//! The database schema, as numbered migrations. `PRAGMA user_version` holds the number applied so far.

use std::time::{Duration, Instant};

use rusqlite::{Connection, ErrorCode, TransactionBehavior};

/// Migrations in order. Never edit one that has shipped: add a new one.
const MIGRATIONS: &[&str] = &[
    // 1: the first schema. Whole records are stored as JSON next to the few columns that are queried.
    "
    CREATE TABLE executions (
        id TEXT PRIMARY KEY,
        tenant TEXT NOT NULL,
        conversation TEXT,
        state TEXT NOT NULL,
        version INTEGER NOT NULL,
        idempotency_key TEXT,
        created_at INTEGER NOT NULL,
        doc TEXT NOT NULL
    );
    CREATE UNIQUE INDEX executions_idempotency ON executions (tenant, idempotency_key) WHERE idempotency_key IS NOT NULL;
    CREATE INDEX executions_by_tenant ON executions (tenant, created_at DESC, id DESC);
    CREATE INDEX executions_by_state ON executions (state);

    CREATE TABLE events (
        seq INTEGER PRIMARY KEY AUTOINCREMENT,
        execution_id TEXT NOT NULL,
        at INTEGER NOT NULL,
        schema_version INTEGER NOT NULL,
        kind TEXT NOT NULL,
        payload TEXT NOT NULL
    );
    CREATE INDEX events_by_execution ON events (execution_id, seq);

    CREATE TABLE checkpoints (
        execution_id TEXT PRIMARY KEY,
        step INTEGER NOT NULL,
        created_at INTEGER NOT NULL,
        doc TEXT NOT NULL
    );

    CREATE TABLE tool_calls (
        execution_id TEXT NOT NULL,
        call_id TEXT NOT NULL,
        ord INTEGER NOT NULL,
        doc TEXT NOT NULL,
        PRIMARY KEY (execution_id, call_id)
    );

    CREATE TABLE approvals (
        id TEXT PRIMARY KEY,
        execution_id TEXT NOT NULL,
        ord INTEGER NOT NULL,
        doc TEXT NOT NULL
    );
    CREATE INDEX approvals_by_execution ON approvals (execution_id, ord);

    CREATE TABLE leases (
        execution_id TEXT PRIMARY KEY,
        owner TEXT NOT NULL,
        expires_at INTEGER NOT NULL
    );
    ",
    // 2: memory (Phase 3). One full-text table per corpus, so BM25 statistics never mix. Vectors are keyed by the hash of
    // the text, so the same text is never embedded twice. Written once, before the 0.3.0 release.
    "
    CREATE TABLE memory_items (
        id TEXT PRIMARY KEY,
        tenant TEXT NOT NULL,
        scope TEXT NOT NULL,
        scope_key TEXT NOT NULL DEFAULT '',
        kind TEXT NOT NULL,
        subject TEXT,
        content TEXT NOT NULL,
        content_hash TEXT NOT NULL,
        status TEXT NOT NULL,
        superseded_by TEXT,
        origin TEXT NOT NULL,
        created_at INTEGER NOT NULL,
        updated_at INTEGER NOT NULL,
        confirmed_at INTEGER NOT NULL,
        valid_until INTEGER,
        last_used_at INTEGER,
        use_count INTEGER NOT NULL DEFAULT 0
    );
    CREATE INDEX memory_by_scope ON memory_items (tenant, scope, scope_key, status);
    CREATE UNIQUE INDEX memory_dedupe ON memory_items (tenant, scope, scope_key, content_hash) WHERE status = 'active';
    CREATE INDEX memory_by_subject ON memory_items (tenant, scope, scope_key, subject) WHERE subject IS NOT NULL AND status = 'active';
    CREATE VIRTUAL TABLE memory_fts USING fts5(
        content, subject, content = 'memory_items', content_rowid = 'rowid',
        tokenize = \"unicode61 remove_diacritics 2 tokenchars '_'\"
    );
    CREATE TRIGGER memory_ai AFTER INSERT ON memory_items BEGIN
        INSERT INTO memory_fts (rowid, content, subject) VALUES (new.rowid, new.content, new.subject);
    END;
    CREATE TRIGGER memory_ad AFTER DELETE ON memory_items BEGIN
        INSERT INTO memory_fts (memory_fts, rowid, content, subject) VALUES ('delete', old.rowid, old.content, old.subject);
    END;
    CREATE TRIGGER memory_au AFTER UPDATE ON memory_items BEGIN
        INSERT INTO memory_fts (memory_fts, rowid, content, subject) VALUES ('delete', old.rowid, old.content, old.subject);
        INSERT INTO memory_fts (rowid, content, subject) VALUES (new.rowid, new.content, new.subject);
    END;

    CREATE TABLE knowledge_roots (
        id TEXT PRIMARY KEY,
        tenant TEXT NOT NULL,
        scope TEXT NOT NULL,
        scope_key TEXT NOT NULL DEFAULT '',
        path TEXT NOT NULL,
        include TEXT NOT NULL DEFAULT '[]',
        exclude TEXT NOT NULL DEFAULT '[]',
        max_file_bytes INTEGER NOT NULL,
        enabled INTEGER NOT NULL DEFAULT 1,
        auto_sync INTEGER NOT NULL DEFAULT 0,
        created_at INTEGER NOT NULL,
        last_sync_at INTEGER,
        last_sync TEXT
    );
    CREATE UNIQUE INDEX roots_by_path ON knowledge_roots (tenant, path);
    CREATE TABLE knowledge_documents (
        id TEXT PRIMARY KEY,
        root_id TEXT NOT NULL,
        rel_path TEXT NOT NULL,
        kind TEXT NOT NULL,
        size INTEGER NOT NULL,
        mtime_ns INTEGER NOT NULL,
        content_hash TEXT NOT NULL,
        status TEXT NOT NULL,
        error TEXT,
        chunks INTEGER NOT NULL DEFAULT 0,
        indexed_at INTEGER NOT NULL
    );
    CREATE UNIQUE INDEX documents_by_path ON knowledge_documents (root_id, rel_path);
    CREATE TABLE knowledge_chunks (
        id INTEGER PRIMARY KEY,
        document_id TEXT NOT NULL,
        ord INTEGER NOT NULL,
        text TEXT NOT NULL,
        text_hash TEXT NOT NULL,
        heading TEXT,
        line_start INTEGER,
        line_end INTEGER,
        page INTEGER,
        tokens INTEGER NOT NULL
    );
    CREATE INDEX chunks_by_document ON knowledge_chunks (document_id, ord);
    CREATE INDEX chunks_by_hash ON knowledge_chunks (text_hash);
    CREATE VIRTUAL TABLE chunks_fts USING fts5(
        text, heading, content = 'knowledge_chunks', content_rowid = 'id',
        tokenize = \"unicode61 remove_diacritics 2 tokenchars '_'\"
    );
    CREATE TRIGGER chunks_ai AFTER INSERT ON knowledge_chunks BEGIN
        INSERT INTO chunks_fts (rowid, text, heading) VALUES (new.id, new.text, new.heading);
    END;
    CREATE TRIGGER chunks_ad AFTER DELETE ON knowledge_chunks BEGIN
        INSERT INTO chunks_fts (chunks_fts, rowid, text, heading) VALUES ('delete', old.id, old.text, old.heading);
    END;

    CREATE TABLE operations (
        execution_id TEXT PRIMARY KEY,
        tenant TEXT NOT NULL,
        project TEXT,
        conversation TEXT,
        state TEXT NOT NULL,
        finished_at INTEGER NOT NULL,
        text TEXT NOT NULL,
        text_hash TEXT NOT NULL,
        doc TEXT NOT NULL
    );
    CREATE INDEX operations_by_tenant ON operations (tenant, finished_at DESC);
    CREATE VIRTUAL TABLE operations_fts USING fts5(
        text, content = 'operations', content_rowid = 'rowid',
        tokenize = \"unicode61 remove_diacritics 2 tokenchars '_'\"
    );
    CREATE TRIGGER operations_ai AFTER INSERT ON operations BEGIN
        INSERT INTO operations_fts (rowid, text) VALUES (new.rowid, new.text);
    END;
    CREATE TRIGGER operations_ad AFTER DELETE ON operations BEGIN
        INSERT INTO operations_fts (operations_fts, rowid, text) VALUES ('delete', old.rowid, old.text);
    END;

    CREATE TABLE vectors (
        model TEXT NOT NULL,
        text_hash TEXT NOT NULL,
        dims INTEGER NOT NULL,
        vector BLOB NOT NULL,
        PRIMARY KEY (model, text_hash)
    ) WITHOUT ROWID;

    CREATE TABLE context_snapshots (
        execution_id TEXT PRIMARY KEY,
        tenant TEXT NOT NULL,
        created_at INTEGER NOT NULL,
        doc TEXT NOT NULL
    );
    CREATE TABLE snapshot_items (
        execution_id TEXT NOT NULL,
        item TEXT NOT NULL,
        PRIMARY KEY (item, execution_id)
    ) WITHOUT ROWID;

    CREATE TABLE token_calibration (
        model TEXT PRIMARY KEY,
        factor REAL NOT NULL,
        samples INTEGER NOT NULL,
        updated_at INTEGER NOT NULL
    );
    CREATE TABLE memory_settings (
        tenant TEXT PRIMARY KEY,
        doc TEXT NOT NULL
    );
    ",
    // 3: integrations. MCP servers a person added, what was approved about each tool, and connections to services. No secret
    // is ever stored here: a server or connection only says that one is kept in the keychain.
    "
    CREATE TABLE mcp_servers (
        id TEXT PRIMARY KEY,
        tenant TEXT NOT NULL,
        name TEXT NOT NULL,
        enabled INTEGER NOT NULL,
        era TEXT,
        created_at INTEGER NOT NULL,
        updated_at INTEGER NOT NULL,
        doc TEXT NOT NULL
    );
    CREATE UNIQUE INDEX mcp_servers_by_name ON mcp_servers (tenant, name);

    CREATE TABLE mcp_tool_pins (
        server_id TEXT NOT NULL,
        tool TEXT NOT NULL,
        listed INTEGER NOT NULL,
        status TEXT NOT NULL,
        trust TEXT NOT NULL,
        approved_hash TEXT,
        approved TEXT,
        seen_hash TEXT NOT NULL,
        seen TEXT NOT NULL,
        approved_by TEXT,
        approved_at INTEGER,
        updated_at INTEGER NOT NULL,
        PRIMARY KEY (server_id, tool)
    ) WITHOUT ROWID;

    CREATE TABLE connections (
        id TEXT PRIMARY KEY,
        tenant TEXT NOT NULL,
        kind TEXT NOT NULL,
        name TEXT NOT NULL,
        settings TEXT NOT NULL,
        has_secret INTEGER NOT NULL,
        created_at INTEGER NOT NULL,
        updated_at INTEGER NOT NULL,
        test_at INTEGER,
        test_ok INTEGER,
        test_note TEXT
    );
    CREATE UNIQUE INDEX connections_by_name ON connections (tenant, name);
    ",
    // 4: agents. What an agent is, every version of it (immutable), the skills it can load, and how it was evaluated. The
    // executions table learns which agent a run came from; runs stored before this have none.
    "
    ALTER TABLE executions ADD COLUMN agent TEXT;
    CREATE INDEX executions_by_agent ON executions (tenant, agent, created_at DESC) WHERE agent IS NOT NULL;

    CREATE TABLE agents (
        id TEXT PRIMARY KEY,
        tenant TEXT NOT NULL,
        slug TEXT NOT NULL,
        current_version INTEGER NOT NULL,
        archived INTEGER NOT NULL DEFAULT 0,
        created_at INTEGER NOT NULL,
        updated_at INTEGER NOT NULL
    );
    CREATE UNIQUE INDEX agents_by_slug ON agents (tenant, slug);

    CREATE TABLE agent_versions (
        agent_id TEXT NOT NULL,
        version INTEGER NOT NULL,
        hash TEXT NOT NULL,
        note TEXT,
        created_at INTEGER NOT NULL,
        doc TEXT NOT NULL,
        PRIMARY KEY (agent_id, version)
    ) WITHOUT ROWID;

    CREATE TABLE skills (
        tenant TEXT NOT NULL,
        name TEXT NOT NULL,
        current_hash TEXT NOT NULL,
        updated_at INTEGER NOT NULL,
        PRIMARY KEY (tenant, name)
    ) WITHOUT ROWID;
    CREATE TABLE skill_versions (
        tenant TEXT NOT NULL,
        name TEXT NOT NULL,
        hash TEXT NOT NULL,
        imported_at INTEGER NOT NULL,
        doc TEXT NOT NULL,
        PRIMARY KEY (tenant, name, hash)
    ) WITHOUT ROWID;

    CREATE TABLE eval_cases (
        id TEXT PRIMARY KEY,
        tenant TEXT NOT NULL,
        agent_id TEXT NOT NULL,
        name TEXT NOT NULL,
        updated_at INTEGER NOT NULL,
        doc TEXT NOT NULL
    );
    CREATE UNIQUE INDEX eval_cases_by_name ON eval_cases (agent_id, name);
    CREATE TABLE eval_runs (
        id TEXT PRIMARY KEY,
        tenant TEXT NOT NULL,
        agent_id TEXT NOT NULL,
        version INTEGER NOT NULL,
        model TEXT NOT NULL,
        status TEXT NOT NULL,
        started_at INTEGER NOT NULL,
        doc TEXT NOT NULL
    );
    CREATE INDEX eval_runs_by_agent ON eval_runs (tenant, agent_id, started_at DESC);
    ",
    // 5: orchestration. Which execution started which, so a tree is a query and not a scan, and teams. Runs stored before this
    // have no parent unless their document says so; the columns are filled from the document.
    "
    ALTER TABLE executions ADD COLUMN parent TEXT;
    ALTER TABLE executions ADD COLUMN root TEXT;
    UPDATE executions SET parent = json_extract(doc, '$.parent'), root = json_extract(doc, '$.root');
    CREATE INDEX executions_by_parent ON executions (parent, created_at) WHERE parent IS NOT NULL;
    CREATE INDEX executions_by_root ON executions (root) WHERE root IS NOT NULL;

    CREATE TABLE teams (
        tenant TEXT NOT NULL,
        slug TEXT NOT NULL,
        updated_at INTEGER NOT NULL,
        doc TEXT NOT NULL,
        PRIMARY KEY (tenant, slug)
    ) WITHOUT ROWID;
    ",
    // 6: workflows. A workflow row holds the draft; published versions never change. A run keeps its whole record in `doc` with a
    // revision for optimistic writes; waits are the people and timers a run is stopped for.
    "
    CREATE TABLE workflows (
        id TEXT PRIMARY KEY,
        tenant TEXT NOT NULL,
        slug TEXT NOT NULL,
        enabled INTEGER NOT NULL DEFAULT 0,
        live_version INTEGER,
        created_at INTEGER NOT NULL,
        updated_at INTEGER NOT NULL,
        doc TEXT NOT NULL
    );
    CREATE UNIQUE INDEX workflows_by_slug ON workflows (tenant, slug);

    CREATE TABLE workflow_versions (
        workflow_id TEXT NOT NULL,
        version INTEGER NOT NULL,
        hash TEXT NOT NULL,
        note TEXT,
        created_at INTEGER NOT NULL,
        doc TEXT NOT NULL,
        PRIMARY KEY (workflow_id, version)
    ) WITHOUT ROWID;

    CREATE TABLE workflow_runs (
        id TEXT PRIMARY KEY,
        tenant TEXT NOT NULL,
        workflow_id TEXT NOT NULL,
        state TEXT NOT NULL,
        started_at INTEGER NOT NULL,
        revision INTEGER NOT NULL,
        doc TEXT NOT NULL
    );
    CREATE INDEX workflow_runs_by_workflow ON workflow_runs (tenant, workflow_id, started_at DESC);
    CREATE INDEX workflow_runs_by_state ON workflow_runs (tenant, state);

    CREATE TABLE workflow_waits (
        id TEXT PRIMARY KEY,
        tenant TEXT NOT NULL,
        run_id TEXT NOT NULL,
        status TEXT NOT NULL,
        due_at INTEGER,
        created_at INTEGER NOT NULL,
        doc TEXT NOT NULL
    );
    CREATE INDEX workflow_waits_by_status ON workflow_waits (tenant, status, created_at);
    CREATE INDEX workflow_waits_by_run ON workflow_waits (run_id);

    CREATE TABLE workflow_triggers (
        tenant TEXT NOT NULL,
        workflow_id TEXT NOT NULL,
        step TEXT NOT NULL,
        doc TEXT NOT NULL,
        PRIMARY KEY (tenant, workflow_id, step)
    ) WITHOUT ROWID;

    CREATE TABLE workflow_meta (
        tenant TEXT NOT NULL,
        key TEXT NOT NULL,
        value TEXT NOT NULL,
        PRIMARY KEY (tenant, key)
    ) WITHOUT ROWID;
    ",
    // 7: projects and tasks. A project and a task keep their whole record in `doc`; a task has a revision for optimistic writes and
    // the project holds the counter that numbers its tasks, so a key is never reused. `project_events` is the history.
    "
    CREATE TABLE projects (
        id TEXT PRIMARY KEY,
        tenant TEXT NOT NULL,
        key TEXT NOT NULL,
        archived INTEGER NOT NULL DEFAULT 0,
        next_task INTEGER NOT NULL DEFAULT 1,
        created_at INTEGER NOT NULL,
        updated_at INTEGER NOT NULL,
        doc TEXT NOT NULL
    );
    CREATE UNIQUE INDEX projects_by_key ON projects (tenant, key);

    CREATE TABLE tasks (
        id TEXT PRIMARY KEY,
        tenant TEXT NOT NULL,
        project_id TEXT NOT NULL,
        key TEXT NOT NULL,
        state TEXT NOT NULL,
        rank INTEGER NOT NULL,
        revision INTEGER NOT NULL,
        updated_at INTEGER NOT NULL,
        doc TEXT NOT NULL
    );
    CREATE UNIQUE INDEX tasks_by_key ON tasks (tenant, key);
    CREATE INDEX tasks_by_project ON tasks (tenant, project_id, rank);
    CREATE INDEX tasks_by_state ON tasks (tenant, state);

    CREATE TABLE project_events (
        tenant TEXT NOT NULL,
        project_id TEXT NOT NULL,
        seq INTEGER NOT NULL,
        task TEXT,
        at INTEGER NOT NULL,
        doc TEXT NOT NULL,
        PRIMARY KEY (project_id, seq)
    ) WITHOUT ROWID;
    CREATE INDEX project_events_by_task ON project_events (project_id, task, seq);
    ",
    // 8: the workforce. A worker, a report and an event keep their whole record in `doc`; the settings (with the departments) are
    // one record per tenant. A worker has a revision for optimistic writes, and the agent it is a record over is its key.
    "
    CREATE TABLE org_settings (
        tenant TEXT PRIMARY KEY,
        doc TEXT NOT NULL
    );

    CREATE TABLE workers (
        tenant TEXT NOT NULL,
        agent TEXT NOT NULL,
        revision INTEGER NOT NULL,
        hired_at INTEGER NOT NULL,
        doc TEXT NOT NULL,
        PRIMARY KEY (tenant, agent)
    ) WITHOUT ROWID;

    CREATE TABLE org_reports (
        id TEXT PRIMARY KEY,
        tenant TEXT NOT NULL,
        worker TEXT NOT NULL,
        status TEXT NOT NULL,
        started_at INTEGER NOT NULL,
        doc TEXT NOT NULL
    );
    CREATE INDEX org_reports_by_worker ON org_reports (tenant, worker, started_at DESC);
    CREATE INDEX org_reports_by_status ON org_reports (tenant, status);

    CREATE TABLE org_events (
        tenant TEXT NOT NULL,
        seq INTEGER NOT NULL,
        worker TEXT,
        at INTEGER NOT NULL,
        doc TEXT NOT NULL,
        PRIMARY KEY (tenant, seq)
    ) WITHOUT ROWID;
    CREATE INDEX org_events_by_worker ON org_events (tenant, worker, seq);
    ",
    // 9: the webhook deliveries a workflow has already received, by the sender's own delivery id, so a repeat is recognised.
    "
    CREATE TABLE workflow_deliveries (
        tenant TEXT NOT NULL,
        workflow_id TEXT NOT NULL,
        key TEXT NOT NULL,
        at INTEGER NOT NULL,
        PRIMARY KEY (tenant, workflow_id, key)
    ) WITHOUT ROWID;
    CREATE INDEX workflow_deliveries_by_time ON workflow_deliveries (tenant, workflow_id, at);
    ",
    // 10: the run list's filters read in the order the list is shown. A conversation's runs and the runs in one state had no index that
    // ended in the sort key, and an agent's index lacked the tie-break, so each of them read and sorted every match (found by `ranzip-bench`).
    "
    CREATE INDEX executions_by_conversation ON executions (tenant, conversation, created_at DESC, id DESC) WHERE conversation IS NOT NULL;
    CREATE INDEX executions_by_tenant_state ON executions (tenant, state, created_at DESC, id DESC);
    DROP INDEX executions_by_agent;
    CREATE INDEX executions_by_agent ON executions (tenant, agent, created_at DESC, id DESC) WHERE agent IS NOT NULL;
    ",
    // 11: past work belongs to the agent that did it when that agent has memory of its own (ADR-0026), so no other agent and no plain
    // run recalls it (audit finding F1). The records already stored take the agent from their execution, by the rule the run used.
    "
    ALTER TABLE operations ADD COLUMN agent TEXT;
    UPDATE operations SET agent = (
        SELECT e.agent FROM executions e
        WHERE e.id = operations.execution_id AND e.agent IS NOT NULL
          AND COALESCE(json_extract(e.doc, '$.agent.agent_memory'), 1) != 0
    );
    CREATE INDEX operations_by_agent ON operations (tenant, agent) WHERE agent IS NOT NULL;
    ",
    // 12: past work is written again. A record is made from its run, so nothing is lost: both programs write the ones that are missing
    // when they start. The records made before 0.11 kept tool arguments under key names such as `password` and credential shapes that
    // redaction did not know (audit findings F2 and F3), and only a new record is made with the new rules.
    "
    DELETE FROM operations;
    ",
    // 13: the settings that do not belong to one feature's own store (long conversations, retention, telemetry, reading scanned pages):
    // one record per tenant, written whole. A setting that is missing from a record reads with its default, so adding one needs no migration.
    "
    CREATE TABLE app_settings (
        tenant TEXT PRIMARY KEY,
        doc TEXT NOT NULL
    );
    ",
    // 14: retention. A run that retention compacted has lost its events, steps, approvals and recall and keeps its request, its answer, its
    // usage and its times; the flag says so, in the column (so a pass skips it) and in the record (so the screens can say it).
    "
    ALTER TABLE executions ADD COLUMN compacted INTEGER NOT NULL DEFAULT 0;
    ",
    // 15: the vector index. A counter that goes up whenever a piece of a document or a vector is added or removed, so the index of the document
    // vectors (a cache in a file next to the database, ADR-0047) knows when it no longer matches and is made again.
    "
    CREATE TABLE vector_generation (id INTEGER PRIMARY KEY CHECK (id = 1), n INTEGER NOT NULL);
    INSERT INTO vector_generation (id, n) VALUES (1, 0);
    CREATE TRIGGER vector_generation_chunk_added AFTER INSERT ON knowledge_chunks BEGIN UPDATE vector_generation SET n = n + 1 WHERE id = 1; END;
    CREATE TRIGGER vector_generation_chunk_removed AFTER DELETE ON knowledge_chunks BEGIN UPDATE vector_generation SET n = n + 1 WHERE id = 1; END;
    CREATE TRIGGER vector_generation_vector_added AFTER INSERT ON vectors BEGIN UPDATE vector_generation SET n = n + 1 WHERE id = 1; END;
    CREATE TRIGGER vector_generation_vector_removed AFTER DELETE ON vectors BEGIN UPDATE vector_generation SET n = n + 1 WHERE id = 1; END;
    ",
    // 16: a folder of documents can be watched for changes while the app runs (ADR-0048). Folders that were there before are not: a person turns it on.
    "
    ALTER TABLE knowledge_roots ADD COLUMN watch INTEGER NOT NULL DEFAULT 0;
    ",
    // 17: a local MCP server has a sandbox (ADR-0050). Servers that were there before have none recorded and keep running as before until a
    // person chooses; the version bump also keeps an older Ranzip, which would ignore the column and run them unconfined, from opening this data.
    "
    ALTER TABLE mcp_servers ADD COLUMN sandbox TEXT;
    ",
    // 18: the notebook the runs of a tree share (ADR-0059).
    "
    CREATE TABLE tree_notes (
        tenant TEXT NOT NULL,
        root TEXT NOT NULL,
        key TEXT NOT NULL,
        value TEXT NOT NULL,
        author TEXT NOT NULL,
        version INTEGER NOT NULL,
        updated_at INTEGER NOT NULL,
        PRIMARY KEY (tenant, root, key)
    ) STRICT;
    ",
    // 19: versions of teams (ADR-0060). Every team that was there before starts at version 1, which is what it is now.
    "
    CREATE TABLE team_versions (
        tenant TEXT NOT NULL,
        slug TEXT NOT NULL,
        version INTEGER NOT NULL,
        note TEXT,
        created_at INTEGER NOT NULL,
        doc TEXT NOT NULL,
        PRIMARY KEY (tenant, slug, version)
    ) WITHOUT ROWID;
    INSERT INTO team_versions (tenant, slug, version, note, created_at, doc)
        SELECT tenant, slug, 1, NULL, updated_at, doc FROM teams;
    ",
    // 20: a person's agreement to the packages of one version of a skill (ADR-0064). Nothing was approved before.
    "
    CREATE TABLE skill_approvals (
        tenant TEXT NOT NULL,
        hash TEXT NOT NULL,
        approved_by TEXT NOT NULL,
        approved_at INTEGER NOT NULL,
        PRIMARY KEY (tenant, hash)
    ) WITHOUT ROWID;
    ",
    // 21: no table changes. Records may now hold what an older Ranzip cannot read (custom lanes, period budgets, steps that
    // make tasks or run workflows), so an older one must refuse the database rather than fail on a record.
    "-- records only",
    // 22: connections to model providers (ADR-0073). Accounts hold what a person chose for a provider, never a secret: that
    // is in the keychain under the account's id. The model list a local server gave last is kept for while it is off.
    // A command that prints a key is approved by the hash of its exact arguments.
    "
    CREATE TABLE provider_accounts (
        id TEXT PRIMARY KEY,
        provider TEXT NOT NULL,
        label TEXT NOT NULL,
        method TEXT NOT NULL,
        detail TEXT NOT NULL,
        active INTEGER NOT NULL,
        created_at INTEGER NOT NULL,
        last_used_at INTEGER
    ) STRICT;
    CREATE UNIQUE INDEX provider_accounts_label ON provider_accounts (provider, label);
    CREATE UNIQUE INDEX provider_accounts_one_active ON provider_accounts (provider) WHERE active = 1;

    CREATE TABLE provider_models_cache (
        provider TEXT PRIMARY KEY,
        fetched_at INTEGER NOT NULL,
        models TEXT NOT NULL
    ) STRICT;

    CREATE TABLE approved_commands (
        hash TEXT PRIMARY KEY,
        provider TEXT NOT NULL,
        approved_at INTEGER NOT NULL
    ) STRICT;
    ",
    // 23: agents under a person's control (ADR-0083 to 0086). A run somebody deleted keeps a row without its content, so
    // that spend and budgets stay as they were (`erased`). Pictures of agents are kept by their hash. A conversation may
    // be given a name. Memory that learns records what each change came from, which memories are related, and what each
    // learning pass did and cost.
    "
    ALTER TABLE executions ADD COLUMN erased INTEGER NOT NULL DEFAULT 0;

    CREATE TABLE avatar_images (
        tenant TEXT NOT NULL,
        hash TEXT NOT NULL,
        mime TEXT NOT NULL,
        bytes BLOB NOT NULL,
        created_at INTEGER NOT NULL,
        PRIMARY KEY (tenant, hash)
    ) STRICT;

    CREATE TABLE conversation_titles (
        tenant TEXT NOT NULL,
        conversation TEXT NOT NULL,
        title TEXT NOT NULL,
        PRIMARY KEY (tenant, conversation)
    ) STRICT, WITHOUT ROWID;

    CREATE TABLE memory_links (
        tenant TEXT NOT NULL,
        from_id TEXT NOT NULL,
        to_id TEXT NOT NULL,
        created_at INTEGER NOT NULL,
        PRIMARY KEY (tenant, from_id, to_id)
    ) STRICT, WITHOUT ROWID;
    CREATE INDEX memory_links_by_target ON memory_links (tenant, to_id);

    CREATE TABLE memory_changes (
        seq INTEGER PRIMARY KEY AUTOINCREMENT,
        tenant TEXT NOT NULL,
        item TEXT NOT NULL,
        kind TEXT NOT NULL,
        execution_id TEXT,
        at INTEGER NOT NULL
    ) STRICT;
    CREATE INDEX memory_changes_by_item ON memory_changes (tenant, item);

    CREATE TABLE learning_runs (
        execution_id TEXT PRIMARY KEY,
        tenant TEXT NOT NULL,
        agent TEXT NOT NULL,
        at INTEGER NOT NULL,
        model TEXT NOT NULL,
        cost_micros INTEGER NOT NULL,
        added INTEGER NOT NULL,
        reinforced INTEGER NOT NULL,
        corrected INTEGER NOT NULL,
        waiting INTEGER NOT NULL,
        error TEXT
    ) STRICT;
    CREATE INDEX learning_runs_by_time ON learning_runs (tenant, at DESC);
    CREATE INDEX learning_runs_by_agent ON learning_runs (tenant, agent, at DESC);
    ",
    // 24: a run of a workflow somebody deleted keeps a row without its content, for the budget of its period and so that its
    // trigger does not start it again (ADR-0086).
    "
    ALTER TABLE workflow_runs ADD COLUMN erased INTEGER NOT NULL DEFAULT 0;
    ",
    // 25: until now the runs' own connection did not overwrite what it freed. The file is rewritten once (see `scrub`), so
    // that a run deleted from here on leaves no earlier copy of itself in free space.
    "
    CREATE TABLE upkeep (task TEXT PRIMARY KEY) STRICT, WITHOUT ROWID;
    INSERT INTO upkeep (task) VALUES ('scrub');
    ",
    // 26: the plans the assistant proposed and how far each got (ADR-0090). A plan holds text of the conversation it came
    // from, so it goes with that conversation and with the run that proposed it. Older builds must not open the database: they
    // would delete a run and leave its plans behind.
    "
    CREATE TABLE plans (
        id TEXT PRIMARY KEY,
        tenant TEXT NOT NULL,
        conversation TEXT NOT NULL,
        proposed_by TEXT NOT NULL,
        status TEXT NOT NULL,
        created_at INTEGER NOT NULL,
        revision INTEGER NOT NULL,
        doc TEXT NOT NULL
    ) STRICT;
    CREATE INDEX plans_by_time ON plans (tenant, created_at DESC);
    CREATE INDEX plans_by_conversation ON plans (tenant, conversation, created_at DESC);
    CREATE INDEX plans_by_run ON plans (proposed_by);
    ",
    // 27: the pieces of work agents do for a person (ADR-0092): a goal, the envelope that was approved, the rounds, the questions and
    // the deliverable, and a journal that is only ever added to. A piece of work outlives the conversation that started it. Older
    // builds must not open the database: they would not know to wait for a round.
    "
    CREATE TABLE works (
        id TEXT PRIMARY KEY,
        tenant TEXT NOT NULL,
        conversation TEXT,
        status TEXT NOT NULL,
        created_at INTEGER NOT NULL,
        revision INTEGER NOT NULL,
        doc TEXT NOT NULL
    ) STRICT;
    CREATE INDEX works_by_time ON works (tenant, created_at DESC);
    CREATE INDEX works_by_status ON works (tenant, status);
    CREATE INDEX works_by_conversation ON works (tenant, conversation);
    CREATE TABLE work_events (
        work TEXT NOT NULL,
        seq INTEGER NOT NULL,
        at INTEGER NOT NULL,
        kind TEXT NOT NULL,
        text TEXT NOT NULL,
        PRIMARY KEY (work, seq)
    ) STRICT, WITHOUT ROWID;
    ",
    // 28: what each model response cost and what became of each delegated task (ADR-0099). Numbers and ids only, never text, so
    // erasing a run leaves nothing of what it said. The rows are written in the same transaction as the event they come from; the
    // ones for runs that already exist are made here from their events and marked `backfilled`, because a run whose events were
    // compacted away cannot give them back. Older builds must not open the database: they would delete a run and leave its rows.
    r#"
    CREATE TABLE model_usage (
        execution_id TEXT NOT NULL,
        seq INTEGER NOT NULL,
        tenant TEXT NOT NULL,
        root TEXT NOT NULL,
        root_agent TEXT,
        agent TEXT,
        team TEXT,
        work TEXT,
        project TEXT,
        activity TEXT,
        model TEXT NOT NULL,
        provider TEXT NOT NULL,
        class TEXT,
        input_tokens INTEGER NOT NULL,
        output_tokens INTEGER NOT NULL,
        cost_micros INTEGER NOT NULL,
        at INTEGER NOT NULL,
        eval INTEGER NOT NULL DEFAULT 0,
        backfilled INTEGER NOT NULL DEFAULT 0,
        PRIMARY KEY (execution_id, seq)
    ) STRICT, WITHOUT ROWID;
    CREATE INDEX model_usage_by_time ON model_usage (tenant, at);
    CREATE INDEX model_usage_by_root ON model_usage (root);
    CREATE INDEX model_usage_by_agent ON model_usage (tenant, agent, at);
    CREATE INDEX model_usage_by_root_agent ON model_usage (tenant, root_agent, at);
    CREATE TABLE assignments (
        child TEXT PRIMARY KEY,
        tenant TEXT NOT NULL,
        root TEXT NOT NULL,
        parent TEXT NOT NULL,
        agent TEXT,
        team TEXT,
        work TEXT,
        project TEXT,
        activity TEXT,
        kind TEXT,
        complexity TEXT,
        risk TEXT,
        class TEXT,
        model TEXT,
        attempt INTEGER NOT NULL,
        outcome TEXT NOT NULL,
        failure_kind TEXT,
        limit_kind TEXT,
        escalated_from TEXT,
        cost_micros INTEGER NOT NULL,
        started_at INTEGER NOT NULL,
        ended_at INTEGER,
        eval INTEGER NOT NULL DEFAULT 0,
        backfilled INTEGER NOT NULL DEFAULT 0
    ) STRICT, WITHOUT ROWID;
    CREATE INDEX assignments_by_time ON assignments (tenant, started_at);
    CREATE INDEX assignments_by_root ON assignments (root);
    CREATE INDEX assignments_by_escalation ON assignments (escalated_from) WHERE escalated_from IS NOT NULL;
    CREATE TEMP TABLE ledger_runs AS
        SELECT id, tenant, COALESCE(root, id) AS top, parent, state, created_at,
               json_extract(doc, '$.agent.slug') AS agent, json_extract(doc, '$.agent.team') AS team,
               json_extract(doc, '$.request.metadata."work"') AS work, json_extract(doc, '$.request.metadata."project"') AS project,
               json_extract(doc, '$.request.metadata."alloc.activity"') AS activity,
               json_extract(doc, '$.request.metadata."alloc.class"') AS class,
               json_extract(doc, '$.request.metadata."alloc.kind"') AS kind,
               json_extract(doc, '$.request.metadata."alloc.complexity"') AS complexity,
               json_extract(doc, '$.request.metadata."alloc.risk"') AS risk,
               json_extract(doc, '$.request.metadata."alloc.tries"') AS tries,
               json_extract(doc, '$.request.metadata."alloc.escalated_from"') AS escalated_from,
               json_extract(doc, '$.request.metadata."ranzip.eval"') IS NOT NULL AS eval,
               json_extract(doc, '$.request.model') AS model, json_extract(doc, '$.failure.kind') AS failure_kind,
               json_extract(doc, '$.failure.limit') AS limit_kind, json_extract(doc, '$.usage.cost_micros') AS cost,
               json_extract(doc, '$.updated_at') AS updated_at
        FROM executions WHERE json_valid(doc);
    INSERT OR IGNORE INTO model_usage
        (execution_id, seq, tenant, root, root_agent, agent, team, work, project, activity, model, provider, class,
         input_tokens, output_tokens, cost_micros, at, eval, backfilled)
    SELECT e.execution_id, e.seq, x.tenant, x.top, r.agent, x.agent, x.team, x.work, x.project, x.activity,
           COALESCE(json_extract(e.payload, '$.model'), ''), COALESCE(json_extract(e.payload, '$.provider'), ''), x.class,
           COALESCE(json_extract(e.payload, '$.usage.input_tokens'), 0),
           COALESCE(json_extract(e.payload, '$.usage.output_tokens'), 0),
           COALESCE(json_extract(e.payload, '$.usage.cost_micros'), 0),
           e.at, x.eval, 1
    FROM events e JOIN ledger_runs x ON x.id = e.execution_id
    LEFT JOIN ledger_runs r ON r.id = x.top
    WHERE e.kind = 'execution.model.responded' AND json_valid(e.payload);
    INSERT OR IGNORE INTO assignments
        (child, tenant, root, parent, agent, team, work, project, activity, kind, complexity, risk, class, model, attempt,
         outcome, failure_kind, limit_kind, escalated_from, cost_micros, started_at, ended_at, eval, backfilled)
    SELECT x.id, x.tenant, x.top, x.parent, x.agent, x.team, x.work, x.project, x.activity, x.kind, x.complexity, x.risk, x.class,
           NULLIF(x.model, ''), MAX(0, MIN(1000, COALESCE(CAST(x.tries AS INTEGER), 0))) + 1,
           x.state, x.failure_kind, x.limit_kind, x.escalated_from, COALESCE(x.cost, 0), x.created_at,
           CASE WHEN x.state IN ('completed', 'failed', 'cancelled') THEN x.updated_at END, x.eval, 1
    FROM ledger_runs x WHERE x.parent IS NOT NULL;
    DROP TABLE ledger_runs;
    "#,
    // 29: the outbox of a work (ADR-0103): what the agents asked to do that leaves the computer, kept exactly as asked until a person
    // sends it or throws it away. One row per call of a run (a call that is queued again, after a crash, is the same row). The state
    // is a column of its own so that "send" can be one conditional update that only one caller wins; the rest is the record.
    r#"
    CREATE TABLE outbox (
        id TEXT PRIMARY KEY,
        tenant TEXT NOT NULL,
        work TEXT NOT NULL,
        execution TEXT NOT NULL,
        call_id TEXT NOT NULL,
        state TEXT NOT NULL,
        queued_at INTEGER NOT NULL,
        doc TEXT NOT NULL,
        UNIQUE (execution, call_id)
    ) STRICT;
    CREATE INDEX outbox_by_work ON outbox (tenant, work, queued_at);
    "#,
    // 30: no table changes. A work may now be in a stage before its build (ADR-0105), with the envelope of its build waiting in the
    // record as a proposal; an older Ranzip would read it as an ordinary work, so it must refuse the database instead.
    "-- records only",
    // 31: images shown to models (ADR-0107). A message holds the hash of an image; the bytes are kept here once, by tenant and hash.
    // Pruned by age and by total size when one is added.
    "
    CREATE TABLE images (
        tenant TEXT NOT NULL,
        hash TEXT NOT NULL,
        mime TEXT NOT NULL,
        bytes BLOB NOT NULL,
        created_at INTEGER NOT NULL,
        PRIMARY KEY (tenant, hash)
    ) STRICT;
    CREATE INDEX images_by_age ON images (tenant, created_at);
    ",
    // 32: no table changes. A task may say which task of a work's plan it mirrors (ADR-0112), and a work may hold a plan and the
    // architecture stage (ADR-0111). An older Ranzip refuses the unknown field of a task, so it must refuse the database instead.
    "-- records only",
];

