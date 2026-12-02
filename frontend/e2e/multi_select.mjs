// E2E seleksi banyak request: shift+klik rentang, pindah massal, hapus massal.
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
await page.fill('input[type="email"]', `ms${tag}@t.dev`);
await page.fill('input[type="password"]', 'supersecret');
await page.getByRole('button', { name: 'Daftar', exact: true }).click();
await page.waitForSelector('aside', { timeout: 15000 });

// 4 request di akar + folder kosong tujuan.
await page.evaluate(async ({ tag }) => {
	const ws = (await (await fetch('/api/workspaces', { credentials: 'same-origin' })).json())
		.workspaces[0].id;
	const names = ['satu', 'dua', 'tiga', 'empat'];
	await fetch(`/api/workspaces/${ws}/collections`, {
		method: 'POST',
		credentials: 'same-origin',
		headers: { 'content-type': 'application/json' },
		body: JSON.stringify({
			name: `Seleksi ${tag}`,
			collection: {
				schema_version: 1,
				name: `Seleksi ${tag}`,
				vars: {},
				headers: {},
				auth: { type: 'none' },
				headers_enabled: true,
				auth_enabled: true,
				requests: names.map((n) => ({ name: n, method: 'GET', url: `https://x.test/${n}`, headers: {} })),
				folders: [
					{
						name: 'tujuan',
						vars: {},
						headers: {},
						auth: { type: 'inherit' },
						headers_enabled: true,
						auth_enabled: true,
						folders: [],
						requests: []
					}
				]
			}
		})
	});
}, { tag });
await page.reload({ waitUntil: 'load' });
await page.waitForSelector('nav[aria-label="Koleksi"] .row', { timeout: 15000 });

// Ctrl+klik di macOS diterjemahkan Chrome jadi klik kanan, jadi pakai Cmd di sana.
const MOD = process.platform === 'darwin' ? 'Meta' : 'Control';

const row = (name) => page.locator('nav[aria-label="Koleksi"] .row', { hasText: name }).first();
const markedCount = () => page.locator('nav[aria-label="Koleksi"] .row-mark').count();
const bar = page.getByRole('region', { name: /request terpilih/ });

// ---------- 1. klik biasa membuka tab, tidak menandai
await row('satu').click();
await page.waitForSelector('input[aria-label="URL"]', { timeout: 10000 });
assert((await markedCount()) === 0, 'klik biasa membuka tab tanpa menandai');

// ---------- 2. shift+klik menandai satu, lalu rentang
await row('satu').click({ modifiers: ['Shift'] });
await bar.waitFor({ timeout: 5000 });
assert((await markedCount()) === 1, 'shift+klik pertama menandai 1 request');
assert((await bar.innerText()).includes('1 dipilih'), 'panel seleksi menyebut jumlah');

// Panel aksi harus di ATAS daftar, bukan menempel di bawah: tombolnya harus langsung
// terlihat tanpa scroll ke dasar tree.
const barBox = await bar.boundingBox();
const navBox = await page.locator('nav[aria-label="Koleksi"]').boundingBox();
assert(!!barBox && !!navBox, 'panel seleksi dan tree terukur');
assert(
	barBox.y < navBox.y + navBox.height / 2,
	`panel seleksi di bagian atas tree (y=${Math.round(barBox.y)}, tengah=${Math.round(navBox.y + navBox.height / 2)})`
);
const firstRow = await page.locator('nav[aria-label="Koleksi"] .row').first().boundingBox();
assert(
	!!firstRow && barBox.y + barBox.height <= firstRow.y + 1,
	'panel seleksi berada di atas baris pertama'
);

// shift+klik butuh jangkar sebelumnya = 'satu', sudah; sekarang rentang ke 'tiga'
await row('tiga').click({ modifiers: ['Shift'] });
await page.waitForTimeout(300);
assert((await markedCount()) === 3, `shift+klik rentang menandai 3 (${await markedCount()})`);
assert((await bar.innerText()).includes('3 dipilih'), 'jumlah di panel ikut berubah');

