//! The envelope of a piece of work (ADR-0093): what a person approves once, so the agents doing the work do not ask at every step.
//!
//! An envelope is a set of limits (money, time, rounds, agents, disk), the agents that may take part, what they may reach (a folder of
//! files, a branch, projects, other agents), the commands they may run and the hosts they may read. Inside it, work goes on without
//! asking; outside it, it asks, as before. It is only data and pure checks: the policy that uses it, and the commands it names, are in
//! the crates that enforce them.
//!
//! What an envelope can never hold is as important as what it holds. It names no way out of the computer (pushing, pull requests,
//! messages, webhooks, databases, MCP servers, HTTP writes), no shell, no program that runs a command it is given as text, and no
//! way to widen itself. A person widens an envelope by approving a new one.

use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};
use serde_json::json;

use crate::access::compile_entry;
use crate::agent::AgentSlug;
use crate::approval::canonical_hash;
use crate::permission::{Grants, network_grant};

/// The most money an envelope may allow, in millionths of the currency unit (a thousand units).
pub const MAX_COST_MICROS: u64 = 1_000_000_000;
/// The longest an envelope may allow a piece of work to run, in minutes (a week).
pub const MAX_ACTIVE_MINUTES: u32 = 7 * 24 * 60;
/// The most rounds an envelope may allow.
pub const MAX_ROUNDS: u32 = 100;
/// The most agents an envelope may name, and the most that may work at once (the delegation limit of a tree).
pub const MAX_AGENTS: usize = 32;
/// The most access entries.
pub const MAX_ACCESS: usize = 64;
/// The most command rules.
pub const MAX_COMMANDS: usize = 64;
/// The most words in one command rule.
pub const MAX_RULE_WORDS: usize = 16;
/// The longest word of a command, in characters.
pub const MAX_WORD: usize = 200;
/// The most words in a command line that is checked.
pub const MAX_LINE_WORDS: usize = 256;
/// The most hosts.
pub const MAX_HOSTS: usize = 32;
/// The smallest disk an envelope may allow, in megabytes.
pub const MIN_DISK_MB: u32 = 64;
/// The largest disk an envelope may allow, in megabytes.
pub const MAX_DISK_MB: u32 = 100_000;

/// The families of access an envelope may hold. Everything that reaches outside the computer, or that a command could use to write
/// elsewhere, is left out on purpose: `git-push`, `chat`, `db`, `jira`, `mcp` and `http` (hosts have their own list), and `repo` only
/// to read.
const FAMILIES: &[&str] = &["read", "write", "git", "agent", "project", "task", "org", "code", "repo"];

/// Programs no command rule may name: shells and what runs another program it is given as text, ways to reach other computers or other
/// programs of the system, and the tools that have their own, stricter, place (git).
const DENIED_PROGRAMS: &[&str] = &[
    "sh",
    "bash",
    "zsh",
    "fish",
    "dash",
    "ksh",
    "csh",
    "tcsh",
    "ash",
    "busybox",
    "cmd",
    "powershell",
    "pwsh",
    "env",
    "xargs",
    "nohup",
    "sudo",
    "su",
    "doas",
    "eval",
    "exec",
    "timeout",
    "nice",
    "watch",
    "script",
    "awk",
    "gawk",
    "mawk",
    "nawk",
    "git",
    "ssh",
    "scp",
    "sftp",
    "rsync",
    "nc",
    "ncat",
    "netcat",
    "curl",
    "wget",
    "telnet",
    "ftp",
    "docker",
    "podman",
    "kubectl",
    "osascript",
    "open",
    "xdg-open",
    "launchctl",
    "systemctl",
    "crontab",
    "at",
    "npx",
    "bunx",
    "pnpx",
    "uvx",
];

/// Programs that run the text they are given when asked to: they may be named, but never with a flag that carries code.
const INTERPRETERS: &[&str] = &[
    "node", "nodejs", "deno", "bun", "python", "python2", "python3", "pythonw", "py", "ruby", "perl", "php", "lua",
    "luajit",
];

