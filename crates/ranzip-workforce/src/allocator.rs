//! The model allocator of the workforce (ADR-0098): it gathers what the choice needs (the policy and the worker behind the agent from the
//! organisation, the models that may be used from the router, and what past work shows from the ledger) and hands it to the pure
//! rule in `ranzip_core::allocate`. It never decides anything itself and never widens: the planner that asks still checks the answer
//! against every list that applies.

use std::sync::Arc;

use async_trait::async_trait;
use ranzip_core::{
    AllocationInput, AllocationRequest, Choice, Clock, LedgerStore, ModelAllocator, ModelCatalog, OrgStore, Rank,
    Spend, Timestamp, allocate,
};

const DAY_MS: i64 = 86_400_000;
/// How far back the record of past work looks.
pub const STATS_DAYS: i64 = 30;
/// The "week" of the money for the advanced models: the last seven days.
pub const WEEK_DAYS: i64 = 7;

/// Chooses the model of a delegated task from the organisation, the router and the ledger.
pub struct WorkforceAllocator {
    org: Arc<dyn OrgStore>,
    ledger: Arc<dyn LedgerStore>,
    catalog: Arc<dyn ModelCatalog>,
    clock: Arc<dyn Clock>,
}

impl WorkforceAllocator {
    /// An allocator that reads the organisation from `org`, past work from `ledger` and the models that may be used from `catalog`.
    pub fn new(
        org: Arc<dyn OrgStore>,
        ledger: Arc<dyn LedgerStore>,
        catalog: Arc<dyn ModelCatalog>,
        clock: Arc<dyn Clock>,
    ) -> Self {
        Self { org, ledger, catalog, clock }
    }
}

/// A number from 0 to 99 made from a key, the same every time: FNV-1a, so that a task that is planned again after a restart gets the
/// same exploration roll and no clock or random source decides.
pub fn roll(key: &str) -> u32 {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in key.as_bytes() {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    (hash % 100) as u32
}

#[async_trait]
impl ModelAllocator for WorkforceAllocator {
    async fn allocate(&self, request: &AllocationRequest<'_>) -> Option<Choice> {
        let settings = self.org.settings(request.tenant).await.ok()?;
        let policy = settings.allocation;
        if !policy.enabled {
            return None;
        }
        // Without the organisation the worker behind the agent is unknown, and what it prefers or is held to cannot be honoured.
        let workers = self.org.workers(request.tenant).await.ok()?;
        let worker = workers.iter().find(|w| w.agent == *request.agent);
        let has_reports = workers.iter().any(|w| w.reports_to.as_ref() == Some(request.agent));
        // The rank in this piece of work, when it has one, is the more specific.
        let rank = request.rank.or_else(|| worker.map(|w| w.effective_rank(has_reports))).unwrap_or(Rank::Specialist);
        let mut models = self.catalog.usable_models(request.allowed);
        models.retain(|m| !request.avoid.contains(&m.selector));
        if models.is_empty() {
            return None;
        }
        let now = self.clock.now();
        let since = |days: i64| Timestamp(now.millis() - days * DAY_MS);
        // Past work that cannot be read leaves the choice to the rule alone: no record means no learning, never a refusal.
        let class_stats = self.ledger.class_stats(request.tenant, since(STATS_DAYS)).await.unwrap_or_default();
        let model_stats = self.ledger.model_stats(request.tenant, since(STATS_DAYS)).await.unwrap_or_default();
        // A week of spend that cannot be read is taken as spent, so that the cap holds rather than lifts.
        let advanced_spent =
            self.ledger.spent(request.tenant, &Spend::Advanced, since(WEEK_DAYS)).await.unwrap_or(u64::MAX);
        let choice = allocate(&AllocationInput {
            profile: request.profile,
            rank,
            worker_class: worker.and_then(|w| w.class),
            worker_model: worker.and_then(|w| w.model.as_deref()),
            structure_class: request.structure_class,
            agent_default: request.agent_default,
            policy: &policy,
            models: &models,
            class_stats: &class_stats,
            model_stats: &model_stats,
            advanced_spent_micros: advanced_spent,
            share_micros: request.share_micros,
            roll: roll(request.key),
            at_least: request.at_least,
        });
        choice.allocated.then_some(choice)
    }

    async fn policy(&self, tenant: &ranzip_core::TenantId) -> Option<ranzip_core::AllocationPolicy> {
        self.org.settings(tenant).await.ok().map(|s| s.allocation)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_roll_is_a_number_below_a_hundred_that_never_changes_for_a_key() {
        for key in ["", "a", "delegate:p:c:0", "delegate:p:c:1"] {
            assert!(roll(key) < 100);
            assert_eq!(roll(key), roll(key));
        }
        let distinct: std::collections::BTreeSet<u32> = (0..50).map(|i| roll(&format!("delegate:p:c:{i}"))).collect();
        assert!(distinct.len() > 10, "different keys do not all roll alike");
    }
}
