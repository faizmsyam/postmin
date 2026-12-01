// E2E pencarian: header folder induk ikut tampil (⚙ / + / ×), request tetap punya ⇢ dan ×.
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
page.on('dialog', (d) => d.dismiss());

await page.goto(BASE, { waitUntil: 'load' });
await page.waitForSelector('form', { timeout: 15000 });
await page.getByRole('button', { name: /Belum punya akun/ }).click();
await page.fill('input[type="email"]', `sr${tag}@t.dev`);
await page.fill('input[type="password"]', 'supersecret');
await page.getByRole('button', { name: 'Daftar', exact: true }).click();
await page.waitForSelector('aside', { timeout: 15000 });

// Dua folder: "billing" (2 request cocok), "kosong" (nama cocok, tanpa request), plus 1 request akar.
await page.evaluate(async ({ tag }) => {
	const ws = (await (await fetch('/api/workspaces', { credentials: 'same-origin' })).json())
		.workspaces[0].id;
	const req = (name) => ({ name, method: 'GET', url: `https://x.test/${name}`, headers: {} });
	const folder = (name, requests = []) => ({
		name,
		vars: {},
		headers: {},
		auth: { type: 'inherit' },
		headers_enabled: true,
		auth_enabled: true,
		folders: [],
		requests
	});
	await fetch(`/api/workspaces/${ws}/collections`, {
		method: 'POST',
		credentials: 'same-origin',
		headers: { 'content-type': 'application/json' },
		body: JSON.stringify({
			name: `Cari ${tag}`,
			collection: {
				schema_version: 1,
				name: `Cari ${tag}`,
				vars: {},
				headers: {},
				auth: { type: 'none' },
				headers_enabled: true,
				auth_enabled: true,
				requests: [req('invoice-akar'), req('lain-lain')],
				folders: [
					folder('billing', [req('invoice-list'), req('invoice-detail')]),
					folder('kosong-invoice')
				]
			}
		})
	});
}, { tag });
await page.reload({ waitUntil: 'load' });
await page.waitForSelector('nav[aria-label="Koleksi"] .row', { timeout: 15000 });

const nav = page.locator('nav[aria-label="Koleksi"]');
const search = page.getByLabel('Cari di koleksi');
await search.fill('invoice');
await page.waitForTimeout(600);

// ---------- 1. header folder induk ikut muncul
const folderRows = await nav.locator('.row-folder').allInnerTexts();
assert(
	folderRows.some((t) => t.includes('billing')),
	`header folder induk tampil di hasil (${folderRows.map((t) => t.split('\n').pop()?.trim()).join(', ')})`
);

// ---------- 2. aksi folder (⚙ setelan, + subfolder, × hapus) tetap ada di hasil
assert(
	(await page.getByRole('button', { name: 'Setelan folder billing', exact: true }).count()) === 1,
	'tombol ⚙ setelan folder ada di hasil pencarian'
);
assert(
	(await page.getByRole('button', { name: 'Folder baru di dalam billing', exact: true }).count()) === 1,
	'tombol + folder ada di hasil pencarian'
);
assert(
	(await page.getByRole('button', { name: 'Hapus folder billing', exact: true }).count()) === 1,
	'tombol × hapus folder ada di hasil pencarian'
);

// ---------- 3. hasil request: hanya yang cocok, tetap punya ⇢ dan ×
const reqRows = await nav.locator('.row:not(.row-folder)').allInnerTexts();
assert(reqRows.length === 3, `3 request cocok (akar + 2 di folder): ${reqRows.length}`);
assert(
	(await page.getByRole('button', { name: 'Pindahkan request invoice-list', exact: true }).count()) === 1,
	'tombol ⇢ pindah ada di hasil pencarian'
);
assert(
	(await page.getByRole('button', { name: 'Hapus request invoice-list', exact: true }).count()) === 1,
	'tombol × hapus request ada di hasil pencarian'
);

