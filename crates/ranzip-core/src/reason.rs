//! Why something failed, as a stable code and its values (ADR-0040).
//!
//! An error's sentence is English and is what the command line prints. A person who reads another language needs the same error as
//! something the interface can write in its own words: a `code` that never changes (`not_found.execution`) and the `args` that fill its
//! sentence (`id`). The interface has a message for each code; a code it does not know, from a newer backend, falls back to the sentence.

use std::collections::BTreeMap;

use crate::error::Error;
use crate::model::{ModelError, ModelErrorKind};
use crate::tool::ToolError;

/// A failure as the interface reads it.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Reason {
    /// A stable name for the kind of failure.
    pub code: &'static str,
    /// The values that fill its sentence.
    pub args: BTreeMap<&'static str, String>,
}

impl Reason {
    /// A reason with these values.
    pub fn new<const N: usize>(code: &'static str, args: [(&'static str, String); N]) -> Self {
        Self { code, args: args.into_iter().collect() }
    }
}

/// Something that can say what it is in a code and values.
pub trait Coded {
    /// The failure as a code and its values.
    fn reason(&self) -> Reason;
}

/// Every code a failure of the core can have, with the English sentence the interface starts from. The interface's catalogue has a message for
/// each (`reason.<code>`), and a test checks that none is missing.
pub const CODES: &[(&str, &str)] = &[
    ("lifecycle.invalid_step", "An execution that is {from} cannot take the step “{trigger}”."),
    ("invalid", "Invalid request: {detail}"),
    ("missing", "{detail}"),
    ("not_found.execution", "Execution {id} was not found."),
    ("conflict.execution", "Execution {id} was changed by something else at the same time. Load it again and retry."),
    ("storage", "The storage failed: {detail}"),
    (
        "storage.full",
        "The disk is full, so Ranzip could not save. Free some space and carry on: nothing that was saved is lost, and work that was interrupted continues from where it stopped.",
    ),
    ("internal", "Internal error: {detail}"),
    ("model.failed", "{detail}"),
    ("model.temporary", "{detail}"),
    ("model.cancelled", "The model call was cancelled."),
    ("model.auth", "{detail}"),
    ("model.not_found", "{detail}"),
    ("model.context_too_long", "{detail}"),
    ("model.rate_limited", "{detail}"),
    ("model.unavailable", "{detail}"),
    ("model.refused", "{detail}"),
    ("model.invalid", "{detail}"),
    ("model.unsupported", "{detail}"),
    ("tool.failed", "{detail}"),
    ("tool.temporary", "{detail}"),
    ("id.invalid", "{detail}"),
    ("message", "{detail}"),
    // Agents, teams and evaluation cases.
    (
        "agent.slug_invalid",
        "“{value}” is not a valid agent name: use 1 to 48 lowercase letters, digits and single hyphens.",
    ),
    ("agent.name_length", "The name has 1 to 80 characters."),
    ("agent.description_length", "The description has {max} characters at most."),
    ("agent.instructions_length", "The instructions have {max} characters at most."),
    ("agent.avatar", "The avatar is one emoji and one of the colours accent, ok, warn, err, info or muted."),
    ("agent.picture_missing", "The picture this names is not here. Choose it again, or import a file that carries it."),
    ("picture.broken", "This picture is not whole, or is animated. Save it again as a PNG, JPEG or WebP."),
    ("picture.kind", "A picture is a PNG, JPEG or WebP file."),
    ("picture.size", "A picture is at most {max} pixels on each side."),
    ("picture.too_large", "A picture is at most {max} KB."),
    ("agent.skills_max", "An agent names {max} skills at most."),
    ("agent.skill_name", "“{name}” is not a skill name."),
    ("agent.skill_hash", "The hash of the skill {name} is not a SHA-256."),
    ("agent.skill_twice", "The skill {name} is named twice."),
    ("agent.access_max", "An agent has 64 tool patterns and 64 access entries at most."),
    ("agent.model_missing", "Choose the model the agent uses by default."),
    ("agent.learning_model", "The model that learns is named as `provider/model`, a route or an alias."),
    ("agent.model_patterns_max", "An agent allows 32 model patterns at most."),
    ("agent.metadata_max", "Metadata has 32 entries at most, with short keys and values."),
    ("agent.schema_large", "The expected output schema is larger than 64 KB."),
    ("team.widens_access", "This file would change who {slug} may ask: {items}."),
    ("team.name_length", "The name has 1 to 80 characters."),
    ("team.description_length", "The description has {max} characters at most."),
    ("team.members_max", "A team has 12 members at most."),
    ("team.lead_is_member", "The lead is not also a member: the lead asks the members."),
    ("team.member_twice", "{member} is in the team twice."),
    ("team.colour", "The colour is accent, ok, warn, err, info or muted."),
    ("plan.person_only", "Only a person answers a plan."),
    ("plan.stale", "This answer is for another version of the plan. Read it again."),
    ("plan.replaced", "A newer plan replaced this one."),
    ("plan.answered", "This plan was already answered."),
    ("plan.not_running", "This plan is not being applied."),
    ("plan.busy", "This step cannot be changed now."),
    ("plan.order", "An earlier step of this plan is not over yet."),
    ("plan.dependency", "A step this one needs was not done."),
    ("plan.altered", "The stored plan is not what was approved, so nothing more is applied."),
    ("plan.person_step", "Only you can do this step."),
    ("plan.step_not_waiting", "This step is not waiting for your answer."),
    ("plan.step_needs_answer", "This step needs your answer before it can run."),
    ("plan.changed", "The plan was changed by something else at the same time. Load it again."),
    ("case.name_length", "A case name has 1 to 80 characters."),
    ("case.prompt_length", "A case prompt has 1 to 20000 characters."),
    ("case.needs_check", "A case needs at least one check or a judge."),
    ("case.too_much", "A case has 32 checks, 16 tags and 16 approvals at most."),
    (
        "case.judge",
        "A judge needs a rubric, a pass score from 1 to 5, at most 8 criteria named once with weights from 1 to 10, and a reference of at most 8000 characters.",
    ),
    ("agent.archived", "{slug} is archived, so it cannot run. Bring it back first."),
    ("agent.widens_access", "This file would let {slug} do more than it does now: {items}."),
    ("agent.name_taken", "There is already an agent called {slug}. Choose another short name."),
    ("draft.empty", "Describe what the agent is for."),
    ("draft.too_long", "The description has {max} characters at most."),
    ("draft.no_answer", "The model could not draft it: {why}"),
    ("draft.too_slow", "{model} did not answer in time. Try again, or pick another model."),
    ("draft.unreadable", "{model} did not answer with a draft. Try again, or pick another model."),
    // MCP servers, their sandbox and connections.
    (
        "mcp.server_name_invalid",
        "“{name}” is not a valid server name: use 1 to 32 lowercase letters, digits, '-' or '_', starting with a letter or digit.",
    ),
    (
        "mcp.env_name_invalid",
        "“{name}” is not a variable name: use letters, digits and '_', not starting with a digit.",
    ),
    ("mcp.env_twice", "The variable {name} is listed twice."),
    (
        "mcp.env_case",
        "The variables {first} and {second} differ only by case, which Windows reads as one variable and Ranzip keeps one secret for. Keep one of them.",
    ),
    ("mcp.too_many_servers", "There are already {max} MCP servers. Remove one first."),
    ("mcp.server_exists", "There is already an MCP server called {name}."),
    ("mcp.too_many_tools", "The server lists {count} tools; Ranzip keeps at most {max} per server."),
    ("mcp.reviewer_needed", "Say who is reviewing."),
    ("mcp.tool_gone", "The server does not list {tool} any more, so there is nothing to approve."),
    (
        "mcp.tool_changed",
        "The server changed {tool} after you looked at it, so it was not approved. Read what it says now and approve again.",
    ),
    ("mcp.approve_first", "Approve the tool's definition before choosing not to be asked."),
    (
        "mcp.not_read_only",
        "{tool} does not report itself as read-only (or it reaches outside the server), so it always asks.",
    ),
    ("mcp.not_read_only_at_all", "{tool} does not report itself as read-only, so it always asks."),
    ("mcp.no_server", "There is no MCP server called {name}. `ranzip mcp list` shows them."),
    ("mcp.no_catalog_entry", "The catalogue has no entry called {id}. `ranzip mcp catalog` lists them."),
    ("mcp.no_such_secret", "{name} does not take a secret called {variable}."),
    ("mcp.not_that_secret", "{name} does not take that secret."),
    ("mcp.no_browser_sign_in", "{name} does not sign in with a browser."),
    ("mcp.bad_address", "The server's address is not valid."),
    ("mcp.disappeared", "{name} disappeared while starting."),
    ("mcp.secret_not_kept", "The secret could not be kept ({detail})."),
    ("sandbox.too_many_folders", "A server may be given at most {max} folders."),
    ("sandbox.folder_not_absolute", "“{folder}” is not a folder Ranzip can give a server: use an absolute path."),
    ("sandbox.folder_parent", "“{folder}” goes up with “..”; write the folder itself."),
    ("sandbox.folder_whole_disk", "“{folder}” is the whole disk. Give a server only the folder it needs."),
    ("sandbox.folder_credentials", "“{folder}” holds credentials and is never given to a server."),
    ("sandbox.remote_server", "{name} is a remote server: it runs elsewhere, so there is nothing here to confine."),
    (
        "sandbox.container_command",
        "A container runs servers started with npx, node, uvx, uv or python; {name} is started with {command}.",
    ),
    (
        "connection.name_invalid",
        "“{name}” is not a valid connection name: use 1 to 32 lowercase letters, digits, '-' or '_', starting with a letter or digit.",
    ),
    ("connection.too_many", "There are already {max} connections. Remove one first."),
    ("connection.exists", "There is already a connection called {name}."),
    (
        "account.label_invalid",
        "“{label}” is not a valid account name: use 1 to 40 characters, with no line breaks and no spaces at the ends.",
    ),
    ("account.too_many", "There are already {max} accounts for this provider. Remove one first."),
    ("account.exists", "The provider {provider} already has an account called {label}."),
    ("account.not_found", "There is no account {id}. `ranzip provider accounts` shows them."),
    ("connection.none", "There is no connection called {name}. `ranzip connect list` shows them."),
    ("connection.needs_site", "The site address (for example https://acme.atlassian.net) is needed."),
    ("connection.needs_email", "The account email is needed."),
    ("connection.needs_api_token", "An API token is needed."),
    ("connection.needs_bot_token", "A bot token is needed."),
    ("connection.needs_api_host", "The host (for example api.example.com) is needed."),
    ("connection.needs_user_name", "The user name is needed."),
    ("connection.needs_credential", "The credential is needed."),
    ("connection.needs_webhook_address", "The webhook address is needed."),
    ("connection.needs_signing_key", "A signing key is needed."),
    ("connection.needs_host", "The host is needed."),
    ("connection.needs_database", "The database name is needed."),
    ("connection.needs_user", "The user is needed."),
    ("connection.needs_sqlite_path", "The path of the SQLite file is needed."),
    ("connection.not_signed_in_to", "{kind} connections are not signed in to; give a token."),
    ("connection.one_host", "A connection names one host; wildcards belong in grants."),
    ("connection.bad_header", "That header name cannot carry a credential."),
    ("connection.bad_auth", "The sign-in kind “{other}” is not supported; use bearer, header or basic."),
    ("connection.bad_webhook_address", "The webhook address is not valid."),
    ("connection.webhook_https", "A webhook must be reached over HTTPS (plain HTTP is only for this computer)."),
    ("connection.webhook_userinfo", "The webhook address must not contain a user name or password."),
    ("connection.bad_sslmode", "sslmode is verify-full (the default) or disable (only for this computer)."),
    ("connection.bad_port", "The port is a number from 1 to 65535."),
    ("connection.no_sqlite_file", "There is no SQLite file at {path}."),
    ("connection.not_a_file", "{path} is not a file."),
    ("connection.token_and_sign_in", "A connection takes a token or a sign-in, not both."),
    (
        "connection.no_builtin_app",
        "This build of Ranzip has no {kind} app of its own: register one and give its client id.",
    ),
    ("connection.sign_in_by_signing_in", "A connection is signed in to by signing in, not by giving settings."),
];

