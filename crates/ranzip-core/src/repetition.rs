//! The same call giving the same result again and again (#195). A model that is stuck spends the whole of a run's limits this way. The rule
//! is worked out from the records of the calls, so it holds after a restart.
//!
//! Two calls are the same when their tool, arguments and result, or error, are the same. The count of each starts again when a call that may
//! change something succeeds with a result not seen before: running the tests again after an edit is not repeating, while going round A, B,
//! A, B brings nothing new after the first of each.

use std::collections::{HashMap, HashSet};

use crate::repository::{ToolCallRecord, ToolCallStatus};

/// From this many times on, the model is told with the result.
pub const WARN_AT: u32 = 3;
/// At this many, the run stops.
pub const STOP_AT: u32 = 10;

/// What the rule needs to know of a tool.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Effects {
    /// It may change something, so a new result of it is progress.
    pub may_change: bool,
    /// It reaches something outside, where asking until it is done is normal: it is warned about and never stops a run.
    pub open_world: bool,
}

type Same<'a> = (&'a str, ToolCallStatus, String);

fn same(record: &ToolCallRecord) -> Same<'_> {
    let outcome = match (&record.result, &record.error) {
        (Some(result), _) => result.to_string(),
        (None, error) => error.clone().unwrap_or_default(),
    };
    (record.call_hash.as_str(), record.status, outcome)
}

/// The settled calls of a run, counted.
pub struct Repetitions<'a> {
    counts: HashMap<Same<'a>, (u32, &'a str, bool)>,
}

impl<'a> Repetitions<'a> {
    /// Count `records`, in the order the calls were asked for.
    pub fn of(records: &'a [ToolCallRecord], effects: impl Fn(&str) -> Effects) -> Self {
        let mut ordered: Vec<&ToolCallRecord> = records.iter().filter(|r| r.status.is_settled()).collect();
        ordered.sort_by_key(|r| r.requested_at);
        let mut seen = HashSet::new();
        let mut counts: HashMap<Same<'a>, (u32, &'a str, bool)> = HashMap::new();
        for record in ordered {
            let effects = effects(&record.tool);
            let key = same(record);
            if seen.insert(key.clone()) && effects.may_change && record.status == ToolCallStatus::Succeeded {
                counts.clear();
            }
            counts.entry(key).or_insert((0, &record.tool, effects.open_world)).0 += 1;
        }
        Self { counts }
    }

    /// How many times what `record` did has happened since something else changed.
    pub fn times(&self, record: &ToolCallRecord) -> u32 {
        self.counts.get(&same(record)).map_or(0, |found| found.0)
    }

    /// A call that has reached [`STOP_AT`]: its tool and how many times.
    pub fn stuck(&self) -> Option<(&'a str, u32)> {
        self.counts
            .values()
            .filter(|(times, _, open_world)| *times >= STOP_AT && !open_world)
            .map(|&(times, tool, _)| (tool, times))
            .max_by_key(|&(tool, times)| (times, tool))
    }
}

/// What the model reads after the result of a call it has made `times` times.
pub fn warning(times: u32) -> String {
    format!(
        "\n\n[Ranzip: this call has now given the same result {times} times with nothing else changing. Calling it again will not help: change what it depends on, or try something else.]"
    )
}
