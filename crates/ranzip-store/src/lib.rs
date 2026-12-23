//! Ranzip store: SQLite persistence for executions, events and checkpoints.
//!
//! [`SqliteRepository`] implements `ExecutionRepository`; [`paths`] says where the data lives and keeps two programs
//! from using it at once.

pub mod accounts;
pub mod agents;
mod calibration;
mod errors;
pub mod integrations;
pub mod ledger;
pub mod memory;
pub mod org;
pub mod outbox;
pub mod paths;
pub mod plans;
pub mod projects;
pub mod retention;
mod schema;
mod schema_copy;
pub mod settings;
mod sqlite;
pub mod vindex;
pub mod workflows;
pub mod works;

pub use accounts::{Account, SqliteAccountStore};
pub use agents::SqliteAgentStore;
pub use calibration::SqliteCalibration;
pub use integrations::SqliteIntegrationStore;
pub use ledger::SqliteLedger;
pub use memory::SqliteMemoryStore;
pub use org::SqliteOrgStore;
pub use outbox::SqliteOutboxStore;
pub use paths::{DataDirLock, HOME_VARIABLE, LockError, data_dir, database_path};
pub use plans::SqlitePlanStore;
pub use projects::SqliteProjectStore;
pub use retention::{EraseOptions, SqliteRetention};
pub use schema::LATEST as SCHEMA_VERSION;
pub use schema_copy::{SchemaCopy, remove_schema_copies, schema_copies};
pub use settings::SqliteSettingsStore;
pub use sqlite::SqliteRepository;
pub use workflows::SqliteWorkflowStore;
pub use works::SqliteWorkStore;

#[cfg(test)]
mod contract {
    use crate::SqliteRepository;

    ranzip_runtime::repository_contract_tests!(SqliteRepository::open_in_memory().unwrap());
}