/// What a person approved for a piece of work.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Envelope {
    /// The most money the work may cost, in millionths of the currency unit.
    pub max_cost_micros: u64,
    /// The most time the agents may spend working, in minutes.
    pub max_active_minutes: u32,
    /// The most rounds (one run of the coordinator each).
    pub max_rounds: u32,
    /// The most agents working at the same time.
    pub max_agents: u32,
    /// The agents that may take part, by name.
    pub agents: Vec<String>,
    /// What they may reach, as the access entries of an agent: `read:src/*`, `write:src/*`, `git:feat/*:write`, `project:ENG`, …
    pub access: Vec<String>,
    /// The commands they may run, each as the start of a command line: `["cargo", "test"]` allows `cargo test --lib`.
    pub commands: Vec<Vec<String>>,
    /// The hosts they may read pages from.
    pub hosts: Vec<String>,
    /// The most disk the copy of the repository and what a build makes may use, in megabytes.
    pub disk_mb: u32,
}

/// The name of a program as it is compared: lowercase, without a folder and without `.exe`, `.cmd` or `.bat`.
fn program_name(program: &str) -> String {
    let name = program.rsplit(['/', '\\']).next().unwrap_or(program).to_ascii_lowercase();
    for suffix in [".exe", ".cmd", ".bat"] {
        if let Some(stripped) = name.strip_suffix(suffix) {
            return stripped.to_string();
        }
    }
    name
}

/// A word of a command: no control characters, not too long.
fn plain_word(word: &str) -> bool {
    !word.is_empty() && word.chars().count() <= MAX_WORD && !word.chars().any(char::is_control)
}

/// Whether `arg` asks an interpreter to run code it is given on the command line (`-c`, `-e`, `-p`, `-pe`, `--eval`, `--print`).
fn carries_code(arg: &str) -> bool {
    if let Some(long) = arg.strip_prefix("--") {
        let name = long.split('=').next().unwrap_or(long);
        return matches!(name, "eval" | "print" | "exec" | "command" | "execute");
    }
    arg.strip_prefix('-').is_some_and(|short| short.chars().any(|c| matches!(c, 'c' | 'e' | 'E' | 'p' | 'x' | 'r')))
}

impl Envelope {
    /// Whether this envelope can be approved, and if not, the first reason, as a sentence for the person.
    pub fn validate(&self) -> Result<(), String> {
        if self.max_cost_micros == 0 || self.max_cost_micros > MAX_COST_MICROS {
            return Err("the envelope needs a cost limit above zero and not above a thousand units of money".into());
        }
        if self.max_active_minutes == 0 || self.max_active_minutes > MAX_ACTIVE_MINUTES {
            return Err("the envelope needs a time limit above zero and not above a week".into());
        }
        if self.max_rounds == 0 || self.max_rounds > MAX_ROUNDS {
            return Err(format!("the envelope needs between 1 and {MAX_ROUNDS} rounds"));
        }
        if self.max_agents == 0 || self.max_agents as usize > MAX_AGENTS {
            return Err(format!("the envelope needs between 1 and {MAX_AGENTS} agents working at once"));
        }
        if !(MIN_DISK_MB..=MAX_DISK_MB).contains(&self.disk_mb) {
            return Err(format!("the envelope needs a disk limit between {MIN_DISK_MB} and {MAX_DISK_MB} megabytes"));
        }
        if self.agents.is_empty() || self.agents.len() > MAX_AGENTS {
            return Err(format!("the envelope names between 1 and {MAX_AGENTS} agents"));
        }
        for agent in &self.agents {
            AgentSlug::new(agent).map_err(|_| format!("“{agent}” is not the name of an agent"))?;
        }
        if self.access.len() > MAX_ACCESS {
            return Err(format!("the envelope has more than {MAX_ACCESS} access entries"));
        }
        for entry in &self.access {
            let family = entry.split(':').next().unwrap_or_default();
            if !FAMILIES.contains(&family) {
                return Err(format!(
                    "“{entry}” reaches outside the work, so an envelope cannot hold it: it would still ask each time"
                ));
            }
            if family == "repo" && entry.ends_with(":write") {
                return Err(format!("“{entry}” writes to a forge, which an envelope cannot allow"));
            }
            compile_entry(entry)?;
        }
        if self.commands.len() > MAX_COMMANDS {
            return Err(format!("the envelope has more than {MAX_COMMANDS} commands"));
        }
        for rule in &self.commands {
            Self::check_rule(rule)?;
        }
        if self.hosts.len() > MAX_HOSTS {
            return Err(format!("the envelope has more than {MAX_HOSTS} hosts"));
        }
        for host in &self.hosts {
            network_grant(host)?;
        }
        Ok(())
    }

