# Fase 5: scripting, tests, collection runner, CLI, version history

Status: selesai dan terverifikasi end-to-end (backend, UI, CLI).

## Yang dibangun

| Bagian | File |
| --- | --- |
| Sandbox QuickJS + batas memori/timeout | `backend/crates/core/src/script.rs` |
| API skrip ala Postman (`pm.test`, `pm.expect`, `pm.environment`) | `backend/crates/core/src/script_prelude.js` |
| Runner (dipakai API + CLI) + JUnit XML | `backend/crates/proxy/src/runner.rs` |
| Parser CSV + data JSON | `backend/crates/core/src/csv.rs` |
| Endpoint `/script/run` | `backend/crates/api/src/routes_script.rs` |
| Endpoint `/collections/{id}/run`, `/runs/{id}` | `backend/crates/api/src/routes_run.rs` |
| Riwayat versi + restore | `backend/crates/api/src/routes_data.rs` |
| CLI `postmin run` | `backend/cli/src/main.rs` |
| Editor Scripts/Tests | `frontend/src/lib/components/ScriptEditor.svelte` |
| Panel hasil tests | `frontend/src/lib/components/ScriptResults.svelte` |
| Dialog Collection Runner | `frontend/src/lib/components/RunnerDialog.svelte` |
| Dialog riwayat versi | `frontend/src/lib/components/VersionHistory.svelte` |

## Endpoint baru

| Method | Path | Keterangan |
| --- | --- | --- |
| POST | /api/script/run | jalankan skrip pada response yang dipegang browser |
| POST | /api/collections/{id}/run | mulai run, 202 + `run_id` |
| GET | /api/runs/{run_id} | 202 saat masih jalan, 200 + laporan saat selesai |
| GET | /api/runs/{run_id}?format=junit | laporan JUnit XML |
| GET | /api/collections/{id}/versions | daftar snapshot versi |
| POST | /api/collections/{id}/versions | pulihkan versi sebagai versi baru |

## Sandbox

QuickJS (rquickjs) satu runtime baru per eksekusi. Batas keras: memori 32 MB, stack 1 MB,
wall-clock 5 detik lewat interrupt handler. Tidak ada `fetch`, `require`, `XMLHttpRequest`,
DOM, atau filesystem. Satu-satunya jalur keluar adalah fungsi host `__envGet/__envSet/__envUnset/__test/__log`
yang hanya menyentuh peta variabel dan daftar hasil milik eksekusi itu.

API: `pm.test(name, fn)`, `pm.expect(v).toBe/toEqual/toContain/toMatch/toBeTruthy/toBeFalsy/
toBeNull/toBeLessThan/toBeGreaterThan/toHaveLength/not`, `pm.environment.get/set/unset/has`,
`pm.response.status/headers/body/responseTime/text()/json()`, `console.log/info/warn/error`.

Nilai secret yang ditulis skrip **tidak pernah** dikembalikan ke browser: `/api/script/run`
menampilkannya sebagai `••••`. Secret bisa dibaca skrip karena dimuat server-side.

## Runner

- Urutan request mengikuti koleksi (root lalu folder secara depth-first), scope variabel
  berlapis: environment → koleksi → folder.
- Satu baris data = satu putaran penuh. Nilai kolom kosong **tidak** menimpa environment.
- Request chaining: variabel yang di-set skrip satu request terpakai di request berikutnya
  pada baris yang sama.
- Request tanpa test tetap dijalankan dan tetap bisa gagal (error transport = gagal).
- Body dibatasi `POSTMIN_MAX_RESPONSE_BYTES`; kelebihan dipotong dan dicatat sebagai log.

## CLI

```
postmin run collection.yaml --env env.yaml --data data.csv --junit junit.xml --json report.json
postmin run - --env env.yaml              # koleksi dari stdin
postmin run collection.yaml --allow-private   # localhost/private, untuk CI lokal
```

