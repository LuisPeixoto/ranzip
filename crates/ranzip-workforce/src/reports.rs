//! What the ledger says, read for a person (ADR-0099): where the money went, how each model did on each kind of work, where a stronger
//! class is used and a cheaper one has done as well, and what a kind of task usually costs. Everything here is arithmetic over the
//! numbers the ledger holds: nothing asks a model, and nothing it says changes anything by itself.

use std::sync::Arc;

use ranzip_core::allocate::{MIN_STAT_SAMPLES, STEP_DOWN_SUCCESS};
use ranzip_core::{
    ActivityKind, Clock, Degree, Error, LedgerStore, ModelClass, Result, TaskRecord, Timestamp, UsageBy, UsageQuery,
    UsageRow,
};
use serde::Serialize;

const DAY_MS: i64 = 86_400_000;
/// The longest period a report may look back.
pub const MAX_DAYS: u32 = 365;
/// The most tasks the quality, savings and estimate reports read.
pub const MOST_TASKS: usize = 5_000;

fn rate(ok: u32, tasks: u32) -> f64 {
    if tasks == 0 { 0.0 } else { f64::from(ok.min(tasks)) / f64::from(tasks) }
}

/// One line of a spend report.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct UsageLine {
    /// What it is for: an agent, a model and so on. Empty becomes `(none)` on a screen.
    pub key: String,
    /// Model responses.
    pub calls: u64,
    /// Tokens sent.
    pub input_tokens: u64,
    /// Tokens produced.
    pub output_tokens: u64,
    /// Cost in millionths of a dollar.
    pub cost_micros: u64,
    /// Its share of the total cost (0 to 1).
    pub share: f64,
    /// Whether some of it was rebuilt from older records and may be short.
    pub approximate: bool,
}

/// Where the money went over a period.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct UsageReport {
    /// What the lines are grouped by.
    pub by: UsageBy,
    /// How many days it looks back.
    pub days: u32,
    /// Everything added up.
    pub total: UsageRow,
    /// The lines, dearest first.
    pub rows: Vec<UsageLine>,
}

/// How one model did on one kind of activity.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct QualityRow {
    /// The model, as the router resolves it.
    pub model: String,
    /// The kind of activity.
    pub kind: ActivityKind,
    /// How many tasks it was first given.
    pub tasks: u32,
    /// How many of them were right the first time.
    pub first_try_ok: u32,
    /// The share right the first time (0 to 1).
    pub rate: f64,
    /// How many had to be tried again on a stronger class.
    pub escalated: u32,
    /// What a task cost on average, tries after the first included, in millionths of a dollar.
    pub avg_cost_micros: u64,
}

/// A place where a cheaper class has done as well as a more capable one.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Saving {
    /// The kind of activity.
    pub kind: ActivityKind,
    /// How hard it was.
    pub complexity: Degree,
    /// The class that has been used.
    pub from: ModelClass,
    /// The class that has done as well.
    pub to: ModelClass,
    /// How many tasks the more capable class had.
    pub tasks: u32,
    /// How many tasks the cheaper class has been measured on.
    pub measured: u32,
    /// The share of those the cheaper class got right the first time (0 to 1).
    pub rate: f64,
    /// What moving those tasks would have saved, in millionths of a dollar. An estimate, from averages.
    pub saved_micros: u64,
}

/// What the savings add up to.
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct SavingsReport {
    /// How many days it looks back.
    pub days: u32,
    /// The places, the biggest first.
    pub savings: Vec<Saving>,
    /// All of them added up, in millionths of a dollar.
    pub saved_micros: u64,
}

/// What a kind of task usually costs on a class.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Estimate {
    /// The class.
    pub class: ModelClass,
    /// How many tasks it is taken from.
    pub samples: u32,
    /// The middle cost of a task, tries after the first included, in millionths of a dollar.
    pub median_micros: u64,
    /// The share right the first time (0 to 1).
    pub rate: f64,
}

