//! What depends on a model provider, asked before it is removed.

use zorix_core::{AgentStore, TenantId};
use zorix_providers::ProvidersConfig;

/// The names of the agents (not archived) whose usual model can go to `provider`.
pub async fn agents_using(
    store: &dyn AgentStore,
    tenant: &TenantId,
    config: &ProvidersConfig,
    provider: &str,
) -> zorix_core::Result<Vec<String>> {
    let mut names = Vec::new();
    for agent in store.agents(tenant, false).await? {
        let Some(version) = store.version(tenant, agent.id, agent.current_version).await? else { continue };
        if config.leads_to(&version.spec.models.default, provider) {
            names.push(version.spec.name);
        }
    }
    names.sort_unstable();
    Ok(names)
}
