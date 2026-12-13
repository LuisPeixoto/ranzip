//! A review of what a work built, by someone who did not build it (ADR-0110).
//!
//! The reviewer is an agent of the work that wrote nothing in it. It reads the diff Ranzip prepared (it never receives one from the
//! coordinator) and gives a verdict on one tree. Ranzip keeps who gave it, what was found and the tree it was about; a hand-over needs an
//! approving review of the tree being handed over, and a reviewer who authored any part of the work is refused.

use serde::{Deserialize, Serialize};

use crate::error::{Error, Result};
use crate::time::Timestamp;

/// The most reviews a work keeps.
pub const MAX_REVIEWS: usize = 50;
/// The most findings one review has.
pub const MAX_FINDINGS: usize = 50;
/// The longest text of a finding or of a summary.
pub const MAX_FINDING_TEXT: usize = 2_000;
/// The most of a diff a reviewer is given at once, in bytes. The rest is a list of files it can read in the copy.
pub const MAX_DIFF_BYTES: usize = 256 * 1024;

/// How much a finding matters. `critical` and `high` stand in the way of the hand-over until they are fixed.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum FindingSeverity {
    /// The system is wrong or unsafe.
    Critical,
    /// A requirement is not met, or a flaw a user will hit.
    High,
    /// Worth fixing.
    Medium,
    /// A remark.
    Low,
}

/// One thing the reviewer found.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ReviewFinding {
    /// How much it matters.
    pub severity: FindingSeverity,
    /// The file, when it is about one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub file: Option<String>,
    /// The line, when it is about one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub line: Option<u32>,
    /// What is wrong and why.
    pub text: String,
}

/// A review of one tree.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CodeReview {
    /// The agent that reviewed, as Ranzip knows it from the run, never as the run says.
    pub reviewer: String,
    /// The commit the review is about.
    pub tree: String,
    /// Whether the reviewer approves it.
    pub approved: bool,
    /// What the reviewer says about it, in a few sentences.
    pub summary: String,
    /// What it found.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub findings: Vec<ReviewFinding>,
    /// When.
    pub at: Timestamp,
}

impl CodeReview {
    /// Check the sizes, and that a review that approves holds nothing that stops a hand-over.
    pub fn validate(&self) -> Result<()> {
        let bad = |what: &str| Err(Error::InvalidInput(what.to_string()));
        if self.reviewer.trim().is_empty() || self.reviewer.chars().count() > 100 {
            return bad("A review names the agent that made it.");
        }
        if self.tree.trim().is_empty() {
            return bad("A review is about a commit.");
        }
        if self.summary.trim().is_empty() || self.summary.chars().count() > MAX_FINDING_TEXT {
            return bad("A review has a summary of at most 2000 characters.");
        }
        if self.findings.len() > MAX_FINDINGS {
            return bad("A review has at most 50 findings.");
        }
        for f in &self.findings {
            if f.text.trim().is_empty() || f.text.chars().count() > MAX_FINDING_TEXT {
                return bad("A finding says what is wrong, in at most 2000 characters.");
            }
            if f.file.as_deref().is_some_and(|p| p.chars().count() > 300 || p.chars().any(char::is_control)) {
                return bad("A finding names a file of the copy.");
            }
        }
        if self.approved
            && self.findings.iter().any(|f| matches!(f.severity, FindingSeverity::Critical | FindingSeverity::High))
        {
            return bad("A review that approves cannot hold a critical or high finding: ask for changes.");
        }
        Ok(())
    }
}

/// The agents that wrote something in a work, from the record of its runs: the coordinator under that name, the others by slug.
pub const COORDINATOR: &str = "coordinator";

#[cfg(test)]
mod tests {
    use super::*;

    fn review(approved: bool, findings: Vec<ReviewFinding>) -> CodeReview {
        CodeReview {
            reviewer: "code-reviewer".into(),
            tree: "abc".into(),
            approved,
            summary: "Reads well.".into(),
            findings,
            at: Timestamp(1),
        }
    }

    #[test]
    fn a_review_that_approves_holds_no_critical_or_high_finding_and_the_sizes_are_bounded() {
        let high = ReviewFinding { severity: FindingSeverity::High, file: None, line: None, text: "No check.".into() };
        let low = ReviewFinding {
            severity: FindingSeverity::Low,
            file: Some("src/a.rs".into()),
            line: Some(3),
            text: "Rename.".into(),
        };
        review(true, vec![low.clone()]).validate().unwrap();
        review(false, vec![high.clone(), low]).validate().unwrap();
        assert!(review(true, vec![high]).validate().is_err());
        assert!(CodeReview { summary: " ".into(), ..review(true, vec![]) }.validate().is_err());
        assert!(CodeReview { reviewer: String::new(), ..review(true, vec![]) }.validate().is_err());
        let many = vec![
            ReviewFinding { severity: FindingSeverity::Low, file: None, line: None, text: "x".into() };
            MAX_FINDINGS + 1
        ];
        assert!(review(false, many).validate().is_err());
        let long = ReviewFinding {
            severity: FindingSeverity::Low,
            file: None,
            line: None,
            text: "x".repeat(MAX_FINDING_TEXT + 1),
        };
        assert!(review(false, vec![long]).validate().is_err());
    }
}
