//! What a person means by `--allow-http`, `--allow-repo` and the like, as grants (ADR-0021). Each flag names a resource; the
//! hub adds the permission on the resource and the right to use the tools that reach it, so one flag is enough.

use crate::permission::{
    Action, Grants, Permission, network_grant, tool_grant, validate_workspace_pattern, workspace_grant,
};

/// The tools that read the files a `read:` entry names.
const READ_TOOLS: [&str; 5] = ["workspace.read", "workspace.list", "workspace.search", "image.view", "code.check"];
/// The tools that change the files a `write:` entry names.
const WRITE_TOOLS: [&str; 2] = ["workspace.write", "workspace.edit"];

fn tools(patterns: &[&str]) -> Vec<Permission> {
    patterns.iter().map(|p| tool_grant(p).expect("a fixed tool pattern is valid")).collect()
}

/// `name` or `name:write`: the resource and whether writing is meant too.
fn split_write(text: &str) -> (&str, bool) {
    match text.strip_suffix(":write") {
        Some(rest) => (rest, true),
        None => (text, false),
    }
}

fn with_actions(prefix: &str, resource: &str, write: bool) -> Vec<Permission> {
    let name = format!("{prefix}:{resource}");
    let mut grants = vec![Permission::new(Action::Read, name.clone())];
    if write {
        grants.push(Permission::new(Action::Write, name));
    }
    grants
}

fn plain(text: &str, extra: &str) -> bool {
    !text.is_empty()
        && text.len() <= 100
        && text.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-') || extra.contains(c))
}

/// `--allow-http HOST`: reach this host over HTTPS with `http.get`, `http.request` and `webhook.send`.
pub fn http(host: &str) -> Result<Vec<Permission>, String> {
    let mut grants = vec![network_grant(host)?];
    grants.extend(tools(&["http.get", "http.request", "webhook.send"]));
    Ok(grants)
}

/// `--allow-repo [github:|gitlab:]OWNER/REPO[:write]`. Without a forge, both are meant (the connection decides which host
/// answers). `OWNER/*` covers every repository of an owner.
pub fn repo(text: &str) -> Result<Vec<Permission>, String> {
    let (text, write) = split_write(text);
    let (forges, path): (&[&str], &str) = if let Some(rest) = text.strip_prefix("github:") {
        (&["github"], rest)
    } else if let Some(rest) = text.strip_prefix("gitlab:") {
        (&["gitlab"], rest)
    } else {
        (&["github", "gitlab"], text)
    };
    let slashes = path.matches('/').count();
    let ok = plain(path, "/*")
        && (slashes == 1 || (slashes >= 1 && forges == ["gitlab"]))
        && !path.starts_with('/')
        && path.split('/').all(|part| !part.is_empty() && part != "." && part != "..");
    if !ok {
        return Err("use OWNER/REPO (or OWNER/*), for example `acme/api` or `gitlab:group/project:write`".into());
    }
    let mut grants = Vec::new();
    for forge in forges {
        grants.extend(with_actions(forge, path, write));
        grants.extend(tools(&[&format!("{forge}.*")]));
    }
    Ok(grants)
}

/// `--allow-jira KEY[:write]`: a Jira project, or `*`.
pub fn jira(text: &str) -> Result<Vec<Permission>, String> {
    let (key, write) = split_write(text);
    let key = key.to_ascii_uppercase();
    if key != "*" && !(plain(&key, "") && key.chars().all(|c| c.is_ascii_uppercase() || c.is_ascii_digit() || c == '_'))
    {
        return Err("use a Jira project key such as `ENG` or `ENG:write`".into());
    }
    let mut grants = with_actions("jira", &key, write);
    grants.extend(tools(&["jira.*"]));
    Ok(grants)
}

/// `--allow-chat slack:CHANNEL[:write]`, `slack:dm[:write]` (every direct message between two people) or
/// `discord:CHANNEL_ID[:write]`.
pub fn chat(text: &str) -> Result<Vec<Permission>, String> {
    let (text, write) = split_write(text);
    let Some((service, channel)) = text.split_once(':') else {
        return Err("use slack:#channel or discord:<channel id>, for example `slack:#alerts:write`".into());
    };
    if !matches!(service, "slack" | "discord") || !plain(channel, "#*") {
        return Err("use slack:#channel or discord:<channel id>, for example `slack:#alerts:write`".into());
    }
    let mut grants = with_actions(service, channel, write);
    grants.extend(tools(&[&format!("{service}.*")]));
    Ok(grants)
}

