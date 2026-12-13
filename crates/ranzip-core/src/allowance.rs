//! The ceiling a person sets once (ADR-0103).
//!
//! An envelope is what a person approves for one piece of work. The *allowance* is how far any envelope may go, whatever a plan asks
//! for: the assistant sets the permissions of each agent when it builds a crew, and a plan, an extension or a hand-made envelope
//! that goes past the allowance is refused when it is checked, before anyone is asked. What fits inside it asks nobody else.
//!
//! It is one record in the settings (`AppSettings::allowance`). When none is saved the first plan that starts a piece of work
//! carries a proposed one, shown on its card, and approving that plan saves it; the person changes it in Settings or with
//! `ranzip allowance`.

use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};

use crate::envelope::{
    Envelope, MAX_ACTIVE_MINUTES, MAX_AGENTS, MAX_COST_MICROS, MAX_DISK_MB, MAX_ROUNDS, MIN_DISK_MB,
};

/// The families of access an allowance may name, the same ones an envelope can hold.
pub const ACCESS_FAMILIES: &[&str] = crate::envelope::FAMILIES;

/// The kinds of thing that leave the computer, which an allowance may let the outbox hold (ADR-0103). Each is the start of an outbox
/// entry of an envelope: `chat:slack:#releases:write` is of kind `slack`.
pub const OUTBOX_KINDS: &[&str] = &["git-push", "github", "gitlab", "jira", "slack", "discord", "mcp", "http", "db"];

/// The most entries of any list of an allowance.
const MAX_ENTRIES: usize = 64;

/// How far an envelope may go.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Allowance {
    /// The most money one piece of work may cost, in millionths of the currency unit.
    pub max_cost_micros: u64,
    /// The most time its agents may spend working, in minutes.
    pub max_active_minutes: u32,
    /// The most rounds.
    pub max_rounds: u32,
    /// The most agents working at once.
    pub max_agents: u32,
    /// The most disk, in megabytes.
    pub disk_mb: u32,
    /// The families of access an envelope may name (`read`, `write`, `git`, `exec`, …).
    pub access: Vec<String>,
    /// The hosts the work may read pages from.
    pub hosts: Vec<String>,
    /// The kinds of action that may wait in the outbox for the person (`git-push`, `slack`, …).
    pub outbox: Vec<String>,
    /// Whether the dependencies of the project may be fetched, once, before the agents start (`exec.fetch`, and `exec:install:*`).
    pub fetch_dependencies: bool,
}

/// One way an envelope goes past an allowance.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Excess {
    /// Which limit, as a short word: `cost`, `time`, `rounds`, `agents`, `disk`, `access`, `hosts`, `outbox`, `fetch`.
    pub limit: String,
    /// What to change, as a sentence for the person.
    pub message: String,
}

impl Default for Allowance {
    /// What is allowed before a person says otherwise: modest money and time, the tools of the copy, no host and nothing that leaves
    /// the computer.
    fn default() -> Self {
        Self {
            max_cost_micros: 10_000_000,
            max_active_minutes: 8 * 60,
            max_rounds: 20,
            max_agents: 8,
            disk_mb: 4_096,
            access: ["read", "write", "git", "agent", "code", "exec", "project", "task", "review"]
                .map(String::from)
                .to_vec(),
            hosts: Vec::new(),
            outbox: Vec::new(),
            fetch_dependencies: false,
        }
    }
}

fn family(entry: &str) -> &str {
    entry.split(':').next().unwrap_or_default()
}

