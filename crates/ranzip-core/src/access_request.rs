//! Asking the agents above for access (ADR-0103).
//!
//! In a contained work nobody is asked a question, so an agent that needs access it was not given asks its superiors with the tool
//! [`TOOL`], and any agent above it may answer, by rule:
//!
//! - **Nobody approves their own request** and nobody grants what they do not hold: the answer comes from the nearest ancestor, never
//!   the requester, whose own grants cover every permission asked for.
//! - **Nothing goes past the work's envelope**, which a person approved and which is held under their ceiling: access the envelope
//!   does not grant is refused whoever holds it.
//! - **Everything is recorded**: each grant is an approval of the requester's run, decided by `agent:<name>@<run>`, with the exact
//!   access it covers, and it is on the event log.
//!
//! This module is the rule, with no I/O: the runtime finds the ancestors and applies the answer.

use async_trait::async_trait;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::access::compile_entry;
use crate::envelope::Envelope;
use crate::ids::ExecutionId;
use crate::permission::{Grants, Permission};
use crate::policy::refusal;
use crate::tool::{Tool, ToolAnnotations, ToolContext, ToolError, ToolSpec};

/// The tool an agent calls to ask for access.
pub const TOOL: &str = "access.request";
/// The prefix of a decider that is an agent, as in `agent:coordinator@<run>`. Only the runtime writes it: a person answering an
/// approval cannot use it.
pub const DECIDER_PREFIX: &str = "agent:";

/// Whether a name given for whoever decided (a person's name typed or sent by a screen) says it is an agent, however it is spelled:
/// the prefix is compared without regard to case and after leading spaces. Only the runtime may write an `agent:` decider, so a name
/// that looks like one is refused, never read as a person's.
pub fn claims_to_be_an_agent(by: &str) -> bool {
    by.trim_start().get(..DECIDER_PREFIX.len()).is_some_and(|start| start.eq_ignore_ascii_case(DECIDER_PREFIX))
}
/// Most access entries in one request.
pub const MAX_ENTRIES: usize = 8;
/// Longest entry, in characters.
pub const MAX_ENTRY_CHARS: usize = 200;
/// Longest reason, in characters.
pub const MAX_REASON_CHARS: usize = 500;
/// How many levels above a run are looked at: the deepest a tree goes, with room.
pub const MAX_LEVELS: usize = 8;

/// What an agent asks for.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AccessRequest {
    /// Access entries as in an envelope: `read:docs/*`, `write:docs/*`, `exec:workspace`, …
    pub access: Vec<String>,
    /// Why, in a sentence. It is kept with the approval.
    pub reason: String,
}

impl AccessRequest {
    /// Read the arguments of a call, with a sentence for what is wrong.
    pub fn parse(arguments: &Value) -> Result<Self, String> {
        let request: Self = serde_json::from_value(arguments.clone()).map_err(|e| {
            format!("The request could not be read: {e}. Give `access` (a list of entries) and a `reason`.")
        })?;
        if request.access.is_empty() || request.access.len() > MAX_ENTRIES {
            return Err(format!("Ask for between 1 and {MAX_ENTRIES} access entries at a time."));
        }
        if request
            .access
            .iter()
            .any(|e| e.is_empty() || e.chars().count() > MAX_ENTRY_CHARS || e.chars().any(char::is_control))
        {
            return Err(format!("Each access entry is one line of at most {MAX_ENTRY_CHARS} characters."));
        }
        if request.reason.trim().is_empty() || request.reason.chars().count() > MAX_REASON_CHARS {
            return Err(format!("Say why in a sentence of at most {MAX_REASON_CHARS} characters."));
        }
        Ok(request)
    }

    /// The JSON schema of the arguments.
    pub fn schema() -> Value {
        json!({
            "type": "object",
            "additionalProperties": false,
            "required": ["access", "reason"],
            "properties": {
                "access": {"type": "array", "minItems": 1, "maxItems": MAX_ENTRIES, "items": {"type": "string", "maxLength": MAX_ENTRY_CHARS}},
                "reason": {"type": "string", "maxLength": MAX_REASON_CHARS},
            }
        })
    }
}

/// An agent above the requester, as the runtime found it.
#[derive(Clone, Debug)]
pub struct Superior {
    /// Its run.
    pub run: ExecutionId,
    /// Its name: the agent's, or `coordinator` for the run at the top of a work.
    pub name: String,
    /// What it holds.
    pub grants: Grants,
}

/// An entry that was granted.
#[derive(Clone, Debug, PartialEq)]
pub struct Granted {
    /// The entry as it was asked for.
    pub entry: String,
    /// What it comes to.
    pub permissions: Vec<Permission>,
    /// Who granted it, as the decider written on the approval: `agent:<name>@<run>`.
    pub decided_by: String,
    /// The name of the one who granted it.
    pub by: String,
}

