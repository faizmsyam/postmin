// E2E: hapus request dari tree dan hapus koleksi, lewat UI nyata.
import { chromium } from '/tmp/node_modules/playwright/index.mjs';

const BASE = process.env.BASE ?? 'http://127.0.0.1:8111';
const tag = Date.now();

const assert = (c, m) => {
	if (!c) throw new Error('FAIL: ' + m);
	console.log('ok  ' + m);
};

const browser = await chromium.launch({ channel: 'chrome' });
const page = await browser.newPage();
const errs = [];
page.on('pageerror', (e) => errs.push(String(e)));
page.on('console', (m) => {
	if (m.type() === 'error' && !m.text().startsWith('Failed to load resource')) errs.push(m.text());
});
// Destructive actions now use an in-page dialog; a native one would be a regression.
page.on('dialog', (d) => d.dismiss());

await page.goto(BASE, { waitUntil: 'load' });
await page.waitForSelector('form', { timeout: 15000 });
await page.getByRole('button', { name: /Belum punya akun/ }).click();
await page.fill('input[type="email"]', `ui${tag}@t.dev`);
await page.fill('input[type="password"]', 'supersecret');
await page.getByRole('button', { name: 'Daftar', exact: true }).click();
await page.waitForSelector('aside', { timeout: 15000 });

// Import an OpenAPI spec so the tree has folders.
const ws = await page.evaluate(async () => {
	const r = await fetch('/api/workspaces', { credentials: 'same-origin' });
	return (await r.json()).workspaces[0].id;
});
const spec = {
	openapi: '3.0.3',
	info: { title: 'UI Grouped', version: '1' },
	servers: [{ url: 'https://api.test' }],
	paths: {
		'/users': { get: { summary: 'List', tags: ['Users'] }, post: { summary: 'Create', tags: ['Users'] } },
		'/orders': { get: { summary: 'Orders' } },
		'/orders/{id}': { get: { summary: 'Order' } }
	}
};
await page.evaluate(
	async ({ ws, spec }) => {
		await fetch(`/api/workspaces/${ws}/import`, {
			method: 'POST',
			credentials: 'same-origin',
			headers: { 'content-type': 'application/json' },
			body: JSON.stringify({
				format: 'json',
				name: `Grouped ${Date.now()}`,
				content: JSON.stringify(spec)
			})
		});
	},
	{ ws, spec }
);
await page.reload({ waitUntil: 'load' });
await page.waitForSelector('select[aria-label="Koleksi"]', { timeout: 15000 });

// Folder hasil import terlihat di tree.
const nav = page.locator('nav[aria-label="Koleksi"]');
await nav.waitFor({ timeout: 10000 });
const navText = await nav.innerText();
assert(navText.includes('Users') && navText.includes('orders'), 'folder hasil import tampil di tree');

// Buka request pertama, lalu hapus lewat tombol di tree.
await nav.locator('.row').filter({ hasText: 'GET' }).first().click();
await page.waitForSelector('input[aria-label="URL"]', { timeout: 10000 });
const before = await nav.locator('.row').count();

const targetName = 'GET List';
const row = nav.locator('.group').filter({ hasText: targetName }).first();
await row.hover();
await row.getByRole('button', { name: /^Hapus request/ }).click();
// The tree button opens a confirmation dialog now; confirm it explicitly.
await page.getByRole('button', { name: 'Hapus request', exact: true }).click();
await page.waitForTimeout(1200);

const after = await nav.locator('.row').count();
assert(after < before, `request hilang dari tree (${before} -> ${after})`);

// Server juga harus sudah tidak punya request itu.
const titles = await page.evaluate(async () => {
	const ws = (await (await fetch('/api/workspaces', { credentials: 'same-origin' })).json()).workspaces[0].id;
	const cols = (await (await fetch(`/api/workspaces/${ws}/collections`, { credentials: 'same-origin' })).json()).collections;
	return Promise.all(
		cols.map(async (c) => {
			const doc = (await (await fetch(`/api/collections/${c.id}`, { credentials: 'same-origin' })).json()).collection;
			return doc.folders.flatMap((f) => f.requests.map((r) => r.name));
		})
	);
});
assert(!titles.flat().includes(targetName), 'request terhapus di server, bukan hanya di UI');

// Hapus seluruh koleksi.
const beforeOptions = await page.locator('select[aria-label="Koleksi"] option').count();
await page.getByRole('button', { name: 'Hapus', exact: true }).click();
await page.getByRole('button', { name: 'Hapus koleksi', exact: true }).click();
await page.waitForTimeout(1500);
const afterOptions = await page.locator('select[aria-label="Koleksi"] option').count();
assert(afterOptions < beforeOptions, `koleksi hilang dari daftar (${beforeOptions} -> ${afterOptions})`);

assert(errs.length === 0, `tidak ada error console (${errs.length})`);
if (errs.length) console.log(errs.join('\n'));

await browser.close();
console.log('\nSEMUA LULUS');
