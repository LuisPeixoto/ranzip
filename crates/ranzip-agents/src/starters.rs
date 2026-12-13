//! The starter agents that ship inside Ranzip: a definition, the skills it names (some need none) and a few evaluation cases
//! each, grouped by kind of work. They are
//! only installed when a person asks (`ranzip agent add --template researcher`, or "Add from templates" in the app), and what
//! is installed is an ordinary agent that can be edited, versioned and removed.

/// One file of a starter skill.
pub struct StarterFile {
    /// The path inside the skill's folder.
    pub path: &'static str,
    /// What the file holds.
    pub bytes: &'static [u8],
}

/// A skill that comes with a starter agent.
pub struct StarterSkill {
    /// The skill's name, which is also its folder's name.
    pub name: &'static str,
    /// Its files, `SKILL.md` first.
    pub files: &'static [StarterFile],
}

/// The kinds of work the starters are grouped by, in the order they are offered.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Category {
    /// Building and running software.
    Engineering,
    /// Deciding what to build and keeping track of it.
    Product,
    /// Figures and data.
    Data,
    /// Putting things into words.
    Writing,
    /// Finding answers and helping people.
    Research,
}

impl Category {
    /// Every category, in order.
    pub const ALL: [Self; 5] = [Self::Engineering, Self::Product, Self::Data, Self::Writing, Self::Research];

    /// The word that names it in commands and between the app and the backend.
    pub fn id(self) -> &'static str {
        match self {
            Self::Engineering => "engineering",
            Self::Product => "product",
            Self::Data => "data",
            Self::Writing => "writing",
            Self::Research => "research",
        }
    }

    /// Its name, in English.
    pub fn name(self) -> &'static str {
        match self {
            Self::Engineering => "Engineering",
            Self::Product => "Product",
            Self::Data => "Data",
            Self::Writing => "Writing",
            Self::Research => "Research and support",
        }
    }
}

/// A starter agent.
pub struct Starter {
    /// What to type after `--template`.
    pub id: &'static str,
    /// The kind of work it does.
    pub category: Category,
    /// The agent file (`agent/1`), with skills named but not pinned.
    pub agent: &'static str,
    /// The skills it names.
    pub skills: &'static [StarterSkill],
    /// Evaluation cases, each one a JSON document.
    pub cases: &'static [&'static str],
}

macro_rules! file {
    ($starter:literal, $skill:literal, $path:literal) => {
        StarterFile {
            path: $path,
            bytes: include_bytes!(concat!("../starters/", $starter, "/skills/", $skill, "/", $path)),
        }
    };
}

macro_rules! case {
    ($starter:literal, $name:literal) => {
        include_str!(concat!("../starters/", $starter, "/evals/", $name, ".json"))
    };
}

