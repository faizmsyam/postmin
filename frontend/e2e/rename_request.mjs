// E2E: klik dua kali pada request di tree mengganti namanya (inline, simpan otomatis).
import { chromium } from '/tmp/node_modules/playwright/index.mjs';

const BASE = process.env.BASE ?? 'http://127.0.0.1:8115';
const tag = Date.now();

const assert = (c, m) => {
	if (!c) throw new Error('FAIL: ' + m);
	console.log('ok  ' + m);
};

const browser = await chromium.launch({ channel: 'chrome' });
const page = await browser.newPage({ viewport: { width: 1280, height: 800 } });
const errs = [];
page.on('pageerror', (e) => errs.push(String(e)));
page.on('console', (m) => {
	if (m.type() === 'error' && !m.text().startsWith('Failed to load resource')) errs.push(m.text());
});

await page.goto(BASE, { waitUntil: 'load' });
await page.waitForSelector('form', { timeout: 15000 });
await page.getByRole('button', { name: /Belum punya akun/ }).click();
await page.fill('input[type="email"]', `rn${tag}@t.dev`);
await page.fill('input[type="password"]', 'supersecret');
await page.getByRole('button', { name: 'Daftar', exact: true }).click();
await page.waitForSelector('aside', { timeout: 15000 });

const ws = await page.evaluate(async () => {
	const r = await fetch('/api/workspaces', { credentials: 'same-origin' });
	return (await r.json()).workspaces[0].id;
});
await page.evaluate(
	async ({ ws, tag }) => {
		await fetch(`/api/workspaces/${ws}/collections`, {
			method: 'POST',
			credentials: 'same-origin',
			headers: { 'content-type': 'application/json' },
			body: JSON.stringify({
				name: `Rename ${tag}`,
				collection: {
					schema_version: 1,
					name: `Rename ${tag}`,
					vars: {},
					folders: [],
					requests: [
						{
							name: 'Nama lama',
							method: 'GET',
							url: 'https://x.test/a',
							headers: {},
							auth: { type: 'none' },
							body: { type: 'none' }
						}
					]
				}
			})
		});
	},
	{ ws, tag }
);
await page.reload({ waitUntil: 'load' });
await page.waitForSelector('select[aria-label="Koleksi"]', { timeout: 15000 });

const row = page.locator('nav[aria-label="Koleksi"] .row', { hasText: 'Nama lama' });
await row.waitFor({ timeout: 10000 });

// ---------- 1. klik dua kali membuka input inline dengan nama lama terpilih
await row.dblclick();
const input = page.getByRole('textbox', { name: 'Nama request', exact: true });
await input.waitFor({ timeout: 5000 });
assert(await input.isVisible(), 'klik dua kali membuka input inline');
const sel = await page.evaluate(() => {
	const el = document.activeElement;
	return el && 'value' in el ? el.selectionEnd - el.selectionStart : -1;
});
assert(sel === 'Nama lama'.length, `nama lama langsung terseleksi (${sel} karakter)`);

// ---------- 2. Escape membatalkan tanpa mengubah apa pun
await page.keyboard.press('Escape');
await input.waitFor({ state: 'detached', timeout: 5000 });
assert((await row.textContent())?.includes('Nama lama'), 'Escape membatalkan, nama tetap');

// ---------- 3. rename lewat klik dua kali + Enter
await row.dblclick();
await input.waitFor({ timeout: 5000 });
await input.fill('Nama baru');
await page.keyboard.press('Enter');
await input.waitFor({ state: 'detached', timeout: 5000 });
const renamed = page.locator('nav[aria-label="Koleksi"] .row', { hasText: 'Nama baru' });
await renamed.waitFor({ timeout: 5000 });
assert(await renamed.isVisible(), 'nama di tree berubah setelah Enter');

// ---------- 4. nama baru benar-benar tersimpan di server
await page.waitForTimeout(1200);
const serverNames = await page.evaluate(async () => {
	const ws = (await (await fetch('/api/workspaces', { credentials: 'same-origin' })).json())
		.workspaces[0].id;
	const cols = (
		await (await fetch(`/api/workspaces/${ws}/collections`, { credentials: 'same-origin' })).json()
	).collections;
	const col = await (
		await fetch(`/api/collections/${cols[0].id}`, { credentials: 'same-origin' })
	).json();
	return col.collection.requests.map((r) => r.name);
});
assert(serverNames.includes('Nama baru'), 'nama baru tersimpan di server');
assert(!serverNames.includes('Nama lama'), 'nama lama tidak lagi ada di server');

// ---------- 5. tab yang terbuka ikut memakai nama baru
await renamed.click();
await page.waitForSelector('input[aria-label="URL"]', { timeout: 10000 });
const tabTitle = await page.locator('button[aria-current="true"], .tab-on').first().textContent();
assert((tabTitle ?? '').includes('Nama baru'), `tab aktif memakai nama baru ("${tabTitle?.trim()}")`);

// ---------- 6. input kosong tidak bisa merusak nama
await renamed.dblclick();
const input2 = page.getByRole('textbox', { name: 'Nama request', exact: true });
await input2.waitFor({ timeout: 5000 });
await input2.fill('   ');
await page.keyboard.press('Enter');
await page.waitForTimeout(400);
assert(
	(await page.locator('nav[aria-label="Koleksi"]').innerText()).includes('Nama baru'),
	'nama kosong/spasi diabaikan'
);

assert(errs.length === 0, `tidak ada error console (${errs.length})`);
if (errs.length) console.log(errs.join('\n'));

await browser.close();
console.log('\nSEMUA LULUS');
