//! Requirements and screens before code (ADR-0105).
//!
//! A request for a new system goes through stages before any code is written: the team writes the requirements, draws the screens
//! (when the system has an interface), and the person reviews both, with the plan and the cost, and presses Start. Until then the work
//! runs on an envelope Ranzip writes, not the model: it reads the copy, writes only under `docs/`, runs no command and has a money limit
//! of its own. The envelope the build will use waits in the record as a proposal, and the person's Start is bound to the hash of what
//! they reviewed.
//!
//! Everything here is plain data and pure rules. Reading the files of the copy and checking them lives in `ranzip-work`.

use serde::{Deserialize, Serialize};
use serde_json::json;

use crate::approval::canonical_hash;
use crate::envelope::{Envelope, MIN_DISK_MB, PermissionMode};
use crate::ids::WorkId;
use crate::time::Timestamp;

/// The ready-made agents of the design stages, in the order they work.
pub const DESIGN_AGENTS: [&str; 2] = ["requirements-analyst", "ux-designer"];
/// The money the design stages may spend when the person set nothing: one unit (US$ 1.00).
pub const DEFAULT_DESIGN_COST_MICROS: u64 = 1_000_000;
/// The most the person may set for the design stages: fifty units.
pub const MAX_DESIGN_COST_MICROS: u64 = 50_000_000;
/// The rounds the design stages may use, revisions included.
pub const DESIGN_ROUNDS: u32 = 14;
/// The time the design stages may use, in minutes.
pub const DESIGN_MINUTES: u32 = 180;
/// The only folder the design stages write to.
pub const DOCS: &str = "docs/";
/// The access of the design stages: read the whole copy, write only under `docs/`.
pub const DESIGN_ACCESS: [&str; 2] = ["read:*", "write:docs/*"];
/// The most items of one section of a brief.
pub const MAX_BRIEF_ITEMS: usize = 30;
/// The longest item of a brief, in characters.
pub const MAX_BRIEF_ITEM: usize = 500;
/// The longest summary of a brief, in characters.
pub const MAX_BRIEF_SUMMARY: usize = 4000;
/// The most files a review covers.
pub const MAX_REVIEWED_FILES: usize = 200;
/// The most requests for a change a work keeps.
pub const MAX_REVISIONS: usize = 100;
/// The longest request for a change, in characters.
pub const MAX_REVISION: usize = 4000;
/// The criterion every build that came from requirements carries.
pub const MEETS_THE_REQUIREMENTS: &str = "Every acceptance criterion of docs/requirements.md is met, and the screens follow docs/screens/ where there are any.";

/// What the interview found: the summary the person confirmed. Every section is required: the interview is not over until each is
/// clear.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DesignBrief {
    /// What the system is for, in plain words.
    pub summary: String,
    /// Who uses it.
    pub users: Vec<String>,
    /// The roles, and what each may do.
    pub roles: Vec<String>,
    /// What it keeps.
    pub data: Vec<String>,
    /// What must always or never happen.
    pub rules: Vec<String>,
    /// What will not be built now.
    pub out_of_scope: Vec<String>,
    /// Whether people use it through screens. A system with no interface skips the screens.
    pub interface: bool,
}

impl DesignBrief {
    /// Every reason this summary is not finished, as sentences for the model that wrote it. Empty when it is.
    pub fn problems(&self) -> Vec<String> {
        let mut problems = Vec::new();
        let summary = self.summary.trim();
        if summary.is_empty() {
            problems.push("design_work needs a summary of what the system is for.".to_string());
        } else if summary.chars().count() > MAX_BRIEF_SUMMARY {
            problems.push(format!("The summary is longer than {MAX_BRIEF_SUMMARY} characters."));
        }
        if self.summary.chars().any(|c| c.is_control() && !matches!(c, '\n' | '\t')) {
            problems.push("The summary has a control character.".to_string());
        }
        for (name, items) in self.sections() {
            if items.iter().all(|i| i.trim().is_empty()) {
                problems.push(format!(
                    "The interview has not made the {name} clear: ask the person, then fill `{}`.",
                    name.replace(' ', "_")
                ));
            }
            if items.len() > MAX_BRIEF_ITEMS {
                problems.push(format!("The {name} have more than {MAX_BRIEF_ITEMS} items."));
            }
            if items.iter().any(|i| i.chars().count() > MAX_BRIEF_ITEM) {
                problems.push(format!("An item of the {name} is longer than {MAX_BRIEF_ITEM} characters."));
            }
            if items.iter().any(|i| i.chars().any(|c| c.is_control())) {
                problems.push(format!("An item of the {name} has a control character."));
            }
        }
        problems
    }

