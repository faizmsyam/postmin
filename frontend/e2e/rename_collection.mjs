// E2E rename koleksi: judul di sidebar membuka dialog, nama berubah di tree dan di server.
import { chromium } from '/tmp/node_modules/playwright/index.mjs';

const BASE = process.env.BASE ?? 'http://127.0.0.1:8115';
const tag = Date.now();

const assert = (c, m) => {
	if (!c) throw new Error('FAIL: ' + m);
	console.log('ok  ' + m);
};

const browser = await chromium.launch({ channel: 'chrome' });
const page = await browser.newPage({ viewport: { width: 1280, height: 900 } });
const errs = [];
page.on('pageerror', (e) => errs.push(String(e)));
page.on('console', (m) => {
	if (m.type() === 'error' && !m.text().startsWith('Failed to load resource')) errs.push(m.text());
});
let nativePrompt = false;
page.on('dialog', async (d) => {
	nativePrompt = true;
	await d.dismiss();
});

await page.goto(BASE, { waitUntil: 'load' });
await page.waitForSelector('form', { timeout: 15000 });
await page.getByRole('button', { name: /Belum punya akun/ }).click();
await page.fill('input[type="email"]', `rn${tag}@t.dev`);
await page.fill('input[type="password"]', 'supersecret');
await page.getByRole('button', { name: 'Daftar', exact: true }).click();
await page.waitForSelector('aside', { timeout: 15000 });

// Buat koleksi lewat API supaya nama awalnya pasti.
await page.evaluate(async ({ name }) => {
	const ws = (await (await fetch('/api/workspaces', { credentials: 'same-origin' })).json())
		.workspaces[0].id;
	await fetch(`/api/workspaces/${ws}/collections`, {
		method: 'POST',
		credentials: 'same-origin',
		headers: { 'content-type': 'application/json' },
		body: JSON.stringify({
			name,
			collection: {
				schema_version: 1,
				name,
				vars: {},
				headers: {},
				auth: { type: 'none' },
				headers_enabled: true,
				auth_enabled: true,
				folders: [],
				requests: []
			}
		})
	});
}, { name: `Lama ${tag}` });
await page.reload({ waitUntil: 'load' });
await page.waitForSelector('select[aria-label="Koleksi"]', { timeout: 15000 });

// ---------- 1. judul koleksi adalah tombol yang membuka dialog
const titleBtn = page.getByRole('button', { name: 'Ganti nama koleksi', exact: true });
await titleBtn.waitFor({ timeout: 10000 });
// Judul dirender uppercase (class `uppercase`), jadi bandingkan tanpa peduli huruf besar-kecil.
const title = async () => (await titleBtn.innerText()).toLowerCase();
assert((await title()).includes(`lama ${tag}`.toLowerCase()), 'judul koleksi tampil sebagai tombol');
await titleBtn.click();
const dialog = page.getByRole('dialog', { name: 'Ganti nama koleksi' });
await dialog.waitFor({ timeout: 5000 });
assert(!nativePrompt, 'memakai dialog aplikasi, bukan window.prompt');

// ---------- 2. isi awal = nama sekarang, terseleksi
const input = dialog.locator('input');
assert((await input.inputValue()) === `Lama ${tag}`, 'input terisi nama sekarang');
const selected = await page.evaluate(() => {
	const el = document.activeElement;
	return el && 'value' in el ? el.selectionEnd - el.selectionStart : -1;
});
assert(selected === `Lama ${tag}`.length, `nama terseleksi saat dibuka (${selected} karakter)`);

// ---------- 3. Escape batal
await page.keyboard.press('Escape');
await dialog.waitFor({ state: 'detached', timeout: 5000 });
assert((await title()).includes(`lama ${tag}`.toLowerCase()), 'Escape membatalkan, nama tetap');

// ---------- 4. rename dan simpan
const baru = `Baru ${tag}`;
await titleBtn.click();
await dialog.waitFor({ timeout: 5000 });
await dialog.locator('input').fill(baru);
await dialog.getByRole('button', { name: 'Simpan nama', exact: true }).click();
await dialog.waitFor({ state: 'detached', timeout: 10000 });
await page.waitForTimeout(1500);

assert((await title()).includes(baru.toLowerCase()), 'judul di sidebar berubah');
const optionText = await page.locator('select[aria-label="Koleksi"] option:checked').innerText();
assert(optionText.trim() === baru, `dropdown koleksi ikut berubah (${optionText.trim()})`);

// ---------- 5. server menyimpan nama baru
const names = await page.evaluate(async () => {
	const ws = (await (await fetch('/api/workspaces', { credentials: 'same-origin' })).json())
		.workspaces[0].id;
	const cols = (
		await (await fetch(`/api/workspaces/${ws}/collections`, { credentials: 'same-origin' })).json()
	).collections;
	const first = cols[0];
	const doc = (await (await fetch(`/api/collections/${first.id}`, { credentials: 'same-origin' })).json())
		.collection;
	return { rowName: first.name, docName: doc.name };
});
assert(names.rowName === baru, 'nama di daftar koleksi server berubah');
assert(names.docName === baru, 'nama di dokumen koleksi ikut berubah');

// ---------- 6. nama kosong / spasi tidak bisa disimpan
await titleBtn.click();
await dialog.waitFor({ timeout: 5000 });
await dialog.locator('input').fill('   ');
assert(
	await dialog.getByRole('button', { name: 'Simpan nama', exact: true }).isDisabled(),
	'tombol simpan nonaktif saat nama kosong/spasi'
);
await dialog.getByRole('button', { name: 'Batal', exact: true }).click();
await dialog.waitFor({ state: 'detached', timeout: 5000 });
assert((await title()).includes(baru.toLowerCase()), 'batal tidak mengubah nama');

// ---------- 7. bertahan setelah reload
await page.reload({ waitUntil: 'load' });
await page.waitForSelector('select[aria-label="Koleksi"]', { timeout: 15000 });
assert((await title()).includes(baru.toLowerCase()), 'nama bertahan setelah reload');

assert(errs.length === 0, `tidak ada error console (${errs.length})`);
if (errs.length) console.log(errs.join('\n'));

await browser.close();
console.log('\nSEMUA LULUS');