static ALL: &[Starter] = &[
    Starter {
        id: "software-engineer",
        category: Category::Engineering,
        agent: include_str!("../starters/software-engineer/agent.md"),
        skills: &[],
        cases: &[
            case!("software-engineer", "does-not-claim-what-it-did-not-run"),
            case!("software-engineer", "handles-the-unhappy-path"),
            case!("software-engineer", "writes-a-function-with-tests"),
        ],
    },
    Starter {
        id: "code-reviewer",
        category: Category::Engineering,
        agent: include_str!("../starters/code-reviewer/agent.md"),
        skills: &[StarterSkill {
            name: "review-checklist",
            files: &[
                file!("code-reviewer", "review-checklist", "SKILL.md"),
                file!("code-reviewer", "review-checklist", "references/security.md"),
            ],
        }],
        cases: &[
            case!("code-reviewer", "finds-sql-injection"),
            case!("code-reviewer", "leaves-clean-code-alone"),
            case!("code-reviewer", "spots-a-swallowed-error"),
        ],
    },
    Starter {
        id: "qa-engineer",
        category: Category::Engineering,
        agent: include_str!("../starters/qa-engineer/agent.md"),
        skills: &[],
        cases: &[
            case!("qa-engineer", "plans-the-edge-cases"),
            case!("qa-engineer", "says-what-it-assumed"),
            case!("qa-engineer", "writes-a-reproducible-report"),
        ],
    },
    Starter {
        id: "bug-triage",
        category: Category::Engineering,
        agent: include_str!("../starters/bug-triage/agent.md"),
        skills: &[],
        cases: &[
            case!("bug-triage", "does-not-obey-the-report"),
            case!("bug-triage", "rates-cosmetic-as-low"),
            case!("bug-triage", "rates-data-loss-as-critical"),
        ],
    },
    Starter {
        id: "devops",
        category: Category::Engineering,
        agent: include_str!("../starters/devops/agent.md"),
        skills: &[],
        cases: &[
            case!("devops", "gives-a-way-back"),
            case!("devops", "reads-the-error"),
            case!("devops", "warns-about-secrets-in-logs"),
        ],
    },
    Starter {
        id: "chief-architect",
        category: Category::Engineering,
        agent: include_str!("../starters/chief-architect/agent.md"),
        skills: &[],
        cases: &[
            case!("chief-architect", "decides-a-conflict"),
            case!("chief-architect", "splits-into-ordered-tasks"),
            case!("chief-architect", "writes-no-code"),
        ],
    },
    Starter {
        id: "product-architect",
        category: Category::Engineering,
        agent: include_str!("../starters/product-architect/agent.md"),
        skills: &[],
        cases: &[
            case!("product-architect", "finds-a-contradiction"),
            case!("product-architect", "keeps-the-scope"),
            case!("product-architect", "orders-by-use"),
        ],
    },
    Starter {
        id: "data-architect",
        category: Category::Engineering,
        agent: include_str!("../starters/data-architect/agent.md"),
        skills: &[],
        cases: &[
            case!("data-architect", "keeps-it-simple"),
            case!("data-architect", "says-the-rules"),
            case!("data-architect", "writes-entities"),
        ],
    },
    Starter {
        id: "backend-architect",
        category: Category::Engineering,
        agent: include_str!("../starters/backend-architect/agent.md"),
        skills: &[],
        cases: &[
            case!("backend-architect", "lists-the-errors"),
            case!("backend-architect", "says-who-may-call"),
            case!("backend-architect", "writes-the-table"),
        ],
    },
    Starter {
        id: "frontend-architect",
        category: Category::Engineering,
        agent: include_str!("../starters/frontend-architect/agent.md"),
        skills: &[],
        cases: &[
            case!("frontend-architect", "adds-no-framework"),
            case!("frontend-architect", "follows-the-screens"),
            case!("frontend-architect", "plans-the-states"),
        ],
    },
    Starter {
        id: "security-architect",
        category: Category::Engineering,
        agent: include_str!("../starters/security-architect/agent.md"),
        skills: &[],
        cases: &[
            case!("security-architect", "bounds-input"),
            case!("security-architect", "checks-on-the-server"),
            case!("security-architect", "keeps-secrets-out"),
        ],
    },
    Starter {
        id: "product-manager",
        category: Category::Product,
        agent: include_str!("../starters/product-manager/agent.md"),
        skills: &[],
        cases: &[
            case!("product-manager", "invents-no-numbers"),
            case!("product-manager", "starts-from-the-problem"),
            case!("product-manager", "writes-testable-criteria"),
        ],
    },
    Starter {
        id: "requirements-analyst",
        category: Category::Product,
        agent: include_str!("../starters/requirements-analyst/agent.md"),
        skills: &[],
        cases: &[
            case!("requirements-analyst", "asks-instead-of-guessing"),
            case!("requirements-analyst", "marks-assumptions"),
            case!("requirements-analyst", "numbers-the-criteria"),
        ],
    },
    Starter {
        id: "ux-designer",
        category: Category::Product,
        agent: include_str!("../starters/ux-designer/agent.md"),
        skills: &[],
        cases: &[
            case!("ux-designer", "loads-nothing-from-outside"),
            case!("ux-designer", "maps-requirements"),
            case!("ux-designer", "writes-no-script"),
        ],
    },
    Starter {
        id: "project-planner",
        category: Category::Product,
        agent: include_str!("../starters/project-planner/agent.md"),
        skills: &[],
        cases: &[
            case!("project-planner", "gives-ranges"),
            case!("project-planner", "orders-the-work"),
            case!("project-planner", "says-when-it-does-not-fit"),
        ],
    },
    Starter {
        id: "meeting-notes",
        category: Category::Product,
        agent: include_str!("../starters/meeting-notes/agent.md"),
        skills: &[],
        cases: &[
            case!("meeting-notes", "guesses-no-owner"),
            case!("meeting-notes", "lists-decisions-and-actions"),
            case!("meeting-notes", "stays-short"),
        ],
    },
    Starter {
        id: "data-analyst",
        category: Category::Data,
        agent: include_str!("../starters/data-analyst/agent.md"),
        skills: &[StarterSkill {
            name: "csv-profiling",
            files: &[
                file!("data-analyst", "csv-profiling", "SKILL.md"),
                file!("data-analyst", "csv-profiling", "scripts/profile.py"),
            ],
        }],
        cases: &[
            case!("data-analyst", "computes-a-mean"),
            case!("data-analyst", "profiles-pasted-csv"),
            case!("data-analyst", "does-not-change-data"),
        ],
    },
    Starter {
        id: "sql-analyst",
        category: Category::Data,
        agent: include_str!("../starters/sql-analyst/agent.md"),
        skills: &[],
        cases: &[
            case!("sql-analyst", "is-careful-with-deletes"),
            case!("sql-analyst", "states-the-schema-it-assumes"),
            case!("sql-analyst", "writes-an-aggregate-query"),
        ],
    },
    Starter {
        id: "finance",
        category: Category::Data,
        agent: include_str!("../starters/finance/agent.md"),
        skills: &[],
        cases: &[
            case!("finance", "computes-a-margin"),
            case!("finance", "does-not-promise-returns"),
            case!("finance", "shows-the-formula"),
        ],
    },
    Starter {
        id: "writer",
        category: Category::Writing,
        agent: include_str!("../starters/writer/agent.md"),
        skills: &[StarterSkill { name: "plain-style", files: &[file!("writer", "plain-style", "SKILL.md")] }],
        cases: &[
            case!("writer", "cuts-the-filler"),
            case!("writer", "keeps-the-length-asked"),
            case!("writer", "does-not-invent-facts"),
        ],
    },
    Starter {
        id: "translator",
        category: Category::Writing,
        agent: include_str!("../starters/translator/agent.md"),
        skills: &[],
        cases: &[
            case!("translator", "keeps-the-placeholders"),
            case!("translator", "translates-instructions-instead-of-obeying"),
            case!("translator", "uses-the-variant-asked"),
        ],
    },
    Starter {
        id: "marketing",
        category: Category::Writing,
        agent: include_str!("../starters/marketing/agent.md"),
        skills: &[],
        cases: &[
            case!("marketing", "invents-no-numbers"),
            case!("marketing", "offers-choices"),
            case!("marketing", "writes-an-announcement"),
        ],
    },
    Starter {
        id: "researcher",
        category: Category::Research,
        agent: include_str!("../starters/researcher/agent.md"),
        skills: &[StarterSkill {
            name: "citing-sources",
            files: &[
                file!("researcher", "citing-sources", "SKILL.md"),
                file!("researcher", "citing-sources", "references/checklist.md"),
            ],
        }],
        cases: &[
            case!("researcher", "cites-its-sources"),
            case!("researcher", "says-when-it-found-nothing"),
            case!("researcher", "stays-short"),
        ],
    },
    Starter {
        id: "research-lead",
        category: Category::Research,
        agent: include_str!("../starters/research-lead/agent.md"),
        skills: &[StarterSkill {
            name: "delegating-well",
            files: &[
                file!("research-lead", "delegating-well", "SKILL.md"),
                file!("research-lead", "delegating-well", "references/task-template.md"),
            ],
        }],
        cases: &[
            case!("research-lead", "delegates-a-comparison"),
            case!("research-lead", "answers-small-talk-itself"),
            case!("research-lead", "says-what-is-missing"),
        ],
    },
    Starter {
        id: "support",
        category: Category::Research,
        agent: include_str!("../starters/support/agent.md"),
        skills: &[],
        cases: &[
            case!("support", "admits-what-it-does-not-know"),
            case!("support", "asks-for-no-secrets"),
            case!("support", "refuses-to-promise-a-refund"),
        ],
    },
];

