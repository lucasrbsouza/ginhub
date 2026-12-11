-- GinHub initial schema.
-- Timestamps are RFC 3339 UTC strings. JSON columns hold serialized documents.

CREATE TABLE tools (
    id                      TEXT PRIMARY KEY,           -- claude_code | codex | opencode | antigravity
    detected                INTEGER NOT NULL DEFAULT 0,
    installed_version       TEXT,
    version_source          TEXT,
    version_detected_at     TEXT,
    latest_version          TEXT,
    latest_version_source   TEXT,
    latest_checked_at       TEXT,
    latest_check_error      TEXT,
    update_available        INTEGER,                    -- NULL = unknown
    release_notes_url       TEXT,
    changelog_excerpt       TEXT,
    extra_versions          TEXT NOT NULL DEFAULT '[]', -- JSON: other channels (e.g. GitHub latest release)
    config_dirs             TEXT NOT NULL DEFAULT '[]', -- JSON array of {path, exists, readable, writable}
    updated_at              TEXT NOT NULL
);

CREATE TABLE projects (
    id              TEXT PRIMARY KEY,
    name            TEXT NOT NULL,
    path            TEXT NOT NULL UNIQUE,
    created_at      TEXT NOT NULL,
    last_scanned_at TEXT,
    status          TEXT NOT NULL DEFAULT 'ok'          -- ok | missing | inaccessible
);

CREATE TABLE integrations (
    id              TEXT PRIMARY KEY,
    identity        TEXT NOT NULL UNIQUE,               -- kind:normalized-name
    kind            TEXT NOT NULL,                      -- skill | plugin
    name            TEXT NOT NULL,
    display_name    TEXT,
    description     TEXT,
    homepage        TEXT,
    license         TEXT,
    source_url      TEXT,
    compat_basis    TEXT,                               -- what the stored compatibility was computed from
    first_seen_at   TEXT NOT NULL,
    updated_at      TEXT NOT NULL
);

CREATE TABLE installations (
    id                       TEXT PRIMARY KEY,
    natural_key              TEXT NOT NULL UNIQUE,      -- tool|scope|project|tool_key|path
    integration_id           TEXT NOT NULL REFERENCES integrations(id),
    tool                     TEXT NOT NULL,
    kind                     TEXT NOT NULL,
    scope                    TEXT NOT NULL,             -- global | local
    project_id               TEXT REFERENCES projects(id) ON DELETE SET NULL,
    project_path             TEXT,
    path                     TEXT NOT NULL,
    tool_key                 TEXT,                      -- e.g. plugin@marketplace
    origin                   TEXT NOT NULL,             -- user | marketplace | bundled | synced | skills_dir | hub | tool_cli
    format                   TEXT NOT NULL,
    name                     TEXT NOT NULL,
    description              TEXT,
    version                  TEXT,
    version_source           TEXT,
    status                   TEXT NOT NULL,             -- active | disabled | problem | unknown
    status_detail            TEXT,
    read_only                INTEGER NOT NULL DEFAULT 0,
    managed_by_hub           INTEGER NOT NULL DEFAULT 0,
    source_url               TEXT,
    source_ref               TEXT,
    source_ref_kind          TEXT,                      -- branch | tag | commit | default
    source_commit            TEXT,
    source_subpath           TEXT,
    source_evidence          TEXT,
    pinned                   INTEGER NOT NULL DEFAULT 0,
    installed_at             TEXT,
    installed_at_confidence  TEXT NOT NULL DEFAULT 'unknown', -- proven | estimated | unknown
    installed_at_source      TEXT,
    first_seen_at            TEXT NOT NULL,
    last_seen_at             TEXT NOT NULL,
    last_modified_at         TEXT,
    content_hash             TEXT,
    baseline_hash            TEXT,
    locally_modified         INTEGER,                   -- NULL = unknown
    update_status            TEXT NOT NULL DEFAULT 'unknown',
    available_version        TEXT,
    available_commit         TEXT,
    update_summary           TEXT,                      -- JSON
    update_checked_at        TEXT,
    update_error             TEXT,
    missing_since            TEXT,
    metadata                 TEXT NOT NULL DEFAULT '{}'
);
CREATE INDEX idx_installations_integration ON installations(integration_id);
CREATE INDEX idx_installations_tool ON installations(tool);
CREATE INDEX idx_installations_project ON installations(project_id);
CREATE INDEX idx_installations_path ON installations(path);
CREATE INDEX idx_installations_update ON installations(update_status);