    fn check_rule(rule: &[String]) -> Result<(), String> {
        let shown = rule.join(" ");
        let Some(program) = rule.first() else {
            return Err("a command of the envelope is empty".into());
        };
        if rule.len() > MAX_RULE_WORDS || !rule.iter().all(|w| plain_word(w)) {
            return Err(format!("“{shown}” is not a command the envelope can hold"));
        }
        if program.contains(['/', '\\']) {
            return Err(format!("“{shown}” names a program by its place; name it by its name, such as cargo or npm"));
        }
        let name = program_name(program);
        if DENIED_PROGRAMS.contains(&name.as_str()) {
            return Err(format!(
                "“{name}” cannot be allowed to run on its own: it runs, reaches or changes what it is given"
            ));
        }
        if INTERPRETERS.contains(&name.as_str()) && rule[1..].iter().any(|w| carries_code(w)) {
            return Err(format!(
                "“{shown}” would run code written in the command; allow a script or a test command instead"
            ));
        }
        Ok(())
    }

    /// The same envelope in one order and without repeats, so two that mean the same thing are equal and hash the same.
    #[must_use]
    pub fn normalized(&self) -> Envelope {
        let sorted = |list: &[String]| list.iter().cloned().collect::<BTreeSet<_>>().into_iter().collect::<Vec<_>>();
        let commands: BTreeSet<Vec<String>> = self.commands.iter().cloned().collect();
        Envelope {
            agents: sorted(&self.agents),
            access: sorted(&self.access),
            commands: commands.into_iter().collect(),
            hosts: sorted(&self.hosts.iter().map(|h| h.to_ascii_lowercase()).collect::<Vec<_>>()),
            ..self.clone()
        }
    }

    /// The hash of the normalized envelope: what an approval is bound to.
    pub fn hash(&self) -> String {
        canonical_hash(&json!({"envelope": self.normalized()}))
    }

    /// Whether the agent with this name may take part.
    pub fn allows_agent(&self, slug: &str) -> bool {
        self.agents.iter().any(|a| a == slug)
    }

    /// Whether the envelope allows this command line (the program and its arguments, as they would be run, with no shell).
    ///
    /// The program must be named by its name (not a path), a rule must start the line, and an interpreter is never given code on the
    /// command line, whatever the rule says: a rule may allow `node`, but not `node -e …`.
    pub fn allows_command(&self, argv: &[String]) -> bool {
        let Some(program) = argv.first() else { return false };
        if program.contains(['/', '\\']) || !argv.iter().all(|w| plain_word(w)) || argv.len() > MAX_LINE_WORDS {
            return false;
        }
        let name = program_name(program);
        if DENIED_PROGRAMS.contains(&name.as_str()) {
            return false;
        }
        if INTERPRETERS.contains(&name.as_str()) && argv[1..].iter().any(|w| carries_code(w)) {
            return false;
        }
        self.commands.iter().any(|rule| !rule.is_empty() && argv.starts_with(rule))
    }

