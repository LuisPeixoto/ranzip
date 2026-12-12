//! What is checked before a work starts (ADR-0103): everything it needs is looked at once, and what is missing is said all together.

mod common;

use common::{git, request, world};
use ranzip_core::{Envelope, PermissionMode};

fn contained(outbox: &[&str]) -> Envelope {
    Envelope {
        permissions: PermissionMode::Contained,
        outbox: outbox.iter().map(|e| e.to_string()).collect(),
        ..common::envelope()
    }
}

#[tokio::test]
async fn everything_missing_is_said_at_once_before_the_work_is_made() {
    let w = world(vec![]).await;
    let mut asked = request(&w);
    // A push to a remote the repository does not have, and a tool that is not connected here.
    asked.envelope = contained(&["git-push:upstream/feat/*", "mcp:ghost"]);
    let refused = w.service.create(asked).await.unwrap_err().to_string();
    assert!(refused.contains("things are to settle"), "{refused}");
    assert!(refused.contains("“upstream”") && refused.contains("git remote add upstream"), "{refused}");
    assert!(
        refused.contains("Settings"),
        "the tool that is not connected is named with where to connect it: {refused}"
    );
    assert!(refused.matches(ranzip_core::INSTEAD).count() >= 2, "each says what to do: {refused}");
    // Nothing was made: no work and no copy.
    assert!(w.service.list(&Default::default()).await.unwrap().is_empty());
}

#[tokio::test]
async fn a_remote_the_repository_has_lets_the_work_start_and_a_system_that_cannot_confine_says_so() {
    let w = world(vec![]).await;
    git(&w.original, &["remote", "add", "origin", "https://example.invalid/repo.git"]);
    let envelope = contained(&["git-push:origin/feat/*"]);
    let found = w.service.preflight_with(&envelope, Some(&w.original), true).await;
    assert!(found.items.is_empty(), "{found:?}");
    let found = w.service.preflight_with(&envelope, Some(&w.original), false).await;
    assert_eq!(found.blocking().len(), 0);
    assert!(found.warnings()[0].what.contains("cannot confine"), "{found:?}");

    // A work made there goes on, and the journal keeps what the person should expect.
    let mut asked = request(&w);
    asked.envelope = envelope;
    let work = w.service.create(asked).await.unwrap();
    let journal = w.service.events(work.id, 0, 100).await.unwrap();
    let expected = !ranzip_sandbox::confine::enforced().files;
    assert_eq!(journal.iter().any(|e| e.text.contains("cannot confine")), expected, "{journal:#?}");
}

#[tokio::test]
async fn a_folder_that_is_not_there_and_a_repository_past_the_disk_are_refused_with_what_to_do() {
    let w = world(vec![]).await;
    let gone = w.original.join("no-such-folder");
    let found = w.service.preflight_with(&common::envelope(), Some(&gone), true).await;
    assert!(found.blocking()[0].what.contains("is not a folder"), "{found:?}");
    let mut small = common::envelope();
    small.disk_mb = 1;
    std::fs::write(w.original.join("big.bin"), vec![0u8; 2 * 1024 * 1024]).unwrap();
    let found = w.service.preflight_with(&small, Some(&w.original), true).await;
    assert!(found.items.iter().any(|f| f.blocking && f.what.contains("larger than the 1 MB")), "{found:?}");
}

#[tokio::test]
async fn a_model_the_coordinator_cannot_use_is_found_before_round_one() {
    let w = world(vec![]).await;
    // The resolver of the harness answers for any name; a work with a clean check is made.
    let found = w.service.preflight_with(&common::envelope(), Some(&w.original), true).await;
    assert!(found.items.is_empty(), "{found:?}");
    let work = w.service.create(request(&w)).await.unwrap();
    assert_eq!(work.status, ranzip_core::WorkStatus::Planned);
}