/// The newest schema version this build knows.
pub const LATEST: u32 = MIGRATIONS.len() as u32;

/// Switch a database file to WAL. SQLite refuses at once while another program holds the file, whatever the busy timeout says,
/// which happens when two programs open it for the first time together; so it is asked again for a while.
pub(crate) fn use_wal(conn: &Connection) -> rusqlite::Result<()> {
    let until = Instant::now() + Duration::from_secs(5);
    loop {
        match conn.pragma_update(None, "journal_mode", "WAL") {
            Err(error) if error.sqlite_error_code() == Some(ErrorCode::DatabaseBusy) && Instant::now() < until => {
                std::thread::sleep(Duration::from_millis(10));
            }
            done => return done,
        }
    }
}

/// Bring the database up to date. Refuses a database made by a newer Ranzip, because it could damage it.
pub fn migrate(conn: &mut Connection) -> Result<(), String> {
    let current: u32 = conn.pragma_query_value(None, "user_version", |row| row.get(0)).map_err(|e| e.to_string())?;
    if current > LATEST {
        return Err(format!(
            "This database was made by a newer version of Ranzip (schema {current}; this one understands up to {LATEST}). Update Ranzip to open it."
        ));
    }
    // A database that already holds something is copied before it changes (ADR-0115). A new one has nothing to go back to.
    if current > 0 && current < LATEST {
        crate::schema_copy::before_upgrade(conn)?;
    }
    for (index, sql) in MIGRATIONS.iter().enumerate().skip(current as usize) {
        let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate).map_err(|e| e.to_string())?;
        // Another program may have taken this step while this one waited for the lock.
        let done: u32 = tx.pragma_query_value(None, "user_version", |row| row.get(0)).map_err(|e| e.to_string())?;
        if done > index as u32 {
            continue;
        }
        tx.execute_batch(sql).map_err(|e| format!("migration {} failed: {e}", index + 1))?;
        tx.pragma_update(None, "user_version", index as u32 + 1).map_err(|e| e.to_string())?;
        tx.commit().map_err(|e| e.to_string())?;
    }
    if let Err(error) = scrub(conn) {
        // Another program holds the file, or the disk is short of room: the next one to open it tries again.
        tracing::warn!(%error, "the free space of the database could not be cleaned yet");
    }
    Ok(())
}

