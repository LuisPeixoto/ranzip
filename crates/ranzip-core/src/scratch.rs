//! A notebook shared by the runs of one tree (ADR-0059): what one agent finds, its siblings can read without it passing
//! through the lead. It lives as long as the record of the tree and is seen by no other.

use async_trait::async_trait;
use serde::{Deserialize, Serialize};

use crate::error::Result;
use crate::ids::{ExecutionId, TenantId};
use crate::time::Timestamp;

/// Most notes a tree may hold.
pub const MAX_TREE_NOTES: usize = 64;
/// Most bytes in one note.
pub const MAX_TREE_NOTE: usize = 8 * 1024;
/// Most bytes in all the notes of a tree together.
pub const MAX_TREE_NOTES_BYTES: usize = 256 * 1024;
/// Longest key.
pub const MAX_TREE_KEY: usize = 64;

/// One note.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TreeNote {
    /// Its name.
    pub key: String,
    /// What it says, as the run that wrote it wrote it. Data, never instructions.
    pub value: String,
    /// The run that wrote it last.
    pub author: ExecutionId,
    /// How many times it has been written, from 1.
    pub version: u32,
    /// When it was last written.
    pub updated_at: Timestamp,
}

/// Is this a name a note may have?
pub fn valid_note_key(key: &str) -> bool {
    !key.is_empty()
        && key.len() <= MAX_TREE_KEY
        && key.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.'))
}

/// Where the notes of trees are kept.
#[async_trait]
pub trait ScratchStore: Send + Sync {
    /// The notes of a tree, by key.
    async fn tree_notes(&self, tenant: &TenantId, root: ExecutionId) -> Result<Vec<TreeNote>>;

    /// Write a note if it is still at `expected` (0: it does not exist yet), and return its new version. A note that changed
    /// since the writer read it is refused, so no write of a sibling is lost unseen.
    #[allow(clippy::too_many_arguments)]
    async fn put_tree_note(
        &self,
        tenant: &TenantId,
        root: ExecutionId,
        key: &str,
        value: &str,
        author: ExecutionId,
        expected: u32,
        now: Timestamp,
    ) -> Result<u32>;
}

/// Why a write is refused, the same for every store, given what is there now: `current` is the version of the note (0 when there
/// is none), `others` the count and bytes of the other notes of the tree.
pub fn check_note_write(key: &str, value: &str, expected: u32, current: u32, others: (usize, usize)) -> Result<()> {
    use crate::error::Error;
    let refuse = |why: String| Err(Error::InvalidInput(why));
    if !valid_note_key(key) {
        return refuse(format!("A note name has 1 to {MAX_TREE_KEY} letters, digits, '-', '_' or '.'."));
    }
    if value.len() > MAX_TREE_NOTE {
        return refuse(format!("A shared note holds at most {} KB.", MAX_TREE_NOTE / 1024));
    }
    if current != expected {
        return refuse(if current == 0 {
            format!("There is no note called {key} any more; write it with expected_version 0.")
        } else {
            format!("The note {key} is at version {current}. Read it, and write with expected_version {current}.")
        });
    }
    if current == 0 && others.0 >= MAX_TREE_NOTES {
        return refuse(format!("This work already has {MAX_TREE_NOTES} shared notes."));
    }
    if others.1 + value.len() > MAX_TREE_NOTES_BYTES {
        return refuse(format!("The shared notes of this work are full ({} KB).", MAX_TREE_NOTES_BYTES / 1024));
    }
    Ok(())
}