Exit code: 0 semua lulus, 1 ada yang gagal, 2 salah pakai/konfigurasi.
`--allow-private` membuka loopback/privat, tapi `--no-insecure-tls` tetap menolak mematikan
verifikasi TLS kecuali `--allow-private` aktif.

Build: `cargo build -p postmin-cli` → `backend/target/debug/postmin`.

## Verifikasi (output nyata)

```
cargo test --workspace            56 lulus (core 37, api 11, proxy 5, spasial 3)
cargo clippy --workspace --all-targets -- -D warnings   bersih
cargo fmt --check                 bersih
npm run check                     0 error, 0 warning
npm run build                     sukses, 200 KB

backend/tests/runner.mjs          27 lulus
backend/tests/script_mask.mjs      4 lulus (secret tidak bocor lewat header)
backend/tests/sharing.mjs         31 lulus (regresi Fase 4)
backend/tests/secrets.mjs         12 lulus (regresi Fase 4)
frontend/e2e/phase5.mjs           16 lulus
frontend/e2e/phase4.mjs           18 lulus (regresi)
frontend/e2e/phase3.mjs           13 lulus (regresi)
```

Bukti dari CLI (echo server lokal, 2 request × 3 baris CSV):

```
ok   row 1 · echo token · 200 · 19 ms
       ✓ status 200
       ✓ body membawa token
       ✓ id benar
ok   row 1 · pakai nilai dari request sebelumnya · 200 · 0 ms
       ✓ header chaining
...
Fase5 Demo · 6 request · 6 lulus · 0 gagal · 38 ms
```

Assertion yang sengaja dirusak menghasilkan exit 1 dan laporan `row 1 · echo token ·
status 200: diharapkan 200 = 201`. Target lokal tanpa `--allow-private` diblokir guard
(`blocked: host not allowed: port 8099 not allowed`).

Bukti dari dalam image Docker (`postmin:fase5`, 30 MB, runtime alpine):

```
$ docker run --rm -v /tmp/fase5:/w -w /w --entrypoint /postmin postmin:fase5 \
    run col_cli.yaml --var id=7 --allow-private --junit /w/junit_container.xml
ok   row 1 · lewat container · 200 · 73 ms
       ✓ status 200
       ✓ id
Container CLI · 1 request · 1 lulus · 0 gagal · 110 ms
```

Sandbox di dalam container: `pm.test` lulus, `typeof fetch === 'undefined'`, dan
`while(true){}` diputus tepat 5 detik (`"error":"script gagal dijalankan: interrupted"`).
Runtime image adalah `alpine:3` (bukan scratch) + `libgcc`: QuickJS adalah kode C, dan
loader musl yang di-hardcode (`/lib/ld-musl-x86_64.so.1`) tidak ada di arm64.

Bukti chaining lewat UI: pre-request `pm.environment.set('t','T'+id)` pada request pertama,
header `x-t: {{t}}` pada request kedua, test `pm.expect(pm.response.json().headers['x-t'])`
lulus untuk kedua baris data.

## Batas ukuran body (413)

Batas default axum adalah **2 MB**, dan itu berlaku sebelum handler mana pun jalan. Akibatnya
export Postman/Bruno berukuran beberapa MB ditolak `413 Payload Too Large` dengan body teks
polos yang tidak bisa ditampilkan UI.

Sekarang:

- Batas eksplisit `POSTMIN_MAX_BODY_BYTES`, default **10 MB**, dipasang lewat
  `DefaultBodyLimit` sehingga semua endpoint punya angka yang sama.
- 413 dari axum ditangkap middleware dan diubah jadi JSON:
  `{"error":"payload_too_large","message":"body melebihi batas 10 MB; naikkan POSTMIN_MAX_BODY_BYTES bila perlu"}`.
- UI menolak file > 10 MB di browser sebelum upload, dengan pesan berisi ukuran file.

Verifikasi (`backend/tests/body_limit.mjs`, 6 assert): payload 3.0 MB (di atas batas lama)
diterima 201 dengan 12/12 request utuh; payload 11 MB ditolak 413 ber-JSON; dan server yang
dijalankan dengan `POSTMIN_MAX_BODY_BYTES=2097152` menolak payload yang sama, membuktikan
env var benar-benar mengikat.