/// Reads the ledger and says what it shows.
pub struct Reports {
    ledger: Arc<dyn LedgerStore>,
    clock: Arc<dyn Clock>,
    tenant: ranzip_core::TenantId,
}

impl Reports {
    /// Reports for `tenant` from `ledger`.
    pub fn new(ledger: Arc<dyn LedgerStore>, clock: Arc<dyn Clock>, tenant: ranzip_core::TenantId) -> Self {
        Self { ledger, clock, tenant }
    }

    fn since(&self, days: u32) -> Result<Timestamp> {
        if days == 0 || days > MAX_DAYS {
            return Err(Error::InvalidInput(format!("A report looks back 1 to {MAX_DAYS} days, not {days}.")));
        }
        Ok(Timestamp(self.clock.now().millis().saturating_sub(i64::from(days) * DAY_MS)))
    }

    async fn tasks(&self, days: u32) -> Result<Vec<TaskRecord>> {
        self.ledger.tasks(&self.tenant, self.since(days)?, MOST_TASKS).await
    }

    /// Where the money went in the last `days` days, grouped by `by`.
    pub async fn usage(&self, by: UsageBy, days: u32) -> Result<UsageReport> {
        let rows = self.ledger.usage(&self.tenant, &UsageQuery::new(by, self.since(days)?)).await?;
        Ok(usage_report(by, days, rows))
    }

    /// Where the money of one piece of work went, grouped by `by`, since it began (`since`, in milliseconds).
    pub async fn usage_of_work(&self, work: &str, by: UsageBy, since: Timestamp) -> Result<Vec<UsageRow>> {
        let mut query = UsageQuery::new(by, since);
        query.work = Some(work.to_string());
        self.ledger.usage(&self.tenant, &query).await
    }

    /// The tasks delegated in the tree of the run `root`, in the order they began, tries and escalations included.
    pub async fn assignments_of(&self, root: ranzip_core::ExecutionId) -> Result<Vec<ranzip_core::Assignment>> {
        self.ledger.assignments(&self.tenant, root).await
    }

    /// How each model did on each kind of work in the last `days` days.
    pub async fn quality(&self, days: u32) -> Result<Vec<QualityRow>> {
        Ok(quality(&self.tasks(days).await?))
    }

    /// Where a cheaper class has done as well as the one used, in the last `days` days.
    pub async fn savings(&self, days: u32) -> Result<SavingsReport> {
        Ok(savings(days, &self.tasks(days).await?))
    }

    /// What a task of `kind` (and `complexity`, when said) has cost on each class in the last `days` days.
    pub async fn estimate(&self, kind: ActivityKind, complexity: Option<Degree>, days: u32) -> Result<Vec<Estimate>> {
        Ok(estimate(&self.tasks(days).await?, kind, complexity))
    }
}

/// Add up the rows and say each one's share.
pub fn usage_report(by: UsageBy, days: u32, rows: Vec<UsageRow>) -> UsageReport {
    let mut total = UsageRow { key: String::new(), ..UsageRow::default() };
    // A report at its limit may have left lines out, so what it adds up to is a lower bound, and it says so.
    total.approximate = rows.len() >= ranzip_core::MOST_USAGE_ROWS;
    for row in &rows {
        total.calls = total.calls.saturating_add(row.calls);
        total.input_tokens = total.input_tokens.saturating_add(row.input_tokens);
        total.output_tokens = total.output_tokens.saturating_add(row.output_tokens);
        total.cost_micros = total.cost_micros.saturating_add(row.cost_micros);
        total.approximate |= row.approximate;
    }
    let rows = rows
        .into_iter()
        .map(|row| UsageLine {
            share: if total.cost_micros == 0 { 0.0 } else { row.cost_micros as f64 / total.cost_micros as f64 },
            key: row.key,
            calls: row.calls,
            input_tokens: row.input_tokens,
            output_tokens: row.output_tokens,
            cost_micros: row.cost_micros,
            approximate: row.approximate,
        })
        .collect();
    UsageReport { by, days, total, rows }
}