impl Allowance {
    /// Whether this allowance makes sense, and if not, the first reason as a sentence.
    pub fn validate(&self) -> Result<(), String> {
        if self.max_cost_micros == 0 || self.max_cost_micros > MAX_COST_MICROS {
            return Err(
                "The most a piece of work may cost is more than zero and at most a thousand units of money.".into()
            );
        }
        if self.max_active_minutes == 0 || self.max_active_minutes > MAX_ACTIVE_MINUTES {
            return Err("The most time a piece of work may take is more than zero and at most a week.".into());
        }
        if self.max_rounds == 0 || self.max_rounds > MAX_ROUNDS {
            return Err(format!("The most rounds is between 1 and {MAX_ROUNDS}."));
        }
        if self.max_agents == 0 || self.max_agents as usize > MAX_AGENTS {
            return Err(format!("The most agents at once is between 1 and {MAX_AGENTS}."));
        }
        if !(MIN_DISK_MB..=MAX_DISK_MB).contains(&self.disk_mb) {
            return Err(format!("The most disk is between {MIN_DISK_MB} and {MAX_DISK_MB} megabytes."));
        }
        for (list, what) in [(&self.access, "access"), (&self.hosts, "hosts"), (&self.outbox, "outbox")] {
            if list.len() > MAX_ENTRIES {
                return Err(format!("The list of {what} has more than {MAX_ENTRIES} entries."));
            }
        }
        if let Some(bad) = self.access.iter().find(|f| !ACCESS_FAMILIES.contains(&f.as_str())) {
            return Err(format!("“{bad}” is not a family of access: {}.", ACCESS_FAMILIES.join(", ")));
        }
        if let Some(bad) = self.outbox.iter().find(|k| !OUTBOX_KINDS.contains(&k.as_str())) {
            return Err(format!("“{bad}” is not a kind of outgoing action: {}.", OUTBOX_KINDS.join(", ")));
        }
        for host in &self.hosts {
            if host.is_empty() || host.len() > 253 || host.contains(['*', '/', ':', ' ']) || !host.contains('.') {
                return Err(format!("“{host}” is not a host: name the site in full, such as docs.rs."));
            }
        }
        Ok(())
    }

    /// What `envelope` adds past this allowance compared with `before`, an envelope that may itself be over it (the person lowered the
    /// ceiling after the work was approved). A number is an addition only when it grew; a list only when it names an entry that was not
    /// there and is not allowed. Comparing the sentences instead would refuse bringing a number down, and let an entry through whose
    /// family was already over.
    pub fn admits_added(&self, envelope: &Envelope, before: &Envelope) -> Vec<Excess> {
        let old = self.admits(before);
        self.admits(envelope)
            .into_iter()
            .filter(|e| match e.limit.as_str() {
                "cost" => envelope.max_cost_micros > before.max_cost_micros,
                "time" => envelope.max_active_minutes > before.max_active_minutes,
                "rounds" => envelope.max_rounds > before.max_rounds,
                "agents" => envelope.max_agents > before.max_agents,
                "disk" => envelope.disk_mb > before.disk_mb,
                "access" => envelope
                    .access
                    .iter()
                    .any(|x| !before.access.contains(x) && !self.access.iter().any(|f| f == family(x))),
                "hosts" => envelope.hosts.iter().any(|h| {
                    !before.hosts.iter().any(|b| b.eq_ignore_ascii_case(h))
                        && !self.hosts.iter().any(|a| a.eq_ignore_ascii_case(h))
                }),
                "outbox" => envelope.outbox.iter().any(|x| {
                    !before.outbox.contains(x)
                        && crate::envelope::outbox_kind(x).is_none_or(|k| !self.outbox.iter().any(|o| o == k))
                }),
                _ => !old.contains(e),
            })
            .collect()
    }