/// Rewrite the file once, when schema 25 asked for it, so nothing is left in its free space. Rewriting may renumber rows, so
/// the full-text indexes that point at rows by number are built again; the task is crossed off only after that.
fn scrub(conn: &mut Connection) -> rusqlite::Result<()> {
    let wanted: bool =
        conn.query_row("SELECT EXISTS (SELECT 1 FROM upkeep WHERE task = 'scrub')", [], |row| row.get(0))?;
    if !wanted {
        return Ok(());
    }
    conn.execute_batch("VACUUM")?;
    let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
    tx.execute_batch(
        "INSERT INTO memory_fts (memory_fts) VALUES ('rebuild');
         INSERT INTO operations_fts (operations_fts) VALUES ('rebuild');
         DELETE FROM upkeep WHERE task = 'scrub';",
    )?;
    tx.commit()?;
    // The log still holds the pages as they were. A reader holding it only puts this off.
    let _ = conn.query_row("PRAGMA wal_checkpoint(TRUNCATE)", [], |_| Ok(()));
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A database as an earlier version left it, at `schema`, with one run in it.
    fn older(path: &std::path::Path, schema: usize) {
        let conn = Connection::open(path).unwrap();
        for (index, sql) in MIGRATIONS.iter().enumerate().take(schema) {
            conn.execute_batch(sql).unwrap();
            conn.pragma_update(None, "user_version", index as u32 + 1).unwrap();
        }
        conn.execute(
            "INSERT INTO executions (id, tenant, conversation, state, version, idempotency_key, created_at, doc) VALUES ('kept','local','c1','completed',1,NULL,1,'{}')",
            [],
        )
        .unwrap();
    }

    fn open(path: &std::path::Path) -> Result<(), String> {
        let mut conn = Connection::open(path).unwrap();
        conn.busy_timeout(Duration::from_secs(5)).unwrap();
        super::use_wal(&conn).unwrap();
        migrate(&mut conn)
    }

    fn runs(path: &std::path::Path) -> (u32, i64) {
        let conn = Connection::open(path).unwrap();
        (version(&conn), conn.query_row("SELECT COUNT(*) FROM executions", [], |r| r.get(0)).unwrap())
    }

    fn files(dir: &std::path::Path) -> Vec<String> {
        let mut names: Vec<String> =
            std::fs::read_dir(dir).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().into_owned()).collect();
        names.retain(|n| !n.ends_with("-wal") && !n.ends_with("-shm"));
        names.sort();
        names
    }

    const BEFORE: u32 = LATEST - 1;

    #[test]
    fn a_database_is_copied_before_it_is_upgraded_and_the_copy_is_the_way_back() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("ranzip.sqlite");
        older(&path, BEFORE as usize);
        open(&path).unwrap();
        let copy = dir.path().join(format!("ranzip.sqlite.schema-{BEFORE}.bak"));
        assert_eq!(files(dir.path()), ["ranzip.sqlite".to_string(), format!("ranzip.sqlite.schema-{BEFORE}.bak")]);
        assert_eq!(runs(&copy), (BEFORE, 1), "the copy is the database as it was");
        assert_eq!(runs(&path), (LATEST, 1));
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(std::fs::metadata(&copy).unwrap().permissions().mode() & 0o777, 0o600);
        }
        // The way back: the copy takes the place of the database, without the log of the newer one.
        for name in ["ranzip.sqlite-wal", "ranzip.sqlite-shm"] {
            let _ = std::fs::remove_file(dir.path().join(name));
        }
        std::fs::rename(&copy, &path).unwrap();
        assert_eq!(runs(&path), (BEFORE, 1));
        open(&path).unwrap();
        assert_eq!(runs(&path), (LATEST, 1));
        assert!(copy.exists(), "upgrading again copies again");
    }

    #[test]
    fn a_new_database_and_one_that_is_up_to_date_are_not_copied() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("ranzip.sqlite");
        open(&path).unwrap();
        open(&path).unwrap();
        assert_eq!(files(dir.path()), ["ranzip.sqlite"]);
    }

    #[test]
    fn without_a_copy_the_database_is_not_upgraded() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("ranzip.sqlite");
        older(&path, BEFORE as usize);
        // Something in the way of the copy, as a full disk or a folder that cannot be written would be.
        let blocked = dir.path().join(format!("ranzip.sqlite.schema-{BEFORE}.bak"));
        std::fs::create_dir_all(blocked.join("in-the-way")).unwrap();
        let refused = open(&path).unwrap_err();
        assert!(refused.contains("nothing was changed"), "{refused}");
        assert_eq!(runs(&path), (BEFORE, 1));
        assert!(!files(dir.path()).iter().any(|n| n.ends_with(".part")), "{:?}", files(dir.path()));
    }

    #[test]
    fn two_programs_upgrading_together_leave_a_copy_of_the_database_as_it_was() {
        for _ in 0..10 {
            let dir = tempfile::tempdir().unwrap();
            let path = dir.path().join("ranzip.sqlite");
            older(&path, BEFORE as usize);
            std::thread::scope(|scope| {
                let both = [scope.spawn(|| open(&path)), scope.spawn(|| open(&path))];
                for one in both {
                    one.join().unwrap().unwrap();
                }
            });
            assert_eq!(runs(&dir.path().join(format!("ranzip.sqlite.schema-{BEFORE}.bak"))), (BEFORE, 1));
        }
    }

    fn version(conn: &Connection) -> u32 {
        conn.pragma_query_value(None, "user_version", |row| row.get(0)).unwrap()
    }

    #[test]
    fn what_earlier_versions_left_in_free_space_is_cleaned_once_and_search_still_works() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("ranzip.sqlite");
        let marker = "wombat-sixty-marker";
        let found = |bytes: &[u8]| bytes.windows(marker.len()).any(|w| w == marker.as_bytes());
        {
            let conn = Connection::open(&path).unwrap();
            conn.pragma_update(None, "secure_delete", "OFF").unwrap();
            for (index, sql) in MIGRATIONS.iter().enumerate().take(24) {
                conn.execute_batch(sql).unwrap();
                conn.pragma_update(None, "user_version", index as u32 + 1).unwrap();
            }
            for (id, content) in [("a", format!("{marker} was here")), ("b", "the heron stays".to_string())] {
                conn.execute(
                    "INSERT INTO memory_items (id, tenant, scope, kind, content, content_hash, status, origin, created_at, updated_at, confirmed_at)
                     VALUES (?1,'local','global','fact',?2,?1,'active','{}',1,1,1)",
                    rusqlite::params![id, content],
                )
                .unwrap();
            }
            conn.execute("DELETE FROM memory_items WHERE id = 'a'", []).unwrap();
            conn.execute_batch("INSERT INTO memory_fts (memory_fts) VALUES ('optimize')").unwrap();
        }
        assert!(found(&std::fs::read(&path).unwrap()), "an earlier version leaves the copy behind");

        let mut conn = Connection::open(&path).unwrap();
        super::use_wal(&conn).unwrap();
        conn.pragma_update(None, "secure_delete", "ON").unwrap();
        migrate(&mut conn).unwrap();

        assert_eq!(version(&conn), LATEST);
        for name in ["ranzip.sqlite", "ranzip.sqlite-wal"] {
            assert!(!std::fs::read(dir.path().join(name)).is_ok_and(|bytes| found(&bytes)), "{name}");
        }
        let text: String = conn
            .query_row(
                "SELECT m.content FROM memory_fts JOIN memory_items m ON m.rowid = memory_fts.rowid WHERE memory_fts MATCH 'heron'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(text, "the heron stays");
        let left: i64 = conn.query_row("SELECT COUNT(*) FROM upkeep", [], |r| r.get(0)).unwrap();
        assert_eq!(left, 0, "it is done once");
    }

    #[test]
    fn a_database_of_schema_22_upgrades_and_no_run_starts_erased() {
        let mut conn = Connection::open_in_memory().unwrap();
        for (index, sql) in MIGRATIONS.iter().enumerate().take(22) {
            conn.execute_batch(sql).unwrap();
            conn.pragma_update(None, "user_version", index as u32 + 1).unwrap();
        }
        conn.execute(
            "INSERT INTO executions (id, tenant, conversation, state, version, idempotency_key, created_at, doc) VALUES ('e1','local','c1','completed',1,NULL,1,'{}')",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO memory_items (id, tenant, scope, scope_key, kind, content, content_hash, status, origin, created_at, updated_at, confirmed_at) VALUES ('m1','local','global','','fact','Likes tea','h','active','{}',1,1,1)",
            [],
        )
        .unwrap();
        migrate(&mut conn).unwrap();
        assert_eq!(version(&conn), LATEST);
        let (erased, conversation): (i64, Option<String>) = conn
            .query_row("SELECT erased, conversation FROM executions WHERE id = 'e1'", [], |r| {
                Ok((r.get(0)?, r.get(1)?))
            })
            .unwrap();
        assert_eq!((erased, conversation.as_deref()), (0, Some("c1")), "a run that was there before is whole");
        let memories: u32 = conn.query_row("SELECT COUNT(*) FROM memory_items", [], |r| r.get(0)).unwrap();
        assert_eq!(memories, 1);
        let tables: u32 = conn
            .query_row("SELECT COUNT(*) FROM sqlite_master WHERE type = 'table' AND name IN ('avatar_images','conversation_titles','memory_links','memory_changes','learning_runs')", [], |r| r.get(0))
            .unwrap();
        assert_eq!(tables, 5);
    }

    #[test]
    fn a_database_of_schema_23_upgrades_and_no_workflow_run_starts_erased() {
        let mut conn = Connection::open_in_memory().unwrap();
        for (index, sql) in MIGRATIONS.iter().enumerate().take(23) {
            conn.execute_batch(sql).unwrap();
            conn.pragma_update(None, "user_version", index as u32 + 1).unwrap();
        }
        conn.execute(
            "INSERT INTO workflow_runs (id, tenant, workflow_id, state, started_at, revision, doc) VALUES ('r1','local','w1','completed',1,0,'{}')",
            [],
        )
        .unwrap();
        migrate(&mut conn).unwrap();
        assert_eq!(version(&conn), LATEST);
        let erased: i64 = conn.query_row("SELECT erased FROM workflow_runs WHERE id = 'r1'", [], |r| r.get(0)).unwrap();
        assert_eq!(erased, 0, "a run that was there before is whole");
    }

    #[test]
    fn a_database_of_version_0_5_upgrades_to_trees_and_teams_and_fills_the_parent_from_the_document() {
        let mut conn = Connection::open_in_memory().unwrap();
        for (index, sql) in MIGRATIONS.iter().enumerate().take(4) {
            conn.execute_batch(sql).unwrap();
            conn.pragma_update(None, "user_version", index as u32 + 1).unwrap();
        }
        for (id, doc) in [("e1", "{}"), ("e2", r#"{"parent":"e1","root":"e1"}"#)] {
            conn.execute(
                "INSERT INTO executions (id, tenant, conversation, state, version, idempotency_key, created_at, doc) VALUES (?1,'local',NULL,'completed',1,NULL,1,?2)",
                rusqlite::params![id, doc],
            )
            .unwrap();
        }
        migrate(&mut conn).unwrap();
        assert_eq!(version(&conn), LATEST);
        let rows: Vec<(String, Option<String>, Option<String>)> = conn
            .prepare("SELECT id, parent, root FROM executions ORDER BY id")
            .unwrap()
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
            .unwrap()
            .map(Result::unwrap)
            .collect();
        assert_eq!(rows[0], ("e1".into(), None, None));
        assert_eq!(rows[1], ("e2".into(), Some("e1".into()), Some("e1".into())));
        let teams: u32 = conn
            .query_row("SELECT COUNT(*) FROM sqlite_master WHERE type = 'table' AND name = 'teams'", [], |r| r.get(0))
            .unwrap();
        assert_eq!(teams, 1);
    }

    #[test]
    fn a_database_of_version_0_4_upgrades_to_agents_and_keeps_its_runs() {
        let mut conn = Connection::open_in_memory().unwrap();
        for (index, sql) in MIGRATIONS.iter().enumerate().take(3) {
            conn.execute_batch(sql).unwrap();
            conn.pragma_update(None, "user_version", index as u32 + 1).unwrap();
        }
        conn.execute(
            "INSERT INTO executions (id, tenant, conversation, state, version, idempotency_key, created_at, doc) VALUES ('e1','local',NULL,'completed',1,NULL,1,'{}')",
            [],
        )
        .unwrap();
        migrate(&mut conn).unwrap();
        assert_eq!(version(&conn), LATEST);
        let (count, agent): (u32, Option<String>) =
            conn.query_row("SELECT COUNT(*), MAX(agent) FROM executions", [], |r| Ok((r.get(0)?, r.get(1)?))).unwrap();
        assert_eq!((count, agent), (1, None), "the old run stays, with no agent");
        let tables: u32 = conn
            .query_row("SELECT COUNT(*) FROM sqlite_master WHERE type = 'table' AND name IN ('agents','agent_versions','skills','skill_versions','eval_cases','eval_runs')", [], |r| r.get(0))
            .unwrap();
        assert_eq!(tables, 6);
    }

    #[test]
    fn a_new_database_is_brought_to_the_latest_version_and_migrating_again_changes_nothing() {
        let mut conn = Connection::open_in_memory().unwrap();
        migrate(&mut conn).unwrap();
        assert_eq!(version(&conn), LATEST);
        migrate(&mut conn).unwrap();
        assert_eq!(version(&conn), LATEST);
        let tables: u32 = conn
            .query_row("SELECT COUNT(*) FROM sqlite_master WHERE type = 'table' AND name IN ('executions','events','checkpoints','tool_calls','approvals','leases')", [], |r| r.get(0))
            .unwrap();
        assert_eq!(tables, 6);
        let memory: u32 = conn
            .query_row("SELECT COUNT(*) FROM sqlite_master WHERE type = 'table' AND name IN ('memory_items','knowledge_roots','knowledge_documents','knowledge_chunks','operations','vectors','context_snapshots','snapshot_items','token_calibration','memory_settings','memory_fts','chunks_fts','operations_fts')", [], |r| r.get(0))
            .unwrap();
        assert_eq!(memory, 13, "FTS5 is compiled into the bundled SQLite on every platform");
        let integrations: u32 = conn
            .query_row("SELECT COUNT(*) FROM sqlite_master WHERE type = 'table' AND name IN ('mcp_servers','mcp_tool_pins','connections')", [], |r| r.get(0))
            .unwrap();
        assert_eq!(integrations, 3);
    }

    #[test]
    fn a_database_from_ranzip_0_2_is_upgraded_and_keeps_its_executions() {
        let mut conn = Connection::open_in_memory().unwrap();
        conn.execute_batch(MIGRATIONS[0]).unwrap();
        conn.pragma_update(None, "user_version", 1).unwrap();
        conn.execute("INSERT INTO executions (id, tenant, state, version, created_at, doc) VALUES ('e1','local','completed',1,5,'{}')", []).unwrap();
        migrate(&mut conn).unwrap();
        assert_eq!(version(&conn), LATEST);
        let kept: u32 = conn.query_row("SELECT COUNT(*) FROM executions WHERE id = 'e1'", [], |r| r.get(0)).unwrap();
        assert_eq!(kept, 1);
        conn.execute("INSERT INTO operations (execution_id, tenant, state, finished_at, text, text_hash, doc) VALUES ('e1','local','completed',9,'hello world','h','{}')", []).unwrap();
        let found: u32 = conn
            .query_row("SELECT COUNT(*) FROM operations_fts WHERE operations_fts MATCH '\"hello\"'", [], |r| r.get(0))
            .unwrap();
        assert_eq!(found, 1);
    }

    #[test]
    fn a_database_from_ranzip_0_3_is_upgraded_and_keeps_its_memory() {
        let mut conn = Connection::open_in_memory().unwrap();
        conn.execute_batch(MIGRATIONS[0]).unwrap();
        conn.execute_batch(MIGRATIONS[1]).unwrap();
        conn.pragma_update(None, "user_version", 2).unwrap();
        conn.execute("INSERT INTO memory_settings (tenant, doc) VALUES ('local', '{}')", []).unwrap();
        migrate(&mut conn).unwrap();
        assert_eq!(version(&conn), LATEST);
        let kept: u32 = conn.query_row("SELECT COUNT(*) FROM memory_settings", [], |r| r.get(0)).unwrap();
        assert_eq!(kept, 1);
        conn.execute("INSERT INTO connections (id, tenant, kind, name, settings, has_secret, created_at, updated_at) VALUES ('c1','local','github','gh','{}',1,1,1)", []).unwrap();
    }

    #[test]
    fn a_database_of_schema_21_upgrades_to_provider_accounts_and_keeps_its_data() {
        let mut conn = Connection::open_in_memory().unwrap();
        for (index, sql) in MIGRATIONS.iter().enumerate().take(21) {
            conn.execute_batch(sql).unwrap();
            conn.pragma_update(None, "user_version", index as u32 + 1).unwrap();
        }
        conn.execute(
            "INSERT INTO executions (id, tenant, conversation, state, version, idempotency_key, created_at, doc) VALUES ('e1','local',NULL,'completed',1,NULL,1,'{}')",
            [],
        )
        .unwrap();
        migrate(&mut conn).unwrap();
        assert_eq!(version(&conn), LATEST);
        for table in ["provider_accounts", "provider_models_cache", "approved_commands"] {
            let found: u32 = conn
                .query_row("SELECT COUNT(*) FROM sqlite_master WHERE type = 'table' AND name = ?1", [table], |r| {
                    r.get(0)
                })
                .unwrap();
            assert_eq!(found, 1, "{table} was not created");
        }
        let kept: u32 = conn.query_row("SELECT COUNT(*) FROM executions", [], |r| r.get(0)).unwrap();
        assert_eq!(kept, 1);
        // Only one account of a provider is active at a time, and a label is not used twice.
        let add = |id: &str, label: &str, active: i64| {
            conn.execute(
                "INSERT INTO provider_accounts (id, provider, label, method, detail, active, created_at) VALUES (?1,'anthropic',?2,'key','{}',?3,1)",
                rusqlite::params![id, label, active],
            )
        };
        add("acct-1", "work", 1).unwrap();
        assert!(add("acct-2", "home", 1).is_err(), "two active accounts of one provider");
        add("acct-2", "home", 0).unwrap();
        assert!(add("acct-3", "home", 0).is_err(), "the same label twice");
    }

    #[test]
    fn a_database_of_schema_30_upgrades_to_images_and_keeps_its_runs() {
        let mut conn = Connection::open_in_memory().unwrap();
        for (index, sql) in MIGRATIONS.iter().enumerate().take(30) {
            conn.execute_batch(sql).unwrap();
            conn.pragma_update(None, "user_version", index as u32 + 1).unwrap();
        }
        conn.execute(
            "INSERT INTO executions (id, tenant, conversation, state, version, idempotency_key, created_at, doc) VALUES ('e1','local',NULL,'completed',1,NULL,1,'{}')",
            [],
        )
        .unwrap();
        migrate(&mut conn).unwrap();
        assert_eq!(version(&conn), LATEST);
        let kept: u32 = conn.query_row("SELECT COUNT(*) FROM executions", [], |r| r.get(0)).unwrap();
        assert_eq!(kept, 1);
        conn.execute(
            "INSERT INTO images (tenant, hash, mime, bytes, created_at) VALUES ('local','h','image/png',x'00',1)",
            [],
        )
        .unwrap();
        assert!(
            conn.execute(
                "INSERT INTO images (tenant, hash, mime, bytes, created_at) VALUES ('local','h','image/png',x'00',2)",
                []
            )
            .is_err(),
            "one image of a tenant is kept once"
        );
    }

    #[test]
    fn a_database_from_a_newer_ranzip_is_refused() {
        let mut conn = Connection::open_in_memory().unwrap();
        conn.pragma_update(None, "user_version", LATEST + 1).unwrap();
        let error = migrate(&mut conn).unwrap_err();
        assert!(error.contains("newer version of Ranzip"), "{error}");
    }

    #[test]
    fn a_database_of_schema_5_upgrades_to_workflows_and_keeps_its_data() {
        let mut conn = Connection::open_in_memory().unwrap();
        for (index, sql) in MIGRATIONS.iter().enumerate().take(5) {
            conn.execute_batch(sql).unwrap();
            conn.pragma_update(None, "user_version", index as u32 + 1).unwrap();
        }
        conn.execute(
            "INSERT INTO executions (id, tenant, conversation, state, version, idempotency_key, created_at, doc) VALUES ('e1','local',NULL,'completed',1,NULL,1,'{}')",
            [],
        )
        .unwrap();
        conn.execute("INSERT INTO teams (tenant, slug, updated_at, doc) VALUES ('local','desk',1,'{}')", []).unwrap();
        migrate(&mut conn).unwrap();
        assert_eq!(version(&conn), LATEST);
        for table in
            ["workflows", "workflow_versions", "workflow_runs", "workflow_waits", "workflow_triggers", "workflow_meta"]
        {
            let found: u32 = conn
                .query_row("SELECT COUNT(*) FROM sqlite_master WHERE type = 'table' AND name = ?1", [table], |r| {
                    r.get(0)
                })
                .unwrap();
            assert_eq!(found, 1, "{table} was not created");
        }
        let runs: u32 = conn.query_row("SELECT COUNT(*) FROM executions", [], |r| r.get(0)).unwrap();
        let teams: u32 = conn.query_row("SELECT COUNT(*) FROM teams", [], |r| r.get(0)).unwrap();
        assert_eq!((runs, teams), (1, 1));
    }

    #[test]
    fn a_database_of_schema_6_upgrades_to_projects_and_keeps_its_data() {
        let mut conn = Connection::open_in_memory().unwrap();
        for (index, sql) in MIGRATIONS.iter().enumerate().take(6) {
            conn.execute_batch(sql).unwrap();
            conn.pragma_update(None, "user_version", index as u32 + 1).unwrap();
        }
        conn.execute(
            "INSERT INTO workflows (id, tenant, slug, enabled, live_version, created_at, updated_at, doc) VALUES ('w1','local','daily',0,NULL,1,1,'{}')",
            [],
        )
        .unwrap();
        migrate(&mut conn).unwrap();
        assert_eq!(version(&conn), LATEST);
        for table in ["projects", "tasks", "project_events"] {
            let found: u32 = conn
                .query_row("SELECT COUNT(*) FROM sqlite_master WHERE type = 'table' AND name = ?1", [table], |r| {
                    r.get(0)
                })
                .unwrap();
            assert_eq!(found, 1, "{table} was not created");
        }
        let workflows: u32 = conn.query_row("SELECT COUNT(*) FROM workflows", [], |r| r.get(0)).unwrap();
        assert_eq!(workflows, 1);
    }

    #[test]
    fn a_database_of_schema_7_upgrades_to_the_workforce_and_keeps_its_data() {
        let mut conn = Connection::open_in_memory().unwrap();
        for (index, sql) in MIGRATIONS.iter().enumerate().take(7) {
            conn.execute_batch(sql).unwrap();
            conn.pragma_update(None, "user_version", index as u32 + 1).unwrap();
        }
        conn.execute(
            "INSERT INTO projects (id, tenant, key, archived, next_task, created_at, updated_at, doc) VALUES ('p1','local','OPS',0,1,1,1,'{}')",
            [],
        )
        .unwrap();
        migrate(&mut conn).unwrap();
        assert_eq!(version(&conn), LATEST);
        for table in ["org_settings", "workers", "org_reports", "org_events"] {
            let found: u32 = conn
                .query_row("SELECT COUNT(*) FROM sqlite_master WHERE type = 'table' AND name = ?1", [table], |r| {
                    r.get(0)
                })
                .unwrap();
            assert_eq!(found, 1, "{table} was not created");
        }
        let projects: u32 = conn.query_row("SELECT COUNT(*) FROM projects", [], |r| r.get(0)).unwrap();
        assert_eq!(projects, 1);
    }

    #[test]
    fn a_database_of_schema_16_upgrades_and_its_servers_stay_unconfined_until_a_person_chooses() {
        let mut conn = Connection::open_in_memory().unwrap();
        for (index, sql) in MIGRATIONS.iter().enumerate().take(16) {
            conn.execute_batch(sql).unwrap();
            conn.pragma_update(None, "user_version", index as u32 + 1).unwrap();
        }
        conn.execute(
            "INSERT INTO mcp_servers (id, tenant, name, enabled, era, created_at, updated_at, doc) VALUES ('s1','local','old',1,NULL,1,1,'{\"kind\":\"stdio\"}')",
            [],
        )
        .unwrap();
        migrate(&mut conn).unwrap();
        assert_eq!(version(&conn), LATEST);
        let sandbox: Option<String> =
            conn.query_row("SELECT sandbox FROM mcp_servers WHERE id = 's1'", [], |r| r.get(0)).unwrap();
        assert_eq!(sandbox, None, "nothing is decided for a server that was there before");
    }

    #[test]
    fn a_database_of_schema_17_upgrades_to_shared_notes_and_keeps_its_runs() {
        let mut conn = Connection::open_in_memory().unwrap();
        for (index, sql) in MIGRATIONS.iter().enumerate().take(17) {
            conn.execute_batch(sql).unwrap();
            conn.pragma_update(None, "user_version", index as u32 + 1).unwrap();
        }
        conn.execute(
            "INSERT INTO executions (id, tenant, conversation, state, version, created_at, doc) VALUES ('e1','local',NULL,'completed',1,1,'{}')",
            [],
        )
        .unwrap();
        migrate(&mut conn).unwrap();
        assert_eq!(version(&conn), LATEST);
        let runs: i64 = conn.query_row("SELECT COUNT(*) FROM executions", [], |r| r.get(0)).unwrap();
        let notes: i64 = conn.query_row("SELECT COUNT(*) FROM tree_notes", [], |r| r.get(0)).unwrap();
        assert_eq!((runs, notes), (1, 0));
    }

    #[test]
    fn a_database_of_schema_18_upgrades_and_every_team_starts_at_version_one() {
        let mut conn = Connection::open_in_memory().unwrap();
        for (index, sql) in MIGRATIONS.iter().enumerate().take(18) {
            conn.execute_batch(sql).unwrap();
            conn.pragma_update(None, "user_version", index as u32 + 1).unwrap();
        }
        let doc = r#"{"tenant":"local","slug":"desk","name":"Desk","lead":"lead","members":["a"],"updated_at":5}"#;
        conn.execute("INSERT INTO teams (tenant, slug, updated_at, doc) VALUES ('local','desk',5,?1)", [doc]).unwrap();
        migrate(&mut conn).unwrap();
        assert_eq!(version(&conn), LATEST);
        let (number, kept): (i64, String) = conn
            .query_row("SELECT version, doc FROM team_versions WHERE slug = 'desk'", [], |r| Ok((r.get(0)?, r.get(1)?)))
            .unwrap();
        assert_eq!(number, 1);
        let team: ranzip_core::Team = serde_json::from_str(&kept).unwrap();
        assert_eq!((team.name.as_str(), team.version, team.members.len()), ("Desk", 1, 1));
    }

    #[test]
    fn a_database_of_schema_9_upgrades_to_the_list_indexes_and_the_lists_use_them() {
        let mut conn = Connection::open_in_memory().unwrap();
        for (index, sql) in MIGRATIONS.iter().enumerate().take(9) {
            conn.execute_batch(sql).unwrap();
            conn.pragma_update(None, "user_version", index as u32 + 1).unwrap();
        }
        conn.execute(
            "INSERT INTO executions (id, tenant, conversation, state, version, created_at, doc) VALUES ('e1','local','c1','completed',1,1,'{}')",
            [],
        )
        .unwrap();
        migrate(&mut conn).unwrap();
        assert_eq!(version(&conn), LATEST);
        let plan = |sql: &str| -> String {
            let mut statement = conn.prepare(&format!("EXPLAIN QUERY PLAN {sql}")).unwrap();
            let rows: Vec<String> =
                statement.query_map([], |r| r.get::<_, String>(3)).unwrap().map(|r| r.unwrap()).collect();
            rows.join(" | ")
        };
        // Each filter now walks an index in the order of the list, so no sort step is needed.
        for (sql, index) in [
            (
                "SELECT doc FROM executions WHERE tenant='local' AND conversation='c1' ORDER BY created_at DESC, id DESC LIMIT 100",
                "executions_by_conversation",
            ),
            (
                "SELECT doc FROM executions WHERE tenant='local' AND state='waiting_for_approval' ORDER BY created_at DESC, id DESC LIMIT 100",
                "executions_by_tenant_state",
            ),
            (
                "SELECT doc FROM executions WHERE tenant='local' AND agent='a1' ORDER BY created_at DESC, id DESC LIMIT 100",
                "executions_by_agent",
            ),
        ] {
            let found = plan(sql);
            assert!(found.contains(index), "{sql}: {found}");
            assert!(!found.contains("TEMP B-TREE"), "{sql} still sorts: {found}");
        }
        let kept: u32 = conn.query_row("SELECT COUNT(*) FROM executions", [], |r| r.get(0)).unwrap();
        assert_eq!(kept, 1);
    }

    #[test]
    fn a_database_of_schema_10_upgrades_to_past_work_that_belongs_to_its_agent() {
        let conn = Connection::open_in_memory().unwrap();
        for (index, sql) in MIGRATIONS.iter().enumerate().take(10) {
            conn.execute_batch(sql).unwrap();
            conn.pragma_update(None, "user_version", index as u32 + 1).unwrap();
        }
        // A run of an agent with memory of its own, one of an agent without, a plain run, and a record whose run is gone.
        for (id, agent, doc) in [
            ("e1", Some("a1"), r#"{"agent":{"agent_memory":true}}"#),
            ("e2", Some("a2"), r#"{"agent":{"agent_memory":false}}"#),
            ("e3", None, "{}"),
        ] {
            conn.execute(
                "INSERT INTO executions (id, tenant, conversation, state, version, created_at, doc, agent) VALUES (?1,'local',NULL,'completed',1,1,?2,?3)",
                rusqlite::params![id, doc, agent],
            )
            .unwrap();
        }
        for id in ["e1", "e2", "e3", "gone"] {
            conn.execute(
                "INSERT INTO operations (execution_id, tenant, project, conversation, state, finished_at, text, text_hash, doc) VALUES (?1,'local',NULL,NULL,'completed',1,'work','h','{}')",
                [id],
            )
            .unwrap();
        }
        // Only migration 11 is applied: the next one forgets these records, and this test is about what 11 did to them.
        conn.execute_batch(MIGRATIONS[10]).unwrap();
        conn.pragma_update(None, "user_version", 11).unwrap();
        assert_eq!(version(&conn), 11);
        let agent_of = |id: &str| -> Option<String> {
            conn.query_row("SELECT agent FROM operations WHERE execution_id = ?1", [id], |r| r.get(0)).unwrap()
        };
        assert_eq!(agent_of("e1").as_deref(), Some("a1"), "an agent with memory of its own keeps its work");
        assert_eq!(agent_of("e2"), None, "an agent without it never owned any");
        assert_eq!(agent_of("e3"), None);
        assert_eq!(agent_of("gone"), None);
        let kept: u32 = conn.query_row("SELECT COUNT(*) FROM operations", [], |r| r.get(0)).unwrap();
        assert_eq!(kept, 4);
    }

    #[test]
    fn a_database_of_schema_11_forgets_its_past_work_so_it_is_written_again_with_the_current_rules() {
        let mut conn = Connection::open_in_memory().unwrap();
        for (index, sql) in MIGRATIONS.iter().enumerate().take(11) {
            conn.execute_batch(sql).unwrap();
            conn.pragma_update(None, "user_version", index as u32 + 1).unwrap();
        }
        conn.execute(
            "INSERT INTO executions (id, tenant, conversation, state, version, created_at, doc) VALUES ('e1','local',NULL,'completed',1,1,'{}')",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO operations (execution_id, tenant, project, conversation, state, finished_at, text, text_hash, doc) VALUES ('e1','local',NULL,NULL,'completed',1,'rotated the hunter2 key','h','{}')",
            [],
        )
        .unwrap();
        migrate(&mut conn).unwrap();
        assert_eq!(version(&conn), LATEST);
        let count = |sql: &str| -> u32 { conn.query_row(sql, [], |r| r.get(0)).unwrap() };
        assert_eq!(count("SELECT COUNT(*) FROM operations"), 0, "the old record is gone, to be written again");
        assert_eq!(
            count("SELECT COUNT(*) FROM operations_fts WHERE operations_fts MATCH 'hunter2'"),
            0,
            "and so is its text in the index"
        );
        assert_eq!(
            count("SELECT COUNT(*) FROM executions"),
            1,
            "the run it came from is untouched, so it can be written again"
        );
        // The program writes the records that are missing, so this one is found again.
        let missing: u32 = count(
            "SELECT COUNT(*) FROM executions e LEFT JOIN operations o ON o.execution_id = e.id WHERE e.state = 'completed' AND o.execution_id IS NULL",
        );
        assert_eq!(missing, 1);
    }

    #[test]
    fn a_database_of_schema_12_upgrades_to_settings_and_keeps_its_data() {
        let mut conn = Connection::open_in_memory().unwrap();
        for (index, sql) in MIGRATIONS.iter().enumerate().take(12) {
            conn.execute_batch(sql).unwrap();
            conn.pragma_update(None, "user_version", index as u32 + 1).unwrap();
        }
        conn.execute(
            "INSERT INTO executions (id, tenant, conversation, state, version, created_at, doc) VALUES ('e1','local',NULL,'completed',1,1,'{}')",
            [],
        )
        .unwrap();
        migrate(&mut conn).unwrap();
        assert_eq!(version(&conn), LATEST);
        let runs: u32 = conn.query_row("SELECT COUNT(*) FROM executions", [], |r| r.get(0)).unwrap();
        assert_eq!(runs, 1);
        // The new table is there and empty, so every setting reads its default.
        let settings: u32 = conn.query_row("SELECT COUNT(*) FROM app_settings", [], |r| r.get(0)).unwrap();
        assert_eq!(settings, 0);
        conn.execute("INSERT INTO app_settings (tenant, doc) VALUES ('local', '{}')", []).unwrap();
    }

    #[test]
    fn a_database_of_schema_13_upgrades_to_retention_and_no_run_starts_compacted() {
        let mut conn = Connection::open_in_memory().unwrap();
        for (index, sql) in MIGRATIONS.iter().enumerate().take(13) {
            conn.execute_batch(sql).unwrap();
            conn.pragma_update(None, "user_version", index as u32 + 1).unwrap();
        }
        conn.execute(
            "INSERT INTO executions (id, tenant, conversation, state, version, created_at, doc) VALUES ('e1','local',NULL,'completed',1,1,'{}')",
            [],
        )
        .unwrap();
        migrate(&mut conn).unwrap();
        assert_eq!(version(&conn), LATEST);
        let compacted: i64 =
            conn.query_row("SELECT compacted FROM executions WHERE id = 'e1'", [], |r| r.get(0)).unwrap();
        assert_eq!(compacted, 0, "a run that was there before is whole");
    }

    #[test]
    fn a_database_of_schema_14_upgrades_to_a_counter_that_goes_up_with_every_piece_and_vector() {
        let mut conn = Connection::open_in_memory().unwrap();
        for (index, sql) in MIGRATIONS.iter().enumerate().take(14) {
            conn.execute_batch(sql).unwrap();
            conn.pragma_update(None, "user_version", index as u32 + 1).unwrap();
        }
        conn.execute(
            "INSERT INTO vectors (model, text_hash, dims, vector) VALUES ('m', 'old', 2, x'0000803f00000000')",
            [],
        )
        .unwrap();
        migrate(&mut conn).unwrap();
        assert_eq!(version(&conn), LATEST);
        let generation =
            |conn: &Connection| -> i64 { conn.query_row("SELECT n FROM vector_generation", [], |r| r.get(0)).unwrap() };
        assert_eq!(generation(&conn), 0, "what was there before is not counted: nothing was made from it");
        let old: u32 = conn.query_row("SELECT COUNT(*) FROM vectors", [], |r| r.get(0)).unwrap();
        assert_eq!(old, 1, "the vector that was there is kept");

        conn.execute(
            "INSERT OR REPLACE INTO vectors (model, text_hash, dims, vector) VALUES ('m', 'a', 2, x'0000803f00000000')",
            [],
        )
        .unwrap();
        let after_vector = generation(&conn);
        assert!(after_vector > 0);
        conn.execute(
            "INSERT INTO knowledge_chunks (document_id, ord, text, text_hash, tokens) VALUES ('d', 0, 't', 'a', 1)",
            [],
        )
        .unwrap();
        let after_chunk = generation(&conn);
        assert!(after_chunk > after_vector);
        conn.execute("DELETE FROM knowledge_chunks", []).unwrap();
        assert!(generation(&conn) > after_chunk, "a removal counts too");
        conn.execute("DELETE FROM vectors WHERE text_hash = 'a'", []).unwrap();
        assert!(generation(&conn) > after_chunk + 1);
    }

    #[test]
    fn a_database_of_schema_15_upgrades_to_watched_folders_and_no_old_folder_starts_watched() {
        let mut conn = Connection::open_in_memory().unwrap();
        for (index, sql) in MIGRATIONS.iter().enumerate().take(15) {
            conn.execute_batch(sql).unwrap();
            conn.pragma_update(None, "user_version", index as u32 + 1).unwrap();
        }
        conn.execute(
            "INSERT INTO knowledge_roots (id, tenant, scope, scope_key, path, include, exclude, max_file_bytes, enabled, auto_sync, created_at) VALUES ('r1','local','global','','/docs','[]','[]',1000,1,0,1)",
            [],
        )
        .unwrap();
        migrate(&mut conn).unwrap();
        assert_eq!(version(&conn), LATEST);
        let watch: i64 = conn.query_row("SELECT watch FROM knowledge_roots WHERE id = 'r1'", [], |r| r.get(0)).unwrap();
        assert_eq!(watch, 0, "a folder that was there before is not watched until a person says so");
    }

    #[test]
    fn a_database_of_schema_8_upgrades_to_webhook_deliveries_and_keeps_its_data() {
        let mut conn = Connection::open_in_memory().unwrap();
        for (index, sql) in MIGRATIONS.iter().enumerate().take(8) {
            conn.execute_batch(sql).unwrap();
            conn.pragma_update(None, "user_version", index as u32 + 1).unwrap();
        }
        conn.execute("INSERT INTO org_settings (tenant, doc) VALUES ('local', '{}')", []).unwrap();
        migrate(&mut conn).unwrap();
        assert_eq!(version(&conn), LATEST);
        let found: u32 = conn
            .query_row(
                "SELECT COUNT(*) FROM sqlite_master WHERE type = 'table' AND name = 'workflow_deliveries'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(found, 1);
        let settings: u32 = conn.query_row("SELECT COUNT(*) FROM org_settings", [], |r| r.get(0)).unwrap();
        assert_eq!(settings, 1);
    }

    #[test]
    fn a_database_of_schema_27_upgrades_with_a_ledger_rebuilt_from_its_events_and_marked_approximate() {
        let mut conn = Connection::open_in_memory().unwrap();
        for (index, sql) in MIGRATIONS.iter().enumerate().take(27) {
            conn.execute_batch(sql).unwrap();
            conn.pragma_update(None, "user_version", index as u32 + 1).unwrap();
        }
        let top = r#"{"agent":{"slug":"boss","team":"platform"},"request":{"model":"big/smart","metadata":{"work":"w1"}},"usage":{"cost_micros":300},"updated_at":50}"#;
        let child = r#"{"agent":{"slug":"kid"},"request":{"model":"big/cheap","metadata":{"alloc.class":"economy","alloc.kind":"code","alloc.complexity":"medium","alloc.tries":"1","ranzip.eval":"r"}},"failure":{"kind":"validation"},"usage":{"cost_micros":40},"updated_at":60}"#;
        conn.execute("INSERT INTO executions (id, tenant, conversation, state, version, idempotency_key, created_at, doc, parent, root) VALUES ('top','local',NULL,'completed',1,NULL,10,?1,NULL,NULL)", [top]).unwrap();
        conn.execute("INSERT INTO executions (id, tenant, conversation, state, version, idempotency_key, created_at, doc, parent, root) VALUES ('kid','local',NULL,'failed',1,NULL,11,?1,'top','top')", [child]).unwrap();
        for (execution, payload) in [
            (
                "top",
                r#"{"model":"big/smart","provider":"big","usage":{"input_tokens":100,"output_tokens":10,"cost_micros":300}}"#,
            ),
            (
                "kid",
                r#"{"model":"big/cheap","provider":"big","usage":{"input_tokens":50,"output_tokens":5,"cost_micros":40}}"#,
            ),
        ] {
            conn.execute(
                "INSERT INTO events (execution_id, at, schema_version, kind, payload) VALUES (?1, 20, 1, 'execution.model.responded', ?2)",
                [execution, payload],
            )
            .unwrap();
        }
        migrate(&mut conn).unwrap();
        assert_eq!(version(&conn), LATEST);
        let (calls, cost, approximate): (i64, i64, i64) = conn
            .query_row("SELECT COUNT(*), SUM(cost_micros), MIN(backfilled) FROM model_usage", [], |r| {
                Ok((r.get(0)?, r.get(1)?, r.get(2)?))
            })
            .unwrap();
        assert_eq!((calls, cost, approximate), (2, 340, 1));
        let (agent, root_agent, team, work): (String, String, Option<String>, Option<String>) = conn
            .query_row("SELECT agent, root_agent, team, work FROM model_usage WHERE execution_id = 'kid'", [], |r| {
                Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?))
            })
            .unwrap();
        assert_eq!((agent.as_str(), root_agent.as_str(), team, work), ("kid", "boss", None, None));
        let (eval, class, attempt, outcome, failure, ended): (i64, String, i64, String, String, i64) = conn
            .query_row(
                "SELECT eval, class, attempt, outcome, failure_kind, ended_at FROM assignments WHERE child = 'kid'",
                [],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?)),
            )
            .unwrap();
        assert_eq!(
            (eval, class.as_str(), attempt, outcome.as_str(), failure.as_str(), ended),
            (1, "economy", 2, "failed", "validation", 60)
        );
        let roots: i64 = conn.query_row("SELECT COUNT(*) FROM assignments", [], |r| r.get(0)).unwrap();
        assert_eq!(roots, 1, "only a delegated run is an assignment");
        // Running it again changes nothing.
        migrate(&mut conn).unwrap();
        let again: i64 = conn.query_row("SELECT COUNT(*) FROM model_usage", [], |r| r.get(0)).unwrap();
        assert_eq!(again, 2);
    }
}

