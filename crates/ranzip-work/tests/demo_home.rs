//! Makes a data folder with work in it, to look at the screens with something on them (a throwaway home, never the person's own).
//! `RANZIP_DEMO_HOME=/tmp/ranzip-demo cargo test -p ranzip-work --test demo_home -- --ignored`

mod common;

use common::*;
use ranzip_core::WorkStatus;
use ranzip_sim::Turn;
use serde_json::json;

#[tokio::test]
#[ignore = "makes files in the folder named by RANZIP_DEMO_HOME"]
async fn make_a_home_with_work_in_it() {
    let Some(target) = std::env::var_os("RANZIP_DEMO_HOME") else { return };
    let target = std::path::PathBuf::from(target);
    std::fs::create_dir_all(&target).unwrap();
    let keep = tempfile::Builder::new().prefix("ranzip-demo-").tempdir_in(&target).unwrap();
    let mut turns = the_round_that_works();
    turns.push(Turn::call(
        "work.ask",
        json!({"question": "Which of the two names should the module use, two or add_two?", "options": ["two", "add_two"]}),
    ));
    turns.push(Turn::Say("I need an answer before I go on.".into()));
    let w = world_in(keep, turns).await;
    let mut done_request = request(&w);
    done_request.title = "Add a function that returns two".into();
    let done = w.service.create(done_request).await.unwrap();
    w.service.start_round(done.id).await.unwrap();
    until(&w.service, done.id, |x| x.status == WorkStatus::Done).await;
    let mut asking = request(&w);
    asking.title = "Name the new module".into();
    asking.goal = "Pick the name of the new module and use it everywhere.".into();
    let asking = w.service.create(asking).await.unwrap();
    w.service.start_round(asking.id).await.unwrap();
    until(&w.service, asking.id, |x| x.status == WorkStatus::WaitingYou).await;
    println!("HOME={}", w.home.display());
    // The folder is kept for the caller.
    std::mem::forget(w);
}
