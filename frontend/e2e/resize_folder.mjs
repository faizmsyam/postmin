// E2E: resize panel kiri (drag + persist), dan hapus folder beserta anggotanya.
import { chromium } from '/tmp/node_modules/playwright/index.mjs';

const BASE = process.env.BASE ?? 'http://127.0.0.1:8112';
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
page.on('dialog', (d) => d.dismiss()); // native dialogs would be a regression

await page.goto(BASE, { waitUntil: 'load' });
await page.waitForSelector('form', { timeout: 15000 });
await page.getByRole('button', { name: /Belum punya akun/ }).click();
await page.fill('input[type="email"]', `rz${tag}@t.dev`);
await page.fill('input[type="password"]', 'supersecret');
await page.getByRole('button', { name: 'Daftar', exact: true }).click();
await page.waitForSelector('aside', { timeout: 15000 });

// ---------- 1. resize panel kiri
const aside = page.locator('aside');
const before = (await aside.boundingBox()).width;
const splitter = page.getByRole('button', { name: /Ubah lebar panel kiri/ });
await splitter.hover();
await page.mouse.down();
await page.mouse.move(before + 140, 400, { steps: 8 });
await page.mouse.up();
await page.waitForTimeout(250);
const after = (await aside.boundingBox()).width;
assert(after > before + 80, `panel melebar dengan drag (${before} -> ${after})`);

// lebar tersimpan dan bertahan setelah reload
await page.reload({ waitUntil: 'load' });
await page.waitForSelector('aside', { timeout: 15000 });
const persisted = (await aside.boundingBox()).width;
assert(Math.abs(persisted - after) < 4, `lebar bertahan setelah reload (${persisted})`);

// klik dua kali reset ke 288
await splitter.dblclick();
await page.waitForTimeout(200);
const reset = (await aside.boundingBox()).width;
assert(Math.abs(reset - 288) < 4, `klik dua kali reset ke 288 (${reset})`);

// keyboard: panah kanan menambah 24
await splitter.focus();
await page.keyboard.press('ArrowRight');
await page.waitForTimeout(150);
assert((await aside.boundingBox()).width > reset, 'panah kanan memperlebar (aksesibel)');

// ---------- 2. import spec berfolder, lalu hapus folder
const ws = await page.evaluate(async () => {
	const r = await fetch('/api/workspaces', { credentials: 'same-origin' });
	return (await r.json()).workspaces[0].id;
});
const spec = {
	openapi: '3.0.3',
	info: { title: 'Folder Del', version: '1' },
	servers: [{ url: 'https://api.test' }],
	paths: {
		'/users': { get: { summary: 'List', tags: ['Users'] }, post: { summary: 'Create', tags: ['Users'] } },
		'/users/{id}': { delete: { summary: 'Del', tags: ['Users'] } },
		'/orders': { get: { summary: 'Orders' }, post: { summary: 'New' } }
	}
};
await page.evaluate(
	async ({ ws, spec }) => {
		await fetch(`/api/workspaces/${ws}/import`, {
			method: 'POST',
			credentials: 'same-origin',
			headers: { 'content-type': 'application/json' },
			body: JSON.stringify({ format: 'json', name: `Folder ${Date.now()}`, content: JSON.stringify(spec) })
		});
	},
	{ ws, spec }
);
await page.reload({ waitUntil: 'load' });
await page.waitForSelector('select[aria-label="Koleksi"]', { timeout: 15000 });

const nav = page.locator('nav[aria-label="Koleksi"]');
const navBefore = await nav.innerText();
assert(navBefore.includes('Users') && navBefore.includes('orders'), 'folder import tampil');

// hitung request Users (3) lalu hapus seluruh folder
const usersRow = nav.locator('.group').filter({ hasText: 'Users' }).first();
await usersRow.hover();
await usersRow.getByRole('button', { name: 'Hapus folder Users' }).click();
await page.getByRole('button', { name: /^Hapus \d+ request$/ }).click();
await page.waitForTimeout(1500);

const navAfter = await nav.innerText();
assert(!navAfter.includes('Users'), 'header folder Users hilang');
assert(navAfter.includes('orders'), 'folder lain tidak ikut terhapus');

// server: ketiga request Users harus benar-benar hilang, orders tetap
const server = await page.evaluate(async () => {
	const ws = (await (await fetch('/api/workspaces', { credentials: 'same-origin' })).json()).workspaces[0].id;
	const cols = (await (await fetch(`/api/workspaces/${ws}/collections`, { credentials: 'same-origin' })).json()).collections;
	const out = [];
	for (const c of cols) {
		const doc = (await (await fetch(`/api/collections/${c.id}`, { credentials: 'same-origin' })).json()).collection;
		out.push({ folders: doc.folders.map((f) => f.name), hasUsers: JSON.stringify(doc).includes('"Users"') });
	}
	return out;
});
assert(server.every((s) => !s.hasUsers), 'folder Users terhapus di server, bukan hanya di UI');
assert(server.some((s) => s.folders.includes('orders')), 'folder orders masih ada di server');

assert(errs.length === 0, `tidak ada error console (${errs.length})`);
if (errs.length) console.log(errs.join('\n'));

await browser.close();
console.log('\nSEMUA LULUS');
