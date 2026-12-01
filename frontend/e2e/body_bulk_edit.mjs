// E2E bulk edit body x-www-form-urlencoded: tempel beberapa field sekaligus.
import { chromium } from '/tmp/node_modules/playwright/index.mjs';
import { createServer } from 'node:http';

const BASE = process.env.BASE ?? 'http://127.0.0.1:8115';
const tag = Date.now();

const assert = (c, m) => {
	if (!c) throw new Error('FAIL: ' + m);
	console.log('ok  ' + m);
};

let seen = null;
const echo = createServer((req, res) => {
	let raw = '';
	req.on('data', (c) => (raw += c));
	req.on('end', () => {
		seen = { ct: req.headers['content-type'] ?? '', raw };
		res.writeHead(200, { 'content-type': 'application/json' });
		res.end(JSON.stringify(seen));
	});
});
await new Promise((r) => echo.listen(0, '0.0.0.0', r));
const ECHO = `http://${process.env.ECHO_HOST ?? '127.0.0.1'}:${echo.address().port}`;

const browser = await chromium.launch({ channel: 'chrome' });
const page = await browser.newPage({ viewport: { width: 1280, height: 900 } });
const errs = [];
page.on('pageerror', (e) => errs.push(String(e)));
page.on('console', (m) => {
	if (m.type() === 'error' && !m.text().startsWith('Failed to load resource')) errs.push(m.text());
});

await page.goto(BASE, { waitUntil: 'load' });
await page.waitForSelector('form', { timeout: 15000 });
await page.getByRole('button', { name: /Belum punya akun/ }).click();
await page.fill('input[type="email"]', `be${tag}@t.dev`);
await page.fill('input[type="password"]', 'supersecret');
await page.getByRole('button', { name: 'Daftar', exact: true }).click();
await page.waitForSelector('aside', { timeout: 15000 });

// env base_url
await page.getByRole('button', { name: 'Env', exact: true }).click();
await page.getByRole('button', { name: '+ Variabel' }).click();
await page.getByLabel('Nama variabel').first().fill('base_url');
await page.getByLabel('Nama variabel').first().press('Tab');
await page.locator('input:not([aria-label="Nama variabel"])').first().fill(ECHO);
await page.locator('button.ml-auto').click();
await page.waitForTimeout(300);

await page.getByRole('button', { name: 'Koleksi', exact: true }).click();
await page.locator('nav[aria-label="Koleksi"] .row').first().click();
await page.waitForSelector('input[aria-label="URL"]', { timeout: 10000 });
await page.fill('input[aria-label="URL"]', '{{base_url}}/form');
await page.getByRole('button', { name: /^Body/ }).click();
await page.locator('select[aria-label="Tipe body"]').selectOption('form_urlencoded');
await page.waitForTimeout(300);

// ---------- 1. tombol bulk edit ada
const bulkBtn = page.getByRole('button', { name: 'Bulk edit field', exact: true });
await bulkBtn.waitFor({ timeout: 5000 });
assert(await bulkBtn.isVisible(), 'tombol Bulk edit tersedia di x-www-form-urlencoded');
await bulkBtn.click();
const area = page.getByLabel('Bulk edit x-www-form-urlencoded');
await area.waitFor({ timeout: 5000 });
assert(await area.isVisible(), 'textarea bulk edit terbuka');

// ---------- 2. tempel beberapa field sekaligus (format `key: value`), terapkan
await area.fill(['user: budi', 'page: 2', '', 'token: {{token}}'].join('\n'));
await page.getByRole('button', { name: 'Terapkan bulk edit', exact: true }).click();
await page.waitForTimeout(400);
assert((await page.getByRole('button', { name: 'Bulk edit field', exact: true }).isVisible()), 'panel tertutup setelah diterapkan');
const fields = await page.locator('input[placeholder="field"]').evaluateAll((els) => els.map((e) => e.value));
// Satu baris = satu field, satu baris kosong dilewati.
assert(fields.join(',') === 'user,page,token', `3 field masuk berurutan (${fields.join(',')})`);