## Import JSON (deteksi otomatis)

`POST /api/workspaces/{id}/import` dengan `format: "json"` menerima JSON apa pun yang
bentuknya dikenali, tanpa memaksa pengguna memilih program asalnya:

| Bentuk yang dikenali | Penanda |
| --- | --- |
| postmin native | `schema_version` + `requests` |
| Postman v2.1 | `info` + `item` |
| Insomnia | `resources[]` dengan `_type` |
| OpenAPI / Swagger | `openapi` atau `swagger` |
| HAR | `log.entries` |

Urutan penting: dokumen postmin native dicek lebih dulu supaya round-trip tidak kehilangan
field. Bentuk asing ditolak dengan 400 `bad_import` yang menyebut format yang didukung,
bukan 500.

`format: "insomnia"` juga tersedia eksplisit. Parser Insomnia memetakan `request_group`
menjadi folder, `headers[{name,value}]` menjadi header, dan `body.mimeType` + `body.text`
menjadi body JSON/raw. Grup bersarang dibuat datar: model postmin mendukung nesting, tapi
re-parenting ekspor yang diedit tangan berisiko siklus.

Export `?format=json` mengeluarkan dokumen native (pretty-printed), sehingga hasil export
bisa langsung diimpor kembali. Seperti format lain, export selalu disanitasi: nilai secret
menjadi `{{secret}}`.

### Grouping OpenAPI

Setiap operasi masuk folder:

1. `tags[0]` kalau ada, karena itu yang penulis spec maksud sebagai grup.
2. Kalau tidak, segmen path pertama yang bukan parameter (`/users/{id}` → `users`).
3. Grup dari path yang hanya berisi satu request dikembalikan ke root: folder `health` untuk
   satu endpoint cuma noise. `tags` tidak pernah di-collapse, karena tag adalah keputusan penulis.

Nama request adalah `"<METHOD> <summary|operationId>"`, supaya tiga GET di folder yang sama
tidak tampil identik. Contoh nyata: spec dengan `/users`, `/users/{id}`, `/orders`,
`/orders/{id}/items`, `/health` menghasilkan folder `Users` (3) dan `orders` (2), plus
`/health` di root.

## Hapus request dan koleksi

| Method | Path | Keterangan |
| --- | --- | --- |
| DELETE | /api/collections/{id} | hapus koleksi (versi + link publik ikut cascade) |
| POST | /api/collections/{id}/requests/delete | `{path: ["Users"], name: "GET List"}` |

Menghapus request adalah read-modify-write pada dokumen JSON dengan snapshot versi lebih dulu,
sama seperti update: penghapusan bisa di-undo lewat version history. Path yang salah atau nama
yang tidak ada menghasilkan 404, bukan sukses palsu.

Di UI: tombol `×` muncul saat kursor di atas request (dengan konfirmasi), dan tombol **Hapus**
di toolbar sidebar menghapus koleksi aktif. Keduanya menulis tree dulu lalu menyimpan, jadi
kalau penyimpanan gagal tree tetap benar dan errornya tampil.

## Hapus koleksi dan design system

### Hapus koleksi

Tombol **Hapus** di toolbar sidebar (gaya danger, hanya aktif untuk koleksi tersimpan) membuka
dialog konfirmasi yang menyebut nama koleksi, jumlah request, dan apa lagi yang ikut hilang
(riwayat versi + link publik). Konfirmasi memakai `ConfirmDialog`, bukan `window.confirm`:
dialog bawaan tidak bisa menyebut nama item, tidak bisa menampilkan bahaya, dan memblokir
main thread.

Detail perilaku yang penting:

- Fokus awal ada di **Batal**, jadi Enter refleks tidak menghapus apa pun.
- `Escape` dan klik di luar dialog membatalkan.
- Focus trap: Tab tidak keluar dari dialog selama terbuka.
- `aria-modal`, `role="alertdialog"`, `aria-labelledby`/`aria-describedby` terisi.

