// E2E gabung koleksi: folder + request masuk, header digabung, koleksi asal utuh.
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

await page.goto(BASE, { waitUntil: 'load' });
await page.waitForSelector('form', { timeout: 15000 });
await page.getByRole('button', { name: /Belum punya akun/ }).click();
await page.fill('input[type="email"]', `mg${tag}@t.dev`);
await page.fill('input[type="password"]', 'supersecret');
await page.getByRole('button', { name: 'Daftar', exact: true }).click();
await page.waitForSelector('aside', { timeout: 15000 });

const ws = await page.evaluate(async () => {
	const r = await fetch('/api/workspaces', { credentials: 'same-origin' });
	return (await r.json()).workspaces[0].id;
});
const mk = (name, extra = {}) =>
	page.evaluate(
		async ({ ws, name, extra }) => {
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
						requests: [
							{ name: 'root-req', method: 'GET', url: 'https://x.test/r', headers: {} }
						],
						...extra
					}
				})
			});
		},
		{ ws, name, extra }
	);

await mk(`Target ${tag}`, {
	headers: { 'x-target': 'yes' },
	folders: [
		{
			name: 'users',
			headers: {},
			auth: { type: 'inherit' },
			headers_enabled: true,
			auth_enabled: true,
			folders: [],
			requests: [{ name: 'list', method: 'GET', url: 'https://x.test/users', headers: {} }]
		}
	]
});
await mk(`Sumber ${tag}`, {
	headers: { 'x-source': 'yes', 'x-target': 'overridden' },
	auth: { type: 'bearer', token: 'SRCTOKEN' },
	folders: [
		{
			name: 'users',
			headers: {},
			auth: { type: 'inherit' },
			headers_enabled: true,
			auth_enabled: true,
			folders: [],
			requests: [{ name: 'detail', method: 'GET', url: 'https://x.test/users/1', headers: {} }]
		},
		{
			name: 'orders',
			headers: {},
			auth: { type: 'inherit' },
			headers_enabled: true,
			auth_enabled: true,
			folders: [],
			requests: [{ name: 'all', method: 'GET', url: 'https://x.test/orders', headers: {} }]
		}
	]
});
await page.reload({ waitUntil: 'load' });
await page.waitForSelector('select[aria-label="Koleksi"]', { timeout: 15000 });

// buka koleksi target
await page.locator('select[aria-label="Koleksi"]').selectOption({ label: `Target ${tag}` });
await page.waitForTimeout(1200);

// ---------- 1. tombol gabung hanya aktif saat ada koleksi lain
const mergeBtn = page.getByRole('button', { name: 'Gabung koleksi', exact: true });
assert(await mergeBtn.isEnabled(), 'tombol gabung aktif saat ada koleksi lain');

// ---------- 2. dialog menyebut koleksi tujuan dan pilihannya
await mergeBtn.click();
const dialog = page.getByRole('dialog', { name: 'Gabung koleksi' });
await dialog.waitFor({ timeout: 5000 });
const dialogText = await dialog.innerText();
assert(dialogText.includes(`Target ${tag}`), 'dialog menyebut koleksi tujuan');
const options = await dialog.locator('select[aria-label="Koleksi yang digabung"] option').allTextContents();
assert(
	options.some((o) => o.includes(`Sumber ${tag}`)) && !options.some((o) => o.includes(`Target ${tag}`)),
	`hanya koleksi lain yang bisa dipilih (${options.join(', ')})`
);

// ---------- 3. gabung
await dialog.locator('select[aria-label="Koleksi yang digabung"]').selectOption({ label: `Sumber ${tag}` });
await dialog.getByRole('button', { name: 'Gabung', exact: true }).click();
await page.waitForTimeout(2000);
assert((await page.getByRole('dialog', { name: 'Gabung koleksi' }).count()) === 0, 'dialog tertutup setelah gabung');

// ---------- 4. isi koleksi tujuan sekarang lengkap
const tree = await page.locator('nav[aria-label="Koleksi"]').innerText();
assert(tree.includes('orders'), 'folder orders masuk');
assert(/users 2/.test(tree.replace(/\s+/g, ' ')) || /users\n2/.test(tree), 'folder users bentrok diberi akhiran');
assert(tree.includes('detail'), 'request dari folder yang digabung ikut masuk');
assert(tree.includes('all'), 'request dari folder baru ikut masuk');

// ---------- 5. server: jumlah request, header digabung, auth diambil
const stored = await page.evaluate(async ({ name }) => {
	const ws = (await (await fetch('/api/workspaces', { credentials: 'same-origin' })).json())
		.workspaces[0].id;
	const cols = (
		await (await fetch(`/api/workspaces/${ws}/collections`, { credentials: 'same-origin' })).json()
	).collections;
	const target = cols.find((c) => c.name === name);
	const col = (await (await fetch(`/api/collections/${target.id}`, { credentials: 'same-origin' })).json())
		.collection;
	const count = (list) => (list ?? []).reduce((n, f) => n + f.requests.length + count(f.folders), 0);
	return {
		root: col.requests.length,
		nested: count(col.folders),
		folderNames: col.folders.map((f) => f.name),
		headers: col.headers,
		auth: col.auth
	};
}, { name: `Target ${tag}` });
assert(stored.root === 2, `request akar 1 -> 2 (${stored.root})`);
assert(stored.nested === 3, `request bersarang 1 -> 3 (${stored.nested})`);
assert(stored.folderNames.length === 3, `tiga folder (${stored.folderNames.join(', ')})`);
assert(stored.headers['x-source'] === 'yes', 'header koleksi sumber ikut digabung');
assert(stored.headers['x-target'] === 'yes', 'header yang bentrok tidak ditimpa');
assert(stored.auth.type === 'bearer', 'auth diambil karena tujuan belum punya');

// ---------- 6. koleksi sumber tidak berubah
const source = await page.evaluate(async ({ name }) => {
	const ws = (await (await fetch('/api/workspaces', { credentials: 'same-origin' })).json())
		.workspaces[0].id;
	const cols = (
		await (await fetch(`/api/workspaces/${ws}/collections`, { credentials: 'same-origin' })).json()
	).collections;
	const c = cols.find((x) => x.name === name);
	const col = (await (await fetch(`/api/collections/${c.id}`, { credentials: 'same-origin' })).json())
		.collection;
	return { folders: col.folders.length, root: col.requests.length };
}, { name: `Sumber ${tag}` });
assert(source.folders === 2 && source.root === 1, 'koleksi sumber utuh (tidak dipindah)');

// ---------- 7. gabung koleksi ke diri sendiri tidak mungkin
await page.getByRole('button', { name: 'Gabung koleksi', exact: true }).click();
const d2 = page.getByRole('dialog', { name: 'Gabung koleksi' });
await d2.waitFor({ timeout: 5000 });
const opts2 = await d2.locator('select[aria-label="Koleksi yang digabung"] option').allTextContents();
assert(!opts2.some((o) => o.includes(`Target ${tag}`)), 'koleksi aktif tidak ada di daftar pilihan');
await d2.getByRole('button', { name: 'Batal' }).click();

assert(errs.length === 0, `tidak ada error console (${errs.length})`);
if (errs.length) console.log(errs.join('\n'));

await browser.close();
console.log('\nSEMUA LULUS');
