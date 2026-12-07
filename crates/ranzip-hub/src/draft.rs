//! Drafting an agent from what a person describes (ADR-0087): the hub says which MCP servers there are, makes one model call
//! and hands back a definition the code built. Nothing is saved here.

use std::time::Duration;

use ranzip_agents::draft::{DraftServer, Dropped, MAX_ASKED, build, request};
use ranzip_core::{AgentSlug, AgentSpec, AgentStore, ModelGateway};
use serde::Serialize;
use tokio_util::sync::CancellationToken;

use crate::{Hub, HubError};

/// The longest a model is waited for.
const WAIT: Duration = Duration::from_secs(120);

/// An agent a model drafted, waiting for a person to read it.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct DraftedAgent {
    /// The definition, with a short name nobody uses.
    pub spec: AgentSpec,
    /// What the model asked for and the draft was not given.
    pub dropped: Vec<Dropped>,
    /// What the model says the job needs that a person has to give by hand.
    pub needs: Vec<String>,
    /// The model that answered.
    pub model: String,
    /// What the call cost, in millionths of a dollar.
    pub cost_micros: u64,
}

/// The model as a person names it: `provider/model`.
fn named(provider: Option<&str>, model: String) -> String {
    match provider {
        Some(provider) if !model.starts_with(&format!("{provider}/")) => format!("{provider}/{model}"),
        _ => model,
    }
}

impl Hub {
    /// Draft an agent from `asked` with one call to `model`. The description is stripped of what looks like a credential
    /// before it leaves, and nothing is written anywhere.
    pub async fn draft_agent(
        &self,
        asked: &str,
        model: &str,
        gateway: &dyn ModelGateway,
        cancel: &CancellationToken,
    ) -> Result<DraftedAgent, HubError> {
        let asked = asked.trim();
        if asked.is_empty() {
            return Err(HubError::coded("draft.empty", []));
        }
        if asked.chars().count() > MAX_ASKED {
            return Err(HubError::coded("draft.too_long", [("max", MAX_ASKED.to_string())]));
        }
        let asked = ranzip_core::redact::redact_text(asked);
        let servers: Vec<DraftServer> = self
            .access_catalog()
            .await?
            .servers
            .into_iter()
            .filter(|s| s.enabled && !s.tools.is_empty())
            .map(|s| DraftServer { name: s.name, tools: s.tools.into_iter().map(|t| t.id).collect() })
            .collect();
        let call = gateway.generate(request(model, &asked, &servers), cancel.child_token());
        let response = match tokio::time::timeout(WAIT, call).await {
            Ok(Ok(response)) => response,
            Ok(Err(error)) => return Err(HubError::coded("draft.no_answer", [("why", error.to_string())])),
            Err(_) => return Err(HubError::coded("draft.too_slow", [("model", model.to_string())])),
        };
        let Some(mut draft) = build(&response.text, &asked, &servers) else {
            return Err(HubError::coded("draft.unreadable", [("model", model.to_string())]));
        };
        draft.spec.slug = self.free_slug(&draft.spec.slug).await?;
        Ok(DraftedAgent {
            spec: draft.spec,
            dropped: draft.dropped,
            needs: draft.needs,
            model: named(response.provider.as_deref(), response.model),
            cost_micros: response.usage.cost_micros,
        })
    }

    /// `wanted`, or `wanted-2`, `wanted-3`, ... the first that no agent has, archived ones included.
    async fn free_slug(&self, wanted: &AgentSlug) -> Result<AgentSlug, HubError> {
        let mut candidate = wanted.clone();
        for n in 2..=99 {
            if self.agents.agent_by_slug(&self.tenant, &candidate).await?.is_none() {
                return Ok(candidate);
            }
            let suffix = format!("-{n}");
            let kept: String = wanted.as_str().chars().take(48 - suffix.len()).collect();
            candidate = AgentSlug::new(format!("{}{suffix}", kept.trim_end_matches('-'))).map_err(HubError::new)?;
        }
        Err(HubError::coded("agent.name_taken", [("slug", wanted.to_string())]))
    }
}