    /// Everything in `envelope` that goes past this allowance. Empty means it fits, and nobody needs to be asked about it again.
    pub fn admits(&self, envelope: &Envelope) -> Vec<Excess> {
        let mut over = Vec::new();
        let mut push = |limit: &str, message: String| over.push(Excess { limit: limit.into(), message });
        if envelope.max_cost_micros > self.max_cost_micros {
            push(
                "cost",
                format!(
                    "The work may cost up to {} units of money, and your ceiling is {}.",
                    units(envelope.max_cost_micros),
                    units(self.max_cost_micros)
                ),
            );
        }
        if envelope.max_active_minutes > self.max_active_minutes {
            push(
                "time",
                format!(
                    "The work may take {} minutes, and your ceiling is {}.",
                    envelope.max_active_minutes, self.max_active_minutes
                ),
            );
        }
        if envelope.max_rounds > self.max_rounds {
            push(
                "rounds",
                format!("The work may take {} rounds, and your ceiling is {}.", envelope.max_rounds, self.max_rounds),
            );
        }
        if envelope.max_agents > self.max_agents {
            push(
                "agents",
                format!(
                    "The work may use {} agents at once, and your ceiling is {}.",
                    envelope.max_agents, self.max_agents
                ),
            );
        }
        if envelope.disk_mb > self.disk_mb {
            push(
                "disk",
                format!("The work may use {} MB of disk, and your ceiling is {}.", envelope.disk_mb, self.disk_mb),
            );
        }
        let mut seen = BTreeSet::new();
        for entry in &envelope.access {
            let family = family(entry);
            if !self.access.iter().any(|f| f == family) && seen.insert(family.to_string()) {
                push("access", format!("The work reaches “{family}”, which your ceiling does not allow."));
            }
            if (entry.starts_with("exec:install") || entry.starts_with("exec:fetch"))
                && !self.fetch_dependencies
                && seen.insert("install".into())
            {
                push(
                    "fetch",
                    "The work installs or fetches packages, and your ceiling does not allow fetching dependencies."
                        .into(),
                );
            }
        }
        for entry in &envelope.outbox {
            let kind = crate::envelope::outbox_kind(entry).unwrap_or("?");
            if !self.outbox.iter().any(|k| k == kind) && seen.insert(format!("outbox:{kind}")) {
                push(
                    "outbox",
                    format!("The work may queue “{kind}” actions for you to send, which your ceiling does not allow."),
                );
            }
        }
        for host in &envelope.hosts {
            let host = host.to_ascii_lowercase();
            if !self.hosts.iter().any(|h| h.eq_ignore_ascii_case(&host)) {
                push("hosts", format!("The work reads from {host}, which your ceiling does not allow."));
            }
        }
        over
    }

    /// An allowance to propose to a person who has none: what `envelope` asks for with room to spare, so the next piece of work is
    /// not refused for being a little bigger. Never more than the limits an envelope itself has.
    #[must_use]
    pub fn proposed_for(envelope: &Envelope) -> Self {
        let base = Self::default();
        let mut access: BTreeSet<String> = base.access.iter().cloned().collect();
        access.extend(envelope.access.iter().map(|e| family(e).to_string()));
        let hosts: BTreeSet<String> = envelope.hosts.iter().map(|h| h.to_ascii_lowercase()).collect();
        Self {
            max_cost_micros: envelope.max_cost_micros.saturating_mul(2).clamp(base.max_cost_micros, MAX_COST_MICROS),
            max_active_minutes: envelope
                .max_active_minutes
                .saturating_mul(2)
                .clamp(base.max_active_minutes, MAX_ACTIVE_MINUTES),
            max_rounds: envelope.max_rounds.saturating_mul(2).clamp(base.max_rounds, MAX_ROUNDS),
            max_agents: envelope.max_agents.max(base.max_agents).min(MAX_AGENTS as u32),
            disk_mb: envelope.disk_mb.saturating_mul(2).clamp(base.disk_mb, MAX_DISK_MB),
            access: access.into_iter().collect(),
            hosts: hosts.into_iter().collect(),
            // Only the kinds the plan itself asks to queue: nothing leaves the computer because a ceiling was made generous.
            outbox: envelope
                .outbox
                .iter()
                .filter_map(|e| crate::envelope::outbox_kind(e))
                .collect::<BTreeSet<_>>()
                .into_iter()
                .map(str::to_string)
                .collect(),
            fetch_dependencies: envelope
                .access
                .iter()
                .any(|e| e.starts_with("exec:install") || e.starts_with("exec:fetch")),
        }
    }
}

