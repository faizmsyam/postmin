// E2E warisan header/auth: koleksi → folder → request, plus uncheck per header dan inherit.
import { chromium } from '/tmp/node_modules/playwright/index.mjs';
import { createServer } from 'node:http';

const BASE = process.env.BASE ?? 'http://127.0.0.1:8115';
const tag = Date.now();

const assert = (c, m) => {
	if (!c) throw new Error('FAIL: ' + m);
	console.log('ok  ' + m);
};

// Echo: kembalikan semua header yang diterima supaya bisa dibandingkan langsung.
const seen = [];
const echo = createServer((req, res) => {
	seen.push({ headers: req.headers });
	req.on('end', () => {
		res.writeHead(200, { 'content-type': 'application/json' });
		res.end(JSON.stringify({ headers: req.headers }));
	});
	req.resume();
});
await new Promise((r) => echo.listen(0, '0.0.0.0', r));
const ECHO = `http://${process.env.ECHO_HOST ?? '127.0.0.1'}:${echo.address().port}`;

const browser = await chromium.launch({ channel: 'chrome' });
const page = await browser.newPage({ viewport: { width: 1400, height: 950 } });
const errs = [];
page.on('pageerror', (e) => errs.push(String(e)));
page.on('console', (m) => {
	if (m.type() === 'error' && !m.text().startsWith('Failed to load resource')) errs.push(m.text());
});

const tree = page.locator('nav[aria-label="Koleksi"]');

await page.goto(BASE, { waitUntil: 'load' });
await page.waitForSelector('form', { timeout: 15000 });
await page.getByRole('button', { name: /Belum punya akun/ }).click();
await page.fill('input[type="email"]', `sc${tag}@t.dev`);
await page.fill('input[type="password"]', 'supersecret');
await page.getByRole('button', { name: 'Daftar', exact: true }).click();
await page.waitForSelector('aside', { timeout: 15000 });

// ---------- 1. setelan header + auth di level koleksi
await page.getByRole('button', { name: 'Setelan koleksi', exact: true }).click();
let dialog = page.getByRole('dialog');
await dialog.waitFor({ timeout: 5000 });
await dialog.getByRole('button', { name: '+ Header' }).click();
await dialog.getByLabel('Nama header warisan 1').fill('x-collection');
await dialog.getByLabel('Nilai header warisan x-collection').fill('dari-koleksi');
await dialog.locator('label:has-text("Tipe auth") select').selectOption('bearer');
await dialog.locator('input[placeholder="{{token}}"]').fill('COLLECTOKEN');
await page.waitForTimeout(900);
await page.getByRole('button', { name: 'Selesai' }).click();
await dialog.waitFor({ state: 'detached', timeout: 5000 });
assert(true, 'header + auth koleksi tersimpan');

// ---------- 2. setelan header di folder httpbin (auth tetap inherit)
const httpbin = tree.locator('.row-folder', { hasText: 'httpbin' });
await httpbin.hover();
await page.getByRole('button', { name: 'Setelan folder httpbin' }).click();
dialog = page.getByRole('dialog');
await dialog.waitFor({ timeout: 5000 });
await dialog.getByRole('button', { name: '+ Header' }).click();
await dialog.getByLabel('Nama header warisan 1').fill('x-folder');
await dialog.getByLabel('Nilai header warisan x-folder').fill('dari-folder');
assert(
	(await dialog.locator('label:has-text("Tipe auth") select').inputValue()) === 'inherit',
	'folder default inherit auth'
);
await page.waitForTimeout(900);
await page.getByRole('button', { name: 'Selesai' }).click();
await dialog.waitFor({ state: 'detached', timeout: 5000 });

// ---------- 3. request di dalam folder: buka request bawaan folder itu
await tree.locator('.row', { hasText: 'GET query' }).click();
await page.waitForSelector('input[aria-label="URL"]', { timeout: 10000 });
await page.fill('input[aria-label="URL"]', `${ECHO}/inherit`);
await page.getByRole('button', { name: /^Headers/ }).click();
await page.waitForTimeout(500);

const panel = await page.locator('body').innerText();
assert(panel.includes('x-collection'), 'header koleksi tampil sebagai warisan');
assert(panel.includes('x-folder'), 'header folder tampil sebagai warisan');
assert(/dari-folder/.test(panel), 'nilai header folder tampil');