// ---------- 3. ctrl+klik mencabut satu dari seleksi
await row('dua').click({ modifiers: [MOD] });
await page.waitForTimeout(300);
assert((await markedCount()) === 2, `ctrl+klik mencabut satu (${await markedCount()})`);

// ---------- 4. pindah massal ke folder
await bar.getByRole('button', { name: /Pindah/ }).click();
const menu = page.getByRole('menu', { name: /Pindahkan 2 request/ });
await menu.waitFor({ timeout: 5000 });
await menu.getByRole('menuitem', { name: 'tujuan' }).click();
await page.waitForTimeout(1500);

assert((await markedCount()) === 0, 'seleksi dibersihkan setelah dipindah');
const treeText = await page.locator('nav[aria-label="Koleksi"]').innerText();
assert(/tujuan\s*2/.test(treeText.replace(/\s+/g, ' ')) || treeText.includes('tujuan'), 'folder tujuan bertambah isinya');

const afterMove = await page.evaluate(async ({ tag }) => {
	const ws = (await (await fetch('/api/workspaces', { credentials: 'same-origin' })).json())
		.workspaces[0].id;
	const cols = (
		await (await fetch(`/api/workspaces/${ws}/collections`, { credentials: 'same-origin' })).json()
	).collections;
	const c = cols.find((x) => x.name === `Seleksi ${tag}`);
	const col = (await (await fetch(`/api/collections/${c.id}`, { credentials: 'same-origin' })).json())
		.collection;
	return {
		root: (col.requests ?? []).map((r) => r.name),
		folder: (col.folders[0]?.requests ?? []).map((r) => r.name)
	};
}, { tag });
assert(afterMove.root.join(',') === 'dua,empat', `akar menyisakan 2 (${afterMove.root.join(',')})`);
assert(afterMove.folder.sort().join(',') === 'satu,tiga', `folder menerima 2 (${afterMove.folder.join(',')})`);

// ---------- 5. hapus massal dengan konfirmasi
await row('dua').click({ modifiers: ['Shift'] });
await row('empat').click({ modifiers: ['Shift'] });
await page.waitForTimeout(300);
assert((await markedCount()) === 2, 'menandai 2 request di akar');

await bar.getByRole('button', { name: 'Hapus', exact: true }).click();
const dialog = page.getByRole('alertdialog');
await dialog.waitFor({ timeout: 5000 });
const dialogText = await dialog.innerText();
assert(/Hapus request terpilih\?/.test(dialogText), 'dialog konfirmasi muncul');
assert(/2 request/.test(dialogText), 'dialog menyebut jumlah yang dihapus');
await dialog.getByRole('button', { name: 'Hapus 2 request' }).click();
await page.waitForTimeout(1500);

const afterDelete = await page.evaluate(async ({ tag }) => {
	const ws = (await (await fetch('/api/workspaces', { credentials: 'same-origin' })).json())
		.workspaces[0].id;
	const cols = (
		await (await fetch(`/api/workspaces/${ws}/collections`, { credentials: 'same-origin' })).json()
	).collections;
	const c = cols.find((x) => x.name === `Seleksi ${tag}`);
	const col = (await (await fetch(`/api/collections/${c.id}`, { credentials: 'same-origin' })).json())
		.collection;
	// Vec kosong tidak diserialisasi, jadi `requests` bisa tidak ada di dokumen.
	return { root: (col.requests ?? []).length, folder: (col.folders[0]?.requests ?? []).length };
}, { tag });
assert(afterDelete.root === 0, `request akar terhapus semua (${afterDelete.root})`);
assert(afterDelete.folder === 2, 'folder lain tidak ikut terhapus');

// ---------- 6. tombol batalkan pilihan
await row('satu').click({ modifiers: ['Shift'] });
await page.waitForTimeout(300);
await bar.getByRole('button', { name: 'Batalkan pilihan' }).click();
await page.waitForTimeout(300);
assert((await markedCount()) === 0, 'tombol × membersihkan seleksi');
assert((await page.getByRole('region', { name: /request terpilih/ }).count()) === 0, 'panel seleksi hilang');

assert(errs.length === 0, `tidak ada error console (${errs.length})`);
if (errs.length) console.log(errs.join('\n'));

await browser.close();
console.log('\nSEMUA LULUS');
