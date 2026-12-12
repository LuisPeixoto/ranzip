//! The ceiling a person sets once (ADR-0103): a work, or an extension of it, that goes past it is refused before anyone is asked.

mod common;

use common::*;
use ranzip_core::{Allowance, AppSettings, SettingsCell};

fn ceiling(allowance: Option<Allowance>) -> SettingsCell {
    SettingsCell::new(AppSettings { allowance, ..AppSettings::default() })
}

#[tokio::test]
async fn with_no_ceiling_saved_nothing_is_refused_here() {
    let w = world(vec![]).await;
    w.service.set_app_settings(Some(ceiling(None)));
    assert!(w.service.create(request(&w)).await.is_ok());
}

#[tokio::test]
async fn a_work_past_the_ceiling_is_refused_limit_by_limit_and_leaves_nothing_behind() {
    let w = world(vec![]).await;
    let small = Allowance {
        max_cost_micros: 1_000_000,
        max_active_minutes: 10,
        access: vec!["read".into()],
        ..Allowance::default()
    };
    w.service.set_app_settings(Some(ceiling(Some(small))));
    let refused = w.service.create(request(&w)).await.expect_err("past the ceiling");
    let text = refused.to_string();
    for wanted in ["ceiling you set", "may cost", "minutes", "“write”", "Settings"] {
        assert!(text.contains(wanted), "{wanted} in: {text}");
    }
    assert!(w.service.list(&ranzip_core::WorkFilter::default()).await.unwrap().is_empty(), "no record");
    assert!(
        !w.home.join("work").exists() || std::fs::read_dir(w.home.join("work")).unwrap().next().is_none(),
        "no copy"
    );
}

#[tokio::test]
async fn a_work_inside_the_ceiling_is_made_and_a_change_that_goes_past_it_is_refused() {
    let w = world(vec![]).await;
    w.service.set_app_settings(Some(ceiling(Some(Allowance::default()))));
    let work = w.service.create(request(&w)).await.expect("inside the ceiling");
    let mut wider = work.envelope.clone();
    wider.max_cost_micros = 500_000_000;
    let refused = w.service.extend(work.id, wider, "Luis").await.expect_err("past the ceiling");
    assert!(refused.to_string().contains("may cost"), "{refused}");
    // Tightening is always allowed, even after the ceiling was lowered under the work.
    w.service.set_app_settings(Some(ceiling(Some(Allowance { max_cost_micros: 1_000_000, ..Allowance::default() }))));
    let mut tighter = work.envelope.clone();
    tighter.max_rounds = 2;
    assert!(w.service.extend(work.id, tighter, "Luis").await.is_ok(), "the excess was already there");
}

#[tokio::test]
async fn a_work_that_is_over_a_lowered_ceiling_can_be_lowered_but_not_raised() {
    let w = world(vec![]).await;
    w.service.set_app_settings(Some(ceiling(Some(Allowance::default()))));
    let work = w.service.create(request(&w)).await.unwrap();
    // The person lowers the ceiling to well under what the work was allowed.
    let low = (work.envelope.max_cost_micros / 5).max(1);
    w.service.set_app_settings(Some(ceiling(Some(Allowance { max_cost_micros: low, ..Allowance::default() }))));

    // Still over the ceiling, but less than before: the person is bringing it down, which must go through.
    let mut lowered = work.envelope.clone();
    lowered.max_cost_micros -= 1_000_000; // the sentence about it changes, the excess is smaller
    assert!(
        w.service.extend(work.id, lowered, "Luis").await.is_ok(),
        "a change that moves toward the ceiling is not refused for what was already over it"
    );
    // Raising it again is refused: that adds to the excess.
    let current = w.service.get(work.id).await.unwrap().envelope;
    let mut raised = current.clone();
    raised.max_cost_micros += 1;
    let refused = w.service.extend(work.id, raised, "Luis").await.expect_err("it adds to what is over");
    assert!(refused.to_string().contains("may cost"), "{refused}");
}
