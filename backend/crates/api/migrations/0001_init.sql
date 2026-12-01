-- Fase 3: auth, workspace, collection, environment, history.
-- SQLite untuk mode single-user/dev. Versi Postgres menyusul di Fase 4 (lihat docs).

CREATE TABLE users (
    id            INTEGER PRIMARY KEY AUTOINCREMENT,
    email         TEXT NOT NULL UNIQUE COLLATE NOCASE,
    password_hash TEXT,                       -- NULL untuk user OAuth-only (Fase 4)
    created_at    INTEGER NOT NULL
);

CREATE TABLE sessions (
    token      TEXT PRIMARY KEY,              -- 256-bit hex, bukan id sekuensial
    user_id    INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    created_at INTEGER NOT NULL,
    expires_at INTEGER NOT NULL
);
CREATE INDEX idx_sessions_user ON sessions(user_id);

CREATE TABLE workspaces (
    id         INTEGER PRIMARY KEY AUTOINCREMENT,
    name       TEXT NOT NULL,
    personal   INTEGER NOT NULL DEFAULT 0,
    owner_id   INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    created_at INTEGER NOT NULL
);

CREATE TABLE workspace_members (
    workspace_id INTEGER NOT NULL REFERENCES workspaces(id) ON DELETE CASCADE,
    user_id      INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    role         TEXT NOT NULL CHECK (role IN ('owner', 'editor', 'viewer')),
    PRIMARY KEY (workspace_id, user_id)
);

CREATE TABLE collections (
    id             INTEGER PRIMARY KEY AUTOINCREMENT,
    workspace_id   INTEGER NOT NULL REFERENCES workspaces(id) ON DELETE CASCADE,
    name           TEXT NOT NULL,
    schema_version INTEGER NOT NULL DEFAULT 1,
    -- Dokumen YAML/JSON utuh: satu sumber kebenaran untuk export dan Git sync.
    doc            TEXT NOT NULL DEFAULT '{}',
    version        INTEGER NOT NULL DEFAULT 1,   -- optimistic locking
    updated_at     INTEGER NOT NULL,
    UNIQUE (workspace_id, name)
);
CREATE INDEX idx_collections_ws ON collections(workspace_id);

CREATE TABLE collection_versions (
    id            INTEGER PRIMARY KEY AUTOINCREMENT,
    collection_id INTEGER NOT NULL REFERENCES collections(id) ON DELETE CASCADE,
    version       INTEGER NOT NULL,
    doc           TEXT NOT NULL,
    author_id     INTEGER REFERENCES users(id),
    created_at    INTEGER NOT NULL,
    UNIQUE (collection_id, version)
);

CREATE TABLE environments (
    id           INTEGER PRIMARY KEY AUTOINCREMENT,
    workspace_id INTEGER NOT NULL REFERENCES workspaces(id) ON DELETE CASCADE,
    name         TEXT NOT NULL,
    -- Variabel non-secret. Secret disimpan terenkripsi di env server (Fase 4).
    vars         TEXT NOT NULL DEFAULT '{}',
    UNIQUE (workspace_id, name)
);

CREATE TABLE history (
    id           INTEGER PRIMARY KEY AUTOINCREMENT,
    workspace_id INTEGER NOT NULL REFERENCES workspaces(id) ON DELETE CASCADE,
    user_id      INTEGER REFERENCES users(id) ON DELETE SET NULL,
    method       TEXT NOT NULL,
    url          TEXT NOT NULL,              -- sudah di-mask
    status       INTEGER,
    duration_ms  INTEGER,
    size_bytes   INTEGER,
    request_name TEXT NOT NULL DEFAULT '',
    created_at   INTEGER NOT NULL
);
CREATE INDEX idx_history_ws ON history(workspace_id, created_at DESC);