/// `--allow-db NAME[:write]`: a database connection.
pub fn db(text: &str) -> Result<Vec<Permission>, String> {
    let (name, write) = split_write(text);
    if name != "*" && !crate::integrations::valid_name(name) {
        return Err("use the name of a database connection, for example `prod` or `prod:write`".into());
    }
    let mut grants = with_actions("db", name, write);
    grants.extend(tools(&["db.*"]));
    Ok(grants)
}

/// `--allow-code LANGUAGE`: run code in the sandbox.
pub fn code(language: &str) -> Result<Vec<Permission>, String> {
    if !matches!(language, "javascript" | "python") {
        return Err("use javascript or python".into());
    }
    let mut grants = vec![Permission::new(Action::Execute, format!("code:{language}"))];
    grants.extend(tools(&["code.*"]));
    Ok(grants)
}

/// `agent:SLUG` or `agent:*`: ask this agent (or any agent) to do part of the work with `agents.delegate` (ADR-0029). The agent
/// asked still gets only what its own grants and its caller's grants share.
pub fn agent(slug: &str) -> Result<Vec<Permission>, String> {
    if slug != "*" {
        crate::agent::AgentSlug::new(slug)
            .map_err(|_| "agent: takes an agent's name, such as `agent:researcher`, or `*`".to_string())?;
    }
    let mut grants = vec![Permission::new(Action::Execute, format!("agent:{slug}"))];
    grants.extend(tools(&[crate::delegation::TOOL]));
    Ok(grants)
}

/// `project:KEY[:write]`: read the tasks of a project with `tasks.list` and `tasks.get`; with `:write`, plan it too with
/// `tasks.create`, `tasks.update`, `tasks.move` and `tasks.comment`. Every write still asks a person (ADR-0037).
pub fn project(text: &str) -> Result<Vec<Permission>, String> {
    let (key, write) = split_write(text);
    crate::project::ProjectKey::new(key)?;
    let mut grants = with_actions("project", key, write);
    grants.extend(tools(&["tasks.list", "tasks.get"]));
    if write {
        grants.extend(tools(&["tasks.create", "tasks.update", "tasks.move", "tasks.comment"]));
    }
    Ok(grants)
}

/// `task:KEY`: report progress, add deliverables and leave notes on this one task, with `task.report_progress`,
/// `task.add_deliverable` and `task.note`. A run a task started gets this and nothing wider.
pub fn task(key: &str) -> Result<Vec<Permission>, String> {
    key.parse::<crate::project::TaskKey>()?;
    let mut grants = vec![Permission::new(Action::Write, format!("task:{key}"))];
    grants.extend(tools(&["task.report_progress", "task.add_deliverable", "task.note"]));
    Ok(grants)
}

/// `exec:workspace`, `exec:fetch` or `exec:install:npm`: run commands in the workspace with `exec.run` (in the system's sandbox, with no
/// network), prepare the dependencies of a build with `exec.fetch` (the one step with the network on), or add npm packages with
/// `exec.install` (the same, without install scripts). Every call still asks a person, unless the envelope of a piece of work names the
/// command (`exec.fetch` is never let through; `exec.install` is, only when the work's envelope holds `exec:install:npm`).
pub fn exec(what: &str) -> Result<Vec<Permission>, String> {
    if what == "browser" {
        // The application of the work and a browser that reaches nothing but it (ADR-0108).
        let mut grants = vec![Permission::new(Action::Execute, crate::envelope::BROWSER_ACCESS)];
        grants.extend(tools(crate::envelope::BROWSER_TOOLS));
        return Ok(grants);
    }
    let (resource, tool) = match what {
        "workspace" => ("exec:workspace", crate::envelope::EXEC_TOOL),
        "fetch" => ("exec:fetch", crate::envelope::FETCH_TOOL),
        "install:npm" => ("exec:install", crate::envelope::INSTALL_TOOL),
        _ => return Err(
            "exec: takes `workspace` (run commands), `fetch` (prepare dependencies), `install:npm` (add npm packages) or `browser` (run the application and use it in a browser), for example `exec:workspace`"
                .into(),
        ),
    };
    let mut grants = vec![Permission::new(Action::Execute, resource)];
    grants.extend(tools(&[tool]));
    Ok(grants)
}

