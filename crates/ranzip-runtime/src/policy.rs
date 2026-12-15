//! The default policy engine (ADR-0006).
//!
//! Order of decisions for a tool call: forbidden actions, explicit deny rules, environment restrictions, grants, then
//! approval requirements. Anything not allowed explicitly is denied.
//!
//! A run that belongs to a piece of work carries the envelope a person approved for it (ADR-0093). Inside the envelope, a call that
//! only the default would hold for a person runs without asking. Nothing else loosens: a tool a person must approve, a tool that reaches
//! outside the computer, an agent's own list of what it always asks, a worker's list, an explicit rule, a level that only suggests, and
//! every denial stay as they were.

use ranzip_core::delegation::meta;
use ranzip_core::{
    AgentPermissions, Autonomy, AutonomyLevel, Execution, Failure, Grants, LimitKind, Permission, PermissionLevel,
    PermissionMode, PolicyDecision, PolicyEngine, PolicyRequest, ToolSpec, lists_tool,
};
use serde::{Deserialize, Serialize};

/// What a rule does to the calls it matches.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Effect {
    /// Never run these calls.
    Deny,
    /// Always ask a person first.
    RequireApproval,
}

/// A rule about tools. `tool` is a tool id, or a prefix ending in `*`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Rule {
    /// The tool id or pattern.
    pub tool: String,
    /// What to do.
    pub effect: Effect,
    /// Why, shown to the person or the model.
    #[serde(default)]
    pub reason: Option<String>,
}

impl Rule {
    fn matches(&self, tool_id: &str) -> bool {
        match self.tool.strip_suffix('*') {
            Some(prefix) => tool_id.starts_with(prefix),
            None => self.tool == tool_id,
        }
    }
}

/// The settings of the default policy engine.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Policy {
    /// Rules about specific tools.
    pub rules: Vec<Rule>,
    /// Permissions that are refused whatever the grants say (same pattern syntax as grants).
    pub forbidden: Vec<Permission>,
    /// Ask a person before running a tool that is marked destructive and not read-only.
    pub approve_destructive: bool,
    /// Allow tools that reach outside this computer. Turn off for an offline environment.
    pub allow_open_world: bool,
}

impl Default for Policy {
    fn default() -> Self {
        Self { rules: Vec::new(), forbidden: Vec::new(), approve_destructive: true, allow_open_world: true }
    }
}

/// The default [`PolicyEngine`].
#[derive(Clone, Debug, Default)]
pub struct DefaultPolicy {
    policy: Policy,
}

impl DefaultPolicy {
    /// An engine with these settings.
    pub fn new(policy: Policy) -> Self {
        Self { policy }
    }

    /// The settings.
    pub fn policy(&self) -> &Policy {
        &self.policy
    }
}

fn deny(reason: String) -> PolicyDecision {
    PolicyDecision::Deny { reason }
}

/// How strict an answer is: of several, the highest wins.
fn strictness(decision: &PolicyDecision) -> u8 {
    match decision {
        PolicyDecision::Allow => 0,
        PolicyDecision::AllowUnattended { .. } => 1,
        PolicyDecision::RequireApproval { .. } | PolicyDecision::Queue { .. } => 2,
        PolicyDecision::Suggest { .. } => 3,
        PolicyDecision::Deny { .. } => 4,
    }
}

/// The stricter of two answers; of two as strict, the first.
fn stricter(first: PolicyDecision, second: PolicyDecision) -> PolicyDecision {
    if strictness(&second) > strictness(&first) { second } else { first }
}

/// What the levels look at in one call.
struct Call<'a> {
    tool: &'a ToolSpec,
    /// What the default policy would hold for a person, apart from an explicit rule.
    held: bool,
    /// A call that changes something outside Ranzip's own records, or that the default holds, is what a level governs.
    /// Asking another agent (`agents.delegate`) only hands work over, so it is left to the run's own limits.
    governed: bool,
    /// The envelope of the work covers this very call, and nothing about the tool keeps it for a person: what the default holds is let
    /// through. Only [`Call::by_default`] looks at this, so every reason to ask that is not "the default holds it" stays.
    enveloped: bool,
}

impl<'a> Call<'a> {
    /// `covered` says the run's envelope covers this call.
    fn new(policy: &Policy, tool: &'a ToolSpec, covered: bool) -> Self {
        let held = tool.requires_approval
            || (policy.approve_destructive && tool.annotations.destructive && !tool.annotations.read_only);
        let changes = !tool.annotations.read_only && (tool.annotations.destructive || tool.annotations.open_world);
        // The flag alone, so a tool that forgot to ask on every call still never runs unattended because of an envelope.
        let person_only = tool.approval_by_person_only;
        Self {
            tool,
            held,
            governed: (changes || held) && tool.id != ranzip_core::delegation::TOOL,
            // A tool that reaches outside is let through by an envelope only when it is on the short list of those that may be (ADR-0100).
            enveloped: covered
                && !person_only
                && (!tool.annotations.open_world || ranzip_core::LIFTED_OPEN_WORLD.contains(&tool.id.as_str())),
        }
    }

    fn held_reason(&self) -> String {
        let [every_call, destructive] = ranzip_core::default_hold_reasons(&self.tool.id);
        if self.tool.requires_approval { every_call } else { destructive }
    }

    /// Only a person who is looking may approve it, whatever any level says.
    fn person_only(&self) -> bool {
        self.tool.requires_approval && self.tool.approval_by_person_only
    }

    fn ask(&self, reason: String) -> PolicyDecision {
        PolicyDecision::RequireApproval { reason }
    }

    /// With no level at all.
    fn by_default(&self) -> PolicyDecision {
        match (self.held, self.enveloped) {
            (false, _) => PolicyDecision::Allow,
            (true, false) => self.ask(self.held_reason()),
            (true, true) => PolicyDecision::AllowUnattended {
                reason: format!(
                    "{} ran without asking: it is inside the envelope a person approved for this work.",
                    self.tool.id
                ),
            },
        }
    }

    /// The answer of one set of permissions, together with the worker's level when the workforce started the run.
    fn answer(&self, permissions: Option<&AgentPermissions>, autonomy: Option<&Autonomy>) -> PolicyDecision {
        match (permissions, autonomy) {
            (None, None) => self.by_default(),
            (None, Some(autonomy)) => self.by_autonomy(autonomy, autonomy.hold_default),
            (Some(permissions), None) => self.by_permissions(permissions),
            // A person chose this agent's level, so a run the workforce did not start no longer holds what both allow.
            (Some(permissions), Some(autonomy)) => {
                stricter(self.by_autonomy(autonomy, false), self.by_permissions(permissions))
            }
        }
    }

    /// What the agent's own permissions say (ADR-0083).
    fn by_permissions(&self, permissions: &AgentPermissions) -> PolicyDecision {
        let id = &self.tool.id;
        if permissions.forbids(id) {
            return deny(ranzip_core::refusal(
                &format!("{id} is turned off for this agent."),
                "use another tool for the job, or hand that part to another agent.",
            ));
        }
        if lists_tool(&permissions.always_ask, id) {
            return self.ask(format!("{id} is one this agent always asks about."));
        }
        let unattended = |why: &str| {
            if self.held {
                PolicyDecision::AllowUnattended { reason: format!("{id} ran without asking: {why}.") }
            } else {
                PolicyDecision::Allow
            }
        };
        if lists_tool(&permissions.always_allow, id) {
            return if self.person_only() { self.by_default() } else { unattended("this agent always allows it") };
        }
        match permissions.level {
            PermissionLevel::Suggest if self.governed && !self.tool.annotations.read_only => PolicyDecision::Suggest {
                reason: format!("{id} was proposed, not run: this agent only suggests, and a person acts."),
            },
            PermissionLevel::Suggest | PermissionLevel::Careful => self.by_default(),
            PermissionLevel::ReadFreely if self.tool.annotations.read_only && !self.person_only() => {
                unattended("this agent reads freely")
            }
            PermissionLevel::ReadFreely => self.by_default(),
            PermissionLevel::Trusted if self.person_only() => self.by_default(),
            PermissionLevel::Trusted => unattended("this agent is trusted"),
        }
    }

    /// What the level of a worker says (ADR-0039). `hold` keeps what the default holds asking, whatever the level.
    fn by_autonomy(&self, autonomy: &Autonomy, hold: bool) -> PolicyDecision {
        let id = &self.tool.id;
        if autonomy.level == AutonomyLevel::Suggest && self.governed {
            return PolicyDecision::Suggest {
                reason: format!("{id} was proposed, not run: this worker only suggests, and a person acts."),
            };
        }
        // What never loosens, at any level: a tool a person must approve, and the worker's own list.
        if self.person_only() {
            return self.ask(self.held_reason());
        }
        if !autonomy.still_ask.is_empty()
            && let Ok(listed) = ranzip_core::access::compile_access(&autonomy.still_ask)
            && self
                .tool
                .all_required_permissions()
                .iter()
                .any(|p| p.action != ranzip_core::Action::UseTool && listed.allows(p))
        {
            return self.ask(format!("{id} touches something this worker always asks about."));
        }
        match autonomy.level {
            AutonomyLevel::Suggest => PolicyDecision::Allow,
            AutonomyLevel::Ask if self.governed => self.ask(if self.held {
                self.held_reason()
            } else {
                format!("{id} changes something, and this worker asks first.")
            }),
            AutonomyLevel::Ask => PolicyDecision::Allow,
            // A run the workforce did not start gets no freedom from the level: what the default holds still asks.
            AutonomyLevel::Notify | AutonomyLevel::Budgeted | AutonomyLevel::Full if self.held && hold => {
                self.ask(self.held_reason())
            }
            AutonomyLevel::Notify | AutonomyLevel::Budgeted | AutonomyLevel::Full if self.held => {
                PolicyDecision::AllowUnattended {
                    reason: format!("{id} ran without asking: this worker is at {}.", autonomy.level),
                }
            }
            _ => PolicyDecision::Allow,
        }
    }
}