    /// The sections, with their names.
    pub fn sections(&self) -> [(&'static str, &Vec<String>); 5] {
        [
            ("users", &self.users),
            ("roles", &self.roles),
            ("data", &self.data),
            ("rules", &self.rules),
            ("out of scope", &self.out_of_scope),
        ]
    }

    /// The same, with blank items dropped, spaces trimmed and secrets redacted: what the record keeps.
    pub fn cleaned(&self) -> Self {
        let clean = |items: &[String]| -> Vec<String> {
            items.iter().map(|i| crate::redact::redact_text(i.trim())).filter(|i| !i.is_empty()).collect()
        };
        Self {
            summary: crate::redact::redact_text(self.summary.trim()),
            users: clean(&self.users),
            roles: clean(&self.roles),
            data: clean(&self.data),
            rules: clean(&self.rules),
            out_of_scope: clean(&self.out_of_scope),
            interface: self.interface,
        }
    }
}

/// Where a piece of work stands on the way from a request to the code (ADR-0105).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WorkStage {
    /// The team writes `docs/requirements.md`.
    Requirements,
    /// The team draws the screens in `docs/screens/`.
    Screens,
    /// The architects close the API and the data model and break the build into tasks, in `docs/architecture/` (ADR-0111).
    Architecture,
    /// The person reviews the requirements, the screens, the plan and the cost, and presses Start or asks for a change.
    AwaitingApproval,
    /// The build: what every work made from `start_work` is from the start, and what a work written before stages reads as.
    #[default]
    Building,
}

impl WorkStage {
    /// The word for it.
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Requirements => "requirements",
            Self::Screens => "screens",
            Self::Architecture => "architecture",
            Self::AwaitingApproval => "awaiting_approval",
            Self::Building => "building",
        }
    }

    /// Read a word.
    pub fn parse(text: &str) -> Option<Self> {
        Some(match text {
            "requirements" => Self::Requirements,
            "screens" => Self::Screens,
            "architecture" => Self::Architecture,
            "awaiting_approval" => Self::AwaitingApproval,
            "building" => Self::Building,
            _ => return None,
        })
    }

    /// Whether the person has not approved the build yet: the team only writes under `docs/` and runs no command.
    pub fn is_design(&self) -> bool {
        *self != Self::Building
    }

    /// Whether it is the build (for serde: the default is left out of the record).
    pub fn is_building(&self) -> bool {
        *self == Self::Building
    }
}

/// The envelope the build will use, proposed with the summary and not in force until the person presses Start.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct BuildProposal {
    /// The envelope, normalized.
    pub envelope: Envelope,
    /// Its hash, part of what the person reviews.
    pub envelope_hash: String,
    /// How the agents of the build are arranged, when the plan said: checked against the build's agents and put in force at Start,
    /// since the design rounds run with other agents.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub structure: Option<crate::allocation::Structure>,
}

impl BuildProposal {
    /// A proposal of `envelope`, validated and normalized.
    pub fn new(envelope: &Envelope) -> Result<Self, String> {
        envelope.validate()?;
        let envelope = envelope.normalized();
        Ok(Self { envelope_hash: envelope.hash(), envelope, structure: None })
    }

    /// The same proposal with the arrangement of the build's agents, which may name only agents of its envelope.
    pub fn with_structure(mut self, structure: Option<crate::allocation::Structure>) -> Result<Self, String> {
        if let Some(structure) = &structure {
            let allowed: std::collections::BTreeSet<crate::agent::AgentSlug> =
                self.envelope.agents.iter().filter_map(|a| crate::agent::AgentSlug::new(a).ok()).collect();
            structure.validate(Some(&allowed)).map_err(|e| e.to_string())?;
        }
        self.structure = structure;
        Ok(self)
    }

    /// Whether the envelope still hashes to what was proposed.
    pub fn is_intact(&self) -> bool {
        self.envelope.hash() == self.envelope_hash
    }
}

/// One file the person reviews, by its path in the copy and the hash of its bytes.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct ReviewedFile {
    /// The path, from the top of the copy, with `/`.
    pub path: String,
    /// The SHA-256 of its bytes, in hex.
    pub sha256: String,
    /// How long it is.
    pub bytes: u64,
}

/// What the person reviews: the files, the proposal of the build and the criteria, under one hash.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Review {
    /// The hash a Start must name.
    pub hash: String,
    /// When it was made.
    pub at: Timestamp,
    /// The files, sorted by path.
    pub files: Vec<ReviewedFile>,
}

/// A change the person asked for while reviewing.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Revision {
    /// When.
    pub at: Timestamp,
    /// Who asked.
    pub by: String,
    /// What they asked for, in their words.
    pub request: String,
    /// It changes the plan only (who does what, in what order), so the requirements and screens stay as they are.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub plan_only: bool,
}

