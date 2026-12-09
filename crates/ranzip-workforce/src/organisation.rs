//! Where the structure of a piece of work comes from when a person gave none (ADR-0097): the organisation. The ranks, classes and
//! reporting lines the workers have are carried over for the agents the work may use; an agent that is no worker is a specialist.

use std::sync::Arc;

use async_trait::async_trait;
use ranzip_core::{AgentSlug, Member, OrgStore, Organisation, Rank, Structure, TenantId};

/// The longest a responsibility is kept (the role of the worker).
const MAX_ROLE: usize = 160;

/// Derives the structure of a piece of work from the workers of the organisation.
pub struct WorkforceOrganisation {
    org: Arc<dyn OrgStore>,
}

impl WorkforceOrganisation {
    /// An organisation that reads the workers from `org`.
    pub fn new(org: Arc<dyn OrgStore>) -> Self {
        Self { org }
    }
}

#[async_trait]
impl Organisation for WorkforceOrganisation {
    async fn structure(&self, tenant: &TenantId, agents: &[String]) -> Option<Structure> {
        let workers = self.org.workers(tenant).await.ok()?;
        let slugs: Vec<AgentSlug> = agents.iter().filter_map(|a| AgentSlug::new(a).ok()).collect();
        let reports_inside = |agent: &AgentSlug| {
            workers.iter().any(|w| w.reports_to.as_ref() == Some(agent) && slugs.contains(&w.agent))
        };
        let members = slugs
            .iter()
            .map(|agent| {
                let worker = workers.iter().find(|w| &w.agent == agent);
                Member {
                    agent: agent.clone(),
                    rank: worker.map_or(Rank::Specialist, |w| w.effective_rank(reports_inside(agent))),
                    class: worker.and_then(|w| w.class),
                    // A line of reporting is kept only when the boss is in the work too.
                    reports_to: worker.and_then(|w| w.reports_to.clone()).filter(|boss| slugs.contains(boss)),
                    responsibility: worker.map(|w| w.role.chars().take(MAX_ROLE).collect()).unwrap_or_default(),
                }
            })
            .collect();
        Some(Structure { members, derived: true })
    }
}