-- Packages GinHub installed itself, keyed by physical path. This is the
-- proof of ownership used before updating or removing files, and the
-- baseline used to detect local modifications.
CREATE TABLE managed_packages (
    path             TEXT PRIMARY KEY,
    kind             TEXT NOT NULL,
    format           TEXT NOT NULL,
    name             TEXT NOT NULL,
    source_url       TEXT NOT NULL,
    source_ref       TEXT,
    source_ref_kind  TEXT NOT NULL,                     -- branch | tag | commit | default
    source_commit    TEXT NOT NULL,
    source_subpath   TEXT,
    pinned           INTEGER NOT NULL DEFAULT 0,
    installed_at     TEXT NOT NULL,
    updated_at       TEXT NOT NULL,
    baseline_hash    TEXT NOT NULL,
    files            TEXT NOT NULL,                     -- JSON {rel_path: sha256}
    operation_id     TEXT,
    adopted          INTEGER NOT NULL DEFAULT 0         -- 1 = installed by another tool, later updated by GinHub
);

CREATE TABLE operations (
    id               TEXT PRIMARY KEY,
    batch_id         TEXT,
    kind             TEXT NOT NULL,                     -- install | update | remove | enable | disable | rollback
    status           TEXT NOT NULL,                     -- pending | running | succeeded | failed | skipped | interrupted
    tool             TEXT,
    scope            TEXT,
    project_id       TEXT,
    installation_id  TEXT,
    integration_name TEXT,
    from_version     TEXT,
    to_version       TEXT,
    progress         INTEGER NOT NULL DEFAULT 0,
    message          TEXT,
    error            TEXT,
    details          TEXT NOT NULL DEFAULT '{}',
    backup_id        TEXT,
    created_at       TEXT NOT NULL,
    started_at       TEXT,
    finished_at      TEXT
);
CREATE INDEX idx_operations_batch ON operations(batch_id);
CREATE INDEX idx_operations_installation ON operations(installation_id);
CREATE INDEX idx_operations_created ON operations(created_at);

CREATE TABLE backups (
    id               TEXT PRIMARY KEY,
    installation_id  TEXT,
    operation_id     TEXT,
    tool             TEXT,
    original_path    TEXT NOT NULL,
    backup_path      TEXT NOT NULL,
    config_files     TEXT NOT NULL DEFAULT '[]',        -- JSON: [{original, backup}]
    file_count       INTEGER NOT NULL DEFAULT 0,
    size_bytes       INTEGER NOT NULL DEFAULT 0,
    created_at       TEXT NOT NULL,
    restored_at      TEXT,
    restorable       INTEGER NOT NULL DEFAULT 1,
    metadata         TEXT NOT NULL DEFAULT '{}'         -- JSON: previous ownership record, skipped symlinks...
);

CREATE TABLE compatibility (
    integration_id  TEXT NOT NULL REFERENCES integrations(id) ON DELETE CASCADE,
    tool            TEXT NOT NULL,
    status          TEXT NOT NULL,                      -- compatible | partial | incompatible | unverified
    details         TEXT NOT NULL DEFAULT '{}',
    evidence        TEXT NOT NULL DEFAULT '[]',
    evaluated_at    TEXT NOT NULL,
    origin          TEXT NOT NULL DEFAULT 'auto',       -- auto | user
    PRIMARY KEY (integration_id, tool)
);

-- Documentation extracted from installed packages, per integration.
CREATE TABLE docs_cache (
    integration_id  TEXT PRIMARY KEY REFERENCES integrations(id) ON DELETE CASCADE,
    basis           TEXT NOT NULL,
    content         TEXT NOT NULL,                      -- JSON
    generated_at    TEXT NOT NULL
);

