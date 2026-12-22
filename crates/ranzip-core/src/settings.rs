//! The settings of the program that do not belong to one feature's own store: what the runtime does with long conversations, how long
//! it keeps what it stored, where it sends telemetry and whether it reads scanned pages. One record per tenant, read by both programs
//! (the command line and the desktop app) and by the parts that act on it while they run.
//!
//! Every setting is off, or the conservative choice, until a person turns it on: nothing is deleted, nothing leaves the computer and no
//! extra model call is made by default except the one that keeps a long conversation inside the model's window.

use std::sync::{Arc, RwLock};

use async_trait::async_trait;
use serde::{Deserialize, Serialize};

use crate::error::{Error, Result};
use crate::ids::TenantId;

/// The longest an address may be.
const MAX_ENDPOINT: usize = 2_048;
/// The fewest days a finished run is kept: a run from yesterday is still something a person looks at.
pub const MIN_RETENTION_DAYS: u32 = 1;
/// The most days: ten years, which is "keep it" for any practical purpose and keeps the arithmetic far from overflow.
pub const MAX_RETENTION_DAYS: u32 = 3_650;

/// What the runtime does when a conversation no longer fits the model's window.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct ContextSettings {
    /// Summarise the turns that no longer fit instead of dropping them. It costs one extra model call each time a span is summarised,
    /// counted in the run's usage and limits.
    pub summaries: bool,
}

impl Default for ContextSettings {
    fn default() -> Self {
        Self { summaries: true }
    }
}

/// What retention does to a run that is old enough.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RetentionMode {
    /// Delete what is bulky (events, checkpoints, tool calls, approvals, recall snapshots) and keep the run with its request, its answer,
    /// its usage and its cost, so lists, spend figures and budgets stay the same.
    #[default]
    Compact,
    /// Delete the run altogether. Refused for a run that a task, a workflow run or another run still refers to.
    Delete,
}

/// How long finished runs are kept.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct RetentionSettings {
    /// Finished runs older than this many days are compacted or deleted. `None` keeps everything for ever.
    pub days: Option<u32>,
    /// What happens to them.
    pub mode: RetentionMode,
}

/// What retention did, or would do, to the runs that are old enough. Counts of rows, and the room they take.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct RetentionReport {
    /// Runs that were compacted or deleted.
    pub runs: u64,
    /// Of them, compacted (the run stays, without its events, steps, approvals and recall).
    pub compacted: u64,
    /// Of them, deleted altogether.
    pub deleted: u64,
    /// Runs that `Delete` would have removed but something refers to (a task, a workflow run, a report): they were compacted.
    pub kept_because_referenced: u64,
    /// Events removed.
    pub events: u64,
    /// Checkpoints removed.
    pub checkpoints: u64,
    /// Tool call records removed.
    pub tool_calls: u64,
    /// Approvals removed.
    pub approvals: u64,
    /// Recall snapshots removed.
    pub snapshots: u64,
    /// About how many bytes those rows take.
    pub bytes: u64,
}

/// Why a run a person asked to delete was left whole.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum KeepReason {
    /// There is no such run (or it was deleted already).
    Missing,
    /// It is part of what another run asked for: the run at the top is deleted, with everything under it.
    SubRun,
    /// Something in its tree has not finished.
    Active,
    /// A workflow that is still going needs it.
    Workflow,
    /// A task still counts it as its run in progress.
    Task,
    /// A report that is still being written needs it.
    Report,
}

/// A run that was not deleted, and why.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct KeptRun {
    /// The run.
    pub id: crate::ids::ExecutionId,
    /// Why it stays.
    pub why: KeepReason,
}

/// What deleting runs did (ADR-0086).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct EraseReport {
    /// Runs a person asked for that are gone.
    pub deleted: Vec<crate::ids::ExecutionId>,
    /// All the runs that went, the sub-runs included.
    pub records: u64,
    /// What stayed.
    pub kept: Vec<KeptRun>,
    /// Memories removed because the person asked to forget what was remembered from these runs.
    #[serde(default)]
    pub forgotten: u64,
}