/// How each model did on each kind: tasks, those right the first time, those tried again, and what a task cost.
pub fn quality(tasks: &[TaskRecord]) -> Vec<QualityRow> {
    use std::collections::BTreeMap;
    // (tasks, ok, escalated, cost)
    let mut groups: BTreeMap<(ActivityKind, String), (u32, u32, u32, u64)> = BTreeMap::new();
    for task in tasks {
        let (Some(model), Some(kind)) = (&task.model, task.kind) else { continue };
        let entry = groups.entry((kind, model.clone())).or_default();
        entry.0 += 1;
        entry.1 += u32::from(task.first_try_ok);
        entry.2 += u32::from(task.escalations > 0);
        entry.3 = entry.3.saturating_add(task.total_micros());
    }
    let mut rows: Vec<QualityRow> = groups
        .into_iter()
        .map(|((kind, model), (tasks, ok, escalated, cost))| QualityRow {
            model,
            kind,
            tasks,
            first_try_ok: ok,
            rate: rate(ok, tasks),
            escalated,
            avg_cost_micros: cost / u64::from(tasks.max(1)),
        })
        .collect();
    rows.sort_by(|a, b| {
        a.kind.as_str().cmp(b.kind.as_str()).then(b.tasks.cmp(&a.tasks)).then_with(|| a.model.cmp(&b.model))
    });
    rows
}

#[derive(Default, Clone, Copy)]
struct ClassFigures {
    tasks: u32,
    ok: u32,
    cost: u64,
}

impl ClassFigures {
    fn avg(&self) -> u64 {
        self.cost / u64::from(self.tasks.max(1))
    }
}

/// Where the most capable class was used and a cheaper one has been measured, on the same kind and difficulty, to do as well. It
/// asks as much of the cheaper class as the allocator does before it steps down by itself, so a suggestion is what the allocator
/// would do once its turn comes.
pub fn savings(days: u32, tasks: &[TaskRecord]) -> SavingsReport {
    use std::collections::BTreeMap;
    let mut groups: BTreeMap<(ActivityKind, Degree), BTreeMap<ModelClass, ClassFigures>> = BTreeMap::new();
    for task in tasks {
        let (Some(class), Some(kind), Some(complexity)) = (task.class, task.kind, task.complexity) else { continue };
        let figures = groups.entry((kind, complexity)).or_default().entry(class).or_default();
        figures.tasks += 1;
        figures.ok += u32::from(task.first_try_ok);
        figures.cost = figures.cost.saturating_add(task.total_micros());
    }
    let mut found = Vec::new();
    for ((kind, complexity), classes) in groups {
        let Some(top) = classes.get(&ModelClass::Advanced).copied() else { continue };
        if top.tasks < MIN_STAT_SAMPLES {
            continue;
        }
        // The cheapest class that has been measured enough, got it right often enough and costs less.
        let best = [ModelClass::Economy, ModelClass::Standard].into_iter().find_map(|class| {
            let figures = classes.get(&class).copied()?;
            let enough = figures.tasks >= MIN_STAT_SAMPLES && rate(figures.ok, figures.tasks) >= STEP_DOWN_SUCCESS;
            (enough && figures.avg() < top.avg()).then_some((class, figures))
        });
        if let Some((to, figures)) = best {
            found.push(Saving {
                kind,
                complexity,
                from: ModelClass::Advanced,
                to,
                tasks: top.tasks,
                measured: figures.tasks,
                rate: rate(figures.ok, figures.tasks),
                saved_micros: (top.avg() - figures.avg()).saturating_mul(u64::from(top.tasks)),
            });
        }
    }
    found.sort_by(|a, b| b.saved_micros.cmp(&a.saved_micros).then(a.kind.as_str().cmp(b.kind.as_str())));
    let saved_micros = found.iter().fold(0u64, |sum, s| sum.saturating_add(s.saved_micros));
    SavingsReport { days, savings: found, saved_micros }
}