Penghapusan request dan folder di tree memakai dialog yang sama, dengan label tombol yang
spesifik (`Hapus 3 request`).

**Folder dan pemindahan request.** Tombol **+ Folder** di atas tree membuat folder di akar;
tombol **+** pada baris folder membuat subfolder. Klik dua kali nama folder untuk mengganti
namanya (Enter menyimpan, Escape membatalkan). Tombol **⇢** pada baris request membuka menu
"pindahkan ke…" berisi semua folder plus "Akar koleksi". Nama folder dipakai sebagai path,
jadi nama duplikat di antara saudaranya otomatis diberi akhiran angka. Ketiga aksi langsung
menyimpan koleksi, sama seperti hapus; tab request yang dipindah tetap terbuka karena id-nya
tidak berubah. Tombol **Hapus** koleksi tetap di toolbar panel koleksi, bukan di dalam folder.

**Tab response.** Urutannya JSON, Tree, Raw, Headers. **JSON** terpilih saat pertama kali
response datang dan menampilkan body yang sudah di-pretty-print 2 spasi, jadi response satu
baris langsung terbaca. Kalau body bukan JSON valid, tab ini menampilkan body apa adanya
(tidak ada error parser). **Raw** selalu body asli, **Tree** collapse + search, **Headers**
daftar header response.

**Tree JSON di kolom kiri.** Panel response punya tombol **◧ Tree kiri** (aktif secara
default untuk body JSON): tree collapse + search tampil di kolom kiri panel, sementara tab
Tree/Raw/Headers tetap bekerja di kolom kanan. Filter yang sama menyaring keduanya, dan
tombol itu menyembunyikan/menampilkan kolom tanpa reload. Di atas 8 MB tree tidak dirender
(diparse di main thread), sehingga kolomnya tidak muncul dan tab Raw tetap tersedia.

### Design system (skill `ui-ux-pro-max`)

Arah yang dipakai dari tool: **Minimalism/Swiss, dark, density 8 (dashboard)**. Keputusan yang
diterapkan:

| Aspek | Keputusan |
| --- | --- |
| Token | semua warna di `app.css`; komponen hanya memakai nama semantik |
| Aksi aman | hijau `--color-primary` (Send, Simpan) |
| Aksi destruktif | merah `--color-danger`, gaya `btn-danger` / `btn-danger-solid` |
| Radius | 4/6/10 px, konsisten |
| Motion | 150 ms, dimatikan oleh `prefers-reduced-motion` |
| Fokus | `:focus-visible` 2px accent, tidak pernah dihapus |

`.btn`, `.tab`, `.field` sekarang didefinisikan sekali di `app.css`; sebelumnya disalin di
sepuluh komponen dengan nilai yang mulai menyimpang. Ukuran tombol naik dari ~22 px ke 26-28 px
supaya nyaman diklik.

Verifikasi aksesibilitas nyata (diukur di browser): kontras teks utama **15.59:1** (syarat 4.5:1),
tinggi tombol **28 px**.

Verifikasi: `frontend/e2e/collection_delete.mjs` (14 assert: dialog, bukan `window.confirm`,
fokus aman, Escape/Batal, hapus sungguhan, kontras, ukuran tombol).

## Autocomplete variabel `{{...}}`

Mengetik `{{` di URL, nilai header, nilai query, atau body langsung memunculkan daftar
variabel. Nama yang diketik memfilter daftar; urutannya prefix-match dulu (`ba` menaruh
`base_url` di atas `user_base_url`).

| Tombol | Aksi |
| --- | --- |
| `↑` `↓` | pindah pilihan |
| `Enter` / `Tab` | sisipkan nama terpilih |
| `Esc` | tutup daftar tanpa mengubah teks |
| `Ctrl/Cmd` + `Space` | buka daftar di posisi kursor |

Detail:

- Sumber saran = variabel environment aktif, ditambah variabel dinamis backend
  (`$uuid`, `$timestamp`, `$isoTimestamp`, `$randomInt`).
- Sisipan mengganti sebagian nama yang sudah diketik, jadi `{{ba` + Enter menjadi
  `{{base_url}}` — tidak ada pengetikan ulang dan tidak ada `}}}}`.
- Kurung kurawal penutup yang sudah diketik user dibuang, jadi menempel di teks yang sudah
  berisi `{{tok}}` juga aman.
- Nama yang tidak ada memberi pesan "Tidak ada variabel X. Tambahkan di tab Env.".
- Implementasi: `VarInput.svelte` (input + popup), dipakai di URL, header, query, dan body.
  App tidak pernah mem-parse input ini, hanya menyimpan string, jadi popup cukup dan bekerja
  sama di semua field.

Verifikasi: `frontend/e2e/var_autocomplete.mjs` (15 assert: muncul, filter, urutan prefix,
Enter/Tab/Arrow/Escape, header, body, nama tak dikenal).

## Pencarian di koleksi

Kotak cari di atas tree (`⌘K` / `Ctrl+K`) menyaring seluruh koleksi, termasuk folder
bersarang. Yang dicocokkan, tanpa peduli huruf besar/kecil:

| Dicari | Contoh |
| --- | --- |
| Judul request | `pengguna` → *Daftar pengguna*, *Buat pengguna* |
| URL | `invoice` → *Invoice PDF* |
| Method | `patch` → *Promote admin* |
| Nama folder | `orders` → seluruh isi folder itu |

Hasil tampil datar dengan path foldernya (`users / admin`), karena endpoint yang dicari
sering tersembunyi beberapa level. `Enter` membuka hasil pertama, `Escape` mengembalikan tree
lengkap, dan jumlah hasil ditampilkan supaya jelas ada berapa yang cocok.

Verifikasi: `frontend/e2e/search.mjs` (15 assert, termasuk nested folder dan shortcut).

## Guard: localhost dan port

**Localhost sekarang bisa diakses.** Sebelumnya backend menolak `localhost`/`127.0.0.1`
dengan `host resolves only to blocked addresses` — mematikan seluruh alur dev. Sekarang ada
flag terpisah dari `allow_private`:

- `POSTMIN_ALLOW_LOOPBACK` (default **true**): izinkan loopback saja.
- `POSTMIN_ALLOW_PRIVATE` (default false): izinkan semua range privat/LAN.

Loopback saja cukup untuk dev server di mesin yang sama, dan tetap menutup LAN perusahaan.
Resolver DNS juga menerima flag ini, jadi tidak ada lagi penolakan saat koneksi dibuka.

**Port tidak lagi dibatasi.** Allowlist lama (`80/443/8080/8443`) menolak 8113, 3000, 5173,
9200 — semua port yang wajar untuk API client. Yang mencegah SSRF adalah klasifikasi IP,
bukan daftar port.

**Nama host yang diizinkan (`POSTMIN_ALLOW_HOSTS`).** Container tidak bisa memakai
`localhost` untuk mencapai mesinmu: `localhost` di dalam container adalah container itu
sendiri. Alamat yang benar adalah `host.docker.internal`, tapi alamat itu berupa IP gateway
privat, jadi guard menolaknya. Sekarang `host.docker.internal` (dan
`host.containers.internal` untuk Podman) diizinkan **berdasarkan nama**, bukan IP:
meminta alamat IP privatnya langsung tetap 403, dan `169.254.169.254` tidak pernah lolos.

Bukti: `127.0.0.1:8113` dan `localhost:5173` lolos; `192.168.1.1` dan `10.0.0.1` tetap 403
tanpa `POSTMIN_ALLOW_PRIVATE`. Lihat `backend/tests/group_delete.mjs` dan unit test
`guard::tests::loopback_is_allowed_only_when_asked`.