/// What deleting a run of a workflow, or a whole workflow, did (ADR-0086). Everything goes or nothing does.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorkflowErase {
    /// Runs of the workflow that are gone, those they started in other workflows included.
    pub runs: u64,
    /// Agent and team runs whose content went with them.
    pub executions: u64,
    /// Why nothing was deleted.
    pub kept: Option<KeepReason>,
}

/// Where traces go.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct TelemetrySettings {
    /// The address of an OpenTelemetry collector (OTLP over HTTP), such as `https://collector.example.com:4318`. `None` sends nothing.
    pub endpoint: Option<String>,
    /// The name of a header the collector needs, such as `authorization`. Its value is a secret and lives in the system keychain, never here.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub header: Option<String>,
}

/// What reading documents does.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct KnowledgeSettings {
    /// Read the text of scanned PDFs on this computer. Needs two small models, which are downloaded when this is turned on.
    pub ocr: bool,
}

/// The most model steps one answer of the assistant may take.
pub const MAX_ASSISTANT_STEPS: u32 = 100;
/// The longest the assistant's model may be named.
const MAX_MODEL: usize = 200;

/// What a person chooses about the assistant. What it may do is not a setting.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct AssistantSettings {
    /// The model it answers with; `None` uses the default model.
    pub model: Option<String>,
    /// The most model steps of one answer.
    pub max_iterations: u32,
    /// The most one answer may cost, in millionths of a dollar. `None` leaves it to [`AssistantSettings::cost_limit`].
    pub max_cost_micros: Option<u64>,
    /// The person chose no limit. Without this, and without a number, the default limit holds.
    pub no_cost_limit: bool,
}

/// What one answer of the assistant may cost until a person says otherwise: US$ 0.50.
pub const DEFAULT_ASSISTANT_COST_MICROS: u64 = 500_000;

impl AssistantSettings {
    /// The limit of one answer. `priced` says whether the model's price is known: the default limit is not put on a model
    /// whose cost cannot be counted, because the run would be refused. A number a person chose always holds.
    pub fn cost_limit(&self, priced: bool) -> Option<u64> {
        self.max_cost_micros.or((!self.no_cost_limit && priced).then_some(DEFAULT_ASSISTANT_COST_MICROS))
    }
}

impl Default for AssistantSettings {
    fn default() -> Self {
        Self { model: None, max_iterations: 30, max_cost_micros: None, no_cost_limit: false }
    }
}

/// What a person chooses about the stages before the build of a new system (ADR-0105).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct DesignSettings {
    /// The most the requirements and screens of one new system may cost, revisions included, in millionths of a dollar.
    pub max_cost_micros: u64,
}

impl Default for DesignSettings {
    fn default() -> Self {
        Self { max_cost_micros: crate::design::DEFAULT_DESIGN_COST_MICROS }
    }
}

/// All of them.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct AppSettings {
    /// Long conversations.
    pub context: ContextSettings,
    /// How long runs are kept.
    pub retention: RetentionSettings,
    /// Where traces go.
    pub telemetry: TelemetrySettings,
    /// Reading documents.
    pub knowledge: KnowledgeSettings,
    /// The assistant.
    pub assistant: AssistantSettings,
    /// The ceiling every envelope is held under (ADR-0103). `None` until a person has set one, or approved a plan that proposed one.
    pub allowance: Option<crate::allowance::Allowance>,
    /// The requirements and screens of a new system.
    pub design: DesignSettings,
}

