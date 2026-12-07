//! What a face shows of a plan beyond what is stored. A step may only name a ready-made agent or workflow, or a definition
//! that is to be published, turned on or run: what stands behind the name is read here, so a person sees what they say yes
//! to.

use ranzip_agents::{format, starters};
use ranzip_core::plan::{Operation, Plan};
use ranzip_core::{Learning, Result, WorkflowSlug, WorkflowStore};
use ranzip_workflows::WorkflowService;
use serde_json::{Value, json};

/// What the template a step uses brings: the whole definition as it will be installed, with its skills. `None` for a step
/// that uses none, or names one that is not there.
pub fn brings(operation: &Operation) -> Option<Value> {
    match operation {
        Operation::AgentFromTemplate { template, slug } => {
            let starter = starters::get(template)?;
            let mut spec = format::parse(starter.agent).ok()?.spec;
            if let Some(slug) = slug {
                spec.slug = slug.clone();
            }
            // A new agent that has its own memory learns on its own.
            spec.learning = spec.agent_memory.then(Learning::automatic);
            let skills: Vec<Value> = starter
                .skills
                .iter()
                .map(|skill| {
                    json!({
                        "name": skill.name,
                        "files": skill.files.iter().map(|file| file.path).collect::<Vec<_>>(),
                        "instructions": skill.files.first().map(|file| String::from_utf8_lossy(file.bytes)),
                    })
                })
                .collect();
            let mut whole = serde_json::to_value(&spec).ok()?;
            whole["limits"] = json!(spec.limits);
            whole["permissions"] = json!(spec.permissions);
            whole["learning"] = json!(spec.learning);
            whole["skills"] = Value::Array(skills);
            Some(whole)
        }
        Operation::WorkflowFromTemplate { template, .. } => {
            serde_json::to_value(WorkflowService::template_file(template).ok()?.workflow).ok()
        }
        _ => None,
    }
}

/// The stored workflow a step names, and whether it takes the draft (to publish it) or what is published.
fn named(operation: &Operation) -> Option<(&WorkflowSlug, bool)> {
    match operation {
        Operation::PublishWorkflow { workflow, .. } => Some((workflow, true)),
        Operation::EnableWorkflow { workflow, enabled: true } | Operation::RunWorkflow { workflow, .. } => {
            Some((workflow, false))
        }
        _ => None,
    }
}

/// Whether a step writes the draft of a workflow, or publishes it.
fn changes(operation: &Operation, slug: &WorkflowSlug, draft: bool) -> bool {
    match operation {
        Operation::CreateWorkflow { slug: made, .. } => draft && made == slug,
        Operation::WorkflowFromTemplate { slug: made, .. } => draft && made.as_ref() == Some(slug),
        Operation::UpdateWorkflow { workflow, .. } => draft && workflow == slug,
        Operation::PublishWorkflow { workflow, .. } => !draft && workflow == slug,
        _ => false,
    }
}

/// What stands behind a step, and what to call it: `brings` for a template, `definition` for the workflow a step
/// publishes (its draft), turns on or runs (what is published). When an earlier step is still to write that, the
/// definition is the sentence that says which, since what is stored now is not what will be used.
pub async fn behind(plan: &Plan, index: usize, flows: &dyn WorkflowStore) -> Result<Option<(&'static str, Value)>> {
    let Some(step) = plan.steps.get(index) else { return Ok(None) };
    let Some((slug, draft)) = named(&step.operation) else {
        return Ok(brings(&step.operation).map(|value| ("brings", value)));
    };
    let earlier = plan.steps.iter().take(index);
    let coming = earlier.enumerate().rfind(|(_, s)| !s.status.is_over() && changes(&s.operation, slug, draft));
    if let Some((at, _)) = coming {
        let does = if draft { "writes" } else { "publishes" };
        return Ok(Some(("definition", Value::String(format!("what step {} {does}", at + 1)))));
    }
    let Some(found) = flows.workflow_by_slug(&plan.tenant, slug).await? else { return Ok(None) };
    let spec = if draft {
        Some(found.draft)
    } else {
        match found.live_version {
            Some(number) => flows.version(&plan.tenant, found.id, number).await?.map(|version| version.spec),
            None => None,
        }
    };
    Ok(spec.and_then(|spec| serde_json::to_value(spec).ok()).map(|value| ("definition", value)))
}