**Catatan Docker:** kalau aplikasi jalan di container, `localhost` berarti container itu
sendiri, bukan mesinmu. Untuk dev server yang jalan di host (mis. `npm run dev` di port
5173), pakai `host.docker.internal:5173` — guard mengizinkannya karena itu alamat gateway,
dan pada Docker Desktop itu bukan loopback container.

Di UI (dialog Bagikan → Export / Import), format default adalah **JSON (deteksi otomatis)**,
dan ada tombol **Pilih file…** yang membaca `.json`/`.txt` (maks 10 MB) ke textarea. Nama file
menentukan format awal (`insomnia-*.json` → Insomnia, `postman-*.json` → Postman, dst), dan
nama koleksi diambil dari nama file supaya import kedua tidak bentrok 409.

Verifikasi: `backend/tests/import_json.mjs` (21 assert, semua format + round-trip + secret)
dan `frontend/e2e/import_json.mjs` (10 assert, paste + unggah file + pesan error).

## Bug nyata yang ditemukan test

1. **Hasil host function hilang.** Closure host memegang clone `Rc`, jadi `Rc::try_unwrap`
   di akhir selalu gagal dan mengembalikan hasil kosong: skrip jalan, tapi tidak ada test
   yang tercatat. Sekarang isi cell dikloning.
2. **Nilai secret bocor lewat header `x-postmin-script`.** `/proxy/send` mengembalikan
   semua nilai yang di-set skrip, termasuk variabel yang ditandai secret. Sekarang nilai
   secret tidak disertakan; namanya masuk daftar `masked`.
3. **Mask `••••` di header merusak encoding.** Nilai header HTTP adalah ISO-8859-1, jadi
   mengirim bullet UTF-8 membuat klien menampilkan mojibake (`â¢â¢â¢â¢`). Bukan kosmetik:
   artinya byte di luar ASCII jangan pernah masuk header. Kontraknya sekarang ASCII murni:
   `{"set":{...non-secret...},"masked":["token"]}`. Test `backend/tests/script_mask.mjs`
   memeriksa seluruh header bebas byte non-ASCII.
4. **`next_token` tidak terdefinisi di request kedua** saat skrip pre-request gagal karena
   port diblokir; pesannya sekarang eksplisit (`variabel tidak terdefinisi: ...`), bukan
   kegagalan test yang membingungkan.
5. **Pemilih body di UI ambigu.** Ada tiga `select` di halaman; memilih "select pertama"
   mengenai pemilih workspace. Selector test sekarang berbasis opsi khas (`option[value=graphql]`).
6. **Path loader musl di-hardcode di Dockerfile** (`/lib/ld-musl-x86_64.so.1`) gagal di
   arm64. Runtime sekarang `alpine:3`, yang membawa loader + CA sesuai arsitektur build.
7. **Dua import berturut-turut kena 409.** Nama koleksi tidak ikut berubah saat file dipilih,
   jadi import kedua memakai nama import pertama (`name_taken`). Sekarang memilih file selalu
   mengambil namanya.
8. **Deteksi format dari nama file saling menimpa.** `insomnia-x.json` cocok ke cabang
   `includes('insomnia')` lalu ditimpa fallback `endsWith('.json')`, sehingga file Insomnia
   diimpor sebagai JSON generik. `.json` sekarang cabang terakhir (`else if`).
9. **`413 Payload Too Large` sebelum handler jalan.** Batas bawaan axum 2 MB menolak import
   koleksi beberapa MB, dengan body teks polos yang tidak bisa ditampilkan UI. Sekarang ada
   `POSTMIN_MAX_BODY_BYTES` (default 10 MB) dan 413 berbadan JSON.

## Belum ada di Fase 5

- Scheduler/monitor berkala (readme menyebut opsional).
- Sync Git dua arah dan dokumentasi publik: Fase 6.
- Laporan run tidak dipersistenkan (disimpan di memori 1 jam). Yang durabel: version history
  dan artefak JUnit/JSON dari CLI.
- Rotasi kunci enkripsi masih manual (lihat PHASE4).