impl AppSettings {
    /// Refuse values that make no sense, with a sentence that says what to change.
    pub fn validate(&self) -> Result<()> {
        let bad = |text: String| Err(Error::InvalidInput(text));
        if let Some(days) = self.retention.days
            && !(MIN_RETENTION_DAYS..=MAX_RETENTION_DAYS).contains(&days)
        {
            return bad(format!(
                "Keep runs for between {MIN_RETENTION_DAYS} and {MAX_RETENTION_DAYS} days, or leave the number empty to keep them for ever."
            ));
        }
        if let Some(endpoint) = &self.telemetry.endpoint {
            let endpoint = endpoint.as_str();
            if endpoint.len() > MAX_ENDPOINT || endpoint.chars().any(|c| c.is_control() || c.is_whitespace()) {
                return bad("The telemetry address must be one line of at most 2048 characters, with no spaces.".into());
            }
            if !(endpoint.starts_with("https://") || endpoint.starts_with("http://")) {
                return bad(
                    "The telemetry address must start with https:// (or http:// for a collector on this computer)."
                        .into(),
                );
            }
        }
        if let Some(name) = &self.telemetry.header {
            let token = |c: char| c.is_ascii_alphanumeric() || "!#$%&'*+-.^_`|~".contains(c);
            if name.is_empty() || name.len() > 64 || !name.chars().all(token) {
                return bad("A header name has letters, digits and - only, and at most 64 characters.".into());
            }
        }
        if let Some(model) = &self.assistant.model
            && (model.trim().is_empty() || model.len() > MAX_MODEL || model.chars().any(char::is_control))
        {
            return bad(
                "The assistant's model is one name of at most 200 characters, or empty for the default model.".into()
            );
        }
        if !(1..=MAX_ASSISTANT_STEPS).contains(&self.assistant.max_iterations) {
            return bad("Give the assistant between 1 and 100 model steps for an answer.".into());
        }
        if self.assistant.max_cost_micros == Some(0) {
            return bad("A cost limit for the assistant is more than zero, or empty.".into());
        }
        if !(1..=crate::design::MAX_DESIGN_COST_MICROS).contains(&self.design.max_cost_micros) {
            return bad("The limit for requirements and screens is more than zero and at most 50.".into());
        }
        if let Some(allowance) = &self.allowance {
            allowance.validate().map_err(Error::InvalidInput)?;
        }
        Ok(())
    }
}

/// Where the settings are kept.
#[async_trait]
pub trait SettingsStore: Send + Sync {
    /// The tenant's settings; the defaults when none were saved.
    async fn settings(&self, tenant: &TenantId) -> Result<AppSettings>;
    /// Save them. Refused when [`AppSettings::validate`] refuses.
    async fn put_settings(&self, tenant: &TenantId, settings: &AppSettings) -> Result<()>;
}

/// The current settings, readable without waiting, shared by everything that acts on them while the program runs. The program that
/// saves a change puts it here too, so the change takes effect at once and without a restart.
#[derive(Clone, Debug, Default)]
pub struct SettingsCell(Arc<RwLock<AppSettings>>);

impl SettingsCell {
    /// A cell holding `settings`.
    pub fn new(settings: AppSettings) -> Self {
        Self(Arc::new(RwLock::new(settings)))
    }

    /// The settings now.
    pub fn get(&self) -> AppSettings {
        self.0.read().unwrap_or_else(|poisoned| poisoned.into_inner()).clone()
    }