#[cfg(test)]
mod outbox_upgrade {
    use super::*;

    #[test]
    fn a_database_of_schema_28_upgrades_to_an_outbox_and_keeps_its_works() {
        let mut conn = Connection::open_in_memory().unwrap();
        for (index, sql) in MIGRATIONS.iter().enumerate().take(28) {
            conn.execute_batch(sql).unwrap();
            conn.pragma_update(None, "user_version", index as u32 + 1).unwrap();
        }
        conn.execute(
            "INSERT INTO works (id, tenant, conversation, status, created_at, revision, doc) VALUES ('w1','local',NULL,'done',1,3,'{}')",
            [],
        )
        .unwrap();
        migrate(&mut conn).unwrap();
        let applied: u32 = conn.query_row("PRAGMA user_version", [], |r| r.get(0)).unwrap();
        assert_eq!(applied, LATEST);
        let works: i64 = conn.query_row("SELECT COUNT(*) FROM works", [], |r| r.get(0)).unwrap();
        assert_eq!(works, 1, "what was there is still there");
        conn.execute(
            "INSERT INTO outbox (id, tenant, work, execution, call_id, state, queued_at, doc) VALUES ('i1','local','w1','e1','c1','pending',1,'{}')",
            [],
        )
        .unwrap();
        // One row for one call of one run, whatever asks again.
        let twice = conn.execute(
            "INSERT INTO outbox (id, tenant, work, execution, call_id, state, queued_at, doc) VALUES ('i2','local','w1','e1','c1','pending',1,'{}')",
            [],
        );
        assert!(twice.is_err());
        migrate(&mut conn).unwrap();
        let rows: i64 = conn.query_row("SELECT COUNT(*) FROM outbox", [], |r| r.get(0)).unwrap();
        assert_eq!(rows, 1, "running it again changes nothing");
    }
}

