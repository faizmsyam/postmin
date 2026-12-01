# Fase 2: frontend dasar

Status: selesai. UI jalan di browser, alur end-to-end lulus 11 assert.

    cd frontend && npm install && npm run dev -- --port 5180     # UI  :5180
    cd backend && cargo run -p postmin-api                        # API :8080
    # vite meneruskan /api ke :8085 (port docker compose). Kalau API lokal di :8080,
    # ubah target proxy di vite.config.ts.

Atau satu perintah, satu image: `docker compose up --build` -> http://localhost:8085

## Yang dibangun

| Bagian | File |
| --- | --- |
| Sidebar tree (folder rekursif, collapse) | `src/lib/components/Tree.svelte` |
| Tab multi-request + tab bar | `src/routes/+page.svelte` |
| Editor method/URL/headers/body | `src/routes/+page.svelte` |
| Response viewer (status, timing, tab Pretty/Raw/Headers, copy, save) | `src/lib/components/ResponsePane.svelte` |
| State (Svelte 5 runes) + persist localStorage | `src/lib/state.svelte.ts` |
| Pengiriman lewat proxy + parsing meta | `src/lib/api.ts` |
| Efek ditunda (belum ada): CodeMirror, virtual list, worker JSON, environment | - |

## Hasil E2E (Chrome asli, bukan mock)

    node e2e/smoke.mjs

    ok  halaman siap 539 ms (< 3000)
    ok  sidebar render
    ok  POST json -> 200 OK
    ok  body JSON tampil dan ter-pretty
    ok  status 404 diteruskan apa adanya
    ok  response 200 KB tampil (194113 char)
    ok  tab multi-request (6 tombol di tab bar)
    ok  tab tertutup
    ok  request baru membuka tab
    ok  SSRF ditolak dan alasannya tampil di UI
    ok  tidak ada error console (0)
    SEMUA LULUS

## Anggaran ukuran

    build/ total        168 KB
    JS terbesar (gzip)  14.3 KB
    CSS (gzip)          10.5 KB -> ~2 KB gzip
    total JS gzip       ~48 KB   (spec: < 300 KB)

Tidak ada CodeMirror di Fase 2 (belum diperlukan untuk kirim/lihat response). Saat editor
body pindah ke CodeMirror di Fase 3, tambahkan lewat import dinamis agar tidak masuk bundle
awal: `const { EditorView } = await import('@codemirror/view')`.

## Keputusan desain yang perlu kamu tahu

1. **Renderer response belum virtualized.** Budget byte + peringatan di atas 1 MB sudah ada,
   dan body 200 KB tampil tanpa masalah (194k karakter di `<pre>`). Virtualisasi baru
   diperlukan untuk 50 MB; itu masuk Fase 3 bersama JSON tree.
2. **Persistensi di localStorage**, bukan IndexedDB. Cukup untuk satu koleksi demo.
   IndexedDB (PWA offline) dijadwalkan Fase 6; pindah sekarang berarti menulis lapisan
   storage yang akan diganti.
3. **Tab memegang salinan request.** Mengedit tab tidak langsung mengubah tree sampai
   `persist()` dipanggil saat Send. Ini meniru perilaku Postman dan mencegah tree
   berkedip saat mengetik.
4. **Proxy vite menunjuk :8085** karena port 8080 di mesin ini sudah dipakai container lain.

## Dependency audit (diperbarui)

`npm audit` sebelumnya melaporkan 7 kerentanan, 2 di antaranya high: advisories SvelteKit
(redirect ke situs tak tepercaya lewat enhanced form, XSS via cache-control, DoS form data)
dan `cookie` (nama/path/domain di luar batas). Versi 2.x tidak punya rilis penambal,
jadi seluruh set dinaikkan:

| Paket | Sebelum | Sesudah |
| --- | --- | --- |
| @sveltejs/kit | 2.70.4 | 3.4.1 |
| @sveltejs/adapter-static | 3.0.11 | 4.0.1 |
| @sveltejs/vite-plugin-svelte | 4.x | 7.3.2 |
| vite | 5.4.21 | 8.3.8 |
| typescript | 5.9.3 | 6.0.3 |

`npm audit` sekarang: **0 vulnerabilities**. Bundle tidak membesar (172 KB build, 20.8 KB
gzip chunk terbesar).

### Perubahan API SvelteKit 3 yang harus diketahui

1. `svelte.config.js` dihapus. Config pindah ke `sveltekit({...})` di `vite.config.ts`,
   dengan kunci yang datar (bukan lagi di dalam `kit: {}`).
2. `$lib` dihapus. Penggantinya subpath imports: `"imports": { "#lib/*": "./src/lib/*" }`
   di `package.json`, lalu `import x from '#lib/x'`.
3. `#lib/*` di-resolve oleh Vite tapi tidak ditulis ke tsconfig yang di-generate, jadi
   tambahkan manual satu baris `paths` di `tsconfig.json` agar svelte-check tidak error.
4. `tsconfig.json` extends `"$app/tsconfig"`, bukan lagi `.svelte-kit/tsconfig.json`.
5. Scaffolder `npm create svelte` sudah diganti `npx sv create`; proyek ini tidak
   memakainya (dibangun manual).

## Satu image untuk self-host

`/Dockerfile` sekarang tiga stage: `node:22-alpine` (build SPA) -> `rust:1-alpine`
(build API statis) -> `scratch` (binary + `/srv/web`). API melayani SPA lewat
`POSTMIN_STATIC_DIR`, dengan fallback ke `index.html` untuk route klien.
Ada integration test untuk itu: `cargo test -p postmin-api --test spa`.

Test itu menangkap bug nyata: `ServeDir::not_found_service` memaksa status 404 pada
semua route klien. Diganti `ServeDir::fallback`, sekarang 200 + HTML.