    /// Replace them.
    pub fn set(&self, settings: AppSettings) {
        *self.0.write().unwrap_or_else(|poisoned| poisoned.into_inner()) = settings;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_defaults_keep_everything_and_send_nothing_and_a_missing_field_takes_its_default() {
        let defaults = AppSettings::default();
        assert!(defaults.context.summaries, "the one thing that is on keeps a long conversation inside the window");
        assert_eq!(defaults.retention, RetentionSettings { days: None, mode: RetentionMode::Compact });
        assert_eq!(defaults.telemetry.endpoint, None);
        assert!(!defaults.knowledge.ocr);
        // An older record, written before a setting existed, reads with that setting's default.
        let older: AppSettings = serde_json::from_str(r#"{"retention": {"days": 90}}"#).unwrap();
        assert_eq!(older.retention.days, Some(90));
        assert!(older.context.summaries && older.telemetry.endpoint.is_none());
        assert!(AppSettings::default().validate().is_ok());
    }

    #[test]
    fn retention_days_and_the_telemetry_address_are_checked() {
        let with = |days: Option<u32>, endpoint: Option<&str>| AppSettings {
            retention: RetentionSettings { days, mode: RetentionMode::Compact },
            telemetry: TelemetrySettings { endpoint: endpoint.map(str::to_string), header: None },
            ..AppSettings::default()
        };
        assert!(with(Some(1), None).validate().is_ok());
        assert!(with(Some(3_650), None).validate().is_ok());
        assert!(with(Some(0), None).validate().is_err(), "zero days would delete everything at once");
        assert!(with(Some(3_651), None).validate().is_err());
        for good in ["https://otel.example.com:4318", "http://127.0.0.1:4318", "https://otel.example.com/v1/traces"] {
            assert!(with(None, Some(good)).validate().is_ok(), "{good}");
        }
        for bad in [
            "otel.example.com",
            "ftp://otel.example.com",
            "https://otel .example.com",
            "https://otel.example.com\n",
            "",
            &format!("https://{}", "a".repeat(2_100)),
        ] {
            assert!(with(None, Some(bad)).validate().is_err(), "{bad:?}");
        }
    }

    #[test]
    fn the_name_of_a_collector_header_is_a_token() {
        let with = |name: &str| AppSettings {
            telemetry: TelemetrySettings { endpoint: None, header: Some(name.to_string()) },
            ..AppSettings::default()
        };
        assert!(with("authorization").validate().is_ok());
        assert!(with("x-honeycomb-team").validate().is_ok());
        for bad in ["", "two words", "a:b", "line\nbreak", &"h".repeat(65)] {
            assert!(with(bad).validate().is_err(), "{bad:?}");
        }
    }

    #[test]
    fn a_cell_shows_a_change_to_everyone_who_holds_it() {
        let cell = SettingsCell::default();
        let other = cell.clone();
        assert!(!other.get().knowledge.ocr);
        cell.set(AppSettings { knowledge: KnowledgeSettings { ocr: true }, ..AppSettings::default() });
        assert!(other.get().knowledge.ocr);
    }

    #[test]
    fn settings_saved_before_the_assistant_load_with_its_defaults() {
        let old: AppSettings = serde_json::from_str(r#"{"knowledge":{"ocr":true}}"#).unwrap();
        assert_eq!(old.assistant, AssistantSettings::default());
        assert!(old.validate().is_ok() && old.knowledge.ocr);
    }

    #[test]
    fn an_answer_is_limited_until_a_person_removes_the_limit() {
        let old: AppSettings = serde_json::from_str(r#"{"assistant":{"max_cost_micros":null}}"#).unwrap();
        assert_eq!(old.assistant.cost_limit(true), Some(DEFAULT_ASSISTANT_COST_MICROS));
        // A model with no known price would be refused with a limit, so the default does not put one on it.
        assert_eq!(old.assistant.cost_limit(false), None);
        let unlimited = AssistantSettings { no_cost_limit: true, ..AssistantSettings::default() };
        let text = serde_json::to_string(&unlimited).unwrap();
        assert_eq!(serde_json::from_str::<AssistantSettings>(&text).unwrap().cost_limit(true), None);
        // A number somebody chose holds, priced or not.
        let chosen = AssistantSettings { max_cost_micros: Some(100_000), ..AssistantSettings::default() };
        assert_eq!((chosen.cost_limit(true), chosen.cost_limit(false)), (Some(100_000), Some(100_000)));
    }

    #[test]
    fn the_assistant_s_choices_are_bounded() {
        let with = |model: Option<&str>, steps: u32, cost: Option<u64>| {
            let assistant = AssistantSettings {
                model: model.map(String::from),
                max_iterations: steps,
                max_cost_micros: cost,
                no_cost_limit: false,
            };
            AppSettings { assistant, ..AppSettings::default() }.validate()
        };
        assert!(with(Some("local/small"), 1, Some(1)).is_ok());
        assert!(with(None, MAX_ASSISTANT_STEPS, None).is_ok());
        let long = "m".repeat(201);
        for bad in [Some(""), Some("  "), Some("a\nb"), Some(long.as_str())] {
            assert!(with(bad, 30, None).is_err(), "{bad:?}");
        }
        assert!(with(None, 0, None).is_err() && with(None, MAX_ASSISTANT_STEPS + 1, None).is_err());
        assert!(with(None, 30, Some(0)).is_err());
    }

    #[test]
    fn the_limit_of_the_design_stages_is_one_dollar_until_set_and_is_bounded() {
        let old: AppSettings = serde_json::from_str("{}").unwrap();
        assert_eq!(old.design.max_cost_micros, 1_000_000);
        let with =
            |micros: u64| AppSettings { design: DesignSettings { max_cost_micros: micros }, ..AppSettings::default() };
        assert!(with(1).validate().is_ok() && with(crate::design::MAX_DESIGN_COST_MICROS).validate().is_ok());
        assert!(with(0).validate().is_err() && with(crate::design::MAX_DESIGN_COST_MICROS + 1).validate().is_err());
    }
}
