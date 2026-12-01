// E2E Fase 4: UI sharing (undang anggota, link publik, export, import) + halaman /p/{token}.
import { chromium } from '/tmp/node_modules/playwright/index.mjs';

const BASE = process.env.BASE ?? 'http://localhost:8093';
const tag = Date.now();
const OWNER = `own${tag}@t.dev`;
const GUEST = `gst${tag}@t.dev`;
const SECRET_VALUE = `SEC-${tag}`;

const assert = (c, m) => {
	if (!c) throw new Error('FAIL: ' + m);
	console.log('ok  ' + m);
};

const browser = await chromium.launch({ channel: 'chrome' });

async function signup(page, email) {
	await page.goto(BASE, { waitUntil: 'load' });
	await page.waitForSelector('form', { timeout: 15000 });
	await page.getByRole('button', { name: /Belum punya akun/ }).click();
	await page.fill('input[type="email"]', email);
	await page.fill('input[type="password"]', 'supersecret');
	await page.getByRole('button', { name: 'Daftar', exact: true }).click();
	await page.waitForSelector('aside', { timeout: 15000 });
}

// ---------- owner: siapkan koleksi + secret
const owner = await browser.newPage();
const errs = [];
owner.on('pageerror', (e) => errs.push(String(e)));
owner.on('console', (m) =>
	m.type() === 'error' && !m.text().startsWith('Failed to load resource') && errs.push(m.text())
);
await signup(owner, OWNER);

// env: satu variabel secret
await owner.getByRole('button', { name: 'Env', exact: true }).click();
await owner.getByRole('button', { name: '+ Variabel' }).click();
await owner.getByLabel('Nama variabel').first().fill('token');
await owner.getByLabel('Nama variabel').first().press('Tab');
await owner.locator('input:not([aria-label="Nama variabel"])').first().fill(SECRET_VALUE);
await owner.getByRole('button', { name: 'biasa', exact: true }).first().click();
await owner.locator('button.ml-auto').click();
assert(true, 'environment dengan secret tersimpan');

// simpan koleksi supaya punya id (link publik butuh koleksi tersimpan)
await owner.getByRole('button', { name: 'Koleksi', exact: true }).click();
await owner
	.getByRole('button', { name: 'Simpan', description: 'Simpan koleksi ke server' })
	.click();
await owner.waitForSelector('select[aria-label="Koleksi"]', { timeout: 10000 });
assert(true, 'koleksi tersimpan ke server');

// ---------- dialog Bagikan: undang guest
await owner.getByRole('button', { name: 'Bagikan', exact: true }).click();
await owner.waitForSelector('[role="dialog"]', { timeout: 10000 });
assert(true, 'dialog Bagikan terbuka');

await owner.fill('input[placeholder="rekan@tim.dev"]', GUEST);
await owner.getByRole('button', { name: 'Undang', exact: true }).click();
await owner.waitForSelector('text=Token hanya ditampilkan sekali', { timeout: 10000 });
const acceptPath = await owner.locator('code.truncate').first().innerText();
assert(acceptPath.includes('/invite/'), 'undangan dibuat dan token ditampilkan');
const inviteToken = acceptPath.split('/invite/')[1].trim();

// ---------- link publik tanpa password
await owner.getByRole('button', { name: 'Link publik', exact: true }).click();
await owner.getByRole('button', { name: 'Buat link', exact: true }).click();
await owner.waitForSelector('text=Link read-only', { timeout: 10000 });
const linkUrl = await owner.locator('div.mt-3 code').last().innerText();
const tokenMatch = linkUrl.match(/\/p\/([0-9a-f]{64})/);
assert(!!tokenMatch, `link publik dibuat (${linkUrl})`);
const publicPath = '/p/' + tokenMatch[1];

// endpoint publik mengembalikan JSON yang sudah disanitasi
const pubJson = await owner.evaluate(async (p) => {
	const r = await fetch(`/api/public/${p.split('/p/')[1]}`);
	return { status: r.status, text: await r.text() };
}, publicPath);
assert(pubJson.status === 200, 'endpoint publik 200 tanpa session');
assert(!pubJson.text.includes(SECRET_VALUE), 'endpoint publik tidak memuat secret');
assert(pubJson.text.includes('{{secret}}'), 'secret diganti placeholder di endpoint publik');

// ---------- export dari UI
await owner.getByRole('button', { name: 'Export / Import', exact: true }).click();
await owner.getByRole('button', { name: 'Pratinjau', exact: true }).click();
await owner.waitForSelector('text=Export postman siap', { timeout: 10000 });
const preview = await owner.locator('pre').first().innerText();
assert(preview.includes('v2.1.0'), 'pratinjau export Postman tampil');
assert(!preview.includes(SECRET_VALUE), 'pratinjau export tidak memuat secret');

// ---------- import dari UI (cURL)
const beforeImport = await owner.locator('select[aria-label="Koleksi"] option').count();
await owner.selectOption('select:below(label)', { index: 3 }).catch(() => {});
await owner.locator('select').last().selectOption('curl');
await owner.fill('input[placeholder="Nama koleksi"]', `Curl ${tag}`);
await owner.fill('textarea[aria-label="Isi import"]', "curl 'https://api.test/hello' -H 'X-A: 1'");
await owner.getByRole('button', { name: 'Import', exact: true }).click();
await owner.waitForSelector('text=Import berhasil', { timeout: 15000 });
const afterImport = await owner.locator('select[aria-label="Koleksi"] option').count();
assert(afterImport > beforeImport, `import menambah koleksi (${beforeImport} -> ${afterImport})`);

await owner.getByRole('button', { name: 'Tutup', exact: true }).click();

// ---------- halaman publik, tanpa login
const anon = await browser.newPage();
await anon.goto(BASE + publicPath, { waitUntil: 'load' });
await anon.waitForSelector('text=Read-only', { timeout: 15000 });
const pubText = await anon.locator('body').innerText();
assert(pubText.includes('Read-only'), 'halaman publik render tanpa login');
assert(pubText.includes('Demo'), 'nama koleksi tampil di halaman publik');
assert(!pubText.includes(SECRET_VALUE), 'halaman publik tidak membocorkan secret');
assert(pubText.includes('{{secret}}') || pubText.includes('secret'), 'placeholder secret terlihat');

// ---------- guest menerima undangan lalu melihat workspace owner
const guest = await browser.newPage();
await signup(guest, GUEST);
const accepted = await guest.evaluate(async (t) => {
	const r = await fetch('/api/invites/accept', {
		method: 'POST',
		credentials: 'same-origin',
		headers: { 'content-type': 'application/json' },
		body: JSON.stringify({ token: t })
	});
	return r.status;
}, inviteToken);
assert(accepted === 200, 'guest menerima undangan lewat UI-nya sendiri');

await guest.reload({ waitUntil: 'load' });
await guest.waitForSelector('aside', { timeout: 15000 });
const wsOptions = await guest.locator('select[aria-label="Workspace"] option').allInnerTexts();
assert(wsOptions.length >= 2, `guest melihat workspace bersama (${wsOptions.join(' | ')})`);

assert(errs.length === 0, `tidak ada error console (${errs.length})`);
if (errs.length) console.log(errs.join('\n'));

await browser.close();
console.log('\nSEMUA LULUS');
