// E2E body multipart/form-data: field teks + file, terkirim utuh ke target.
import { chromium } from '/tmp/node_modules/playwright/index.mjs';
import { createServer } from 'node:http';

const BASE = process.env.BASE ?? 'http://127.0.0.1:8115';
const tag = Date.now();

const assert = (c, m) => {
	if (!c) throw new Error('FAIL: ' + m);
	console.log('ok  ' + m);
};

// Echo server: kembalikan content-type dan body mentah supaya bisa diperiksa dari UI.
let seen = null;
const echo = createServer((req, res) => {
	const chunks = [];
	req.on('data', (c) => chunks.push(c));
	req.on('end', () => {
		const raw = Buffer.concat(chunks).toString('latin1');
		seen = { ct: req.headers['content-type'] ?? '', raw };
		res.writeHead(200, { 'content-type': 'application/json' });
		res.end(JSON.stringify({ ct: seen.ct, body: raw }));
	});
});
await new Promise((r) => echo.listen(0, '0.0.0.0', r));
// Echo harus listen di 0.0.0.0: saat UI dibuka dari container, API memanggil balik lewat
// host.docker.internal, dan alamat itu bukan loopback dari sudut pandang echo.
const HOST = process.env.ECHO_HOST ?? '127.0.0.1';
const ECHO = `http://${HOST}:${echo.address().port}`;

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
await page.fill('input[type="email"]', `mp${tag}@t.dev`);
await page.fill('input[type="password"]', 'supersecret');
await page.getByRole('button', { name: 'Daftar', exact: true }).click();
await page.waitForSelector('aside', { timeout: 15000 });

// env + request lewat UI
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
await page.fill('input[aria-label="URL"]', '{{base_url}}/upload');
await page.getByRole('button', { name: /^Body/ }).click();

// ---------- 1. form-data ada di daftar tipe
const typeSelect = page.locator('select[aria-label="Tipe body"]');
const hasFormData = await typeSelect.locator('option[value="multipart"]').count();
assert(hasFormData === 1, 'tipe body form-data tersedia');

await typeSelect.selectOption('multipart');
await page.waitForTimeout(200);
assert(
	await page.getByRole('button', { name: '+ File', exact: true }).isVisible(),
	'editor multipart punya tombol + File'
);

// ---------- 2. field teks dengan variabel di-resolve server
await page.getByRole('button', { name: '+ Field', exact: true }).click();
await page.getByLabel('Nama field multipart 1').fill('user');
await page.getByLabel('Nilai field user').fill('budi');
await page.getByRole('button', { name: '+ Field', exact: true }).click();
await page.getByLabel('Nama field multipart 2').fill('host');
await page.getByLabel('Nilai field host').fill('{{base_url}}');

// ---------- 3. field file
await page.getByRole('button', { name: '+ File', exact: true }).click();
await page.getByLabel('Nama field multipart 3').fill('avatar');
await page.locator('input[type="file"]').last().setInputFiles({
	name: 'catatan.txt',
	mimeType: 'text/plain',
	buffer: Buffer.from('isi file uji')
});
await page.waitForTimeout(300);
const shown = await page.locator('text=catatan.txt').first().innerText().catch(() => '');
assert(shown.includes('catatan.txt'), `nama file tampil di baris (${shown.split('\n')[0]})`);

// ---------- 4. kirim, target menerima multipart yang benar
await page.getByRole('button', { name: 'Send', exact: true }).click();
await page.waitForTimeout(2500);

assert(!!seen, 'target menerima request');
assert(/^multipart\/form-data; boundary=----postmin[0-9a-f]{16}$/.test(seen.ct), `content-type + boundary (${seen.ct})`);
const b = seen.ct.split('boundary=')[1];
assert(seen.raw.includes(`--${b}\r\n`), 'body memakai boundary yang diumumkan');
assert(seen.raw.includes('name="user"\r\n\r\nbudi\r\n'), 'field teks user terkirim');
assert(seen.raw.includes(`name="host"\r\n\r\n${ECHO}\r\n`), 'variabel {{base_url}} di-resolve di field');
assert(seen.raw.includes('name="avatar"; filename="catatan.txt"'), 'field file membawa filename');
assert(seen.raw.includes('Content-Type: text/plain'), 'field file membawa content-type');
assert(seen.raw.includes('isi file uji'), 'isi file terkirim utuh');
assert(seen.raw.trimEnd().endsWith(`--${b}--`), 'body ditutup boundary akhir');

// ---------- 5. tersimpan di server dan bertahan setelah reload
await page.getByRole('button', { name: 'Simpan', exact: true }).click();
await page.waitForTimeout(1200);
await page.reload({ waitUntil: 'load' });
await page.waitForSelector('select[aria-label="Koleksi"]', { timeout: 15000 });
await page.locator('nav[aria-label="Koleksi"] .row').first().click();
await page.getByRole('button', { name: /^Body/ }).click();
await page.waitForTimeout(500);
assert(
	(await page.locator('select[aria-label="Tipe body"]').inputValue()) === 'multipart',
	'tipe form-data bertahan setelah reload'
);
assert(
	(await page.getByLabel('Nama field multipart 1').inputValue()) === 'user',
	'field multipart bertahan setelah reload'
);

assert(errs.length === 0, `tidak ada error console (${errs.length})`);
if (errs.length) console.log(errs.join('\n'));

await browser.close();
echo.close();
console.log('\nSEMUA LULUS');