/// The hash of a review: the work, every reviewed file by path and content, the envelope of the build, the criteria and the plan of
/// the tasks. Any change to any of them is a different hash, so a Start that names an older one is refused.
pub fn review_hash(
    work: &WorkId,
    files: &[ReviewedFile],
    build: &BuildProposal,
    criteria: &[String],
    plan: Option<&str>,
) -> String {
    let mut files = files.to_vec();
    files.sort();
    let files: Vec<_> = files.iter().map(|f| json!({"path": f.path, "sha256": f.sha256, "bytes": f.bytes})).collect();
    let mut review = json!({
        "review": work,
        "files": files,
        "build": build.envelope_hash,
        "criteria": criteria,
    });
    // Left out when there is no plan, so a review made before there were plans keeps its hash.
    if let (Some(plan), Some(object)) = (plan, review.as_object_mut()) {
        object.insert("plan".into(), json!(plan));
    }
    canonical_hash(&review)
}

/// The agents of the design stages of a work: the two that write the documents, then its architects.
pub fn design_agents(architects: &[String]) -> Vec<String> {
    DESIGN_AGENTS.iter().map(|a| a.to_string()).chain(architects.iter().cloned()).collect()
}

/// The envelope of the design stages: Ranzip writes it, not the model. It reads the whole copy, writes only under `docs/`, runs no
/// command, reaches no host, queues nothing, installs nothing, and spends at most `max_cost_micros`.
pub fn design_envelope(max_cost_micros: u64, disk_mb: u32, architects: &[String]) -> Envelope {
    let agents = design_agents(architects);
    Envelope {
        max_cost_micros: max_cost_micros.clamp(1, MAX_DESIGN_COST_MICROS),
        max_active_minutes: DESIGN_MINUTES,
        max_rounds: DESIGN_ROUNDS,
        max_agents: u32::try_from(agents.len()).unwrap_or(u32::MAX),
        agents,
        access: DESIGN_ACCESS.iter().map(|a| a.to_string()).collect(),
        commands: Vec::new(),
        hosts: Vec::new(),
        disk_mb: disk_mb.max(MIN_DISK_MB),
        permissions: PermissionMode::Contained,
        crew: Default::default(),
        outbox: Vec::new(),
    }
}

/// Whether an access entry may stay in force before the build: reading, and writing under `docs/` only. Everything else (commands,
/// git writes, installs, the network, other agents' tools) waits for the person's Start.
pub fn allowed_before_building(entry: &str) -> bool {
    if entry.starts_with("read:") || entry.starts_with("agent:") {
        return true;
    }
    match entry.strip_prefix("write:") {
        Some(pattern) => pattern.starts_with(DOCS) && !pattern.contains(".."),
        None => false,
    }
}