/// `review:code`: read the diff Ranzip prepares of what the work built and give a verdict on it, with `review.diff` and `review.verdict`.
/// It gives no right to read files, write or run anything; Ranzip refuses the verdict of an agent that wrote part of the work.
pub fn review(what: &str) -> Result<Vec<Permission>, String> {
    if what != "code" {
        return Err("review: takes `code`, for example `review:code`".into());
    }
    let mut grants = vec![Permission::new(Action::Execute, crate::envelope::REVIEW_ACCESS)];
    grants.extend(tools(crate::envelope::REVIEW_TOOLS));
    Ok(grants)
}

/// A branch name or pattern of the workspace's repository: letters, digits, `/`, `-`, `_`, `.`, and a `*` at the end.
fn branch_pattern(text: &str) -> bool {
    let name = text.strip_suffix('*').unwrap_or(text);
    text == "*"
        || (plain(name, "/") && !name.starts_with(['/', '.', '-']) && !name.contains("..") && !name.contains("//"))
}

/// `--allow-git BRANCH[:write]`: look at the workspace's repository on a branch, and with `:write` commit and switch to it.
/// What files a run sees and commits still needs the file grants.
pub fn git(text: &str) -> Result<Vec<Permission>, String> {
    let (branch, write) = split_write(text);
    if !branch_pattern(branch) {
        return Err("use a branch such as `main`, `feat/*` or `*`, optionally `:write`".into());
    }
    let mut grants = with_actions("git", branch, write);
    grants.extend(tools(&["git.status", "git.diff", "git.log"]));
    if write {
        grants.extend(tools(&["git.branch", "git.commit"]));
    }
    Ok(grants)
}

/// `--allow-git-push REMOTE/BRANCH`: push to a branch of a configured remote. Every push still asks a person.
pub fn git_push(text: &str) -> Result<Vec<Permission>, String> {
    let Some((remote, branch)) = text.split_once('/') else {
        return Err("use REMOTE/BRANCH, for example `origin/feat/*`".into());
    };
    if !plain(remote, "") || remote.starts_with(['-', '.']) || !branch_pattern(branch) {
        return Err("use REMOTE/BRANCH, for example `origin/feat/*`".into());
    }
    let mut grants = vec![Permission::new(Action::Write, format!("git-push:{remote}/{branch}"))];
    grants.extend(tools(&["git.push"]));
    Ok(grants)
}

/// `org:team`: read who reports to the agent, what they have open, what they spent this week and how free they are, with
/// `org.team`. A virtual manager gets this to plan the week and write the report (ADR-0038).
pub fn org(what: &str) -> Result<Vec<Permission>, String> {
    if what != "team" {
        return Err("org: takes `team`, for example `org:team`".into());
    }
    let mut grants = vec![Permission::new(Action::Read, "org:team")];
    grants.extend(tools(&["org.team"]));
    Ok(grants)
}

/// One access entry of an agent, in the syntax of the `--allow-…` flags with a prefix naming the family:
/// `http:HOST`, `repo:[github:|gitlab:]OWNER/REPO[:write]`, `jira:KEY[:write]`, `chat:slack:#channel[:write]`,
/// `chat:discord:ID[:write]`, `db:NAME[:write]`, `code:LANGUAGE`, `mcp:SERVER` (every tool of an MCP server), `agent:SLUG` (ask that agent, or `*`),
/// `project:KEY[:write]` (a project's tasks), `task:KEY` (one task), `org:team` (the workers who report to it),
/// `exec:workspace`, `exec:fetch`, `git:BRANCH[:write]`, `git-push:REMOTE/BRANCH`, `read:PATTERN`
/// and `write:PATTERN` (workspace paths, relative).
pub fn compile_entry(entry: &str) -> Result<Vec<Permission>, String> {
    let (family, rest) = entry.split_once(':').ok_or_else(|| {
        format!(
            "“{entry}” needs a family before the colon: http, repo, jira, chat, db, code, mcp, agent, project, task, org, git, git-push, read or write."
        )
    })?;
    match family {
        "http" => http(rest),
        "repo" => repo(rest),
        "jira" => jira(rest),
        "chat" => chat(rest),
        "db" => db(rest),
        "code" => code(rest),
        "mcp" => {
            if !crate::integrations::valid_name(rest) {
                return Err("mcp: takes the name of a server, for example `mcp:github`".into());
            }
            Ok(vec![tool_grant(&format!("mcp.{rest}.*"))?])
        }
        "agent" => agent(rest),
        "project" => project(rest),
        "task" => task(rest),
        "org" => org(rest),
        "exec" => exec(rest),
        "review" => review(rest),
        "git" => git(rest),
        "git-push" => git_push(rest),
        "read" | "write" => {
            validate_workspace_pattern(rest)?;
            let action = if family == "read" { Action::Read } else { Action::Write };
            // The right on the files comes with the tools that use it, as `exec:` and `agent:` do: an agent given `read:src/*` can
            // read those files without also being given the tool by name. Which files stays decided by the pattern alone.
            let mut grants = vec![workspace_grant(action, rest)?];
            grants.extend(tools(if family == "read" { &READ_TOOLS[..] } else { &WRITE_TOOLS[..] }));
            Ok(grants)
        }
        other => Err(format!(
            "“{other}” is not a family of access (http, repo, jira, chat, db, code, mcp, agent, project, task, org, git, git-push, read, write)."
        )),
    }
}