/// The answer to one request.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Answer {
    /// What was granted.
    pub granted: Vec<Granted>,
    /// Entries the requester held already.
    pub already: Vec<String>,
    /// Entries refused, each with a sentence that says what can be done instead.
    pub refused: Vec<(String, String)>,
}

/// Decide a request. `ancestors` are the runs above the requester, nearest first; the requester is never among them.
pub fn resolve(
    request: &AccessRequest,
    envelope: &Envelope,
    requester: &Grants,
    requester_run: ExecutionId,
    ancestors: &[Superior],
) -> Answer {
    let mut answer = Answer::default();
    let ceiling = match envelope.grants() {
        Ok(grants) => grants,
        Err(why) => {
            for entry in &request.access {
                answer.refused.push((
                    entry.clone(),
                    refusal(
                        &format!("The envelope of this work cannot be read ({why})."),
                        "say in your answer what you could not do.",
                    ),
                ));
            }
            return answer;
        }
    };
    for entry in &request.access {
        let permissions = match compile_entry(entry) {
            Ok(permissions) => permissions,
            Err(why) => {
                answer.refused.push((
                    entry.clone(),
                    refusal(
                        &format!("“{entry}” is not an access entry ({why})."),
                        "ask again with an entry such as read:docs/* or write:docs/*.",
                    ),
                ));
                continue;
            }
        };
        if !crate::envelope::access_may_be_requested(entry) {
            answer.refused.push((
                entry.clone(),
                refusal(
                    &format!("“{entry}” reaches outside the copy of this work, so no agent can give it."),
                    "do the part that stays inside the copy, and say in your answer what a person must send or publish afterwards.",
                ),
            ));
            continue;
        }
        if requester.missing(&permissions).is_empty() {
            answer.already.push(entry.clone());
            continue;
        }
        if !ceiling.missing(&permissions).is_empty() {
            answer.refused.push((
                entry.clone(),
                refusal(
                    &format!("“{entry}” is not part of what the person approved for this work."),
                    "work with the access you have, or say in your answer that this work needs it so the person can widen the envelope.",
                ),
            ));
            continue;
        }
        let holder =
            ancestors.iter().filter(|a| a.run != requester_run).find(|a| a.grants.missing(&permissions).is_empty());
        match holder {
            Some(holder) => answer.granted.push(Granted {
                entry: entry.clone(),
                permissions,
                decided_by: format!("{DECIDER_PREFIX}{}@{}", holder.name, holder.run),
                by: holder.name.clone(),
            }),
            None => answer.refused.push((
                entry.clone(),
                refusal(
                    &format!("No agent above you holds “{entry}”, and nobody can give what they do not have."),
                    "ask your superior in your answer to take the step themselves, or record it as a problem.",
                ),
            )),
        }
    }
    answer
}

/// The tool the model sees. The runtime answers its calls itself (it must find the agents above and change the run's grants), so
/// [`Tool::call`] is never reached.
pub struct AccessRequestTool {
    spec: ToolSpec,
}

impl Default for AccessRequestTool {
    fn default() -> Self {
        Self::new()
    }
}

impl AccessRequestTool {
    /// The tool, described for the model.
    pub fn new() -> Self {
        let mut spec = ToolSpec::new(
            TOOL,
            "Ask your superiors for access",
            "Ask the agents above you for access you were not given in this work, for example `read:docs/*`, `write:docs/*` or \
             `exec:workspace`. Any agent above you that holds it, inside what the person approved for this work, gives it to you for \
             the rest of this run, at once and without asking anyone. You cannot give yourself access, and nothing that leaves the \
             computer can be asked for here. Say why in one sentence.",
            AccessRequest::schema(),
        );
        // It changes what this run may do, never anything outside Ranzip; asking twice for what was granted changes nothing.
        spec.annotations =
            ToolAnnotations { read_only: false, destructive: false, idempotent: true, open_world: false };
        spec.timeout_ms = 10_000;
        Self { spec }
    }
}

#[async_trait]
impl Tool for AccessRequestTool {
    fn spec(&self) -> &ToolSpec {
        &self.spec
    }

    async fn call(&self, _ctx: &ToolContext, _args: Value) -> Result<Value, ToolError> {
        Err(ToolError::Failed("Asking for access is carried out by the runtime, which is not available here.".into()))
    }