/// Whether a call changes a file outside the folder a run of a planned build is given to keep (ADR-0111): the run at the top, and
/// every run it asks without a task of the plan. The owner of a task is given none, and writes as its own access allows.
fn leaves_its_folder(request: &PolicyRequest<'_>) -> bool {
    let execution = request.execution;
    let Some(folder) = execution.request.metadata.get(meta::OWN_WRITES) else { return false };
    if !matches!(request.tool.id.as_str(), "workspace.write" | "workspace.edit") {
        return false;
    }
    let path = request.arguments.get("path").and_then(|p| p.as_str()).unwrap_or_default();
    let mut parts = path.split('/').filter(|part| !part.is_empty() && *part != ".");
    let inside = parts.next() == Some(folder.trim_end_matches('/')) && parts.clone().next().is_some();
    !inside || parts.any(|part| part == "..")
}

impl PolicyEngine for DefaultPolicy {
    fn standing_denial(&self, tool: &ToolSpec, grants: &Grants) -> Option<String> {
        let required = tool.all_required_permissions();
        // Every refusal says what the agent can do instead (ADR-0103): one that leaves it with nothing to do makes it try again.
        if let Some(hit) = required.iter().find(|p| self.policy.forbidden.iter().any(|f| f.covers(p))) {
            return Some(ranzip_core::refusal(
                &format!("The action “{hit}” is forbidden by policy."),
                "do the job without it, and say in your answer what it was needed for.",
            ));
        }
        if let Some(rule) = self.policy.rules.iter().find(|r| r.effect == Effect::Deny && r.matches(&tool.id)) {
            let said = rule.reason.clone().unwrap_or_else(|| format!("The tool {} is blocked by policy.", tool.id));
            return Some(ranzip_core::refusal(
                &format!("{}.", said.trim_end_matches('.')),
                "use another tool for the same job, or say in your answer what is missing.",
            ));
        }
        if !self.policy.allow_open_world && tool.annotations.open_world {
            return Some(ranzip_core::refusal(
                &format!("{} reaches outside this computer, which this environment does not allow.", tool.id),
                "do the part that stays on this computer, and say in your answer what a person should do outside it.",
            ));
        }
        let missing = grants.missing(&required);
        if !missing.is_empty() {
            let list: Vec<String> = missing.iter().map(|p| p.to_string()).collect();
            // A run that was given the way to ask the agents above is pointed to it; one that was not, to its own access.
            let instead = if grants.allows(&Permission::use_tool(ranzip_core::access_request::TOOL)) {
                "ask the agents above with access.request, naming the access and why, or work with what you have and say in your answer what is missing."
            } else {
                "work with the access you have, or say in your answer what else the job needs."
            };
            return Some(ranzip_core::refusal(
                &format!("This execution has no permission for: {}.", list.join(", ")),
                instead,
            ));
        }
        None
    }

    fn evaluate_tool_call(&self, request: &PolicyRequest<'_>) -> PolicyDecision {
        let tool = request.tool;

        // A contained work (ADR-0103) holds what leaves the computer in its outbox, for the targets its envelope names. The runs hold
        // only the right to use such a tool; what it may reach is what the envelope's outbox says, added here and nowhere else.
        let contained = request
            .execution
            .envelope
            .as_ref()
            .filter(|e| e.permissions == PermissionMode::Contained && ranzip_core::outbound(tool));
        let outbound_grants = contained.map(|e| {
            // The right to use the tool is the run's own, never the outbox's: a tool the run was not given cannot be queued.
            e.outbox_grants().map(|outbox| {
                outbox
                    .iter()
                    .filter(|p| p.action != ranzip_core::Action::UseTool)
                    .fold(request.execution.grants.clone(), |all, p| all.with(p.clone()))
            })
        });
        let standing = match &outbound_grants {
            Some(Ok(all)) => self.standing_denial(tool, all),
            Some(Err(why)) => Some(format!("The outbox of this work cannot be read ({why}).")),
            None => self.standing_denial(tool, &request.execution.grants),
        };
        // A target in the arguments (the branch, the address, the channel) must be one the outbox names: the agent hears it now.
        let standing = standing.or_else(|| {
            let (Some(Ok(all)), Some(any)) =
                (&outbound_grants, ranzip_core::outbox::target_of(&tool.id, request.arguments))
            else {
                return None;
            };
            let named = contained.and_then(|e| e.outbox_grants().ok()).unwrap_or_else(Grants::none);
            let _ = all;
            (!any.iter().any(|p| named.allows(p)))
                .then(|| "the outbox of this work does not name where it goes.".to_string())
        });
        if standing.is_none() && leaves_its_folder(request) {
            return deny(ranzip_core::refusal(
                "This piece of work builds a plan, so you change only docs/: the product is written by the tasks of the plan",
                "say what should change: the owner of its task does it, asked with plan_task.",
            ));
        }
        if let Some(reason) = standing {
            return if contained.is_some() {
                deny(ranzip_core::refusal(
                    &format!("{} is not something this work may send: {reason}", tool.id),
                    "do the part that stays inside the copy, and say in your answer what a person should send afterwards so it can be added to the outbox.",
                ))
            } else {
                deny(reason)
            };
        }
        let rule_asks = self.policy.rules.iter().find(|r| r.effect == Effect::RequireApproval && r.matches(&tool.id));
        let covered = request.execution.envelope.as_ref().is_some_and(|e| e.covers_call(&tool.id, request.arguments));
        let call = Call::new(&self.policy, tool, covered);

        // The run's own permissions, and each of those that bound it, is asked as if it were alone with the worker's level;
        // the strictest answer wins, so nothing is freer than any of them (ADR-0039, ADR-0083).
        let agent = request.execution.agent.as_ref();
        let autonomy = agent.and_then(|a| a.autonomy.as_ref());
        let own = agent.and_then(|a| a.effective_permissions());
        let bounds = agent.into_iter().flat_map(|a| a.bounds.iter().map(Option::as_ref));
        let decision = std::iter::once(own.as_ref())
            .chain(bounds)
            .map(|link| call.answer(link, autonomy))
            .reduce(stricter)
            .unwrap_or_else(|| call.by_default());

        // An explicit rule is a floor no level loosens.
        let decision = match (rule_asks, decision) {
            (_, decision @ (PolicyDecision::Deny { .. } | PolicyDecision::Suggest { .. })) => decision,
            (Some(rule), _) => PolicyDecision::RequireApproval {
                reason: rule.reason.clone().unwrap_or_else(|| format!("Policy requires approval to use {}.", tool.id)),
            },
            (None, decision) => decision,
        };
        // A piece of work: the mode its envelope was approved with decides what happens to a call that would need a yes (ADR-0102).
        // Only a call the tool itself holds is touched. What a person chose to ask about stays: an explicit rule, an agent's own list of
        // what it always asks, a worker's list. What the grants refuse was refused above, whatever the mode.
        let mode = request.execution.envelope.as_ref().map(|e| e.permissions);
        match (decision, mode) {
            // Contained: nothing that leaves the computer runs, whatever the agent's level says. It waits in the outbox, unless a person
            // chose to be asked about it (an explicit rule, the agent's own list, the worker's): that stays a question.
            (decision, Some(PermissionMode::Contained)) if contained.is_some() => match decision {
                PolicyDecision::Deny { .. } | PolicyDecision::Suggest { .. } => decision,
                PolicyDecision::RequireApproval { reason }
                    if rule_asks.is_some() || !ranzip_core::default_hold_reasons(&tool.id).contains(&reason) =>
                {
                    PolicyDecision::RequireApproval { reason }
                }
                _ => PolicyDecision::Queue {
                    reason: format!(
                        "{} leaves the computer, so it waits in the outbox of this work until a person sends it.",
                        tool.id
                    ),
                },
            },
            (PolicyDecision::RequireApproval { reason }, Some(PermissionMode::Bypass)) => {
                if ranzip_core::never_unattended(&tool.id) {
                    deny(ranzip_core::refusal(
                        &format!(
                            "This work asks nobody, and {} is one that never runs without a person, so it is refused.",
                            tool.id
                        ),
                        "do it another way inside the envelope, or say in your answer what a person must do.",
                    ))
                } else if tool.approval_by_person_only {
                    deny(ranzip_core::refusal(
                        &format!(
                            "This work asks nobody, and {} is one only a person may approve, so it is refused.",
                            tool.id
                        ),
                        "do it another way inside the envelope, or say in your answer what a person must do.",
                    ))
                } else if rule_asks.is_none() && ranzip_core::default_hold_reasons(&tool.id).contains(&reason) {
                    PolicyDecision::AllowUnattended {
                        reason: format!(
                            "{} ran without asking: the person who approved this work chose that nobody is asked.",
                            tool.id
                        ),
                    }
                } else {
                    // A reason a person chose to ask about stays a reason to ask.
                    PolicyDecision::RequireApproval { reason }
                }
            }
            // Contained (ADR-0103): nothing is put to anybody. A call the copy and the sandbox keep inside was let through above, as
            // a tool of the copy whose command the envelope covers. What is left is held for one of three reasons:
            (PolicyDecision::RequireApproval { reason }, Some(PermissionMode::Contained)) => {
                if rule_asks.is_some() || !ranzip_core::default_hold_reasons(&tool.id).contains(&reason) {
                    // A person chose to ask about it (a rule, the agent's own list, the worker's): that stays a question, and the
                    // check before the start listed it.
                    PolicyDecision::RequireApproval { reason }
                } else if ranzip_core::lifted_by_envelope(&tool.id) {
                    // A tool of the copy that the system cannot keep inside (no confinement here): the question stays where
                    // there is no isolation.
                    PolicyDecision::RequireApproval { reason }
                } else if tool.approval_by_person_only || ranzip_core::never_unattended(&tool.id) {
                    deny(ranzip_core::refusal(
                        &format!(
                            "This work runs without questions, and {} reaches outside the copy or is one only a person may approve, so it is not done here.",
                            tool.id
                        ),
                        &format!(
                            "do the part that stays inside the copy, and say in your answer what a person must do with {} afterwards.",
                            tool.id
                        ),
                    ))
                } else {
                    deny(ranzip_core::refusal(
                        &format!(
                            "This work runs without questions, and {} is not one the work's envelope lets through.",
                            tool.id
                        ),
                        "do it with the tools of the copy (workspace.*, exec.run, git.commit), or say in your answer what is missing.",
                    ))
                }
            }
            // Manual waits for a person; automatic waits for the coordinator, which decides or hands it to a person.
            (decision, _) => decision,
        }
    }