/// Whether a path goes up with `..` anywhere. Read on the text as well as on its parts: on Windows a verbatim path (`\\?\C:\…`)
/// does not split on `/`, so `a/../b` is a single part there, and its parts alone would miss it.
pub fn climbs(path: &std::path::Path) -> bool {
    path.to_string_lossy().split(['/', '\\']).any(|part| part == "..")
        || path.components().any(|c| matches!(c, std::path::Component::ParentDir))
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_path_that_goes_up_is_seen_on_either_separator_and_in_a_verbatim_path() {
        use std::path::Path;
        assert!(climbs(Path::new("/a/../b")));
        assert!(climbs(Path::new(r"\\?\C:\Temp\a/../b")));
        assert!(climbs(Path::new(r"C:\a\..\b")));
        assert!(!climbs(Path::new("/a/..b/c..")));
        assert!(!climbs(Path::new("/a/b")));
    }

    use super::*;

    fn brief() -> DesignBrief {
        DesignBrief {
            summary: "Book meeting rooms.".into(),
            users: vec!["Staff".into()],
            roles: vec!["Admin manages rooms".into()],
            data: vec!["Rooms, bookings".into()],
            rules: vec!["No double booking".into()],
            out_of_scope: vec!["Payments".into()],
            interface: true,
        }
    }

    #[test]
    fn a_summary_with_every_section_is_finished_and_one_without_any_says_which() {
        assert!(brief().problems().is_empty());
        let mut b = brief();
        b.rules = vec![" ".into()];
        b.out_of_scope.clear();
        let problems = b.problems();
        assert_eq!(problems.len(), 2, "{problems:?}");
        assert!(problems[0].contains("rules") && problems[1].contains("out_of_scope"), "{problems:?}");
        assert!(!DesignBrief::default().problems().is_empty());
    }

    #[test]
    fn a_summary_too_long_or_with_control_characters_is_refused() {
        let mut b = brief();
        b.users = vec!["x".repeat(MAX_BRIEF_ITEM + 1)];
        b.data = vec!["a\u{7}".into()];
        b.roles = vec!["r".into(); MAX_BRIEF_ITEMS + 1];
        assert_eq!(b.problems().len(), 3, "{:?}", b.problems());
    }

    #[test]
    fn the_stage_reads_and_writes_its_word_and_a_missing_one_is_building() {
        for stage in [
            WorkStage::Requirements,
            WorkStage::Screens,
            WorkStage::Architecture,
            WorkStage::AwaitingApproval,
            WorkStage::Building,
        ] {
            assert_eq!(WorkStage::parse(stage.as_str()), Some(stage));
            assert_eq!(serde_json::to_value(stage).unwrap(), stage.as_str());
        }
        assert_eq!(WorkStage::default(), WorkStage::Building);
        assert!(WorkStage::parse("deploy").is_none());
        assert!(!WorkStage::Building.is_design() && WorkStage::Screens.is_design());
    }

    #[test]
    fn the_design_envelope_reads_writes_docs_only_and_runs_nothing() {
        let e = design_envelope(DEFAULT_DESIGN_COST_MICROS, 10, &[]);
        e.validate().unwrap();
        assert!(e.commands.is_empty() && e.hosts.is_empty() && e.outbox.is_empty());
        assert_eq!(e.permissions, PermissionMode::Contained);
        assert!(e.access.iter().all(|a| allowed_before_building(a)), "{:?}", e.access);
        assert_eq!(e.disk_mb, MIN_DISK_MB);
        assert_eq!(design_envelope(u64::MAX, 100, &[]).max_cost_micros, MAX_DESIGN_COST_MICROS);
        assert_eq!(design_envelope(0, 100, &[]).max_cost_micros, 1);
    }

    #[test]
    fn the_design_envelope_takes_the_two_writers_and_the_architects_of_the_work() {
        let e = design_envelope(5, 100, &["chief-architect".to_string(), "data-architect".to_string()]);
        e.validate().unwrap();
        assert_eq!(e.agents, ["requirements-analyst", "ux-designer", "chief-architect", "data-architect"]);
        assert_eq!(e.max_agents, 4);
    }

    #[test]
    fn only_reads_and_writes_under_docs_are_allowed_before_the_build() {
        for ok in ["read:*", "read:src/*", "write:docs/*", "write:docs/screens/*", "agent:ux-designer"] {
            assert!(allowed_before_building(ok), "{ok}");
        }
        for no in [
            "write:*",
            "write:src/*",
            "write:docs",
            "write:docs/../src/*",
            "exec:workspace",
            "exec:install:npm",
            "git:feat/*:write",
            "http:example.com",
            "project:ENG",
        ] {
            assert!(!allowed_before_building(no), "{no}");
        }
    }

    #[test]
    fn the_review_hash_changes_with_any_file_the_build_or_the_criteria_and_not_with_order() {
        let work = WorkId::new();
        let build = BuildProposal::new(&design_envelope(5, 100, &[])).unwrap();
        let a = ReviewedFile { path: "docs/requirements.md".into(), sha256: "aa".into(), bytes: 2 };
        let b = ReviewedFile { path: "docs/plan.md".into(), sha256: "bb".into(), bytes: 2 };
        let criteria = vec!["works".to_string()];
        let base = review_hash(&work, &[a.clone(), b.clone()], &build, &criteria, None);
        assert_eq!(base, review_hash(&work, &[b.clone(), a.clone()], &build, &criteria, None));
        let changed = ReviewedFile { sha256: "ab".into(), ..a.clone() };
        assert_ne!(base, review_hash(&work, &[changed, b.clone()], &build, &criteria, None));
        assert_ne!(base, review_hash(&work, std::slice::from_ref(&a), &build, &criteria, None));
        let other = BuildProposal::new(&design_envelope(6, 100, &[])).unwrap();
        assert_ne!(base, review_hash(&work, &[a.clone(), b.clone()], &other, &criteria, None));
        assert_ne!(base, review_hash(&work, &[a.clone(), b.clone()], &build, &[], None));
        assert_ne!(base, review_hash(&work, &[a.clone(), b.clone()], &build, &criteria, Some("plan")));
        assert_ne!(base, review_hash(&WorkId::new(), &[a, b], &build, &criteria, None));
    }

    #[test]
    fn a_proposal_whose_envelope_was_edited_is_not_intact() {
        let mut p = BuildProposal::new(&design_envelope(5, 100, &[])).unwrap();
        assert!(p.is_intact());
        p.envelope.max_cost_micros = 9;
        assert!(!p.is_intact());
        assert!(BuildProposal::new(&Envelope::default()).is_err());
    }
}
