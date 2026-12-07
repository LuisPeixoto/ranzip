//! `scratch.list`, `scratch.read` and `scratch.write`: the notebook the runs of one tree share (ADR-0059).

use std::sync::Arc;

use async_trait::async_trait;
use ranzip_core::{
    Clock, MAX_TREE_KEY, MAX_TREE_NOTE, ScratchStore, SystemClock, Tool, ToolAnnotations, ToolContext, ToolError,
    ToolSpec, redact_text,
};
use serde_json::{Value, json};

/// The tree a call belongs to: the top of it, or the run itself when it was started by a person.
fn tree(ctx: &ToolContext) -> ranzip_core::ExecutionId {
    ctx.root.unwrap_or(ctx.execution_id)
}

fn failed(error: ranzip_core::Error) -> ToolError {
    ToolError::Failed(match error {
        ranzip_core::Error::InvalidInput(why) => why,
        other => other.to_string(),
    })
}

fn key_schema() -> Value {
    json!({"type": "string", "minLength": 1, "maxLength": MAX_TREE_KEY, "pattern": "^[A-Za-z0-9_.-]+$"})
}

struct ListScratch {
    spec: ToolSpec,
    store: Arc<dyn ScratchStore>,
}

struct ReadScratch {
    spec: ToolSpec,
    store: Arc<dyn ScratchStore>,
}

struct WriteScratch {
    spec: ToolSpec,
    store: Arc<dyn ScratchStore>,
}

#[async_trait]
impl Tool for ListScratch {
    fn spec(&self) -> &ToolSpec {
        &self.spec
    }

    async fn call(&self, ctx: &ToolContext, _args: Value) -> Result<Value, ToolError> {
        let notes = self.store.tree_notes(&ctx.tenant, tree(ctx)).await.map_err(failed)?;
        Ok(
            json!({"notes": notes.iter().map(|n| json!({"key": n.key, "version": n.version, "bytes": n.value.len()})).collect::<Vec<_>>()}),
        )
    }
}

#[async_trait]
impl Tool for ReadScratch {
    fn spec(&self) -> &ToolSpec {
        &self.spec
    }

    async fn call(&self, ctx: &ToolContext, args: Value) -> Result<Value, ToolError> {
        let key = args["key"].as_str().unwrap_or_default();
        let notes = self.store.tree_notes(&ctx.tenant, tree(ctx)).await.map_err(failed)?;
        let note = notes
            .into_iter()
            .find(|n| n.key == key)
            .ok_or_else(|| ToolError::Failed(format!("There is no shared note called {key}.")))?;
        Ok(json!({"key": note.key, "value": note.value, "version": note.version}))
    }
}

#[async_trait]
impl Tool for WriteScratch {
    fn spec(&self) -> &ToolSpec {
        &self.spec
    }

    async fn call(&self, ctx: &ToolContext, args: Value) -> Result<Value, ToolError> {
        let key = args["key"].as_str().unwrap_or_default();
        // A secret that a run read must not be left where its siblings, and the record, would keep it.
        let value = redact_text(args["value"].as_str().unwrap_or_default());
        let expected = args["expected_version"].as_u64().and_then(|v| u32::try_from(v).ok()).unwrap_or(0);
        let version = self
            .store
            .put_tree_note(&ctx.tenant, tree(ctx), key, &value, ctx.execution_id, expected, SystemClock.now())
            .await
            .map_err(failed)?;
        Ok(json!({"saved": key, "version": version}))
    }
}

fn spec(id: &str, name: &str, description: &str, schema: Value, read_only: bool) -> ToolSpec {
    let mut spec = ToolSpec::new(id, name, description, schema);
    // The notes belong to this piece of work and nothing outside it sees them, so writing one asks nobody.
    spec.annotations = ToolAnnotations { read_only, destructive: false, idempotent: read_only, open_world: false };
    spec
}

/// The three tools over a store.
pub fn scratch_tools(store: Arc<dyn ScratchStore>) -> Vec<Arc<dyn Tool>> {
    vec![
        Arc::new(ListScratch {
            spec: spec(
                "scratch.list",
                "List shared notes",
                "The notes shared by every agent working on this task: their names, versions and sizes.",
                json!({"type": "object", "properties": {}, "additionalProperties": false}),
                true,
            ),
            store: store.clone(),
        }),
        Arc::new(ReadScratch {
            spec: spec(
                "scratch.read",
                "Read a shared note",
                "Read one note shared by the agents working on this task.",
                json!({"type": "object", "properties": {"key": key_schema()}, "required": ["key"], "additionalProperties": false}),
                true,
            ),
            store: store.clone(),
        }),
        Arc::new(WriteScratch {
            spec: spec(
                "scratch.write",
                "Write a shared note",
                "Leave a note for the other agents working on this task. To change a note, pass the version you read as expected_version; for a new one, leave it out.",
                json!({"type": "object", "properties": {
                    "key": key_schema(),
                    "value": {"type": "string", "maxLength": MAX_TREE_NOTE},
                    "expected_version": {"type": "integer", "minimum": 0}
                }, "required": ["key", "value"], "additionalProperties": false}),
                false,
            ),
            store,
        }),
    ]
}