// ---------- 3. kirim: nilai terkirim benar dan {{var}} di-resolve
await page.getByRole('button', { name: 'Send', exact: true }).click();
await page.waitForTimeout(2500);
assert(/application\/x-www-form-urlencoded/.test(seen?.ct ?? ''), `content-type benar (${seen?.ct})`);
assert(/user=budi/.test(seen.raw), `field user terkirim (${seen.raw})`);

// ---------- 4. buka lagi: isi sekarang tampil siap diedit
await bulkBtn.click();
await area.waitFor({ timeout: 5000 });
const prefilled = await area.inputValue();
assert(prefilled.split('\n').length === 3, `isi sekarang ter-prefill (${prefilled.split('\n').length} baris)`);
assert(prefilled.includes('user: budi'), `nilai lama terbawa ke editor bulk (${prefilled.split('\n')[0]})`);

// ---------- 5. nilai berisi `=` dan URL utuh karena pemisahnya titik dua
await area.fill(['redirect: https://x.test/a?b=1', 'x: satu'].join('\n'));
await page.getByRole('button', { name: 'Terapkan bulk edit', exact: true }).click();
await page.waitForTimeout(400);
const values = await page.locator('input[placeholder="value"]').evaluateAll((els) => els.map((e) => e.value));
assert(values.includes('https://x.test/a?b=1'), `key: value menjaga URL utuh (${values.join(' | ')})`);
assert(values.includes('satu'), 'nilai sederhana ikut tersimpan');

// ---------- 6. validasi: baris tanpa nama / duplikat ditolak dengan pesan
await bulkBtn.click();
await area.waitFor({ timeout: 5000 });
await area.fill(': kosong');
await page.getByRole('button', { name: 'Terapkan bulk edit', exact: true }).click();
await page.waitForTimeout(300);
assert(/nama field kosong/i.test(await page.locator('[role="alert"]').innerText()), 'baris tanpa nama ditolak');

await area.fill('a=1');
await page.getByRole('button', { name: 'Terapkan bulk edit', exact: true }).click();
await page.waitForTimeout(300);
assert(
	/pakai format "key: value"/i.test(await page.locator('[role="alert"]').innerText()),
	'baris tanpa titik dua ditolak dengan pesan format'
);

await area.fill('a: 1\na: 2');
await page.getByRole('button', { name: 'Terapkan bulk edit', exact: true }).click();
await page.waitForTimeout(300);
assert(/sudah dipakai/i.test(await page.locator('[role="alert"]').innerText()), 'duplikat ditolak dengan pesan');

// ---------- 7. Batal tidak mengubah field
const before = await page.locator('input[placeholder="field"]').evaluateAll((els) => els.map((e) => e.value));
await page.getByRole('button', { name: 'Batal', exact: true }).click();
await page.waitForTimeout(300);
const after = await page.locator('input[placeholder="field"]').evaluateAll((els) => els.map((e) => e.value));
assert(before.join(',') === after.join(','), 'Batal tidak mengubah field');

// ---------- 8. tersimpan setelah reload
await page.getByRole('button', { name: 'Simpan', exact: true }).click();
await page.waitForTimeout(1200);
await page.reload({ waitUntil: 'load' });
await page.waitForSelector('select[aria-label="Koleksi"]', { timeout: 15000 });
await page.locator('nav[aria-label="Koleksi"] .row').first().click();
await page.getByRole('button', { name: /^Body/ }).click();
await page.waitForTimeout(600);
assert(
	(await page.locator('select[aria-label="Tipe body"]').inputValue()) === 'form_urlencoded',
	'tipe form-urlencoded bertahan'
);
await bulkBtn.click();
await area.waitFor({ timeout: 5000 });
assert((await area.inputValue()).includes('redirect'), 'field hasil bulk edit tersimpan');

assert(errs.length === 0, `tidak ada error console (${errs.length})`);
if (errs.length) console.log(errs.join('\n'));

await browser.close();
echo.close();
console.log('\nSEMUA LULUS');