    fn check_limits(&self, execution: &Execution) -> Option<Failure> {
        let limits = &execution.limits;
        if execution.iteration > limits.max_iterations {
            return Some(Failure::limit(
                LimitKind::Iterations,
                format!("Stopped after {} model steps, the limit for this execution.", limits.max_iterations),
            ));
        }
        if execution.tool_calls_requested > limits.max_tool_calls {
            return Some(Failure::limit(
                LimitKind::ToolCalls,
                format!("Stopped: the model asked for more than {} tool calls.", limits.max_tool_calls),
            ));
        }
        if let Some(max) = limits.max_total_tokens
            && execution.usage.total_tokens() > max
        {
            return Some(Failure::limit(LimitKind::Tokens, format!("Stopped: more than {max} tokens were used.")));
        }
        if let Some(max) = limits.max_cost_micros
            && execution.usage.cost_micros > max
        {
            return Some(Failure::limit(LimitKind::Cost, "Stopped: the cost limit was reached."));
        }
        if execution.active_ms > limits.max_active_ms {
            return Some(Failure::limit(
                LimitKind::ActiveTime,
                format!("Stopped: the work took longer than {} ms.", limits.max_active_ms),
            ));
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use ranzip_core::{
        Action, ExecutionId, FailureKind, Grants, NewExecution, TaskRequest, Timestamp, ToolAnnotations, ToolSpec,
    };
    use serde_json::{Value, json};

    use super::*;

    fn execution(grants: Grants) -> Execution {
        let new = NewExecution {
            request: TaskRequest { prompt: "p".into(), model: "m".into(), ..TaskRequest::default() },
            grants,
            ..NewExecution::default()
        };
        Execution::new(ExecutionId::new(), new, Timestamp(0))
    }

    fn reader() -> ToolSpec {
        let mut spec = ToolSpec::new("files.read", "Read", "reads", json!({"type": "object"}));
        spec.annotations = ToolAnnotations::safe_read();
        spec.required_permissions = vec![Permission::new(Action::Read, "workspace:docs/a.txt")];
        spec
    }

    fn writer() -> ToolSpec {
        let mut spec = ToolSpec::new("files.write", "Write", "writes", json!({"type": "object"}));
        spec.annotations =
            ToolAnnotations { read_only: false, destructive: true, idempotent: false, open_world: false };
        spec.required_permissions = vec![Permission::new(Action::Write, "workspace:out.txt")];
        spec
    }

    fn decide(policy: &DefaultPolicy, execution: &Execution, tool: &ToolSpec) -> PolicyDecision {
        policy.evaluate_tool_call(&PolicyRequest { execution, tool, arguments: &Value::Null })
    }

    fn full_grants() -> Grants {
        Grants::none()
            .with(Permission::new(Action::UseTool, "files.*"))
            .with(Permission::new(Action::Read, "workspace:*"))
            .with(Permission::new(Action::Write, "workspace:*"))
    }

    #[test]
    fn with_no_grants_everything_is_denied_and_the_reason_names_the_missing_permissions() {
        let decision = decide(&DefaultPolicy::default(), &execution(Grants::none()), &reader());
        let PolicyDecision::Deny { reason } = decision else { panic!("expected a denial") };
        assert!(reason.contains("use_tool files.read"), "{reason}");
        assert!(reason.contains("read workspace:docs/a.txt"), "{reason}");
    }

    #[test]
    fn the_run_at_the_top_of_a_planned_build_writes_only_the_folder_it_keeps() {
        let mut top = execution(full_grants().with(Permission::new(Action::UseTool, "workspace.*")));
        top.request.metadata.insert(meta::OWN_WRITES.to_string(), "docs/".to_string());
        let mut spec = ToolSpec::new("workspace.write", "Write", "writes", json!({"type": "object"}));
        spec.annotations = ToolAnnotations::safe_read();
        let asked = |execution: &Execution, path: &str| {
            let arguments = json!({ "path": path });
            let request = PolicyRequest { execution, tool: &spec, arguments: &arguments };
            DefaultPolicy::default().evaluate_tool_call(&request)
        };
        for kept in ["docs/plan.md", "./docs/notes/a.md", "docs//a.md"] {
            assert_eq!(asked(&top, kept), PolicyDecision::Allow, "{kept}");
        }
        for other in ["server.js", "docs", "docsx/a", "docs/../server.js", "DOCS/../src/a", ""] {
            let PolicyDecision::Deny { reason } = asked(&top, other) else { panic!("{other} was allowed") };
            assert!(reason.contains("plan_task"), "{reason}");
        }
        // The rule goes with the folder a run is given to keep, at any depth: a run it asked without a task of the plan is held too.
        let mut asked_run = top.clone();
        asked_run.depth = 1;
        assert!(matches!(asked(&asked_run, "server.js"), PolicyDecision::Deny { .. }));
        // The owner of a task is given no folder to keep, so it writes as its own access allows.
        asked_run.request.metadata.remove(meta::OWN_WRITES);
        assert_eq!(asked(&asked_run, "server.js"), PolicyDecision::Allow);
    }

    #[test]
    fn a_covered_read_only_tool_is_allowed() {
        assert_eq!(decide(&DefaultPolicy::default(), &execution(full_grants()), &reader()), PolicyDecision::Allow);
    }

    #[test]
    fn a_tool_without_the_use_grant_is_denied_even_if_the_resource_is_granted() {
        let grants = Grants::none().with(Permission::new(Action::Read, "workspace:*"));
        assert!(matches!(
            decide(&DefaultPolicy::default(), &execution(grants), &reader()),
            PolicyDecision::Deny { .. }
        ));
    }

    #[test]
    fn destructive_tools_need_approval_by_default_and_not_when_that_is_turned_off() {
        let execution = execution(full_grants());
        assert!(matches!(
            decide(&DefaultPolicy::default(), &execution, &writer()),
            PolicyDecision::RequireApproval { .. }
        ));
        let relaxed = DefaultPolicy::new(Policy { approve_destructive: false, ..Policy::default() });
        assert_eq!(decide(&relaxed, &execution, &writer()), PolicyDecision::Allow);
    }

    #[test]
    fn the_tool_can_ask_for_approval_itself() {
        let mut spec = reader();
        spec.requires_approval = true;
        assert!(matches!(
            decide(&DefaultPolicy::default(), &execution(full_grants()), &spec),
            PolicyDecision::RequireApproval { .. }
        ));
    }

    // ---- Autonomy (ADR-0039) -----------------------------------------------------------------------------------------

    use ranzip_core::AgentBinding;

    fn with_level(level: AutonomyLevel, still_ask: &[&str]) -> Execution {
        let mut exec = execution(
            Grants::none()
                .with(Permission::new(Action::UseTool, "*"))
                .with(Permission::new(Action::Read, "*"))
                .with(Permission::new(Action::Write, "*")),
        );
        let slug = ranzip_core::AgentSlug::new("forge").unwrap();
        let spec = ranzip_core::AgentSpec::new(slug.clone(), "Forge", "demo");
        let agent = ranzip_core::Agent {
            id: ranzip_core::AgentId::new(),
            tenant: exec.tenant.clone(),
            slug,
            current_version: 1,
            archived: false,
            created_at: Timestamp(0),
            updated_at: Timestamp(0),
        };
        let version = ranzip_core::AgentVersion {
            agent: agent.id,
            version: 1,
            hash: spec.hash(),
            spec,
            note: None,
            created_at: Timestamp(0),
        };
        let mut binding = AgentBinding::of(&agent, &version);
        binding.autonomy =
            Some(Autonomy { still_ask: still_ask.iter().map(|s| s.to_string()).collect(), ..Autonomy::new(level) });
        exec.agent = Some(binding);
        exec
    }

    /// A tool that changes things outside, and that the default holds for a person.
    fn default_held() -> ToolSpec {
        writer()
    }

    /// A tool that asks on every call but changes only Ranzip's own records.
    fn asks_by_itself() -> ToolSpec {
        let mut spec = ToolSpec::new("tasks.create", "Create", "creates", json!({"type": "object"}));
        spec.annotations =
            ToolAnnotations { read_only: false, destructive: false, idempotent: false, open_world: false };
        spec.requires_approval = true;
        spec
    }

    /// A tool that only a person who is looking may approve.
    fn person_only() -> ToolSpec {
        let mut spec = asks_by_itself();
        spec.id = "tasks.move".into();
        spec.approval_by_person_only = true;
        spec
    }

    /// An own-record tool that does not ask by default.
    fn bookkeeping() -> ToolSpec {
        let mut spec = ToolSpec::new("task.report_progress", "Report", "reports", json!({"type": "object"}));
        spec.annotations =
            ToolAnnotations { read_only: false, destructive: false, idempotent: true, open_world: false };
        spec
    }

    #[derive(Debug, PartialEq)]
    enum Kind {
        Allow,
        Unattended,
        Ask,
        /// Refused at once: the work asks nobody and the tool is one only a person may approve.
        Refused,
        Suggest,
        /// Kept in the outbox of the work for a person to send.
        Queued,
    }

    fn kind(decision: PolicyDecision) -> Kind {
        match decision {
            PolicyDecision::Allow => Kind::Allow,
            PolicyDecision::AllowUnattended { .. } => Kind::Unattended,
            PolicyDecision::RequireApproval { .. } => Kind::Ask,
            PolicyDecision::Suggest { .. } => Kind::Suggest,
            PolicyDecision::Queue { .. } => Kind::Queued,
            PolicyDecision::Deny { reason }
                if reason.contains("asks nobody") || reason.contains("runs without questions") =>
            {
                Kind::Refused
            }
            PolicyDecision::Deny { reason } => panic!("denied: {reason}"),
        }
    }

    #[test]
    fn each_level_decides_each_kind_of_call_as_the_decision_says() {
        use AutonomyLevel::*;
        let policy = DefaultPolicy::default();
        // (tool, then the answer at Suggest, Ask, Notify, Budgeted, Full)
        let table: Vec<(&str, ToolSpec, [Kind; 5])> = vec![
            ("a read", reader(), [Kind::Allow, Kind::Allow, Kind::Allow, Kind::Allow, Kind::Allow]),
            (
                "a call the default holds",
                default_held(),
                [Kind::Suggest, Kind::Ask, Kind::Unattended, Kind::Unattended, Kind::Unattended],
            ),
            (
                "a tool that asks by itself",
                asks_by_itself(),
                [Kind::Suggest, Kind::Ask, Kind::Unattended, Kind::Unattended, Kind::Unattended],
            ),
            (
                "a tool only a person may approve",
                person_only(),
                [Kind::Suggest, Kind::Ask, Kind::Ask, Kind::Ask, Kind::Ask],
            ),
            (
                "bookkeeping on the worker's own records",
                bookkeeping(),
                [Kind::Allow, Kind::Allow, Kind::Allow, Kind::Allow, Kind::Allow],
            ),
        ];
        for (name, tool, expected) in table {
            for (level, want) in [Suggest, Ask, Notify, Budgeted, Full].into_iter().zip(expected) {
                let got = kind(decide(&policy, &with_level(level, &[]), &tool));
                assert_eq!(got, want, "{name} at {level}");
            }
        }
    }

    #[test]
    fn a_run_that_holds_the_default_applies_the_restrictions_of_a_level_and_adds_no_freedom() {
        use AutonomyLevel::*;
        let policy = DefaultPolicy::default();
        let held = |level, still_ask: &[&str]| {
            let mut exec = with_level(level, still_ask);
            exec.agent.as_mut().unwrap().autonomy.as_mut().unwrap().hold_default = true;
            exec
        };
        for level in [Notify, Budgeted, Full] {
            assert_eq!(kind(decide(&policy, &held(level, &[]), &default_held())), Kind::Ask, "{level}");
            assert_eq!(kind(decide(&policy, &held(level, &[]), &asks_by_itself())), Kind::Ask, "{level}");
            assert_eq!(kind(decide(&policy, &held(level, &[]), &reader())), Kind::Allow, "{level}");
            assert_eq!(kind(decide(&policy, &held(level, &[]), &bookkeeping())), Kind::Allow, "{level}");
        }
        assert_eq!(kind(decide(&policy, &held(Suggest, &[]), &default_held())), Kind::Suggest);
        assert_eq!(kind(decide(&policy, &held(Ask, &[]), &default_held())), Kind::Ask);
    }

    #[test]
    fn a_run_with_no_level_is_decided_as_before() {
        let policy = DefaultPolicy::default();
        let exec = execution(full_grants());
        assert_eq!(kind(decide(&policy, &exec, &default_held())), Kind::Ask);
        assert_eq!(kind(decide(&policy, &exec, &reader())), Kind::Allow);
    }

    #[test]
    fn an_explicit_rule_still_asks_at_every_level_but_suggest_which_proposes() {
        let policy = DefaultPolicy::new(Policy {
            rules: vec![Rule {
                tool: "files.*".into(),
                effect: Effect::RequireApproval,
                reason: Some("by rule".into()),
            }],
            ..Policy::default()
        });
        for level in [AutonomyLevel::Ask, AutonomyLevel::Notify, AutonomyLevel::Budgeted, AutonomyLevel::Full] {
            assert_eq!(kind(decide(&policy, &with_level(level, &[]), &default_held())), Kind::Ask, "{level}");
        }
    }

    #[test]
    fn the_workers_own_list_asks_about_what_it_names_and_only_that() {
        let policy = DefaultPolicy::default();
        let mut write_docs = default_held();
        write_docs.required_permissions = vec![Permission::new(Action::Write, "workspace:docs/a.txt")];
        let mut write_other = default_held();
        write_other.required_permissions = vec![Permission::new(Action::Write, "workspace:src/a.txt")];
        // `write:docs/*` compiles to a workspace write pattern.
        let asked = with_level(AutonomyLevel::Full, &["write:docs/*"]);
        assert_eq!(kind(decide(&policy, &asked, &write_docs)), Kind::Ask);
        assert_eq!(kind(decide(&policy, &asked, &write_other)), Kind::Unattended);
    }

    #[test]
    fn open_world_calls_are_governed_even_when_not_destructive() {
        let policy = DefaultPolicy::default();
        let mut post = default_held();
        post.annotations =
            ToolAnnotations { read_only: false, destructive: false, idempotent: false, open_world: true };
        // The default does not hold it, so Notify and up let it run; Suggest and Ask govern it.
        assert_eq!(kind(decide(&policy, &with_level(AutonomyLevel::Suggest, &[]), &post)), Kind::Suggest);
        assert_eq!(kind(decide(&policy, &with_level(AutonomyLevel::Ask, &[]), &post)), Kind::Ask);
        assert_eq!(kind(decide(&policy, &with_level(AutonomyLevel::Notify, &[]), &post)), Kind::Allow);
    }

    #[test]
    fn a_read_the_person_chose_not_to_be_asked_about_runs_in_a_workflow_while_a_write_to_the_same_service_asks() {
        use AutonomyLevel::*;
        let policy = DefaultPolicy::default();
        let held = |level| {
            let mut exec = with_level(level, &[]);
            exec.agent.as_mut().unwrap().autonomy.as_mut().unwrap().hold_default = true;
            exec
        };
        // What an MCP tool is when the server says it only reads and a person lifted the question: it reaches outside, asks for nothing.
        let mut lifted = reader();
        lifted.annotations =
            ToolAnnotations { read_only: true, destructive: false, idempotent: true, open_world: true };
        // The same service's tool that changes something, which nobody lifted.
        let mut write = default_held();
        write.annotations =
            ToolAnnotations { read_only: false, destructive: true, idempotent: false, open_world: true };
        write.requires_approval = true;
        for level in [Ask, Notify, Budgeted, Full] {
            assert_eq!(kind(decide(&policy, &held(level), &lifted)), Kind::Allow, "{level}");
            assert_eq!(kind(decide(&policy, &held(level), &write)), Kind::Ask, "{level}");
        }
        // And when the environment forbids tools that reach outside, nothing lifts that.
        let closed = DefaultPolicy::new(Policy { allow_open_world: false, ..Policy::default() });
        assert!(matches!(decide(&closed, &held(Full), &lifted), PolicyDecision::Deny { .. }));
    }

    #[test]
    fn a_missing_grant_is_still_a_denial_whatever_the_level() {
        let policy = DefaultPolicy::default();
        let mut exec = with_level(AutonomyLevel::Full, &[]);
        exec.grants = Grants::none();
        assert!(matches!(decide(&policy, &exec, &default_held()), PolicyDecision::Deny { .. }));
    }

    #[test]
    fn rules_can_deny_or_require_approval_by_pattern() {
        let policy = DefaultPolicy::new(Policy {
            rules: vec![
                Rule { tool: "files.write".into(), effect: Effect::Deny, reason: Some("no writing today".into()) },
                Rule { tool: "files.r*".into(), effect: Effect::RequireApproval, reason: None },
            ],
            ..Policy::default()
        });
        let execution = execution(full_grants());
        let PolicyDecision::Deny { reason } = decide(&policy, &execution, &writer()) else { panic!("denied") };
        assert!(reason.starts_with("no writing today.") && reason.contains(ranzip_core::INSTEAD), "{reason}");
        assert!(matches!(decide(&policy, &execution, &reader()), PolicyDecision::RequireApproval { .. }));
    }

    #[test]
    fn forbidden_actions_win_over_grants_and_over_approval() {
        let policy = DefaultPolicy::new(Policy {
            forbidden: vec![Permission::new(Action::Write, "workspace:secrets*")],
            ..Policy::default()
        });
        let mut spec = writer();
        spec.required_permissions = vec![Permission::new(Action::Write, "workspace:secrets/key.txt")];
        let everything =
            Grants::none().with(Permission::new(Action::UseTool, "*")).with(Permission::new(Action::Write, "*"));
        let PolicyDecision::Deny { reason } = decide(&policy, &execution(everything), &spec) else { panic!("denied") };
        assert!(reason.contains("forbidden"), "{reason}");
    }

    #[test]
    fn an_offline_environment_refuses_tools_that_reach_outside() {
        let policy = DefaultPolicy::new(Policy { allow_open_world: false, ..Policy::default() });
        let mut spec = reader();
        spec.annotations.open_world = true;
        let PolicyDecision::Deny { reason } = decide(&policy, &execution(full_grants()), &spec) else {
            panic!("denied")
        };
        assert!(reason.contains("outside this computer"));
    }

    #[test]
    fn limits_trip_one_by_one_and_name_which() {
        let policy = DefaultPolicy::default();
        let mut run = execution(Grants::none());
        assert_eq!(policy.check_limits(&run), None);

        run.iteration = run.limits.max_iterations + 1;
        assert_eq!(policy.check_limits(&run).unwrap().limit, Some(LimitKind::Iterations));
        run.iteration = 1;

        run.tool_calls_requested = run.limits.max_tool_calls + 1;
        assert_eq!(policy.check_limits(&run).unwrap().limit, Some(LimitKind::ToolCalls));
        run.tool_calls_requested = 0;

        run.limits.max_total_tokens = Some(100);
        run.usage.input_tokens = 60;
        run.usage.output_tokens = 41;
        assert_eq!(policy.check_limits(&run).unwrap().limit, Some(LimitKind::Tokens));
        run.usage = Default::default();

        run.limits.max_cost_micros = Some(10);
        run.usage.cost_micros = 11;
        assert_eq!(policy.check_limits(&run).unwrap().limit, Some(LimitKind::Cost));
        run.usage = Default::default();

        run.active_ms = run.limits.max_active_ms + 1;
        let failure = policy.check_limits(&run).unwrap();
        assert_eq!((failure.kind, failure.limit), (FailureKind::LimitExceeded, Some(LimitKind::ActiveTime)));
    }

    #[test]
    fn exactly_at_the_limit_is_still_fine() {
        let mut run = execution(Grants::none());
        run.iteration = run.limits.max_iterations;
        run.tool_calls_requested = run.limits.max_tool_calls;
        assert_eq!(DefaultPolicy::default().check_limits(&run), None);
    }

    #[test]
    fn a_policy_can_be_read_from_partial_json() {
        let policy: Policy = serde_json::from_str(r#"{"allow_open_world": false}"#).unwrap();
        assert!(policy.approve_destructive && !policy.allow_open_world);
    }

    // ---- Agent permissions (ADR-0083) --------------------------------------------------------------------------------

    use ranzip_core::{AgentPermissions, PermissionLevel};

    /// A read that the default holds for a person, as a read of a server that was not trusted to run unasked.
    fn read_that_asks() -> ToolSpec {
        let mut spec = ToolSpec::new("mcp.tickets.read", "Read", "reads", json!({"type": "object"}));
        spec.annotations = ToolAnnotations { read_only: true, destructive: false, idempotent: true, open_world: true };
        spec.requires_approval = true;
        spec
    }

    /// An agent run with these permissions and no worker's level.
    fn allowed_to(permissions: Option<AgentPermissions>) -> Execution {
        let mut exec = with_level(AutonomyLevel::Ask, &[]);
        let binding = exec.agent.as_mut().unwrap();
        binding.autonomy = None;
        binding.permissions = permissions;
        exec
    }

    fn level(level: PermissionLevel) -> Option<AgentPermissions> {
        Some(AgentPermissions::new(level))
    }

    #[test]
    fn each_agent_level_decides_each_kind_of_call_as_the_decision_says() {
        let policy = DefaultPolicy::default();
        use Kind::*;
        // (tool, then the answer with no permissions, and at Suggest, Careful, ReadFreely, Trusted)
        let table: Vec<(&str, ToolSpec, [Kind; 5])> = vec![
            ("a read", reader(), [Allow, Allow, Allow, Allow, Allow]),
            ("a read that asks", read_that_asks(), [Ask, Ask, Ask, Unattended, Unattended]),
            ("a destructive write", default_held(), [Ask, Suggest, Ask, Ask, Unattended]),
            ("a write that asks", asks_by_itself(), [Ask, Suggest, Ask, Ask, Unattended]),
            ("a tool only a person approves", person_only(), [Ask, Suggest, Ask, Ask, Ask]),
            ("the agent's own bookkeeping", bookkeeping(), [Allow, Allow, Allow, Allow, Allow]),
        ];
        for (what, tool, expected) in table {
            let levels = [
                None,
                level(PermissionLevel::Suggest),
                level(PermissionLevel::Careful),
                level(PermissionLevel::ReadFreely),
                level(PermissionLevel::Trusted),
            ];
            for (permissions, wanted) in levels.into_iter().zip(expected) {
                let got = kind(decide(&policy, &allowed_to(permissions.clone()), &tool));
                assert_eq!(got, wanted, "{what} with {permissions:?}");
            }
        }
    }

    #[test]
    fn no_level_gives_an_agent_a_tool_or_a_resource_it_was_not_granted() {
        let mut exec = allowed_to(level(PermissionLevel::Trusted));
        exec.grants = Grants::none();
        let policy = DefaultPolicy::default();
        assert!(matches!(decide(&policy, &exec, &reader()), PolicyDecision::Deny { .. }));
        let mut everything = AgentPermissions::new(PermissionLevel::Trusted);
        everything.always_allow = vec!["*".into()];
        exec.agent.as_mut().unwrap().permissions = Some(everything);
        assert!(matches!(decide(&policy, &exec, &default_held()), PolicyDecision::Deny { .. }));
    }

    #[test]
    fn an_exception_wins_over_the_level_and_never_over_a_person() {
        let policy = DefaultPolicy::default();
        let with = |level: PermissionLevel, ask: &[&str], allow: &[&str], never: &[&str]| {
            let list = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
            allowed_to(Some(AgentPermissions {
                level,
                always_ask: list(ask),
                always_allow: list(allow),
                never: list(never),
            }))
        };
        use PermissionLevel::{Careful, Suggest, Trusted};
        let off = with(Trusted, &[], &["files.*"], &["files.write"]);
        assert!(
            matches!(decide(&policy, &off, &default_held()), PolicyDecision::Deny { reason } if reason.contains("turned off"))
        );
        let asking = with(Trusted, &["files.*"], &["files.write"], &[]);
        assert_eq!(kind(decide(&policy, &asking, &default_held())), Kind::Ask);
        assert_eq!(kind(decide(&policy, &asking, &reader())), Kind::Ask, "even a read that would not be held");
        let allowed = with(Careful, &[], &["files.write", "tasks.*"], &[]);
        assert_eq!(kind(decide(&policy, &allowed, &default_held())), Kind::Unattended);
        assert_eq!(kind(decide(&policy, &allowed, &person_only())), Kind::Ask);
        let one_thing = with(Suggest, &[], &["files.write"], &[]);
        assert_eq!(kind(decide(&policy, &one_thing, &default_held())), Kind::Unattended);
        assert_eq!(kind(decide(&policy, &one_thing, &asks_by_itself())), Kind::Suggest);
    }

    #[test]
    fn a_rule_of_the_policy_is_a_floor_no_agent_loosens() {
        let policy = DefaultPolicy::new(Policy {
            rules: vec![Rule { tool: "files.*".into(), effect: Effect::RequireApproval, reason: Some("ours".into()) }],
            ..Policy::default()
        });
        let mut trusted = AgentPermissions::new(PermissionLevel::Trusted);
        trusted.always_allow = vec!["files.*".into()];
        let exec = allowed_to(Some(trusted));
        for tool in [reader(), default_held()] {
            assert_eq!(decide(&policy, &exec, &tool), PolicyDecision::RequireApproval { reason: "ours".into() });
        }
        let suggests = allowed_to(level(PermissionLevel::Suggest));
        assert_eq!(kind(decide(&policy, &suggests, &default_held())), Kind::Suggest, "asking would be looser");
    }

    #[test]
    fn of_a_workers_level_and_the_agents_the_stricter_answer_wins() {
        let policy = DefaultPolicy::default();
        let both = |worker: AutonomyLevel, agent: PermissionLevel| {
            let mut exec = with_level(worker, &[]);
            exec.agent.as_mut().unwrap().permissions = level(agent);
            exec
        };
        use AutonomyLevel::{Ask as Asks, Full, Suggest as Proposes};
        use PermissionLevel::{Careful, Suggest, Trusted};
        assert_eq!(kind(decide(&policy, &both(Full, Trusted), &default_held())), Kind::Unattended);
        assert_eq!(kind(decide(&policy, &both(Full, Careful), &default_held())), Kind::Ask);
        assert_eq!(kind(decide(&policy, &both(Asks, Trusted), &default_held())), Kind::Ask);
        assert_eq!(kind(decide(&policy, &both(Proposes, Trusted), &default_held())), Kind::Suggest);
        assert_eq!(kind(decide(&policy, &both(Full, Suggest), &default_held())), Kind::Suggest);
        let mut listed = both(Full, Trusted);
        listed.agent.as_mut().unwrap().autonomy.as_mut().unwrap().still_ask = vec!["write:*".into()];
        assert_eq!(kind(decide(&policy, &listed, &default_held())), Kind::Ask, "the worker's own list still asks");
    }

    #[test]
    fn in_a_workflow_a_level_the_person_chose_for_the_agent_is_applied() {
        let policy = DefaultPolicy::default();
        let mut exec = with_level(AutonomyLevel::Full, &[]);
        exec.agent.as_mut().unwrap().autonomy.as_mut().unwrap().hold_default = true;
        assert_eq!(kind(decide(&policy, &exec, &default_held())), Kind::Ask, "without one, the default is held");
        exec.agent.as_mut().unwrap().permissions = level(PermissionLevel::Trusted);
        assert_eq!(kind(decide(&policy, &exec, &default_held())), Kind::Unattended);
        // The worker still bounds it.
        exec.agent.as_mut().unwrap().autonomy.as_mut().unwrap().level = AutonomyLevel::Ask;
        assert_eq!(kind(decide(&policy, &exec, &default_held())), Kind::Ask);
    }

    #[test]
    fn delegated_work_is_never_freer_than_any_run_above_it() {
        let policy = DefaultPolicy::default();
        let under = |bounds: Vec<Option<AgentPermissions>>| {
            let mut exec = allowed_to(level(PermissionLevel::Trusted));
            exec.agent.as_mut().unwrap().bounds = bounds;
            exec
        };
        assert_eq!(kind(decide(&policy, &under(vec![]), &default_held())), Kind::Unattended);
        assert_eq!(kind(decide(&policy, &under(vec![None]), &default_held())), Kind::Ask, "asked by a plain run");
        let suggests = under(vec![level(PermissionLevel::Trusted), level(PermissionLevel::Suggest)]);
        assert_eq!(kind(decide(&policy, &suggests, &default_held())), Kind::Suggest);
        let mut never = AgentPermissions::new(PermissionLevel::Trusted);
        never.never = vec!["files.read".into()];
        assert!(matches!(decide(&policy, &under(vec![Some(never)]), &reader()), PolicyDecision::Deny { .. }));
        // A run of a worker started by a workflow, asked by an agent with no level of its own: the default stays held.
        let mut exec = under(vec![None]);
        exec.agent.as_mut().unwrap().autonomy =
            Some(Autonomy { hold_default: true, ..Autonomy::new(AutonomyLevel::Full) });
        assert_eq!(kind(decide(&policy, &exec, &default_held())), Kind::Ask);
    }

    // ---- The envelope of a piece of work (ADR-0093) ------------------------------------------------------------------

    use ranzip_core::Envelope;

    fn envelope() -> Envelope {
        Envelope {
            max_cost_micros: 1_000_000,
            max_active_minutes: 30,
            max_rounds: 3,
            max_agents: 2,
            agents: vec!["forge".into()],
            access: vec!["read:*".into()],
            commands: vec![vec!["cargo".into(), "test".into()]],
            hosts: vec![],
            disk_mb: 512,
            permissions: Default::default(),
            crew: Default::default(),
            outbox: Default::default(),
        }
    }

    /// A run of an agent at `level` (with what it always asks about) inside the envelope, with grants for everything.
    fn working(level: PermissionLevel, always_ask: &[&str]) -> Execution {
        let mut exec = with_level(AutonomyLevel::Ask, &[]);
        let binding = exec.agent.as_mut().unwrap();
        binding.autonomy = None;
        binding.permissions = Some(ranzip_core::AgentPermissions {
            level,
            always_ask: always_ask.iter().map(|s| s.to_string()).collect(),
            ..Default::default()
        });
        exec.envelope = Some(envelope());
        exec
    }

    fn decide_with(
        policy: &DefaultPolicy,
        execution: &Execution,
        tool: &ToolSpec,
        arguments: &Value,
    ) -> PolicyDecision {
        policy.evaluate_tool_call(&PolicyRequest { execution, tool, arguments })
    }

    /// A write the envelope may let through: the file tool of a piece of work.
    fn lifted_write() -> ToolSpec {
        let mut spec = default_held();
        spec.id = "workspace.write".into();
        spec
    }

    fn exec_tool() -> ToolSpec {
        let mut spec = ToolSpec::new(ranzip_core::EXEC_TOOL, "Run", "runs a command", json!({"type": "object"}));
        spec.annotations =
            ToolAnnotations { read_only: false, destructive: true, idempotent: false, open_world: false };
        spec.requires_approval = true;
        spec
    }

    #[test]
    fn inside_the_envelope_what_only_the_default_holds_runs_without_asking_and_outside_it_still_asks() {
        let policy = DefaultPolicy::default();
        let inside = working(PermissionLevel::Careful, &[]);
        let mut outside = working(PermissionLevel::Careful, &[]);
        outside.envelope = None;
        for tool in [lifted_write(), asks_by_itself()] {
            assert_eq!(kind(decide(&policy, &inside, &tool)), Kind::Unattended, "{} inside", tool.id);
            assert_eq!(kind(decide(&policy, &outside, &tool)), Kind::Ask, "{} outside", tool.id);
        }
        assert_eq!(kind(decide(&policy, &inside, &reader())), Kind::Allow, "a read was never held");
        let PolicyDecision::AllowUnattended { reason } = decide(&policy, &inside, &lifted_write()) else { panic!() };
        assert!(reason.contains("envelope"), "the record says why it ran unattended: {reason}");
    }

    #[test]
    fn a_tool_the_envelope_does_not_list_still_asks_even_when_nothing_else_holds_it_back() {
        let policy = DefaultPolicy::default();
        let exec = working(PermissionLevel::Careful, &[]);
        // `files.write` is a held tool like any other, but the envelope never named it, so a tool added later asks until it is decided.
        assert_eq!(kind(decide(&policy, &exec, &default_held())), Kind::Ask);
        let mut unknown = asks_by_itself();
        unknown.id = "something.new".into();
        assert_eq!(kind(decide(&policy, &exec, &unknown)), Kind::Ask);
        assert_eq!(kind(decide(&policy, &exec, &lifted_write())), Kind::Unattended);
    }

    #[test]
    fn a_command_runs_unattended_only_when_the_envelope_names_it() {
        let policy = DefaultPolicy::default();
        let exec = working(PermissionLevel::Careful, &[]);
        let run = |program: &str, args: &[&str]| {
            decide_with(&policy, &exec, &exec_tool(), &json!({"program": program, "args": args}))
        };
        assert_eq!(kind(run("cargo", &["test", "--lib"])), Kind::Unattended);
        for (program, args) in [
            ("cargo", vec!["publish"]),
            ("cargo", vec![]),
            ("sh", vec!["-c", "cargo test"]),
            ("/usr/bin/cargo", vec!["test"]),
            ("git", vec!["push"]),
            ("node", vec!["-e", "1"]),
        ] {
            assert_eq!(kind(run(program, &args)), Kind::Ask, "{program} {args:?}");
        }
        for arguments in [
            Value::Null,
            json!({}),
            json!({"program": 7}),
            json!({"program": "cargo", "args": "test"}),
            json!({"program": "cargo", "args": ["test"], "shell": true}),
        ] {
            assert_eq!(kind(decide_with(&policy, &exec, &exec_tool(), &arguments)), Kind::Ask, "{arguments}");
        }
    }

    #[test]
    fn nothing_that_is_not_the_default_holding_a_call_is_loosened_by_an_envelope() {
        let policy = DefaultPolicy::default();
        // A tool only a person may approve, and one that reaches outside, ask inside the envelope too.
        assert_eq!(kind(decide(&policy, &working(PermissionLevel::Careful, &[]), &person_only())), Kind::Ask);
        let mut outside_world = lifted_write();
        outside_world.annotations.open_world = true;
        assert_eq!(kind(decide(&policy, &working(PermissionLevel::Careful, &[]), &outside_world)), Kind::Ask);
        assert_eq!(kind(decide(&policy, &working(PermissionLevel::Trusted, &[]), &person_only())), Kind::Ask);
        // What an agent always asks about, and an agent that only suggests.
        assert_eq!(
            kind(decide(&policy, &working(PermissionLevel::Careful, &["workspace.write"]), &lifted_write())),
            Kind::Ask
        );
        assert_eq!(kind(decide(&policy, &working(PermissionLevel::Suggest, &[]), &lifted_write())), Kind::Suggest);
        // A worker's level and the list it always asks about.
        let mut worker = working(PermissionLevel::Careful, &[]);
        worker.agent.as_mut().unwrap().autonomy = Some(Autonomy::new(AutonomyLevel::Ask));
        assert_eq!(kind(decide(&policy, &worker, &lifted_write())), Kind::Ask);
        worker.agent.as_mut().unwrap().autonomy =
            Some(Autonomy { still_ask: vec!["write:*".into()], ..Autonomy::new(AutonomyLevel::Full) });
        assert_eq!(kind(decide(&policy, &worker, &lifted_write())), Kind::Ask);
        // An explicit rule is a floor.
        let ruled = DefaultPolicy::new(Policy {
            rules: vec![Rule {
                tool: "workspace.*".into(),
                effect: Effect::RequireApproval,
                reason: Some("by rule".into()),
            }],
            ..Policy::default()
        });
        assert_eq!(kind(decide(&ruled, &working(PermissionLevel::Careful, &[]), &lifted_write())), Kind::Ask);
    }

    #[test]
    fn a_level_above_still_bounds_a_run_inside_the_envelope() {
        // A child of a run that always asks about a tool asks about it too, whatever the envelope says.
        let policy = DefaultPolicy::default();
        let mut child = working(PermissionLevel::Careful, &[]);
        child.agent.as_mut().unwrap().bounds = vec![Some(ranzip_core::AgentPermissions {
            level: PermissionLevel::Careful,
            always_ask: vec!["workspace.write".into()],
            ..Default::default()
        })];
        assert_eq!(kind(decide(&policy, &child, &lifted_write())), Kind::Ask);
        child.agent.as_mut().unwrap().bounds =
            vec![Some(ranzip_core::AgentPermissions { level: PermissionLevel::Suggest, ..Default::default() })];
        assert_eq!(kind(decide(&policy, &child, &lifted_write())), Kind::Suggest);
    }

    #[test]
    fn a_denial_is_a_denial_inside_an_envelope_and_a_tool_on_the_never_list_is_not_let_through_by_a_wrong_label() {
        let policy = DefaultPolicy::default();
        let mut no_grants = working(PermissionLevel::Careful, &[]);
        no_grants.grants = Grants::none();
        assert!(matches!(decide(&policy, &no_grants, &lifted_write()), PolicyDecision::Deny { .. }));
        let mut turned_off = working(PermissionLevel::Careful, &[]);
        turned_off.agent.as_mut().unwrap().permissions.as_mut().unwrap().never = vec!["workspace.write".into()];
        assert!(matches!(decide(&policy, &turned_off, &lifted_write()), PolicyDecision::Deny { .. }));
        // Tools that reach outside, even when one is wrongly labelled as staying inside, and the way to fetch dependencies.
        for id in [
            "git.push",
            "exec.fetch",
            "http.request",
            "webhook.send",
            "db.execute",
            "github.create_pull_request",
            "gitlab.comment",
            "jira.create_issue",
            "slack.send_message",
            "discord.send_message",
            "mcp.files.write_file",
            "memory.remember",
            "tasks.move",
        ] {
            let mut tool = asks_by_itself();
            tool.id = id.into();
            assert_eq!(kind(decide(&policy, &working(PermissionLevel::Careful, &[]), &tool)), Kind::Ask, "{id}");
            // An agent a person chose to trust is as free with it as it was before: the envelope neither adds to that nor takes it away.
            let mut bare = working(PermissionLevel::Trusted, &[]);
            let with = kind(decide(&policy, &bare, &tool));
            bare.envelope = None;
            assert_eq!(with, kind(decide(&policy, &bare, &tool)), "{id}");
        }
    }

    /// A run of the work in `mode`, careful, with grants for everything.
    fn in_mode(mode: PermissionMode) -> Execution {
        let mut exec = working(PermissionLevel::Careful, &[]);
        exec.envelope.as_mut().unwrap().permissions = mode;
        exec
    }

    #[test]
    fn manual_and_automatic_hold_what_needs_a_yes_and_bypass_runs_it_without_asking() {
        let policy = DefaultPolicy::default();
        let unlisted = json!({"program": "ls", "args": ["-la"]});
        for mode in [PermissionMode::Manual, PermissionMode::Automatic] {
            // Manual waits for a person, automatic for the coordinator: the policy holds the call in both.
            assert_eq!(kind(decide_with(&policy, &in_mode(mode), &exec_tool(), &unlisted)), Kind::Ask, "{mode:?}");
        }
        let PolicyDecision::AllowUnattended { reason } =
            decide_with(&policy, &in_mode(PermissionMode::Bypass), &exec_tool(), &unlisted)
        else {
            panic!("bypass runs an unlisted command without asking");
        };
        assert!(reason.contains("nobody is asked"), "the record says why: {reason}");
        // What the envelope already allows runs unattended in every mode.
        let listed = json!({"program": "cargo", "args": ["test"]});
        for mode in [PermissionMode::Manual, PermissionMode::Automatic, PermissionMode::Bypass] {
            assert_eq!(kind(decide_with(&policy, &in_mode(mode), &exec_tool(), &listed)), Kind::Unattended, "{mode:?}");
        }
    }

    #[test]
    fn bypass_never_widens_the_grants_nor_a_denial_and_refuses_what_only_a_person_may_approve() {
        let policy = DefaultPolicy::default();
        // A tool only a person may approve: nobody is asked, so it is refused.
        assert_eq!(kind(decide(&policy, &in_mode(PermissionMode::Bypass), &person_only())), Kind::Refused);
        // No grants: refused before any mode is looked at.
        let mut bare = in_mode(PermissionMode::Bypass);
        bare.grants = Grants::none();
        assert!(matches!(decide(&policy, &bare, &lifted_write()), PolicyDecision::Deny { .. }));
        // An agent's own never-list stays.
        let mut turned_off = in_mode(PermissionMode::Bypass);
        turned_off.agent.as_mut().unwrap().permissions.as_mut().unwrap().never = vec!["workspace.write".into()];
        assert!(matches!(decide(&policy, &turned_off, &lifted_write()), PolicyDecision::Deny { .. }));
        // An agent that only suggests still only suggests.
        let mut suggests = in_mode(PermissionMode::Bypass);
        suggests.agent.as_mut().unwrap().permissions.as_mut().unwrap().level = PermissionLevel::Suggest;
        assert_eq!(kind(decide(&policy, &suggests, &lifted_write())), Kind::Suggest);
        // Outside any work the mode does not exist: a held call asks.
        let mut outside = in_mode(PermissionMode::Bypass);
        outside.envelope = None;
        assert_eq!(kind(decide_with(&policy, &outside, &exec_tool(), &json!({"program": "ls"}))), Kind::Ask);
    }

    #[test]
    fn bypass_keeps_what_a_person_chose_to_ask_about_and_what_never_runs_without_one() {
        let policy = DefaultPolicy::default();
        // An agent's own list of what it always asks about stays a reason to ask, even when nobody is asked about the rest.
        let mut listed = in_mode(PermissionMode::Bypass);
        listed.agent.as_mut().unwrap().permissions.as_mut().unwrap().always_ask = vec!["workspace.write".into()];
        assert_eq!(kind(decide(&policy, &listed, &lifted_write())), Kind::Ask, "always_ask is a floor");
        // An explicit rule of the policy too.
        let ruled = DefaultPolicy::new(Policy {
            rules: vec![Rule {
                tool: "exec.run".into(),
                effect: Effect::RequireApproval,
                reason: Some("by rule".into()),
            }],
            ..Policy::default()
        });
        let unlisted = json!({"program": "ls", "args": []});
        assert_eq!(kind(decide_with(&ruled, &in_mode(PermissionMode::Bypass), &exec_tool(), &unlisted)), Kind::Ask);
        // A tool that never runs without a person is refused, even when it is not marked as only a person may approve it.
        for id in ["tasks.move", "http.request", "mcp.files.write_file", "git.push", "slack.send_message"] {
            let mut tool = asks_by_itself();
            tool.id = id.into();
            tool.approval_by_person_only = false;
            assert_eq!(kind(decide(&policy, &in_mode(PermissionMode::Bypass), &tool)), Kind::Refused, "{id}");
        }
    }

    #[test]
    fn contained_runs_any_command_inside_the_copy_without_asking_anybody() {
        let policy = DefaultPolicy::default();
        // The commands that no list of commands may name in the other modes: a shell, an interpreter given code, a search that
        // can run what it finds, an environment prefix. The copy and the sandbox are the boundary here, not the text.
        let commands = [
            ("ls", vec!["-la"]),
            ("sh", vec!["-c", "cat a | wc -l"]),
            ("node", vec!["-e", "console.log(1)"]),
            ("find", vec![".", "-name", "*.rs"]),
            ("env", vec!["FOO=1", "cargo", "test"]),
            ("python3", vec!["-c", "print(1)"]),
            ("npm", vec!["run", "build"]),
        ];
        for (program, args) in &commands {
            let arguments = json!({"program": program, "args": args});
            let PolicyDecision::AllowUnattended { reason } =
                decide_with(&policy, &in_mode(PermissionMode::Contained), &exec_tool(), &arguments)
            else {
                panic!("{program} {args:?} must run without asking in a contained work");
            };
            assert!(reason.contains("envelope"), "the record says why: {reason}");
            // The same line is held in the modes that read the text.
            assert_eq!(
                kind(decide_with(&policy, &in_mode(PermissionMode::Automatic), &exec_tool(), &arguments)),
                Kind::Ask,
                "{program}"
            );
        }
    }

    #[test]
    fn contained_still_asks_where_the_system_cannot_keep_a_command_inside_the_copy() {
        let policy = DefaultPolicy::default();
        // What `exec.run` says of itself on a system with no confinement: open to the world and only a person may approve it.
        let mut unconfined = exec_tool();
        unconfined.annotations.open_world = true;
        unconfined.approval_by_person_only = true;
        let arguments = json!({"program": "ls", "args": []});
        assert_eq!(kind(decide_with(&policy, &in_mode(PermissionMode::Contained), &unconfined, &arguments)), Kind::Ask);
    }

    /// A tool that leaves the computer, as `git.push` does: it needs the right to push to the branch the call names.
    fn push_tool() -> ToolSpec {
        let mut spec = asks_by_itself();
        spec.id = "git.push".into();
        spec.annotations =
            ToolAnnotations { read_only: false, destructive: false, idempotent: false, open_world: true };
        spec
    }

    fn push_to(branch: &str) -> Value {
        json!({"remote": "origin", "branch": branch, "commit": "0".repeat(40)})
    }

    /// A contained work whose runs hold the right to use `git.push` and whose outbox names `outbox`.
    fn with_outbox(outbox: &[&str]) -> Execution {
        let mut exec = in_mode(PermissionMode::Contained);
        exec.grants = exec.grants.clone().with(Permission::use_tool("git.push"));
        exec.envelope.as_mut().unwrap().outbox = outbox.iter().map(|e| e.to_string()).collect();
        exec
    }

    #[test]
    fn contained_queues_what_leaves_the_computer_only_for_the_targets_the_outbox_names() {
        let policy = DefaultPolicy::default();
        let queued = decide_with(&policy, &with_outbox(&["git-push:origin/feat/*"]), &push_tool(), &push_to("feat/a"));
        let PolicyDecision::Queue { reason } = queued else {
            panic!("a push to a branch the outbox names waits in it: {queued:?}");
        };
        assert!(reason.contains("outbox"), "{reason}");
        // The same call for a branch it does not name, with no outbox at all, or for an outbox of another kind: refused, with what to do.
        for outbox in [&["git-push:origin/main"][..], &[], &["chat:slack:#releases:write"]] {
            let PolicyDecision::Deny { reason } =
                decide_with(&policy, &with_outbox(outbox), &push_tool(), &push_to("feat/a"))
            else {
                panic!("{outbox:?}: a target the outbox does not name is refused");
            };
            assert!(reason.contains(ranzip_core::INSTEAD), "{outbox:?}: {reason}");
            assert!(reason.contains("git.push"), "{reason}");
        }
        // Outside a contained work a push asks, as it always did.
        let mut manual = with_outbox(&["git-push:origin/feat/*"]);
        manual.envelope.as_mut().unwrap().permissions = PermissionMode::Manual;
        assert_eq!(kind(decide_with(&policy, &manual, &push_tool(), &push_to("feat/a"))), Kind::Ask);
    }

    #[test]
    fn contained_never_lets_an_outgoing_call_run_whatever_the_level_of_the_agent_and_keeps_what_a_person_chose() {
        let policy = DefaultPolicy::default();
        let mut trusted = with_outbox(&["git-push:origin/feat/*"]);
        trusted.agent.as_mut().unwrap().permissions.as_mut().unwrap().level = PermissionLevel::Trusted;
        assert_eq!(
            kind(decide_with(&policy, &trusted, &push_tool(), &push_to("feat/a"))),
            Kind::Queued,
            "trusted does not send"
        );
        let mut allowed = with_outbox(&["git-push:origin/feat/*"]);
        allowed.agent.as_mut().unwrap().permissions.as_mut().unwrap().always_allow = vec!["git.push".into()];
        assert_eq!(
            kind(decide_with(&policy, &allowed, &push_tool(), &push_to("feat/a"))),
            Kind::Queued,
            "always_allow does not send either"
        );
        // A person's own rule, or the agent's own list, stays a question, and a refusal stays a refusal.
        let ruled = DefaultPolicy::new(Policy {
            rules: vec![Rule { tool: "git.push".into(), effect: Effect::RequireApproval, reason: None }],
            ..Policy::default()
        });
        assert_eq!(
            kind(decide_with(&ruled, &with_outbox(&["git-push:origin/feat/*"]), &push_tool(), &push_to("feat/a"))),
            Kind::Ask
        );
        let mut listed = with_outbox(&["git-push:origin/feat/*"]);
        listed.agent.as_mut().unwrap().permissions.as_mut().unwrap().always_ask = vec!["git.push".into()];
        assert_eq!(kind(decide_with(&policy, &listed, &push_tool(), &push_to("feat/a"))), Kind::Ask);
        let mut off = with_outbox(&["git-push:origin/feat/*"]);
        off.agent.as_mut().unwrap().permissions.as_mut().unwrap().never = vec!["git.push".into()];
        assert!(matches!(decide_with(&policy, &off, &push_tool(), &push_to("feat/a")), PolicyDecision::Deny { .. }));
        let mut suggests = with_outbox(&["git-push:origin/feat/*"]);
        suggests.agent.as_mut().unwrap().permissions.as_mut().unwrap().level = PermissionLevel::Suggest;
        assert_eq!(kind(decide_with(&policy, &suggests, &push_tool(), &push_to("feat/a"))), Kind::Suggest);
        // The right to use the tool is not enough without the outbox, and an outbox is not enough without the right to use the tool.
        let mut no_right = with_outbox(&["git-push:origin/feat/*"]);
        no_right.grants = full_grants();
        assert!(matches!(
            decide_with(&policy, &no_right, &push_tool(), &push_to("feat/a")),
            PolicyDecision::Deny { .. }
        ));
    }

    #[test]
    fn contained_refuses_what_is_neither_in_the_copy_nor_an_outgoing_call_and_says_what_to_do_instead() {
        let policy = DefaultPolicy::default();
        // `tasks.move` and `memory.remember` carry a family's name but stay in Ranzip's records, and `exec.fetch` is how packages come in:
        // none of them is something to send, and none runs unattended in a contained work.
        for id in ["memory.remember", "tasks.move", "something.new"] {
            let mut tool = asks_by_itself();
            tool.id = id.into();
            let PolicyDecision::Deny { reason } = decide(&policy, &in_mode(PermissionMode::Contained), &tool) else {
                panic!("{id} must not run in a contained work");
            };
            assert!(reason.contains("runs without questions"), "{id}: {reason}");
            assert!(reason.contains("Do ") || reason.contains("do "), "{id} says what to do instead: {reason}");
        }
    }

    /// Every way the policy refuses a call, each with what the agent can do instead (ADR-0103): a refusal that leaves the agent with
    /// nothing to do makes it try again. The table lists the ways; a new one that is not here is found by `every_refusal_...` failing.
    #[test]
    fn every_refusal_of_the_policy_says_what_the_agent_can_do_instead() {
        let denied = |decision: PolicyDecision| match decision {
            PolicyDecision::Deny { reason } => reason,
            other => panic!("expected a refusal, got {other:?}"),
        };
        let mut reasons: Vec<(&str, String)> = Vec::new();
        // The standing refusals: forbidden, blocked by a rule, offline, and a grant the run does not hold (with and without the way
        // to ask the agents above).
        let forbidding = DefaultPolicy::new(Policy {
            forbidden: vec![Permission::new(Action::Read, "workspace:secrets/*")],
            ..Policy::default()
        });
        let mut secret = reader();
        secret.required_permissions = vec![Permission::new(Action::Read, "workspace:secrets/a")];
        reasons.push(("forbidden", denied(decide(&forbidding, &execution(full_grants()), &secret))));
        let blocking = DefaultPolicy::new(Policy {
            rules: vec![Rule { tool: "files.read".into(), effect: Effect::Deny, reason: None }],
            ..Policy::default()
        });
        reasons.push(("a rule", denied(decide(&blocking, &execution(full_grants()), &reader()))));
        let offline = DefaultPolicy::new(Policy { allow_open_world: false, ..Policy::default() });
        reasons.push(("offline", denied(decide(&offline, &execution(full_grants()), &push_tool()))));
        let plain = DefaultPolicy::default();
        reasons.push(("no grant", denied(decide(&plain, &execution(Grants::none()), &reader()))));
        let asking = Grants::none().with(Permission::use_tool(ranzip_core::access_request::TOOL));
        let with_way = denied(decide(&plain, &execution(asking), &reader()));
        assert!(with_way.contains("access.request"), "a run that may ask the agents above is told to: {with_way}");
        reasons.push(("no grant, may ask", with_way));
        // The agent's own list, and each mode that asks nobody.
        let mut off = in_mode(PermissionMode::Manual);
        off.agent.as_mut().unwrap().permissions.as_mut().unwrap().never = vec!["workspace.write".into()];
        reasons.push(("turned off", denied(decide(&plain, &off, &lifted_write()))));
        reasons.push(("bypass, person only", denied(decide(&plain, &in_mode(PermissionMode::Bypass), &person_only()))));
        let mut never = asks_by_itself();
        never.id = "http.request".into();
        never.approval_by_person_only = false;
        reasons.push(("bypass, never unattended", denied(decide(&plain, &in_mode(PermissionMode::Bypass), &never))));
        reasons.push((
            "contained, person only",
            denied(decide(&plain, &in_mode(PermissionMode::Contained), &person_only())),
        ));
        let mut unknown = asks_by_itself();
        unknown.id = "something.new".into();
        reasons.push((
            "contained, not let through",
            denied(decide(&plain, &in_mode(PermissionMode::Contained), &unknown)),
        ));
        reasons.push((
            "contained, not in the outbox",
            denied(decide_with(&plain, &with_outbox(&[]), &push_tool(), &push_to("feat/a"))),
        ));
        for (what, reason) in &reasons {
            assert!(reason.contains(ranzip_core::INSTEAD), "{what} leaves the agent with nothing to do: {reason}");
            let after = reason.split(ranzip_core::INSTEAD).nth(1).unwrap_or_default().trim();
            assert!(after.len() > 20, "{what}: what to do instead is a sentence: {reason}");
        }
        assert!(reasons.len() >= 11);
    }

    #[test]
    fn contained_never_widens_a_grant_a_denial_or_what_a_person_chose_to_ask_about() {
        let policy = DefaultPolicy::default();
        let mut bare = in_mode(PermissionMode::Contained);
        bare.grants = Grants::none();
        assert!(matches!(decide(&policy, &bare, &lifted_write()), PolicyDecision::Deny { .. }));
        let mut turned_off = in_mode(PermissionMode::Contained);
        turned_off.agent.as_mut().unwrap().permissions.as_mut().unwrap().never = vec!["workspace.write".into()];
        assert!(matches!(decide(&policy, &turned_off, &lifted_write()), PolicyDecision::Deny { .. }));
        let mut suggests = in_mode(PermissionMode::Contained);
        suggests.agent.as_mut().unwrap().permissions.as_mut().unwrap().level = PermissionLevel::Suggest;
        assert_eq!(kind(decide(&policy, &suggests, &lifted_write())), Kind::Suggest);
        let mut listed = in_mode(PermissionMode::Contained);
        listed.agent.as_mut().unwrap().permissions.as_mut().unwrap().always_ask = vec!["workspace.write".into()];
        assert_eq!(kind(decide(&policy, &listed, &lifted_write())), Kind::Ask, "always_ask is a floor");
        let ruled = DefaultPolicy::new(Policy {
            rules: vec![Rule { tool: "exec.run".into(), effect: Effect::RequireApproval, reason: None }],
            ..Policy::default()
        });
        let ls = json!({"program": "ls", "args": []});
        assert_eq!(kind(decide_with(&ruled, &in_mode(PermissionMode::Contained), &exec_tool(), &ls)), Kind::Ask);
        // A line that is not a program and its arguments is not a command at all.
        for arguments in [Value::Null, json!({}), json!({"program": 7}), json!({"program": "ls", "args": "-la"})] {
            assert_eq!(
                kind(decide_with(&policy, &in_mode(PermissionMode::Contained), &exec_tool(), &arguments)),
                Kind::Ask,
                "{arguments}"
            );
        }
    }

    fn install_tool() -> ToolSpec {
        let mut spec =
            ToolSpec::new(ranzip_core::INSTALL_TOOL, "Install", "installs packages", json!({"type": "object"}));
        spec.annotations = ToolAnnotations { read_only: false, destructive: true, idempotent: true, open_world: true };
        spec.requires_approval = true;
        spec
    }

    #[test]
    fn an_install_runs_unattended_only_when_the_envelope_holds_the_right_and_the_call_names_plain_packages() {
        let policy = DefaultPolicy::default();
        let mut exec = working(PermissionLevel::Careful, &[]);
        let ask = |exec: &Execution, arguments: Value| kind(decide_with(&policy, exec, &install_tool(), &arguments));
        let good = json!({"kind": "npm", "packages": ["express@^4.19.0", "@types/node"], "dev": false});
        // The envelope does not hold it: asks.
        assert_eq!(ask(&exec, good.clone()), Kind::Ask);
        exec.envelope.as_mut().unwrap().access.push("exec:install:npm".into());
        assert_eq!(ask(&exec, good.clone()), Kind::Unattended);
        assert_eq!(
            ask(&exec, json!({"kind": "npm"})),
            Kind::Unattended,
            "no packages: install what package.json lists"
        );
        // A package that points somewhere else, or an argument the tool does not take, asks.
        for packages in [
            json!(["evil@git+https://example.com/x.git"]),
            json!(["https://example.com/x.tgz"]),
            json!(["file:../x"]),
            json!(["npm:other@1"]),
            json!(["--registry=https://example.com"]),
            json!(["../x"]),
            json!(["Express"]),
        ] {
            assert_eq!(ask(&exec, json!({"kind": "npm", "packages": packages})), Kind::Ask, "{packages}");
        }
        assert_eq!(ask(&exec, json!({"kind": "pnpm"})), Kind::Ask);
        assert_eq!(ask(&exec, json!({"kind": "npm", "registry": "https://example.com"})), Kind::Ask);
        // No other tool that reaches outside is lifted by the same entry, and the fetch step still asks a person.
        let mut other = install_tool();
        other.id = "http.request".into();
        assert_eq!(kind(decide_with(&policy, &exec, &other, &good)), Kind::Ask);
        let mut fetch = install_tool();
        fetch.id = ranzip_core::FETCH_TOOL.into();
        fetch.approval_by_person_only = true;
        assert_eq!(kind(decide_with(&policy, &exec, &fetch, &json!({"kind": "npm"}))), Kind::Ask);
        // A run outside any envelope asks.
        exec.envelope = None;
        assert_eq!(ask(&exec, good), Kind::Ask);
    }

    fn browser_tool(id: &str) -> ToolSpec {
        let mut spec = ToolSpec::new(id, "Browser", "uses the application", json!({"type": "object"}));
        spec.annotations =
            ToolAnnotations { read_only: false, destructive: false, idempotent: false, open_world: false };
        spec.requires_approval = true;
        spec
    }

    #[test]
    fn the_application_and_the_browser_run_unattended_only_in_a_contained_work_that_holds_the_right() {
        let policy = DefaultPolicy::default();
        let start = json!({"program": "node", "args": ["server.js"]});
        let call = |exec: &Execution, id: &str, arguments: &Value| {
            kind(decide_with(&policy, exec, &browser_tool(id), arguments))
        };
        let mut contained = in_mode(PermissionMode::Contained);
        // Without the right in the envelope every one of them asks, and so does the whole of the rest of the family.
        for id in ranzip_core::BROWSER_TOOLS {
            assert_eq!(call(&contained, id, &start), Kind::Ask, "{id} needs the right");
        }
        contained.envelope.as_mut().unwrap().access.push(ranzip_core::BROWSER_ACCESS.into());
        for id in ranzip_core::BROWSER_TOOLS {
            assert_eq!(
                call(&contained, id, &if *id == "app.start" { start.clone() } else { json!({"path": "/"}) }),
                Kind::Unattended,
                "{id}"
            );
        }
        // The program of an application is a program and its arguments, as for a command.
        for arguments in [json!({}), json!({"program": 7}), json!({"command": "node server.js"})] {
            assert_eq!(call(&contained, "app.start", &arguments), Kind::Ask, "{arguments}");
        }
        // Where nothing but a person's say holds the work in, they ask, right or not.
        for mode in [PermissionMode::Manual, PermissionMode::Automatic] {
            let mut exec = in_mode(mode);
            exec.envelope.as_mut().unwrap().access.push(ranzip_core::BROWSER_ACCESS.into());
            assert_eq!(call(&exec, "browser.open", &json!({"path": "/"})), Kind::Ask, "{mode:?}");
        }
        // The right is not a way to anything else: a tool that is not of the family is not lifted by it.
        assert!(
            matches!(
                decide_with(&policy, &contained, &browser_tool("http.request"), &json!({})),
                PolicyDecision::Deny { .. }
            ),
            "the right opens nothing else"
        );
        contained.envelope = None;
        assert_eq!(call(&contained, "browser.open", &json!({"path": "/"})), Kind::Ask, "outside any envelope");
    }
}