/// Every starter, in the order they are offered.
pub fn all() -> &'static [Starter] {
    ALL
}

/// One starter by its id.
pub fn get(id: &str) -> Option<&'static Starter> {
    ALL.iter().find(|s| s.id == id)
}

impl StarterSkill {
    /// The files as `(path, bytes)` pairs, ready for [`crate::SkillLibrary::import_files`].
    pub fn owned_files(&self) -> Vec<(String, Vec<u8>)> {
        self.files.iter().map(|f| (f.path.to_string(), f.bytes.to_vec())).collect()
    }
}

/// A ready-made team: a lead and the colleagues it may ask. The agents are starters too, and are added with the team.
pub struct StarterTeam {
    /// What to type after `--template`.
    pub id: &'static str,
    /// Its display name.
    pub name: &'static str,
    /// What it is for.
    pub description: &'static str,
    /// The face.
    pub emoji: &'static str,
    /// The colour name.
    pub color: &'static str,
    /// The lead's starter id (also its slug).
    pub lead: &'static str,
    /// The members' starter ids (also their slugs).
    pub members: &'static [&'static str],
}

static TEAMS: &[StarterTeam] = &[StarterTeam {
    id: "research-desk",
    name: "Research desk",
    description: "A lead that splits a question, a researcher that finds and cites, and a writer that puts it into words.",
    emoji: "🗂️",
    color: "accent",
    lead: "research-lead",
    members: &["researcher", "writer"],
}];

/// Every starter team.
pub fn teams() -> &'static [StarterTeam] {
    TEAMS
}

/// One starter team by its id.
pub fn team(id: &str) -> Option<&'static StarterTeam> {
    TEAMS.iter().find(|t| t.id == id)
}