fn units(micros: u64) -> String {
    format!("{:.2}", micros as f64 / 1_000_000.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn envelope() -> Envelope {
        Envelope {
            max_cost_micros: 5_000_000,
            max_active_minutes: 120,
            max_rounds: 10,
            max_agents: 4,
            agents: vec!["coder".into()],
            access: vec!["read:*".into(), "write:src/*".into(), "exec:run".into()],
            disk_mb: 2_048,
            ..Envelope::default()
        }
    }

    #[test]
    fn the_default_is_valid_and_admits_a_modest_envelope_of_the_copy() {
        assert!(Allowance::default().validate().is_ok());
        assert!(Allowance::default().admits(&envelope()).is_empty());
    }

    #[test]
    fn an_envelope_past_any_limit_is_named_limit_by_limit() {
        let mut big = envelope();
        big.max_cost_micros = 50_000_000;
        big.max_active_minutes = 9_999;
        big.max_rounds = 90;
        big.max_agents = 30;
        big.disk_mb = 50_000;
        big.access.push("org:*".into());
        big.hosts.push("docs.rs".into());
        let limits: Vec<String> = Allowance { access: vec!["read".into()], ..Allowance::default() }
            .admits(&big)
            .into_iter()
            .map(|e| e.limit)
            .collect();
        for wanted in ["cost", "time", "rounds", "agents", "disk", "access", "hosts"] {
            assert!(limits.iter().any(|l| l == wanted), "{wanted} in {limits:?}");
        }
    }

    #[test]
    fn what_the_outbox_may_hold_is_part_of_the_ceiling() {
        let queuing = Envelope {
            outbox: vec!["git-push:origin/feat/*".into(), "http:hooks.example.com".into()],
            permissions: crate::envelope::PermissionMode::Contained,
            ..envelope()
        };
        let over = Allowance::default().admits(&queuing);
        let kinds: Vec<&str> = over.iter().map(|e| e.limit.as_str()).collect();
        assert_eq!(kinds, ["outbox", "outbox"], "{over:?}: each kind is named once, and the person is told which");
        assert!(over[0].message.contains("git-push") && over[1].message.contains("http"));
        let wide = Allowance { outbox: vec!["git-push".into(), "http".into()], ..Allowance::default() };
        assert!(wide.admits(&queuing).is_empty());
    }

    #[test]
    fn installing_packages_needs_the_right_to_fetch_dependencies() {
        let mut env = envelope();
        env.access.push("exec:install:npm".into());
        let none = Allowance::default().admits(&env);
        assert_eq!(none.iter().map(|e| e.limit.as_str()).collect::<Vec<_>>(), ["fetch"]);
        assert!(Allowance { fetch_dependencies: true, ..Allowance::default() }.admits(&env).is_empty());
    }

    #[test]
    fn a_hand_made_allowance_that_makes_no_sense_is_refused_with_a_sentence() {
        let bad = |change: fn(&mut Allowance)| {
            let mut a = Allowance::default();
            change(&mut a);
            a.validate().expect_err("must be refused")
        };
        assert!(bad(|a| a.max_cost_micros = 0).contains("cost"));
        assert!(bad(|a| a.max_cost_micros = u64::MAX).contains("cost"));
        assert!(bad(|a| a.max_active_minutes = 0).contains("time"));
        assert!(bad(|a| a.max_rounds = 1_000).contains("rounds"));
        assert!(bad(|a| a.max_agents = 0).contains("agents"));
        assert!(bad(|a| a.disk_mb = 1).contains("disk"));
        assert!(bad(|a| a.access.push("chat".into())).contains("family"));
        assert!(bad(|a| a.outbox.push("telepathy".into())).contains("kind"));
        assert!(bad(|a| a.hosts.push("*.example.com".into())).contains("host"));
        assert!(bad(|a| a.hosts = vec!["x.io".into(); 65]).contains("more than"));
    }

    #[test]
    fn a_proposal_has_room_over_what_the_plan_asks_and_is_itself_valid_and_admits_it() {
        let mut env = envelope();
        env.hosts.push("Docs.rs".into());
        env.access.push("exec:install:npm".into());
        let proposed = Allowance::proposed_for(&env);
        assert!(proposed.validate().is_ok(), "{proposed:?}");
        assert!(proposed.admits(&env).is_empty(), "{:?}", proposed.admits(&env));
        assert!(proposed.max_cost_micros >= env.max_cost_micros * 2 && proposed.hosts == ["docs.rs"]);
        assert!(proposed.outbox.is_empty(), "nothing leaves the computer unless the person says so");
        let queuing = Envelope {
            outbox: vec![
                "git-push:origin/feat/*".into(),
                "chat:slack:#releases:write".into(),
                "git-push:origin/fix/*".into(),
            ],
            permissions: crate::envelope::PermissionMode::Contained,
            ..env.clone()
        };
        let asked = Allowance::proposed_for(&queuing);
        assert_eq!(asked.outbox, ["git-push", "slack"], "the kinds the plan names, once each");
        assert!(asked.admits(&queuing).is_empty());
        // Even a plan at the very top of what an envelope may be gets a valid proposal.
        let top = Envelope {
            max_cost_micros: MAX_COST_MICROS,
            max_rounds: MAX_ROUNDS,
            max_agents: MAX_AGENTS as u32,
            disk_mb: MAX_DISK_MB,
            max_active_minutes: MAX_ACTIVE_MINUTES,
            ..env
        };
        assert!(Allowance::proposed_for(&top).validate().is_ok());
    }

    #[test]
    fn the_ceiling_names_only_kinds_the_envelope_can_hold_and_gates_every_fetch() {
        // A kind no outbox entry can ever have would be a promise that cannot be used.
        let webhook = Allowance { outbox: vec!["webhook".into()], ..Allowance::default() };
        assert!(webhook.validate().is_err(), "webhook is not a kind of outbox entry");
        for kind in OUTBOX_KINDS {
            assert!(
                ["git-push", "github", "gitlab", "jira", "slack", "discord", "mcp", "http", "db"].contains(kind),
                "{kind}"
            );
        }
        // Fetching is gated whether the entry says install or fetch.
        let ceiling = Allowance::default();
        for entry in ["exec:install:npm", "exec:fetch"] {
            let env = Envelope { access: vec![entry.into()], ..Envelope::default() };
            let over = ceiling.admits(&env);
            assert!(over.iter().any(|e| e.limit == "fetch"), "{entry}: {over:?}");
        }
    }

    #[test]
    fn what_an_extension_adds_is_judged_by_entries_and_numbers_not_by_sentences() {
        // The ceiling was lowered under a work that holds `write:src/*`, which the ceiling no longer allows.
        let ceiling = Allowance { access: vec!["read".into()], ..Allowance::default() };
        let before = Envelope { access: vec!["read:*".into(), "write:src/*".into()], ..Envelope::default() };
        let same = before.clone();
        assert!(ceiling.admits_added(&same, &before).is_empty(), "nothing added, nothing refused");
        let narrower = Envelope { access: vec!["read:*".into()], ..before.clone() };
        assert!(ceiling.admits_added(&narrower, &before).is_empty());
        // Another entry of the family that is already over is an addition, though the sentence about the family is the same.
        let wider =
            Envelope { access: vec!["read:*".into(), "write:src/*".into(), "write:docs/*".into()], ..before.clone() };
        let added = ceiling.admits_added(&wider, &before);
        assert!(added.iter().any(|e| e.limit == "access"), "{added:?}");
        // A new host that is not allowed.
        let host = Envelope { hosts: vec!["example.com".into()], ..before.clone() };
        assert!(ceiling.admits_added(&host, &before).iter().any(|e| e.limit == "hosts"));
    }
}