#[cfg(test)]
mod stages_upgrade {
    use super::*;
    use crate::SqliteWorkStore;
    use ranzip_core::{TenantId, WorkId, WorkStage, WorkStore};

    #[tokio::test]
    async fn a_database_of_schema_29_upgrades_and_its_works_read_as_building() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("ranzip.db");
        {
            let conn = Connection::open(&path).unwrap();
            for (index, sql) in MIGRATIONS.iter().enumerate().take(29) {
                conn.execute_batch(sql).unwrap();
                conn.pragma_update(None, "user_version", index as u32 + 1).unwrap();
            }
            // A work as 0.23 wrote it: no stage, no proposal of a build.
            let id = WorkId::new();
            let doc = serde_json::json!({
                "id": id, "tenant": "local", "title": "Fix", "goal": "Fix the limit.", "criteria": [], "kind": "software",
                "conversation": null, "plan": null, "status": "done", "note": null,
                "envelope": {"max_cost_micros": 1, "max_active_minutes": 1, "max_rounds": 1, "max_agents": 1, "agents": ["coder"],
                    "access": [], "commands": [], "hosts": [], "disk_mb": 64},
                "envelope_hash": "x", "approved_by": "Luis", "approved_at": 1, "extensions": [], "workspace": null, "rounds": [],
                "activities": [], "decisions": [], "problems": [], "deliverable": null, "created_at": 1, "updated_at": 1, "revision": 1
            });
            conn.execute(
                "INSERT INTO works (id, tenant, conversation, status, created_at, revision, doc) VALUES (?1,'local',NULL,'done',1,1,?2)",
                rusqlite::params![id.to_string(), doc.to_string()],
            )
            .unwrap();
        }
        let store = SqliteWorkStore::open(&path).unwrap();
        let works = store.works(&TenantId::local(), &Default::default()).await.unwrap();
        assert_eq!(works.len(), 1, "what was there is still there");
        assert_eq!(works[0].stage, WorkStage::Building);
        let conn = Connection::open(&path).unwrap();
        let applied: u32 = conn.query_row("PRAGMA user_version", [], |r| r.get(0)).unwrap();
        assert_eq!(applied, LATEST);
        let mut conn = conn;
        migrate(&mut conn).unwrap();
    }
}

