# Fase 3: auth, workspace, database, environment, JSON tree

Status: selesai dan terverifikasi end-to-end.

## Yang dibangun

| Bagian | File |
| --- | --- |
| Migrasi SQLite (users, sessions, workspaces, members, collections, versions, environments, history) | `backend/crates/api/migrations/0001_init.sql` |
| Pool + migrasi + provisioning workspace otomatis | `backend/crates/api/src/db.rs` |
| argon2id, session token opaque, extractor `Auth`, cek role | `backend/crates/api/src/auth.rs` |
| register / login / logout / me | `backend/crates/api/src/routes_auth.rs` |
| workspace, collection, environment, history | `backend/crates/api/src/routes_data.rs` |
| render `{{var}}` (selalu masked) | `backend/crates/api/src/render.rs` |
| header keamanan + CSRF origin check | `backend/crates/api/src/lib.rs` |
| `render` / `render_masked` di core (dipakai API + CLI nanti) | `backend/crates/core/src/apply.rs` |
| login gate, sidebar, env editor, auth editor, body editor, JSON tree | `frontend/src/lib/components/*` |

## Endpoint baru

| Method | Path | Keterangan |
| --- | --- | --- |
| POST | /api/auth/register | buat akun + session cookie, workspace "Personal" otomatis |
| POST | /api/auth/login | masuk |
| POST | /api/auth/logout | hapus session di DB + cookie |
| GET | /api/auth/me | user aktif |
| GET/POST | /api/workspaces | daftar / buat workspace |
| GET/POST | /api/workspaces/{id}/collections | daftar / buat koleksi |
| GET/PUT | /api/collections/{id} | baca / tulis (optimistic version) |
| GET/POST | /api/workspaces/{id}/environments | daftar / simpan environment |
| GET | /api/workspaces/{id}/history | 200 request terakhir |
| POST | /api/render | resolve `{{var}}` tanpa mengirim |

## Verifikasi (output nyata)

```
cargo test --workspace          30 test lulus
cargo clippy -D warnings        bersih
cargo fmt --check               bersih
npm run check                   0 error, 0 warning
npm run build                   sukses, 200 KB

backend/tests/secrets.mjs       10/10 lulus
frontend/e2e/phase3.mjs         13/13 lulus
```

Alur E2E yang terbukti: register, isi environment (nama + nilai + tanda secret), buka
request ber-`{{base_url}}` dan Bearer `{{token}}`, kirim (200), JSON tree render, simpan
koleksi, history terisi, logout, login ulang, koleksi tetap ada dari database.

## Empat bug nyata yang ditemukan test, dan perbaikannya

1. **Secret bocor lewat `GET /environments`.** Nilai plaintext terkirim ke browser.
   Sekarang hanya `{"secret": true, "value": ""}`; proxy memuat nilai asli dari DB.
2. **`/api/render` punya flag `reveal` yang membocorkan secret.** Flag dihapus total;
   masking dilakukan di resolver (`render_masked`), jadi nilai asli tidak pernah
   terbentuk di string respons.
3. **Auth tidak pernah diteruskan ke proxy**, sehingga Bearer/Basic/API Key tidak terkirim.
   Sekarang `auth` diteruskan dan diterapkan server-side.
4. **`structuredClone` gagal pada proxy `$state` Svelte**, sehingga klik request tidak
   membuka tab sama sekali. Diganti clone via JSON.

Tambahan: field nama variabel sebelumnya `readonly` (fitur environment tidak bisa dipakai),
tombol user hanya mengosongkan state tanpa logout, dan layout koleksi memakai array header
sementara core mengharapkan map. Semua dibetulkan.

## Catatan CSP (penting kalau mengubah header)

SvelteKit menyisipkan script bootstrap inline dan menulis CSP-nya sendiri sebagai `<meta>`
berisi hash. Dua CSP digabung secara **irisan**, jadi header dari Rust tidak boleh
menetapkan `script-src`: kalau lebih ketat, bootstrap diblokir dan halaman tampil kosong.
Yang dipegang header hanya hal yang tidak bisa diatur `<meta>`:
`frame-ancestors 'none'; base-uri 'none'; form-action 'self'`.

## Belum ada di Fase 3 (sengaja)

- UI version history / restore. Tabel `collection_versions` sudah terisi tiap update,
  endpoint restore belum dibuat.
- Secret belum dienkripsi di DB (masih plaintext di kolom `vars`). Enkripsi AES-GCM
  dijadwalkan Fase 4 bersama sharing.
- Cookie `Secure` belum di-set karena pengembangan lewat HTTP. Aktifkan saat HTTPS.
- OAuth, PostgreSQL, kolaborasi realtime: Fase 4 dan 6.
