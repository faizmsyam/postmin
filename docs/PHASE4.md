# Fase 4: sharing, export/import, secret terenkripsi

Status: selesai, backend + UI, terverifikasi end-to-end.

## Yang dibangun

| Bagian | File |
| --- | --- |
| Migrasi sharing (invites, public_links, secret_vars) | `backend/crates/api/migrations/0002_sharing.sql` |
| AES-256-GCM + manajemen key | `backend/crates/core/src/secret.rs` |
| Sanitasi, export/import 5 format | `backend/crates/core/src/share.rs` |
| Undangan, role, link publik, export, import, secret | `backend/crates/api/src/routes_share.rs` |
| base64 decode (dipakai secret key) | `backend/crates/core/src/apply.rs` |
| Dialog Bagikan (anggota, link, export/import) | `frontend/src/lib/components/ShareDialog.svelte` |
| Halaman publik read-only | `frontend/src/routes/p/[token]/+page.svelte` |

## Endpoint baru

| Method | Path | Keterangan |
| --- | --- | --- |
| GET | /api/workspaces/{id}/members | anggota + undangan pending |
| POST | /api/workspaces/{id}/invites | undang via email, role editor/viewer, token 7 hari |
| POST | /api/invites/accept | terima undangan (email harus cocok, token sekali pakai) |
| POST | /api/collections/{id}/links | link publik read-only, password opsional, kedaluwarsa wajib |
| GET | /api/public/{token} | **publik**, tanpa session, hasil selalu disanitasi |
| GET | /p/{token} | halaman manusia (SPA read-only) yang memanggil endpoint di atas |
| GET | /api/collections/{id}/export?format= | yaml · folder · postman · json · openapi · curl |
| POST | /api/workspaces/{id}/import | postman · openapi · curl · har · insomnia · json (auto-detect) |

## Verifikasi (output nyata)

```
cargo test --workspace      42 test lulus
cargo clippy -D warnings    bersih
cargo fmt --check           bersih
npm run check               0 error, 0 warning
backend/tests/sharing.mjs   31 lulus
frontend/e2e/phase4.mjs     18 lulus
frontend/e2e/phase3.mjs     13 lulus (regresi)
```

Alur yang terbukti: owner mengundang guest sebagai viewer → undangan hanya bisa diterima
oleh email yang dituju → token sekali pakai → viewer bisa membaca tapi tidak bisa menulis
(403) → link publik dibuka tanpa login → link berpassword menolak tanpa password dan
menerima dengan password benar → kelima format export jalan dan tidak ada yang memuat
secret → import Postman dan cURL berhasil → proxy mengirim secret hasil dekripsi ke target.

## Bukti enkripsi (dicek langsung di SQLite)

```
plaintext 'TOPSECRET-XYZ' ditemukan di: TIDAK ADA (bersih)

kolom vars:
  Local -> {"base_url":{"value":"https://httpbin.org"},"token":{"value":"","secret":true}}

secret_vars:
  token: oayZZezn6fjwidjeU1KJbRGSRjNPr9K9...   (nonce||ciphertext, base64)
```

Pemeriksaan menyapu **semua tabel dan semua kolom**, bukan hanya kolom yang kita duga.
Skrip: `backend/tests/check_plaintext.py`.

## Tujuh bug nyata yang ditemukan test

1. **Parser cURL menganggap kata `curl` sebagai URL**, jadi setiap import cURL menghasilkan
   URL `"curl"`. Sekarang token pertama dilewati.
2. **Parser cURL membuang header `Content-Type`** yang dikirim user secara eksplisit.
3. **Nilai secret tetap tersimpan plaintext di kolom `vars`** meski sudah dienkripsi ke
   `secret_vars`. Ini pelanggaran langsung terhadap spesifikasi. Sekarang kolom `vars`
   hanya menyimpan nilai non-secret (`{"value":"","secret":true}` untuk secret), dan
   ciphertext hidup terpisah. Diverifikasi dengan penyapuan seluruh database.
4. **`/p/{token}` dipakai dua hal sekaligus**: endpoint JSON dan halaman SPA. JSON menang,
   jadi halaman publik tidak pernah dirender. Endpoint JSON dipindah ke `/api/public/{token}`.
5. **`$app/state` tidak bisa diandalkan** untuk SPA statis di SvelteKit 3; `page.params`
   kosong saat hidrasi. Token sekarang dibaca dari `location.pathname`.
6. **Halaman publik crash 500** karena dokumen dari server tidak punya `id` (kunci
   `{#each}` bernilai `undefined`). Kunci sekarang berbasis index.
7. **Core menghilangkan array kosong saat serialisasi**, jadi `f.folders` bisa `undefined`
   dan loop di halaman publik meledak. Sekarang defensif dengan `?? []`.

Ditambah satu cacat UX: workspace bersama berlabel "(pribadi)" bagi anggota lain sehingga
tidak bisa dibedakan dari workspace sendiri. Sekarang anggota melihat role-nya.

## Manajemen key

Prioritas: `POSTMIN_SECRET_KEY` (base64, 32 byte) → `POSTMIN_SECRET_KEY_FILE` →
`<db>.key` (dibuat otomatis, mode 0600).

Konsekuensi yang perlu kamu tahu: **kehilangan key berarti kehilangan semua secret**, bukan
kehilangan aplikasi. Untuk produksi, set `POSTMIN_SECRET_KEY` dari secret manager dan
backup terpisah dari database. Ganti key tidak didukung otomatis (belum ada re-enkripsi);
kalau perlu rotasi, jalankan skrip migrate kecil: decrypt dengan key lama, encrypt dengan
key baru.

## Belum ada di Fase 4

- Version history UI + restore (tabel `collection_versions` terisi tiap update).
- Sinkronisasi Git dua arah (bagian dari Fase 6 di readme, bukan Fase 4).
- Rotasi key otomatis.
- Pengiriman email undangan. Token ditampilkan sekali di UI untuk disalin manual; integrasi
  SMTP di luar cakupan.