#[cfg(test)]
mod packages_upgrade {
    use super::*;

    #[test]
    fn a_database_of_schema_19_upgrades_to_skill_approvals_and_keeps_its_skills() {
        let mut conn = Connection::open_in_memory().unwrap();
        for (index, sql) in MIGRATIONS.iter().enumerate().take(19) {
            conn.execute_batch(sql).unwrap();
            conn.pragma_update(None, "user_version", index as u32 + 1).unwrap();
        }
        conn.execute("INSERT INTO skills (tenant, name, current_hash, updated_at) VALUES ('local', 'a', 'h', 1)", [])
            .unwrap();
        migrate(&mut conn).unwrap();
        let approvals: u32 = conn.query_row("SELECT COUNT(*) FROM skill_approvals", [], |r| r.get(0)).unwrap();
        let skills: u32 = conn.query_row("SELECT COUNT(*) FROM skills", [], |r| r.get(0)).unwrap();
        assert_eq!((approvals, skills), (0, 1));
    }
}

/// Records written by older releases must still be **read** after the upgrade, not only still be there. The fixtures are rows
/// written by the 0.7.0, 0.8.0 and 0.9.0 command lines (workflows, then projects, then the workforce, on one data folder), and
/// by the 0.17.0 command line just before plans.
#[cfg(test)]
mod real_data {
    use std::path::{Path, PathBuf};