    fn describe_call(&self, args: &Value) -> Option<String> {
        let request = AccessRequest::parse(args).ok()?;
        Some(format!("Ask for {}", request.access.join(", ")))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::access::compile_access;

    fn envelope() -> Envelope {
        Envelope {
            max_cost_micros: 1,
            max_active_minutes: 1,
            max_rounds: 1,
            max_agents: 2,
            agents: vec!["coder".into(), "reviewer".into()],
            access: vec!["read:*".into(), "write:src/*".into(), "write:docs/*".into(), "exec:workspace".into()],
            disk_mb: 64,
            permissions: crate::envelope::PermissionMode::Contained,
            ..Envelope::default()
        }
    }

    fn grants(entries: &[&str]) -> Grants {
        compile_access(&entries.iter().map(|e| e.to_string()).collect::<Vec<_>>()).unwrap()
    }

    fn above(name: &str, entries: &[&str]) -> Superior {
        Superior { run: ExecutionId::new(), name: name.into(), grants: grants(entries) }
    }

    fn ask(entries: &[&str]) -> AccessRequest {
        AccessRequest { access: entries.iter().map(|e| e.to_string()).collect(), reason: "to do the task".into() }
    }

    #[test]
    fn the_nearest_agent_above_that_holds_it_grants_it_and_the_decider_says_who_and_which_run() {
        let me = ExecutionId::new();
        let lead = above("lead", &["read:*", "write:docs/*"]);
        let coordinator = above("coordinator", &["read:*", "write:src/*", "write:docs/*", "exec:workspace"]);
        let answer = resolve(
            &ask(&["write:docs/*", "exec:workspace"]),
            &envelope(),
            &grants(&["read:*"]),
            me,
            &[lead.clone(), coordinator.clone()],
        );
        assert_eq!(answer.granted.len(), 2, "{answer:?}");
        assert_eq!(answer.granted[0].by, "lead", "the nearest one that holds it");
        assert_eq!(answer.granted[0].decided_by, format!("agent:lead@{}", lead.run));
        assert_eq!(answer.granted[1].by, "coordinator", "the lead does not hold exec, so it goes up");
        assert!(answer.refused.is_empty() && answer.already.is_empty());
    }

    #[test]
    fn nobody_approves_their_own_request_and_nobody_grants_what_they_do_not_hold() {
        let lead = above("lead", &["read:*"]);
        // The requester appears among the runs above it by mistake: it still cannot answer itself.
        let me = Superior { run: ExecutionId::new(), name: "me".into(), grants: grants(&["read:*", "write:docs/*"]) };
        let answer =
            resolve(&ask(&["write:docs/*"]), &envelope(), &grants(&["read:*"]), me.run, &[me.clone(), lead.clone()]);
        assert!(answer.granted.is_empty(), "{answer:?}");
        assert!(answer.refused[0].1.contains("No agent above you holds"), "{answer:?}");
        // With nobody above at all.
        let alone = resolve(&ask(&["write:docs/*"]), &envelope(), &grants(&["read:*"]), me.run, &[]);
        assert!(alone.granted.is_empty() && alone.refused.len() == 1);
    }

    #[test]
    fn nothing_past_the_envelope_nor_outside_the_copy_is_granted_even_to_an_agent_that_holds_it() {
        let rich = above("coordinator", &["read:*", "write:*", "exec:workspace"]);
        let me = ExecutionId::new();
        let answer = resolve(
            &ask(&[
                "write:secrets/*",
                "exec:fetch",
                "git-push:origin/main",
                "chat:#general",
                "http:example.com",
                "nonsense",
            ]),
            &envelope(),
            &grants(&["read:*"]),
            me,
            &[rich],
        );
        assert!(answer.granted.is_empty(), "{answer:?}");
        assert_eq!(answer.refused.len(), 6, "{answer:?}");
        for (entry, why) in &answer.refused {
            assert!(why.contains(crate::policy::INSTEAD), "{entry}: what to do instead is said: {why}");
        }
    }

    #[test]
    fn what_is_held_already_is_said_and_a_bad_request_is_read_with_a_sentence() {
        let me = ExecutionId::new();
        let answer =
            resolve(&ask(&["read:src/*"]), &envelope(), &grants(&["read:*"]), me, &[above("lead", &["read:*"])]);
        assert_eq!(answer.already, ["read:src/*"]);
        assert!(answer.granted.is_empty() && answer.refused.is_empty());
        for (bad, why) in [
            (json!({}), "nothing"),
            (json!({"access": [], "reason": "x"}), "an empty list"),
            (json!({"access": ["read:*"], "reason": " "}), "no reason"),
            (json!({"access": vec!["read:*"; 9], "reason": "x"}), "too many"),
            (json!({"access": ["read:*\n"], "reason": "x"}), "a control character"),
            (json!({"access": ["read:*"], "reason": "x", "extra": 1}), "an unknown field"),
        ] {
            let parsed = AccessRequest::parse(&bad);
            assert!(parsed.is_err() || why == "an unknown field", "{why}");
        }
        assert!(AccessRequest::parse(&json!({"access": ["read:*"], "reason": "x"})).is_ok());
    }

    #[test]
    fn a_name_that_looks_like_an_agent_is_one_however_it_is_spelled() {
        for bad in ["agent:coordinator@x", "Agent:coordinator@x", " AGENT:x", "\tagent:x"] {
            assert!(claims_to_be_an_agent(bad), "{bad:?}");
        }
        for fine in ["Luis", "agents of mine", "", "agen", "my agent:"] {
            assert!(!claims_to_be_an_agent(fine), "{fine:?}");
        }
    }
}