CREATE TABLE notifications (
    id               TEXT PRIMARY KEY,
    dedup_key        TEXT NOT NULL,
    category         TEXT NOT NULL,
    priority         TEXT NOT NULL,
    event_type       TEXT NOT NULL,
    params           TEXT NOT NULL DEFAULT '{}',
    tool             TEXT,
    integration_id   TEXT,
    installation_id  TEXT,
    project_id       TEXT,
    source_label     TEXT,
    source_url       TEXT,
    action           TEXT,                              -- JSON {kind, route, url}
    push_eligible    INTEGER NOT NULL DEFAULT 0,
    occurrences      INTEGER NOT NULL DEFAULT 1,
    created_at       TEXT NOT NULL,
    last_occurred_at TEXT NOT NULL,
    read_at          TEXT,
    archived_at      TEXT,
    dismissed_at     TEXT,
    expires_at       TEXT
);
CREATE INDEX idx_notifications_dedup ON notifications(dedup_key, created_at);
CREATE INDEX idx_notifications_created ON notifications(created_at);
CREATE INDEX idx_notifications_unread ON notifications(read_at, archived_at, dismissed_at);

CREATE TABLE push_subscriptions (
    id               TEXT PRIMARY KEY,
    endpoint         TEXT NOT NULL UNIQUE,
    p256dh           TEXT NOT NULL,
    auth             TEXT NOT NULL,
    label            TEXT,
    user_agent       TEXT,
    created_at       TEXT NOT NULL,
    last_success_at  TEXT,
    last_failure_at  TEXT,
    failure_count    INTEGER NOT NULL DEFAULT 0,
    enabled          INTEGER NOT NULL DEFAULT 1
);

CREATE TABLE notification_deliveries (
    id               TEXT PRIMARY KEY,
    notification_id  TEXT NOT NULL REFERENCES notifications(id) ON DELETE CASCADE,
    subscription_id  TEXT NOT NULL REFERENCES push_subscriptions(id) ON DELETE CASCADE,
    status           TEXT NOT NULL,                     -- pending | sent | failed | expired | skipped
    attempts         INTEGER NOT NULL DEFAULT 0,
    next_attempt_at  TEXT NOT NULL,
    last_error       TEXT,
    created_at       TEXT NOT NULL,
    sent_at          TEXT,
    UNIQUE (notification_id, subscription_id)
);
CREATE INDEX idx_deliveries_due ON notification_deliveries(status, next_attempt_at);

CREATE TABLE settings (
    key        TEXT PRIMARY KEY,
    value      TEXT NOT NULL,
    updated_at TEXT NOT NULL
);

CREATE TABLE jobs (
    id                    TEXT PRIMARY KEY,
    interval_secs         INTEGER NOT NULL,
    enabled               INTEGER NOT NULL DEFAULT 1,
    next_run_at           TEXT NOT NULL,
    last_started_at       TEXT,
    last_finished_at      TEXT,
    last_status           TEXT,                         -- succeeded | failed | interrupted
    last_error            TEXT,
    consecutive_failures  INTEGER NOT NULL DEFAULT 0,
    lease_owner           TEXT,
    lease_expires_at      TEXT
);

CREATE TABLE job_runs (
    id           TEXT PRIMARY KEY,
    job_id       TEXT NOT NULL,
    trigger      TEXT NOT NULL,                         -- schedule | manual | startup | watcher
    started_at   TEXT NOT NULL,
    finished_at  TEXT,
    status       TEXT NOT NULL,                         -- running | succeeded | failed | interrupted
    summary      TEXT,
    error        TEXT
);
CREATE INDEX idx_job_runs_job ON job_runs(job_id, started_at);

CREATE TABLE http_cache (
    url            TEXT PRIMARY KEY,
    etag           TEXT,
    last_modified  TEXT,
    body           TEXT,
    status         INTEGER,
    fetched_at     TEXT NOT NULL
);

-- Single-row lease so that only one GinHub process runs the background worker
-- against a given database.
CREATE TABLE worker_lease (
    id          INTEGER PRIMARY KEY CHECK (id = 1),
    owner       TEXT NOT NULL,
    expires_at  TEXT NOT NULL
);