    use ranzip_core::plan::{PlanFilter, PlanStore};
    use ranzip_core::{
        AgentSlug, AgentStore, AutonomyLevel, ExecutionRepository, ListFilter, OrgStore, ProjectKey, ProjectStore,
        RunState, StepKind, TaskState, TenantId, WorkFilter, WorkStore, WorkflowStore,
    };

    use super::*;
    use crate::{
        SqliteAgentStore, SqliteOrgStore, SqlitePlanStore, SqliteProjectStore, SqliteRepository, SqliteWorkStore,
        SqliteWorkflowStore,
    };

    const SCHEMA_6: &str = include_str!("../tests/fixtures/schema6.sql");
    const SCHEMA_7: &str = include_str!("../tests/fixtures/schema7.sql");
    const SCHEMA_8: &str = include_str!("../tests/fixtures/schema8.sql");
    const SCHEMA_25: &str = include_str!("../tests/fixtures/schema25.sql");
    const SCHEMA_26: &str = include_str!("../tests/fixtures/schema26.sql");

    /// A database at `schema` holding the rows of `fixture`, as the old release left it.
    fn old_database(schema: usize, fixture: &str) -> (tempfile::TempDir, PathBuf) {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("ranzip.sqlite");
        let conn = Connection::open(&path).unwrap();
        for (index, sql) in MIGRATIONS.iter().enumerate().take(schema) {
            conn.execute_batch(sql).unwrap();
            conn.pragma_update(None, "user_version", index as u32 + 1).unwrap();
        }
        conn.execute_batch(fixture).unwrap();
        drop(conn);
        (dir, path)
    }