// ---------- 4. folder yang namanya cocok tetap muncul walau tanpa request
const text = await nav.innerText();
assert(text.includes('kosong-invoice'), 'folder tanpa request tapi namanya cocok tetap tampil');
assert(/belum punya request/i.test(text), 'diberi keterangan folder kosong');

// ---------- 5. ⚙ membuka dialog setelan folder dari hasil pencarian
await page.getByRole('button', { name: 'Setelan folder billing', exact: true }).click();
const scopeDialog = page.getByRole('dialog', { name: /Header dan auth/ });
await scopeDialog.waitFor({ timeout: 5000 });
assert((await scopeDialog.innerText()).includes('billing'), 'dialog setelan menyebut folder yang benar');
await scopeDialog.getByRole('button', { name: 'Selesai' }).click();
await scopeDialog.waitFor({ state: 'detached', timeout: 5000 });

// ---------- 6. ⇢ memindahkan request hasil pencarian ke folder lain
await page.getByRole('button', { name: 'Pindahkan request invoice-akar', exact: true }).click();
const menu = page.getByRole('menu', { name: /Pindahkan/ });
await menu.waitFor({ timeout: 5000 });
await menu.getByRole('menuitem', { name: 'billing' }).click();
await page.waitForTimeout(1500);
const stored = await page.evaluate(async ({ tag }) => {
	const ws = (await (await fetch('/api/workspaces', { credentials: 'same-origin' })).json())
		.workspaces[0].id;
	const cols = (
		await (await fetch(`/api/workspaces/${ws}/collections`, { credentials: 'same-origin' })).json()
	).collections;
	const c = cols.find((x) => x.name === `Cari ${tag}`);
	const col = (await (await fetch(`/api/collections/${c.id}`, { credentials: 'same-origin' })).json())
		.collection;
	return {
		root: (col.requests ?? []).map((r) => r.name),
		billing: (col.folders[0]?.requests ?? []).map((r) => r.name)
	};
}, { tag });
assert(!stored.root.includes('invoice-akar'), 'request keluar dari akar');
assert(stored.billing.includes('invoice-akar'), 'request masuk ke folder billing');

// ---------- 7. × dari hasil pencarian menghapus request yang benar
await search.fill('invoice-detail');
await page.waitForTimeout(600);
await page.getByRole('button', { name: 'Hapus request invoice-detail', exact: true }).click();
const confirm = page.getByRole('alertdialog');
await confirm.waitFor({ timeout: 5000 });
assert((await confirm.innerText()).includes('invoice-detail'), 'dialog konfirmasi menyebut request yang benar');
await confirm.getByRole('button', { name: /Hapus request/ }).click();
await page.waitForTimeout(1500);
const afterDelete = await page.evaluate(async ({ tag }) => {
	const ws = (await (await fetch('/api/workspaces', { credentials: 'same-origin' })).json())
		.workspaces[0].id;
	const cols = (
		await (await fetch(`/api/workspaces/${ws}/collections`, { credentials: 'same-origin' })).json()
	).collections;
	const c = cols.find((x) => x.name === `Cari ${tag}`);
	const col = (await (await fetch(`/api/collections/${c.id}`, { credentials: 'same-origin' })).json())
		.collection;
	return (col.folders[0]?.requests ?? []).map((r) => r.name);
}, { tag });
assert(!afterDelete.includes('invoice-detail'), 'request terhapus dari server');
assert(afterDelete.includes('invoice-list'), 'request lain di folder yang sama tidak ikut terhapus');

// ---------- 8. kosongkan pencarian mengembalikan tree penuh
await search.fill('');
await page.waitForTimeout(500);
assert((await nav.locator('.row-folder').count()) === 2, 'tree penuh kembali setelah pencarian dikosongkan');

assert(errs.length === 0, `tidak ada error console (${errs.length})`);
if (errs.length) console.log(errs.join('\n'));

await browser.close();
console.log('\nSEMUA LULUS');