/// The English sentence of a reason, from [`CODES`]. A code without an entry gives its code.
pub fn english(reason: &Reason) -> String {
    let template = CODES.iter().find(|(code, _)| *code == reason.code).map_or(reason.code, |(_, text)| *text);
    reason.args.iter().fold(template.to_string(), |text, (name, value)| text.replace(&format!("{{{name}}}"), value))
}

fn detail(text: &str) -> [(&'static str, String); 1] {
    [("detail", text.to_string())]
}

impl Coded for Error {
    fn reason(&self) -> Reason {
        match self {
            Error::InvalidTransition(t) => Reason::new(
                "lifecycle.invalid_step",
                [("from", t.from.to_string()), ("trigger", t.trigger.to_string())],
            ),
            Error::InvalidInput(text) => Reason::new("invalid", detail(text)),
            Error::NotFound(id) => Reason::new("not_found.execution", [("id", id.to_string())]),
            Error::Conflict(id) => Reason::new("conflict.execution", [("id", id.to_string())]),
            Error::Missing(text) => Reason::new("missing", detail(text)),
            Error::Storage(text) if text.starts_with("The disk is full") => Reason::new("storage.full", []),
            Error::Storage(text) => {
                Reason::new("storage", detail(text.strip_prefix("The storage failed: ").unwrap_or(text)))
            }
            Error::Internal(text) => Reason::new("internal", detail(text)),
            Error::Refused(reason) => (**reason).clone(),
        }
    }
}

impl Coded for ModelError {
    fn reason(&self) -> Reason {
        match self {
            ModelError::Transient { message, .. } => Reason::new("model.temporary", detail(message)),
            ModelError::Permanent(message) => Reason::new("model.failed", detail(message)),
            ModelError::Cancelled => Reason::new("model.cancelled", []),
            ModelError::Provider { kind, message, .. } => Reason::new(
                match kind {
                    ModelErrorKind::Auth => "model.auth",
                    ModelErrorKind::NotFound => "model.not_found",
                    ModelErrorKind::ContextTooLong => "model.context_too_long",
                    ModelErrorKind::RateLimited => "model.rate_limited",
                    ModelErrorKind::Unavailable => "model.unavailable",
                    ModelErrorKind::Refused => "model.refused",
                    ModelErrorKind::Invalid => "model.invalid",
                    ModelErrorKind::Cancelled => "model.cancelled",
                    ModelErrorKind::Unsupported => "model.unsupported",
                },
                detail(message),
            ),
        }
    }
}

impl Coded for ToolError {
    fn reason(&self) -> Reason {
        match self {
            ToolError::Retryable(text) => Reason::new("tool.temporary", detail(text)),
            ToolError::Failed(text) => Reason::new("tool.failed", detail(text)),
        }
    }
}

impl Coded for crate::ids::IdError {
    fn reason(&self) -> Reason {
        Reason::new("id.invalid", detail(&self.to_string()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ids::ExecutionId;

    #[test]
    fn a_coded_error_says_in_english_what_its_own_sentence_says() {
        let id = ExecutionId::new();
        let samples: Vec<(Error, Reason)> = vec![
            (Error::NotFound(id), Error::NotFound(id).reason()),
            (Error::Conflict(id), Error::Conflict(id).reason()),
            (
                Error::InvalidInput("Say who is deciding.".into()),
                Error::InvalidInput("Say who is deciding.".into()).reason(),
            ),
            (
                Error::Missing("This execution has no such approval.".into()),
                Error::Missing("This execution has no such approval.".into()).reason(),
            ),
            (Error::Storage("no such table".into()), Error::Storage("no such table".into()).reason()),
            (Error::Internal("a bug".into()), Error::Internal("a bug".into()).reason()),
        ];
        for (error, reason) in samples {
            assert_eq!(english(&reason), error.to_string(), "{}", reason.code);
        }
    }

    #[test]
    fn a_full_disk_has_its_own_code_and_every_code_is_listed_once() {
        let full = Error::Storage("The disk is full, so Ranzip could not save. Free some space and carry on: nothing that was saved is lost, and work that was interrupted continues from where it stopped.".into());
        assert_eq!(full.reason().code, "storage.full");
        assert_eq!(
            english(&full.reason()),
            full.to_string().strip_prefix("The storage failed: ").unwrap_or(&full.to_string())
        );
        let mut seen = std::collections::HashSet::new();
        for (code, _) in CODES {
            assert!(seen.insert(*code), "{code} is listed twice");
        }
    }

    /// `reasons.json` lists every code with its English sentence, for the interface's catalogue and its test. Run the tests with
    /// `UPDATE_REASONS=1` to write it; without it, this fails when the file is not what `CODES` says.
    #[test]
    fn the_list_the_interface_reads_is_current() {
        let list: Vec<[&str; 2]> = CODES.iter().map(|(code, template)| [*code, *template]).collect();
        let text = format!("{}\n", serde_json::to_string_pretty(&list).unwrap());
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("reasons.json");
        if std::env::var_os("UPDATE_REASONS").is_some() {
            std::fs::write(&path, &text).unwrap();
        }
        // A Windows checkout may turn the file's line ends into CRLF; the content is what must match.
        let on_disk = std::fs::read_to_string(&path).unwrap_or_default().replace("\r\n", "\n");
        assert_eq!(on_disk, text, "reasons.json is stale: run the tests with UPDATE_REASONS=1");
    }

    #[test]
    fn model_and_tool_failures_have_codes_by_kind() {
        let rate = ModelError::Provider {
            kind: ModelErrorKind::RateLimited,
            message: "Slow down.".into(),
            retry_after_ms: Some(5),
        };
        assert_eq!((rate.reason().code, rate.reason().args["detail"].as_str()), ("model.rate_limited", "Slow down."));
        assert_eq!(ModelError::Cancelled.reason().code, "model.cancelled");
        assert_eq!(
            ModelError::Transient { message: "busy".into(), retry_after_ms: None }.reason().code,
            "model.temporary"
        );
        assert_eq!(ToolError::Failed("the disk is full".into()).reason().code, "tool.failed");
        assert_eq!(ToolError::Retryable("try again".into()).reason().code, "tool.temporary");
    }
}
