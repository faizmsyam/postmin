// Smoke test Fase 2: alur nyata di browser (bukan mock).
// Jalankan: node e2e/smoke.mjs  (butuh dev server di localhost:5180 dan API di 8085)
import { chromium } from '/tmp/node_modules/playwright/index.mjs';

const BASE = process.env.BASE ?? 'http://localhost:5180';

const assert = (cond, msg) => {
	if (!cond) throw new Error('FAIL: ' + msg);
	console.log('ok  ' + msg);
};

// Pakai Chrome lokal supaya tidak perlu unduh browser Playwright.
const browser = await chromium.launch({ channel: 'chrome' });
const page = await browser.newPage();
const errors = [];
// Chrome mencatat setiap respons 4xx sebagai console error; itu perilaku normal,
// bukan bug aplikasi. Yang kita pedulikan: error JS dan error console lainnya.
const isNetworkLog = (t) => t.startsWith('Failed to load resource');
page.on('console', (m) => m.type() === 'error' && !isNetworkLog(m.text()) && errors.push(m.text()));
page.on('pageerror', (e) => errors.push(String(e)));

const t0 = Date.now();
await page.goto(BASE, { waitUntil: 'load' });
// SPA: konten muncul setelah hidrasi. Sejak Fase 3 halaman pertama adalah AuthGate,
// jadi daftar dulu; baru sidebar muncul.
await page.waitForSelector('form', { timeout: 10000 });
await page.getByRole('button', { name: /Belum punya akun/ }).click();
await page.fill('input[type="email"]', `sm${Date.now()}@t.dev`);
await page.fill('input[type="password"]', 'supersecret');
await page.getByRole('button', { name: 'Daftar', exact: true }).click();
await page.waitForSelector('aside', { timeout: 10000 });
assert(Date.now() - t0 < 8000, `halaman siap ${Date.now() - t0} ms (< 8000)`);

assert(
	await page.locator('aside').getByText('postmin', { exact: true }).isVisible(),
	'sidebar render'
);

// buka POST json dari tree
// Baris tree, bukan tombol aksi (⇢/×) yang aria-label-nya juga memuat nama request.
await page.locator('aside nav button.row', { hasText: 'POST json' }).click();
// URL eksplisit: demo memakai {{base_url}}, dan environment akun baru belum tentu punya.
await page.fill('input[aria-label="URL"]', 'https://httpbin.org/post');
await page.getByRole('button', { name: 'Send' }).click();
await page.waitForSelector('text=200 OK', { timeout: 20000 });
assert(await page.isVisible('text=200 OK'), 'POST json -> 200 OK');

const pretty = await page.locator('pre').first().innerText();
assert(pretty.includes('"name": "Budi"'), 'body JSON tampil dan ter-pretty');

// status 404
await page.locator('aside nav button.row', { hasText: 'Status 404' }).click();
await page.fill('input[aria-label="URL"]', 'https://httpbin.org/status/404');
await page.getByRole('button', { name: 'Send' }).click();
await page.waitForSelector('text=404 NOT FOUND', { timeout: 20000 });
assert(await page.isVisible('text=404 NOT FOUND'), 'status 404 diteruskan apa adanya');

// response besar 200 KB
await page.locator('aside nav button.row', { hasText: 'Besar (200 KB)' }).click();
await page.fill('input[aria-label="URL"]', 'https://httpbin.org/bytes/204800');
await page.getByRole('button', { name: 'Send' }).click();
// waitForSelector, bukan waitForFunction: CSP produksi tidak mengizinkan unsafe-eval,
// jadi predicate yang di-serialize Playwright ditolak browser.
await page.waitForSelector('text=200 OK', { timeout: 30000 });
await page.getByRole('button', { name: 'Raw' }).click();
const raw = await page.locator('pre').first().innerText();
assert(raw.length > 1000, `response 200 KB tampil (${raw.length} char)`);

// tab bar: 3 tab terbuka
const tabs = await page.locator('main > div').first().getByRole('button').count();
assert(tabs >= 3, `tab multi-request (${tabs} tombol di tab bar)`);

// tutup tab
await page.getByRole('button', { name: 'Tutup Status 404' }).click();
assert(!(await page.isVisible('text=404 NOT FOUND')), 'tab tertutup');

// request baru (tombol + di tab bar)
await page.getByRole('button', { name: 'Request baru' }).click();
assert(await page.isVisible('input[aria-label="URL"]'), 'request baru membuka tab');

// error state: backend mati -> pesan jelas (simulasikan dengan URL diblokir guard)
await page.fill('input[aria-label="URL"]', 'http://169.254.169.254/latest/meta-data/');
await page.getByRole('button', { name: 'Send' }).click();
// 403 = guard strict. 502 = POSTMIN_ALLOW_PRIVATE=true (mode fleksibel): guard meloloskan,
// metadata endpoint-nya sendiri yang tidak menjawab.
await page.waitForSelector('text=/40[3]|50[2]/', { timeout: 20000 });
const body = await page.locator('pre').first().innerText();
assert(
	body.includes('blocked_target') || body.includes('upstream_error'),
	'request ke metadata cloud tidak sukses dan alasannya tampil di UI'
);

assert(errors.length === 0, `tidak ada error console (${errors.length})`);
if (errors.length) console.log(errors);

await browser.close();
console.log('\nSEMUA LULUS');