/// Every access entry of an agent as grants. Fails on the first entry that is not valid.
pub fn compile_access(entries: &[String]) -> Result<Grants, String> {
    let mut grants = Grants::none();
    for entry in entries {
        for permission in compile_entry(entry)? {
            grants = grants.with(permission);
        }
    }
    Ok(grants)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn has(grants: &[Permission], action: Action, resource: &str) -> bool {
        grants.iter().any(|g| g.action == action && g.resource == resource)
    }

    #[test]
    fn reading_or_writing_files_grants_the_tools_that_do_it_and_only_on_those_files() {
        let read = compile_access(&["read:src/*".into()]).unwrap();
        for tool in READ_TOOLS {
            assert!(read.allows(&Permission::use_tool(tool)), "{tool}");
        }
        for tool in WRITE_TOOLS {
            assert!(!read.allows(&Permission::use_tool(tool)), "reading is not writing: {tool}");
        }
        assert!(read.allows(&Permission::new(Action::Read, "workspace:src/main.rs")));
        assert!(!read.allows(&Permission::new(Action::Read, "workspace:secrets/key")), "only the files named");
        assert!(!read.allows(&Permission::new(Action::Write, "workspace:src/main.rs")));
        let write = compile_access(&["write:docs/*".into()]).unwrap();
        for tool in WRITE_TOOLS {
            assert!(write.allows(&Permission::use_tool(tool)), "{tool}");
        }
        assert!(write.allows(&Permission::new(Action::Write, "workspace:docs/a.md")));
        assert!(!write.allows(&Permission::new(Action::Write, "workspace:src/main.rs")));
        assert!(!write.allows(&Permission::use_tool("exec.run")), "nothing else comes with it");
    }

    #[test]
    fn asking_an_agent_grants_execute_on_it_and_the_delegate_tool() {
        let one = compile_entry("agent:researcher").unwrap();
        assert!(has(&one, Action::Execute, "agent:researcher") && has(&one, Action::UseTool, "agents.delegate"));
        let grants = compile_access(&["agent:researcher".into()]).unwrap();
        assert!(grants.allows(&Permission::new(Action::Execute, "agent:researcher")));
        assert!(!grants.allows(&Permission::new(Action::Execute, "agent:writer")), "only the one that was named");
        let any = compile_access(&["agent:*".into()]).unwrap();
        assert!(any.allows(&Permission::new(Action::Execute, "agent:writer")));
        for bad in ["agent:", "agent:Not A Slug", "agent:a/b"] {
            assert!(compile_entry(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn exec_access_grants_the_right_to_run_or_to_fetch_and_the_matching_tool_and_nothing_else() {
        let run = compile_entry("exec:workspace").unwrap();
        assert!(has(&run, Action::Execute, "exec:workspace") && has(&run, Action::UseTool, "exec.run"));
        assert!(!has(&run, Action::UseTool, "exec.fetch"), "running is not fetching");
        let fetch = compile_access(&["exec:fetch".into()]).unwrap();
        assert!(
            fetch.allows(&Permission::new(Action::Execute, "exec:fetch"))
                && fetch.allows(&Permission::use_tool("exec.fetch"))
        );
        assert!(
            !fetch.allows(&Permission::new(Action::Execute, "exec:workspace"))
                && !fetch.allows(&Permission::use_tool("exec.run"))
        );
        for bad in [
            "exec:",
            "exec:shell",
            "exec:*",
            "exec:workspace:write",
            "exec:install",
            "exec:install:pnpm",
            "exec:install:*",
        ] {
            assert!(compile_entry(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn the_install_entry_grants_the_install_tool_and_nothing_else() {
        let install = compile_access(&["exec:install:npm".into()]).unwrap();
        assert!(
            install.allows(&Permission::new(Action::Execute, "exec:install"))
                && install.allows(&Permission::use_tool("exec.install"))
        );
        for not in [Permission::use_tool("exec.fetch"), Permission::use_tool("exec.run")] {
            assert!(!install.allows(&not), "{not:?}");
        }
        assert!(!install.allows(&Permission::new(Action::Execute, "exec:fetch")));
    }

    #[test]
    fn the_browser_entry_grants_the_application_and_the_browser_tools_and_no_other_way_to_run_something() {
        let browser = compile_access(&["exec:browser".into()]).unwrap();
        assert!(browser.allows(&Permission::new(Action::Execute, "exec:browser")));
        for tool in crate::envelope::BROWSER_TOOLS {
            assert!(browser.allows(&Permission::use_tool(tool)), "{tool}");
        }
        for not in ["exec.run", "exec.fetch", "exec.install", "http.request"] {
            assert!(!browser.allows(&Permission::use_tool(not)), "{not}");
        }
        assert!(!browser.allows(&Permission::new(Action::Execute, "exec:workspace")));
        assert!(compile_entry("exec:browsers").is_err());
    }

    #[test]
    fn the_review_entry_grants_the_two_tools_of_a_reviewer_and_nothing_that_changes_anything() {
        let reviewer = compile_access(&["review:code".into()]).unwrap();
        for tool in crate::envelope::REVIEW_TOOLS {
            assert!(reviewer.allows(&Permission::use_tool(tool)), "{tool}");
        }
        for not in ["workspace.write", "workspace.read", "exec.run", "work.deliver", "work.prove"] {
            assert!(!reviewer.allows(&Permission::use_tool(not)), "{not}");
        }
        assert!(!reviewer.allows(&Permission::new(Action::Write, "workspace:src/a.rs")));
        assert!(compile_entry("review:everything").is_err());
        assert!(compile_entry("review").is_err());
    }

    #[test]
    fn git_access_covers_the_branch_named_and_pushing_is_its_own_grant() {
        let read = compile_entry("git:main").unwrap();
        assert!(has(&read, Action::Read, "git:main") && !has(&read, Action::Write, "git:main"));
        assert!(has(&read, Action::UseTool, "git.diff") && !has(&read, Action::UseTool, "git.commit"));
        let write = compile_access(&["git:feat/*:write".into()]).unwrap();
        assert!(write.allows(&Permission::new(Action::Write, "git:feat/x")));
        assert!(!write.allows(&Permission::new(Action::Write, "git:main")));
        assert!(!write.allows(&Permission::new(Action::Write, "git-push:origin/feat/x")), "committing is not pushing");
        let push = compile_access(&["git-push:origin/feat/*".into()]).unwrap();
        assert!(push.allows(&Permission::new(Action::Write, "git-push:origin/feat/x")));
        assert!(!push.allows(&Permission::new(Action::Write, "git-push:upstream/feat/x")));
        assert!(!push.allows(&Permission::new(Action::Write, "git-push:origin/main")));
        for bad in ["git:", "git:-f", "git:a b", "git:*x", "git-push:origin", "git-push:or*/x", "git-push:/x"] {
            assert!(compile_entry(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn one_flag_grants_the_resource_and_the_tools_that_reach_it() {
        let grants = http("api.example.com").unwrap();
        assert!(has(&grants, Action::Network, "http:api.example.com"));
        assert!(has(&grants, Action::UseTool, "http.get") && has(&grants, Action::UseTool, "webhook.send"));

        let repo_grants = repo("acme/api").unwrap();
        assert!(
            has(&repo_grants, Action::Read, "github:acme/api") && has(&repo_grants, Action::Read, "gitlab:acme/api")
        );
        assert!(!repo_grants.iter().any(|g| g.action == Action::Write), "read only unless :write");
        let writing = repo("github:acme/*:write").unwrap();
        assert!(has(&writing, Action::Write, "github:acme/*") && !has(&writing, Action::Read, "gitlab:acme/*"));
        assert!(has(&writing, Action::UseTool, "github.*"));

        assert!(has(&jira("eng:write").unwrap(), Action::Write, "jira:ENG"));
        assert!(has(&chat("slack:#alerts:write").unwrap(), Action::Write, "slack:#alerts"));
        let dm = chat("slack:dm").unwrap();
        assert!(has(&dm, Action::Read, "slack:dm") && !has(&dm, Action::Write, "slack:dm"), "read only unless :write");
        assert!(has(&chat("slack:dm:write").unwrap(), Action::Write, "slack:dm"));
        assert!(has(&chat("discord:123456789012345678").unwrap(), Action::Read, "discord:123456789012345678"));
        assert!(
            has(&db("prod").unwrap(), Action::Read, "db:prod") && !has(&db("prod").unwrap(), Action::Write, "db:prod")
        );
        assert!(has(&code("python").unwrap(), Action::Execute, "code:python"));
    }

    #[test]
    fn an_agent_access_list_compiles_to_grants_and_a_bad_entry_names_itself() {
        let grants = compile_access(&[
            "http:api.example.com".into(),
            "repo:acme/api:write".into(),
            "db:prod".into(),
            "mcp:github".into(),
            "read:docs/*".into(),
            "code:python".into(),
        ])
        .unwrap();
        assert!(grants.allows(&Permission::new(Action::Network, "http:api.example.com")));
        assert!(grants.allows(&Permission::new(Action::Write, "github:acme/api")));
        assert!(grants.allows(&Permission::use_tool("mcp.github.create_issue")));
        assert!(grants.allows(&Permission::new(Action::Read, "workspace:docs/a.md")));
        assert!(!grants.allows(&Permission::new(Action::Write, "workspace:docs/a.md")));
        for bad in ["nocolon", "ftp:host", "repo:nonsense", "mcp:Bad Name", "read:../etc", "chat:teams:x"] {
            let error = compile_access(&[bad.to_string()]).unwrap_err();
            assert!(!error.is_empty(), "{bad}");
        }
    }

    #[test]
    fn a_project_grant_reads_its_tasks_and_writing_adds_the_planning_tools() {
        let read = compile_access(&["project:OPS".into()]).unwrap();
        assert!(read.allows(&Permission::new(Action::Read, "project:OPS")));
        assert!(read.allows(&Permission::use_tool("tasks.list")));
        assert!(
            !read.allows(&Permission::use_tool("tasks.move"))
                && !read.allows(&Permission::new(Action::Write, "project:OPS"))
        );
        let write = compile_access(&["project:OPS:write".into()]).unwrap();
        assert!(
            write.allows(&Permission::new(Action::Write, "project:OPS"))
                && write.allows(&Permission::use_tool("tasks.move"))
        );
        assert!(!write.allows(&Permission::new(Action::Write, "project:WEB")), "only the project that was named");
        let one = compile_access(&["task:OPS-38".into()]).unwrap();
        assert!(
            one.allows(&Permission::new(Action::Write, "task:OPS-38"))
                && one.allows(&Permission::use_tool("task.add_deliverable"))
        );
        assert!(
            !one.allows(&Permission::new(Action::Write, "task:OPS-39"))
                && !one.allows(&Permission::use_tool("tasks.move"))
        );
        for bad in ["project:ops", "project:", "task:OPS", "task:ops-1", "project:TOOLONG"] {
            assert!(compile_entry(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn nonsense_is_refused_with_an_example() {
        for bad in ["", "no-slash", "a/b/c", "../x", "a b/c"] {
            assert!(repo(bad).is_err(), "{bad}");
        }
        assert!(repo("group/sub/project").is_err(), "a bare path with two slashes is not an owner/repo");
        assert!(repo("gitlab:group/sub/project").is_ok(), "GitLab has nested groups");
        for bad in ["", "e n g", "ENG-1"] {
            assert!(jira(bad).is_err(), "{bad}");
        }
        assert!(chat("teams:x").is_err() && chat("slack").is_err());
        assert!(db("Prod Server").is_err());
        assert!(code("ruby").is_err());
        assert!(http("bad host").is_err());
        assert!(http("*.example.com").is_err(), "a * is only allowed at the end");
        assert!(http("api.example.*").is_ok());
    }
}