/// What a task of `kind` (of `complexity`, when said) has cost on each class: the middle cost of the tasks seen.
pub fn estimate(tasks: &[TaskRecord], kind: ActivityKind, complexity: Option<Degree>) -> Vec<Estimate> {
    ModelClass::ALL
        .into_iter()
        .filter_map(|class| {
            let mut costs: Vec<u64> = Vec::new();
            let mut ok = 0u32;
            for task in tasks {
                if task.class == Some(class)
                    && task.kind == Some(kind)
                    && complexity.is_none_or(|c| task.complexity == Some(c))
                {
                    costs.push(task.total_micros());
                    ok += u32::from(task.first_try_ok);
                }
            }
            if costs.is_empty() {
                return None;
            }
            costs.sort_unstable();
            let middle = costs.len() / 2;
            let median = if costs.len() % 2 == 1 { costs[middle] } else { (costs[middle - 1] + costs[middle]) / 2 };
            let samples = costs.len() as u32;
            Some(Estimate { class, samples, median_micros: median, rate: rate(ok, samples) })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn task(class: ModelClass, kind: ActivityKind, ok: bool, cost: u64, extra: u64) -> TaskRecord {
        TaskRecord {
            model: Some(format!("{class}-model")),
            class: Some(class),
            kind: Some(kind),
            complexity: Some(Degree::Medium),
            first_try_ok: ok,
            escalations: u32::from(extra > 0),
            cost_micros: cost,
            extra_micros: extra,
            started_at: Timestamp(1),
        }
    }

    fn many(n: u32, ok_of: u32, class: ModelClass, cost: u64) -> Vec<TaskRecord> {
        (0..n).map(|i| task(class, ActivityKind::Code, i < ok_of, cost, 0)).collect()
    }

    #[test]
    fn a_usage_report_adds_up_and_says_each_share() {
        let rows = vec![
            UsageRow {
                key: "a".into(),
                calls: 3,
                input_tokens: 30,
                output_tokens: 3,
                cost_micros: 750,
                approximate: false,
            },
            UsageRow {
                key: "b".into(),
                calls: 1,
                input_tokens: 10,
                output_tokens: 1,
                cost_micros: 250,
                approximate: true,
            },
        ];
        let report = usage_report(UsageBy::Agent, 7, rows);
        assert_eq!((report.total.calls, report.total.cost_micros, report.total.approximate), (4, 1_000, true));
        assert_eq!(report.rows[0].share, 0.75);
        assert_eq!(report.rows[1].share, 0.25);
        // Nothing spent is no division by zero.
        let none = usage_report(UsageBy::Model, 1, vec![UsageRow { key: "x".into(), ..UsageRow::default() }]);
        assert_eq!(none.rows[0].share, 0.0);
    }

    #[test]
    fn quality_groups_by_model_and_kind_and_counts_what_was_tried_again_and_what_it_cost() {
        let mut tasks = many(4, 3, ModelClass::Economy, 10);
        tasks.push(task(ModelClass::Economy, ActivityKind::Code, false, 10, 90));
        tasks.push(task(ModelClass::Advanced, ActivityKind::Review, true, 500, 0));
        // A task with no model or no kind says nothing about either.
        tasks.push(TaskRecord { model: None, ..task(ModelClass::Economy, ActivityKind::Code, true, 1, 0) });
        let rows = quality(&tasks);
        assert_eq!(rows.len(), 2);
        let code = rows.iter().find(|r| r.kind == ActivityKind::Code).unwrap();
        assert_eq!((code.tasks, code.first_try_ok, code.escalated, code.avg_cost_micros), (5, 3, 1, 28));
        assert_eq!(code.rate, 0.6);
        let review = rows.iter().find(|r| r.kind == ActivityKind::Review).unwrap();
        assert_eq!((review.model.as_str(), review.rate), ("advanced-model", 1.0));
    }

    #[test]
    fn a_saving_is_suggested_only_where_the_cheaper_class_was_measured_enough_and_did_as_well() {
        let mut tasks = many(10, 10, ModelClass::Advanced, 1_000);
        tasks.extend(many(8, 8, ModelClass::Economy, 100));
        let report = savings(30, &tasks);
        assert_eq!(report.savings.len(), 1);
        let s = &report.savings[0];
        assert_eq!(
            (s.from, s.to, s.tasks, s.measured, s.rate),
            (ModelClass::Advanced, ModelClass::Economy, 10, 8, 1.0)
        );
        assert_eq!((s.saved_micros, report.saved_micros), (9_000, 9_000));

        // Too few measured, too many wrong, or no cheaper in cost: nothing is suggested.
        let mut few = many(10, 10, ModelClass::Advanced, 1_000);
        few.extend(many(4, 4, ModelClass::Economy, 100));
        assert!(savings(30, &few).savings.is_empty());
        let mut weak = many(10, 10, ModelClass::Advanced, 1_000);
        weak.extend(many(10, 8, ModelClass::Economy, 100));
        assert!(savings(30, &weak).savings.is_empty());
        let mut dear = many(10, 10, ModelClass::Advanced, 100);
        dear.extend(many(10, 10, ModelClass::Standard, 500));
        assert!(savings(30, &dear).savings.is_empty());
        // Tasks tried again cost what all their tries cost, so a cheap class that always needs a stronger one saves nothing.
        let mut retried = many(10, 10, ModelClass::Advanced, 1_000);
        retried.extend((0..10).map(|_| task(ModelClass::Economy, ActivityKind::Code, true, 100, 950)));
        assert!(savings(30, &retried).savings.is_empty());
        // The cheapest class that qualifies is the one suggested.
        let mut both = many(10, 10, ModelClass::Advanced, 1_000);
        both.extend(many(6, 6, ModelClass::Standard, 400));
        both.extend(many(6, 6, ModelClass::Economy, 100));
        assert_eq!(savings(30, &both).savings[0].to, ModelClass::Economy);
    }

    #[test]
    fn an_estimate_is_the_middle_cost_of_the_tasks_seen_on_each_class() {
        let mut tasks = vec![
            task(ModelClass::Economy, ActivityKind::Code, true, 10, 0),
            task(ModelClass::Economy, ActivityKind::Code, true, 30, 0),
            task(ModelClass::Economy, ActivityKind::Code, false, 20, 480),
            task(ModelClass::Advanced, ActivityKind::Code, true, 900, 0),
            task(ModelClass::Advanced, ActivityKind::Review, true, 5, 0),
        ];
        tasks.push(TaskRecord {
            complexity: Some(Degree::High),
            ..task(ModelClass::Economy, ActivityKind::Code, true, 1_000_000, 0)
        });
        let all = estimate(&tasks, ActivityKind::Code, Some(Degree::Medium));
        assert_eq!(all.len(), 2, "a class never seen is left out: {all:?}");
        let economy = &all[0];
        assert_eq!((economy.class, economy.samples, economy.median_micros), (ModelClass::Economy, 3, 30));
        assert!((economy.rate - 2.0 / 3.0).abs() < 1e-9);
        assert_eq!(all[1].median_micros, 900);
        // With no difficulty said, every difficulty counts (and an even number takes the middle two).
        let any = estimate(&tasks, ActivityKind::Code, None);
        assert_eq!(any[0].samples, 4);
        assert_eq!(any[0].median_micros, (30 + 500) / 2);
        assert!(estimate(&tasks, ActivityKind::Write, None).is_empty());
    }
}
