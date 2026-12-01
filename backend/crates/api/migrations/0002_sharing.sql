-- Fase 4: sharing (invite, public link), secret terenkripsi, riwayat versi yang bisa dipulihkan.

-- Undangan & keanggotaan: token sekali pakai, bukan email blast.
CREATE TABLE invites (
    id           INTEGER PRIMARY KEY AUTOINCREMENT,
    workspace_id INTEGER NOT NULL REFERENCES workspaces(id) ON DELETE CASCADE,
    email        TEXT NOT NULL COLLATE NOCASE,
    role         TEXT NOT NULL CHECK (role IN ('editor', 'viewer')),
    token        TEXT NOT NULL UNIQUE,
    created_by   INTEGER REFERENCES users(id) ON DELETE SET NULL,
    created_at   INTEGER NOT NULL,
    accepted_at  INTEGER,
    expires_at   INTEGER NOT NULL
);
CREATE INDEX idx_invites_ws ON invites(workspace_id);

-- Link publik read-only. Token 256-bit; password opsional (argon2); kedaluwarsa wajib.
CREATE TABLE public_links (
    id            INTEGER PRIMARY KEY AUTOINCREMENT,
    collection_id INTEGER NOT NULL REFERENCES collections(id) ON DELETE CASCADE,
    token         TEXT NOT NULL UNIQUE,
    password_hash TEXT,
    expires_at    INTEGER NOT NULL,
    created_by    INTEGER REFERENCES users(id) ON DELETE SET NULL,
    created_at    INTEGER NOT NULL
);
CREATE INDEX idx_public_links_collection ON public_links(collection_id);

-- Secret disimpan terenkripsi di kolom sendiri, terpisah dari vars plaintext.
-- Nilai di sini adalah `nonce||ciphertext` base64 dari AES-256-GCM.
CREATE TABLE secret_vars (
    environment_id INTEGER NOT NULL REFERENCES environments(id) ON DELETE CASCADE,
    name           TEXT NOT NULL,
    ciphertext     TEXT NOT NULL,
    PRIMARY KEY (environment_id, name)
);

-- Riwayat versi sudah ada di 0001; ini hanya index untuk restore cepat.
CREATE INDEX IF NOT EXISTS idx_versions_collection ON collection_versions(collection_id, version DESC);
