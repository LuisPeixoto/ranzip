//! What later work learns from earlier work (ADR-0092). A lesson is proposed by the coordinator and waits in memory for a person: it is
//! used nowhere until they approve it, and a text that came from a file or a page can plant nothing but a proposal.

use std::sync::Arc;

use async_trait::async_trait;
use ranzip_core::{
    Clock, MemoryFilter, MemoryItem, MemoryKind, MemoryOrigin, MemoryStore, NewMemory, Result, Scope, TenantId,
    Timestamp, Visibility, Work,
};

use crate::service::Lessons;

/// The most lessons a round is given.
const MOST: usize = 12;

/// Lessons kept in the long-term memory, in the scope of the repository (or everywhere, when the coordinator says it holds anywhere).
pub struct MemoryLessons {
    store: Arc<dyn MemoryStore>,
    tenant: TenantId,
    clock: Arc<dyn Clock>,
}

impl MemoryLessons {
    /// Lessons over a memory store.
    pub fn new(store: Arc<dyn MemoryStore>, tenant: TenantId, clock: Arc<dyn Clock>) -> Self {
        Self { store, tenant, clock }
    }

    /// The scope of a repository: its folder, as the memory of a run on it is scoped.
    fn scope_of(repository: &str) -> Scope {
        Scope::Project(repository.to_string())
    }
}

/// How long ago, in words a round can read, so that it can weigh a lesson by its age.
fn age(item: &MemoryItem, now: Timestamp) -> String {
    let days = (now.millis().saturating_sub(item.confirmed_at.millis())).max(0) / 86_400_000;
    match days {
        0 => "confirmed today".into(),
        1 => "confirmed 1 day ago".into(),
        n => format!("confirmed {n} days ago"),
    }
}

#[async_trait]
impl Lessons for MemoryLessons {
    async fn approved(&self, repository: Option<&str>) -> Vec<String> {
        let visibility = Visibility {
            tenant: self.tenant.clone(),
            project: repository.map(str::to_string),
            conversation: None,
            agent: None,
        };
        let filter = MemoryFilter { kind: Some(MemoryKind::Learning), limit: MOST * 4, ..MemoryFilter::default() };
        let now = self.clock.now();
        // Only what is in force: what waits for a person is not listed, and is not read as if it were true.
        let Ok(items) = self.store.list_memory(&visibility, &filter, now).await else { return Vec::new() };
        items
            .into_iter()
            .filter(|item| matches!(item.scope, Scope::Global | Scope::Project(_)))
            .take(MOST)
            .map(|item| format!("{} ({})", item.content.trim(), age(&item, now)))
            .collect()
    }

    async fn propose(&self, work: &Work, round: u32, text: &str, global: bool) -> Result<()> {
        let scope = match (&work.workspace, global) {
            (Some(space), false) => Self::scope_of(&space.repository),
            _ => Scope::Global,
        };
        let execution_id = work
            .rounds
            .iter()
            .find(|r| r.number == round)
            .and_then(|r| r.execution)
            .ok_or_else(|| ranzip_core::Error::InvalidInput("The round has no run.".into()))?;
        let new = NewMemory {
            scope,
            kind: MemoryKind::Learning,
            subject: None,
            content: text.trim().to_string(),
            valid_until: None,
            origin: MemoryOrigin::Learned {
                execution_id,
                model: "the coordinator of a piece of work".into(),
                quote: None,
                replaces: Vec::new(),
                approved_by: None,
            },
            replaces: Vec::new(),
        };
        self.store.propose_memory(&self.tenant, new, self.clock.now()).await?;
        Ok(())
    }
}