// ---------- 4. kirim: target menerima 2 header warisan + auth koleksi
await page.getByRole('button', { name: 'Send', exact: true }).click();
await page.waitForTimeout(2500);
const got = seen.at(-1)?.headers ?? {};
assert(got['x-collection'] === 'dari-koleksi', 'header koleksi terkirim');
assert(got['x-folder'] === 'dari-folder', 'header folder terkirim');
assert(got['authorization'] === 'Bearer COLLECTOKEN', `auth diwarisi dari koleksi (${got['authorization']})`);

// ---------- 5. uncheck satu header warisan: tidak terkirim, header lain tetap
await page.getByRole('checkbox', { name: 'Pakai header warisan x-collection' }).uncheck();
await page.waitForTimeout(900);
await page.getByRole('button', { name: 'Send', exact: true }).click();
await page.waitForTimeout(2500);
const got2 = seen.at(-1)?.headers ?? {};
assert(!got2['x-collection'], 'header warisan yang di-uncheck tidak terkirim');
assert(got2['x-folder'] === 'dari-folder', 'header warisan lain tetap terkirim');

// ---------- 6. auth request: none mematikan auth warisan
await page.getByRole('button', { name: /^Auth/ }).click();
await page.waitForTimeout(400);
const authSelect = page.locator('select:has(option[value="inherit"])').first();
assert((await authSelect.inputValue()) === 'inherit', 'request bawaan folder memakai inherit');
await authSelect.selectOption('none');
await page.waitForTimeout(800);
await page.getByRole('button', { name: 'Send', exact: true }).click();
await page.waitForTimeout(2500);
const got3 = seen.at(-1)?.headers ?? {};
assert(!got3['authorization'], 'auth "none" mematikan auth warisan');
assert(got3['x-folder'] === 'dari-folder', 'header tetap terkirim saat auth dimatikan');

// ---------- 7. auth folder sendiri menang atas koleksi
await tree.locator('.row-folder', { hasText: 'httpbin' }).hover();
await page.getByRole('button', { name: 'Setelan folder httpbin' }).click();
dialog = page.getByRole('dialog');
await dialog.waitFor({ timeout: 5000 });
await dialog.locator('label:has-text("Tipe auth") select').selectOption('bearer');
await dialog.locator('input[placeholder="{{token}}"]').fill('FOLDERTOKEN');
await page.waitForTimeout(900);
await page.getByRole('button', { name: 'Selesai' }).click();
await dialog.waitFor({ state: 'detached', timeout: 5000 });
await page.getByRole('button', { name: /^Auth/ }).click();
await page.waitForTimeout(400);
await page.locator('select:has(option[value="inherit"])').first().selectOption('inherit');
await page.waitForTimeout(800);
await page.getByRole('button', { name: 'Send', exact: true }).click();
await page.waitForTimeout(2500);
const got4 = seen.at(-1)?.headers ?? {};
assert(
	got4['authorization'] === 'Bearer FOLDERTOKEN',
	`auth folder menang atas koleksi (${got4['authorization']})`
);

// ---------- 8. tersimpan di server
await page.getByRole('button', { name: 'Simpan', exact: true }).click();
await page.waitForTimeout(1500);
const stored = await page.evaluate(async () => {
	const ws = (await (await fetch('/api/workspaces', { credentials: 'same-origin' })).json())
		.workspaces[0].id;
	const cols = (
		await (await fetch(`/api/workspaces/${ws}/collections`, { credentials: 'same-origin' })).json()
	).collections;
	const col = await (await fetch(`/api/collections/${cols[0].id}`, { credentials: 'same-origin' })).json();
	return { headers: col.collection.headers, auth: col.collection.auth, folder: col.collection.folders[0] };
});
assert(stored.headers['x-collection'] === 'dari-koleksi', 'header koleksi tersimpan di server');
assert(stored.auth.type === 'bearer', 'auth koleksi tersimpan di server');
assert(stored.folder?.headers?.['x-folder'] === 'dari-folder', 'header folder tersimpan di server');
assert(stored.folder?.auth?.type === 'bearer', 'auth folder tersimpan di server');

assert(errs.length === 0, `tidak ada error console (${errs.length})`);
if (errs.length) console.log(errs.join('\n'));

await browser.close();
echo.close();
console.log('\nSEMUA LULUS');
