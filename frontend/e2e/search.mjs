// E2E: pencarian di koleksi (judul, URL, method, folder) + shortcut ⌘/Ctrl+K.
import { chromium } from '/tmp/node_modules/playwright/index.mjs';

const BASE = process.env.BASE ?? 'http://127.0.0.1:8114';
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
await page.fill('input[type="email"]', `srch${tag}@t.dev`);
await page.fill('input[type="password"]', 'supersecret');
await page.getByRole('button', { name: 'Daftar', exact: true }).click();
await page.waitForSelector('aside', { timeout: 15000 });

// Koleksi dengan beberapa folder dan endpoint yang mirip, supaya pencarian benar-benar diuji.
const ws = await page.evaluate(async () => {
	const r = await fetch('/api/workspaces', { credentials: 'same-origin' });
	return (await r.json()).workspaces[0].id;
});
const collection = {
	schema_version: 1,
	name: 'Pencarian',
	vars: {},
	folders: [
		{
			name: 'users',
			requests: [
				{ name: 'Daftar pengguna', method: 'GET', url: 'https://api.test/users', headers: {} },
				{ name: 'Buat pengguna', method: 'POST', url: 'https://api.test/users', headers: {} },
				{ name: 'Hapus pengguna', method: 'DELETE', url: 'https://api.test/users/{id}', headers: {} }
			],
			folders: [
				{
					name: 'admin',
					requests: [
						{ name: 'Promote admin', method: 'PATCH', url: 'https://api.test/users/{id}/role', headers: {} }
					],
					folders: []
				}
			]
		},
		{
			name: 'orders',
			requests: [
				{ name: 'Daftar pesanan', method: 'GET', url: 'https://api.test/orders', headers: {} },
				{ name: 'Invoice PDF', method: 'GET', url: 'https://api.test/orders/{id}/invoice', headers: {} }
			],
			folders: []
		}
	],
	requests: [{ name: 'Health', method: 'GET', url: 'https://api.test/health', headers: {} }]
};
await page.evaluate(
	async ({ ws, collection }) => {
		await fetch(`/api/workspaces/${ws}/collections`, {
			method: 'POST',
			credentials: 'same-origin',
			headers: { 'content-type': 'application/json' },
			body: JSON.stringify({ name: collection.name, collection })
		});
	},
	{ ws, collection }
);
await page.reload({ waitUntil: 'load' });
await page.waitForSelector('nav[aria-label="Koleksi"]', { timeout: 15000 });

const nav = page.locator('nav[aria-label="Koleksi"]');
const search = nav.getByRole('textbox', { name: 'Cari di koleksi' });
await search.waitFor({ timeout: 10000 });
assert(true, 'kotak cari tersedia di panel koleksi');

// ---------- 1. cari judul
await search.fill('pengguna');
await page.waitForTimeout(250);
let text = await nav.innerText();
// Label hasil sekarang menyebut jumlah request dan folder ("3 request · 1 folder").
assert(/3 request/.test(text), `pencarian judul menemukan 3 request (${text.match(/\d+ request/)?.[0]})`);
assert(text.includes('Daftar pengguna') && text.includes('Hapus pengguna'), 'semua judul cocok tampil');
assert(!text.includes('Daftar pesanan'), 'yang tidak cocok disembunyikan');

// ---------- 2. hasil menampilkan path folder
assert(text.includes('users'), 'path folder ikut ditampilkan di hasil');

// ---------- 3. cari berdasarkan URL
await search.fill('invoice');
await page.waitForTimeout(250);
text = await nav.innerText();
assert(text.includes('Invoice PDF'), 'pencarian URL menemukan endpoint');
assert(/1 request/.test(text), 'hanya satu request yang cocok');

// ---------- 4. cari berdasarkan method
await search.fill('patch');
await page.waitForTimeout(250);
text = await nav.innerText();
assert(text.includes('Promote admin'), 'pencarian method (PATCH) bekerja');
assert(text.includes('users / admin'), 'nested folder ikut di path');

// ---------- 5. cari nama folder mengembalikan seluruh isinya
await search.fill('orders');
await page.waitForTimeout(250);
text = await nav.innerText();
assert(text.includes('Daftar pesanan') && text.includes('Invoice PDF'), 'nama folder membuka seluruh isinya');

// ---------- 6. tidak ada hasil -> pesan jelas
await search.fill('zzz-tidak-ada');
await page.waitForTimeout(250);
text = await nav.innerText();
assert(text.includes('Tidak ada yang cocok'), 'pesan kosong yang jelas');

// ---------- 7. Escape membersihkan, tree kembali normal
await search.press('Escape');
await page.waitForTimeout(250);
text = await nav.innerText();
assert(text.includes('Health') && text.includes('orders'), 'Escape mengembalikan tree lengkap');

// ---------- 8. Enter membuka hasil pertama
await search.fill('invoice');
await page.waitForTimeout(200);
await search.press('Enter');
await page.waitForSelector('input[aria-label="URL"]', { timeout: 10000 });
const url = await page.inputValue('input[aria-label="URL"]');
assert(url.includes('/invoice'), `Enter membuka hasil pertama (${url})`);

// ---------- 9. shortcut Ctrl+K memfokuskan kotak cari
await page.locator('input[aria-label="URL"]').click();
await page.keyboard.press('Control+k');
await page.waitForTimeout(200);
const focused = await page.evaluate(() =>
	document.activeElement?.getAttribute('aria-label')
);
assert(focused === 'Cari di koleksi', `Ctrl+K memfokuskan pencarian (${focused})`);

assert(errs.length === 0, `tidak ada error console (${errs.length})`);
if (errs.length) console.log(errs.join('\n'));

await browser.close();
console.log('\nSEMUA LULUS');