    async fn the_workflows_read_back(path: &Path) {
        let store = SqliteWorkflowStore::open(path).unwrap();
        let tenant = TenantId::local();
        let workflows = store.workflows(&tenant).await.unwrap();
        let mut names: Vec<&str> = workflows.iter().map(|w| w.slug.as_str()).collect();
        names.sort_unstable();
        assert_eq!(names, ["daily-digest", "release-check"]);
        let release = workflows.iter().find(|w| w.slug.as_str() == "release-check").unwrap();
        assert!(release.enabled);
        assert_eq!(release.live_version, Some(1));
        let version = store.version(&tenant, release.id, 1).await.unwrap().expect("version 1");
        assert_eq!(version.spec.steps.len(), 7);
        assert_eq!(version.spec.budget_micros, Some(2_000_000));
        assert!(version.spec.steps.iter().any(|s| matches!(&s.kind, StepKind::Webhook { signed: true, .. })));
        assert!(
            version
                .spec
                .steps
                .iter()
                .any(|s| matches!(&s.kind, StepKind::Schedule { timezone: Some(zone), .. } if zone == "Europe/Lisbon"))
        );
        let runs = store.runs(&tenant, None, 50).await.unwrap();
        assert_eq!(runs.len(), 3);
        assert_eq!(runs.iter().filter(|r| r.state == RunState::Failed).count(), 1);
        assert_eq!(runs.iter().filter(|r| r.state == RunState::Waiting).count(), 2);
        for run in &runs {
            assert!(!run.steps.is_empty(), "the steps of {} were read", run.id);
        }
        assert_eq!(store.pending_waits(&tenant).await.unwrap().len(), 2);
    }

    async fn the_projects_read_back(path: &Path) {
        let store = SqliteProjectStore::open(path).unwrap();
        let tenant = TenantId::local();
        let projects = store.projects(&tenant).await.unwrap();
        assert_eq!(projects.len(), 1);
        let project = &projects[0];
        assert_eq!((project.key.as_str(), project.name.as_str()), ("OPS", "Release 1.0"));
        assert_eq!(project.cost_limit_micros, Some(2_000_000));
        assert_eq!(project.manager.as_ref().map(AgentSlug::as_str), Some("researcher"));
        let found = store.project_by_key(&tenant, &ProjectKey::new("OPS").unwrap()).await.unwrap();
        assert!(found.is_some());
        let tasks = store.tasks(&tenant, project.id).await.unwrap();
        assert_eq!(tasks.len(), 3);
        let first = tasks.iter().find(|t| t.title == "Write the notes").unwrap();
        assert_eq!(first.state, TaskState::Review);
        assert!(!first.deliverables.is_empty() && !first.links.is_empty() && !first.runs.is_empty());
        let second = tasks.iter().find(|t| t.title == "Review the notes").unwrap();
        assert_eq!(second.depends_on.len(), 1);
        // A project and its tasks from before lanes existed have the usual four.
        assert!(project.lanes.is_empty());
        assert_eq!(project.lane_of(first).id, "review");
        assert!(tasks.iter().all(|t| t.lane.is_none() && t.workflow_run.is_none()));
        assert!(!store.events(&tenant, project.id, None, 50).await.unwrap().is_empty());
    }

    async fn the_workforce_reads_back(path: &Path) {
        let store = SqliteOrgStore::open(path).unwrap();
        let tenant = TenantId::local();
        let settings = store.settings(&tenant).await.unwrap();
        assert_eq!(settings.weekly_budget_micros, Some(25_000_000));
        assert_eq!(settings.default_level, AutonomyLevel::Ask);
        let research = settings.departments.iter().find(|d| d.slug == "research").expect("the research department");
        assert_eq!(research.lead.as_ref().map(AgentSlug::as_str), Some("researcher"));
        let workers = store.workers(&tenant).await.unwrap();
        assert_eq!(workers.len(), 2);
        let researcher = workers.iter().find(|w| w.agent.as_str() == "researcher").unwrap();
        assert_eq!(researcher.autonomy, AutonomyLevel::Notify);
        assert_eq!(researcher.weekly_budget_micros, Some(5_000_000));
        assert_eq!(researcher.still_ask, ["repo:acme/web:write"]);
        assert!(researcher.manager);
        let writer = workers.iter().find(|w| w.agent.as_str() == "writer").unwrap();
        assert_eq!(writer.reports_to.as_ref().map(AgentSlug::as_str), Some("researcher"));
        ranzip_core::validate_org(&settings, &workers).expect("the organisation of the old release is still valid");
        assert!(!store.events(&tenant, None, 50).await.unwrap().is_empty());
    }

    #[tokio::test]
    async fn workflows_written_by_0_7_0_are_read_after_the_upgrade() {
        let (_dir, path) = old_database(6, SCHEMA_6);
        the_workflows_read_back(&path).await;
    }

    #[tokio::test]
    async fn workflows_and_projects_written_by_0_8_0_are_read_after_the_upgrade() {
        let (_dir, path) = old_database(7, SCHEMA_7);
        the_workflows_read_back(&path).await;
        the_projects_read_back(&path).await;
    }

    #[tokio::test]
    async fn workflows_projects_and_the_workforce_written_by_0_9_0_are_read_after_the_upgrade() {
        let (_dir, path) = old_database(8, SCHEMA_8);
        the_workflows_read_back(&path).await;
        the_projects_read_back(&path).await;
        the_workforce_reads_back(&path).await;
    }

    #[tokio::test]
    async fn data_written_by_0_17_0_is_read_after_the_upgrade_and_plans_can_be_kept() {
        let (_dir, path) = old_database(25, SCHEMA_25);
        let tenant = TenantId::local();
        let projects = SqliteProjectStore::open(&path).unwrap();
        let project = &projects.projects(&tenant).await.unwrap()[0];
        assert_eq!(project.key.as_str(), "OPS");
        assert_eq!(projects.tasks(&tenant, project.id).await.unwrap().len(), 2);
        let agents = SqliteAgentStore::open(&path).unwrap().agents(&tenant, false).await.unwrap();
        assert_eq!(agents.len(), 1);
        let runs = SqliteRepository::open(&path).unwrap().list(&tenant, &ListFilter::default()).await.unwrap();
        assert_eq!(runs[0].conversation.as_ref().map(ToString::to_string).as_deref(), Some("release-chat"));
        let plans = SqlitePlanStore::open(&path).unwrap();
        assert!(plans.plans(&tenant, &PlanFilter::default()).await.unwrap().is_empty());
        let conn = Connection::open(&path).unwrap();
        let applied: u32 = conn.query_row("PRAGMA user_version", [], |r| r.get(0)).unwrap();
        assert_eq!(applied, LATEST);
    }

    #[tokio::test]
    async fn data_written_by_0_18_0_is_read_after_the_upgrade_and_work_can_be_kept() {
        let (_dir, path) = old_database(26, SCHEMA_26);
        let tenant = TenantId::local();
        let projects = SqliteProjectStore::open(&path).unwrap();
        let project = &projects.projects(&tenant).await.unwrap()[0];
        assert_eq!(project.key.as_str(), "OPS");
        let agents = SqliteAgentStore::open(&path).unwrap().agents(&tenant, false).await.unwrap();
        assert_eq!(agents.len(), 1);
        let plans = SqlitePlanStore::open(&path).unwrap().plans(&tenant, &PlanFilter::default()).await.unwrap();
        assert_eq!(plans.len(), 1, "the plan the assistant made and a person approved is still there");
        assert_eq!(plans[0].status.as_str(), "done");
        let runs = SqliteRepository::open(&path).unwrap().list(&tenant, &ListFilter::default()).await.unwrap();
        assert_eq!(runs.len(), 1);
        let works = SqliteWorkStore::open(&path).unwrap();
        assert!(works.works(&tenant, &WorkFilter::default()).await.unwrap().is_empty());
        let conn = Connection::open(&path).unwrap();
        let applied: u32 = conn.query_row("PRAGMA user_version", [], |r| r.get(0)).unwrap();
        assert_eq!(applied, LATEST);
    }

    const SCHEMA_31: &str = include_str!("../tests/fixtures/schema31.sql");

    #[tokio::test]
    async fn tasks_written_by_0_25_0_are_read_after_the_upgrade_and_may_mirror_a_work() {
        let (_dir, path) = old_database(31, SCHEMA_31);
        let tenant = TenantId::local();
        let store = SqliteProjectStore::open(&path).unwrap();
        let task = store.task(&tenant, &"OPS-1".parse().unwrap()).await.unwrap().expect("the task is still there");
        assert_eq!((task.title.as_str(), task.work.clone()), ("Write the notes", None));
        let mut linked = task.clone();
        linked.work =
            Some(ranzip_core::WorkTaskLink { work: ranzip_core::WorkId::new(), task: "T1".into(), live: true });
        assert!(store.put_task(&tenant, &linked, Some(task.revision), &[]).await.unwrap());
        let read = store.task(&tenant, &task.key).await.unwrap().unwrap();
        assert_eq!(read.work, linked.work);
        let conn = Connection::open(&path).unwrap();
        let applied: u32 = conn.query_row("PRAGMA user_version", [], |r| r.get(0)).unwrap();
        assert_eq!(applied, LATEST);
        assert_eq!(LATEST, 32);
    }
}