    /// The grants the work gets: its access, the right to ask each of its agents and to reach its hosts. Never more than that.
    pub fn grants(&self) -> Result<Grants, String> {
        let mut grants = Grants::none();
        let entries = self.access.iter().cloned().chain(self.agents.iter().map(|a| format!("agent:{a}")));
        for entry in entries {
            for permission in compile_entry(&entry)? {
                grants = grants.with(permission);
            }
        }
        for host in &self.hosts {
            grants = grants.with(network_grant(host)?);
        }
        Ok(grants)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::permission::{Action, Permission};

    fn good() -> Envelope {
        Envelope {
            max_cost_micros: 5_000_000,
            max_active_minutes: 120,
            max_rounds: 8,
            max_agents: 4,
            agents: vec!["coder".into(), "reviewer".into()],
            access: vec!["read:*".into(), "write:src/*".into(), "git:zorix/*:write".into()],
            commands: vec![vec!["cargo".into(), "test".into()], vec!["npm".into(), "test".into()], vec!["node".into()]],
            hosts: vec!["docs.rs".into()],
            disk_mb: 4096,
        }
    }

    fn argv(line: &str) -> Vec<String> {
        line.split(' ').map(str::to_string).collect()
    }

    fn words(rule: &[&str]) -> Vec<String> {
        rule.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn a_reasonable_envelope_is_valid_and_each_limit_has_a_floor_and_a_ceiling() {
        assert_eq!(good().validate(), Ok(()));
        let cases: [(&str, Envelope); 8] = [
            ("no money", Envelope { max_cost_micros: 0, ..good() }),
            ("too much money", Envelope { max_cost_micros: MAX_COST_MICROS + 1, ..good() }),
            ("no time", Envelope { max_active_minutes: 0, ..good() }),
            ("more than a week", Envelope { max_active_minutes: MAX_ACTIVE_MINUTES + 1, ..good() }),
            ("no rounds", Envelope { max_rounds: 0, ..good() }),
            ("no agents at once", Envelope { max_agents: 0, ..good() }),
            ("too many at once", Envelope { max_agents: MAX_AGENTS as u32 + 1, ..good() }),
            ("a tiny disk", Envelope { disk_mb: 8, ..good() }),
        ];
        for (why, envelope) in cases {
            assert!(envelope.validate().is_err(), "{why}");
        }
        assert!(Envelope { agents: vec![], ..good() }.validate().is_err(), "an envelope with nobody in it");
        assert!(Envelope { agents: vec!["Not A Slug".into()], ..good() }.validate().is_err());
        assert!(Envelope::default().validate().is_err());
    }

    #[test]
    fn nothing_that_reaches_outside_the_computer_can_be_in_an_envelope() {
        for entry in [
            "git-push:origin/main",
            "chat:slack:#alerts:write",
            "chat:discord:123456789012345678",
            "db:prod",
            "db:prod:write",
            "jira:ENG:write",
            "mcp:github",
            "http:api.example.com",
            "repo:acme/api:write",
            "write:../outside",
            "nonsense",
        ] {
            let envelope = Envelope { access: vec![entry.into()], ..good() };
            assert!(envelope.validate().is_err(), "{entry} must be refused");
        }
        for entry in [
            "read:src/*",
            "write:docs/*",
            "git:main",
            "git:feat/*:write",
            "project:ENG:write",
            "task:ENG-1",
            "org:team",
            "code:python",
            "repo:acme/api",
            "agent:coder",
        ] {
            let envelope = Envelope { access: vec![entry.into()], ..good() };
            assert_eq!(envelope.validate(), Ok(()), "{entry}");
        }
    }

    #[test]
    fn a_command_rule_names_a_program_and_never_a_shell_or_a_way_to_run_text() {
        for rule in [
            vec!["sh", "-c", "make"],
            vec!["bash"],
            vec!["/usr/bin/cargo", "test"],
            vec!["..\\cargo.exe"],
            vec!["cmd.exe", "/C"],
            vec!["env", "cargo"],
            vec!["xargs"],
            vec!["git", "push"],
            vec!["curl", "http://x"],
            vec!["npx", "tool"],
            vec!["awk", "BEGIN{system(\"id\")}"],
            vec!["node", "-e", "1"],
            vec!["python3", "-c", "1"],
            vec!["perl", "-pe", "1"],
            vec!["ruby", "--eval", "1"],
            vec!["cargo", "te\nst"],
            vec![],
        ] {
            let envelope = Envelope { commands: vec![words(&rule)], ..good() };
            assert!(envelope.validate().is_err(), "{rule:?} must be refused");
        }
        for rule in [
            vec!["cargo", "test"],
            vec!["cargo", "clippy", "--", "-D", "warnings"],
            vec!["npm", "run", "test"],
            vec!["node", "--test"],
            vec!["python3", "-m", "pytest"],
            vec!["make", "check"],
        ] {
            let envelope = Envelope { commands: vec![words(&rule)], ..good() };
            assert_eq!(envelope.validate(), Ok(()), "{rule:?}");
        }
    }

    #[test]
    fn a_command_line_is_allowed_only_when_a_rule_starts_it() {
        let envelope = good();
        for line in ["cargo test", "cargo test --lib -- --nocapture", "npm test", "node script.js"] {
            assert!(envelope.allows_command(&argv(line)), "{line}");
        }
        for line in [
            "cargo",
            "cargo build",
            "cargo publish",
            "npm install",
            "/usr/bin/cargo test",
            "./cargo test",
            "sh -c cargo",
            "git status",
            "node -e process.exit()",
            "node -pe 1",
            "node --eval=1",
            "rm -rf src",
            "",
        ] {
            let words: Vec<String> = line.split_whitespace().map(str::to_string).collect();
            assert!(!envelope.allows_command(&words), "{line:?} must not be allowed");
        }
        assert!(!envelope.allows_command(&words(&["cargo", "test", "a\nb"])), "a control character in a word");
        assert!(!Envelope::default().allows_command(&argv("cargo test")), "nothing is allowed by default");
    }

    #[test]
    fn a_rule_that_allows_an_interpreter_never_lets_it_run_code_from_the_command_line() {
        let envelope = Envelope { commands: vec![vec!["python3".into()]], ..good() };
        assert!(envelope.allows_command(&argv("python3 tools/check.py")));
        assert!(envelope.allows_command(&argv("python3 -m pytest")));
        assert!(!envelope.allows_command(&argv("python3 -c print(1)")));
        assert!(!envelope.allows_command(&argv("python3 -Sc 1")));
    }

    #[test]
    fn two_envelopes_that_mean_the_same_thing_have_the_same_hash_and_any_change_changes_it() {
        let a = good();
        let b = Envelope {
            agents: vec!["reviewer".into(), "coder".into(), "coder".into()],
            access: vec!["git:zorix/*:write".into(), "write:src/*".into(), "read:*".into()],
            commands: vec![vec!["node".into()], vec!["npm".into(), "test".into()], vec!["cargo".into(), "test".into()]],
            hosts: vec!["DOCS.RS".into()],
            ..good()
        };
        assert_eq!(a.hash(), b.hash());
        assert_eq!(a.hash().len(), 64);
        for changed in [
            Envelope { max_cost_micros: a.max_cost_micros + 1, ..good() },
            Envelope { max_rounds: a.max_rounds + 1, ..good() },
            Envelope { agents: vec!["coder".into()], ..good() },
            Envelope { access: vec!["read:*".into()], ..good() },
            Envelope { commands: vec![], ..good() },
            Envelope { disk_mb: a.disk_mb + 1, ..good() },
        ] {
            assert_ne!(a.hash(), changed.hash());
        }
    }

    #[test]
    fn the_grants_are_the_access_the_agents_and_the_hosts_and_nothing_more() {
        let grants = good().grants().unwrap();
        assert!(grants.allows(&Permission::new(Action::Write, "git:zorix/x")));
        assert!(grants.allows(&Permission::new(Action::Execute, "agent:coder")));
        assert!(grants.allows(&Permission::new(Action::Network, "http:docs.rs")));
        assert!(!grants.allows(&Permission::new(Action::Execute, "agent:writer")), "only the agents it names");
        assert!(
            !grants.allows(&Permission::new(Action::Write, "git-push:origin/zorix/x")),
            "committing is not pushing"
        );
        assert!(!grants.allows(&Permission::new(Action::Write, "git:main")));
        assert!(!grants.allows(&Permission::new(Action::Network, "http:evil.example")));
        assert!(good().allows_agent("coder") && !good().allows_agent("writer"));
    }

    #[test]
    fn an_envelope_round_trips_and_refuses_a_field_it_does_not_know() {
        let text = serde_json::to_string(&good()).unwrap();
        assert_eq!(serde_json::from_str::<Envelope>(&text).unwrap(), good());
        let mut value: serde_json::Value = serde_json::from_str(&text).unwrap();
        value["allow_everything"] = json!(true);
        assert!(serde_json::from_value::<Envelope>(value).is_err());
    }
}
