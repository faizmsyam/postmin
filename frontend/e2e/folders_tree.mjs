// E2E: response JSON di kolom kiri, tutup semua tab, dan folder (buat, rename, pindah).
import { chromium } from '/tmp/node_modules/playwright/index.mjs';

const BASE = process.env.BASE ?? 'http://127.0.0.1:8091';
// Target dipanggil dari dalam API; lihat catatan di response_tabs.mjs.
const TARGET = process.env.TARGET ?? BASE;
const tag = Date.now();

const assert = (c, m) => {
	if (!c) throw new Error('FAIL: ' + m);
	console.log('ok  ' + m);
};

const browser = await chromium.launch({ channel: 'chrome' });
const page = await browser.newPage({ viewport: { width: 1400, height: 900 } });
const errs = [];
page.on('pageerror', (e) => errs.push(String(e)));
page.on('console', (m) => {
	if (m.type() === 'error' && !m.text().startsWith('Failed to load resource')) errs.push(m.text());
});

await page.goto(BASE, { waitUntil: 'load' });
await page.waitForSelector('form', { timeout: 15000 });
await page.getByRole('button', { name: /Belum punya akun/ }).click();
await page.fill('input[type="email"]', `f${tag}@t.dev`);
await page.fill('input[type="password"]', 'supersecret');
await page.getByRole('button', { name: 'Daftar', exact: true }).click();
await page.waitForSelector('aside', { timeout: 15000 });

// Koleksi bersih dengan satu folder, supaya tree mudah diperiksa.
await page.evaluate(async ({ tag, TARGET }) => {
	const ws = (await (await fetch('/api/workspaces', { credentials: 'same-origin' })).json())
		.workspaces[0].id;
	await fetch(`/api/workspaces/${ws}/collections`, {
		method: 'POST',
		credentials: 'same-origin',
		headers: { 'content-type': 'application/json' },
		body: JSON.stringify({
			name: `Folder ${tag}`,
			collection: {
				schema_version: 1,
				name: `Folder ${tag}`,
				requests: [{ name: 'root', method: 'GET', url: `${TARGET}/api/health`, headers: {} }],
				folders: [
					{
						name: 'api',
						requests: [
							{ name: 'health', method: 'GET', url: `${TARGET}/api/health`, headers: {} }
						],
						folders: []
					}
				]
			}
		})
	});
}, { tag, TARGET });
await page.reload({ waitUntil: 'load' });
await page.waitForSelector('select[aria-label="Koleksi"]', { timeout: 15000 });
await page.getByRole('button', { name: /GET root/ }).click();

// ---------- 1. response JSON tampil di kolom kiri, bukan hanya di kanan
await page.getByRole('button', { name: 'Send', exact: true }).click();
await page.waitForSelector('text=200 OK', { timeout: 20000 });

const main = page.locator('main');
// Tata letak tetap vertikal (editor di atas, response di bawah); tree kiri hidup di
// dalam panel response. Cek: panel response berada di bawah editor, bukan di sampingnya.
const layout = await main.evaluate((el) => {
	const grid = el.querySelector('.grid.min-h-0');
	// editor, splitter (ditarik), response
	const [editor, splitter, response] = [...grid.children].map((c) => c.getBoundingClientRect());
	return { rows: getComputedStyle(grid).gridTemplateRows, editor, splitter, response };
});
// Dua baris isi + satu baris splitter tipis untuk menarik tinggi response.
assert(layout.rows.split(' ').length === 3, `grid punya 3 baris (${layout.rows})`);
assert(layout.splitter.height <= 8, `splitter tipis (${Math.round(layout.splitter.height)}px)`);
assert(
	Math.abs(layout.editor.x - layout.response.x) < 2 &&
		layout.response.y > layout.editor.y,
	'response berada di bawah editor'
);

// ---------- 1b. tree JSON sebagai kolom kiri panel response
const pane = page.getByRole('region', { name: 'Response', exact: true });
const sideToggle = pane.getByRole('button', { name: '◧ Tree kiri' });
assert(await sideToggle.isVisible(), 'tombol tree kiri ada di panel response');
const paneBox = await pane.boundingBox();
const sideTreeEl = pane.locator('div[aria-label="Tree response"]');
let sBox = await sideTreeEl.boundingBox();
assert(!!sBox, 'kolom tree kiri tampil');
assert(
	sBox.x + sBox.width <= paneBox.x + paneBox.width / 2,
	`tree kiri berada di sebelah kiri panel (${Math.round(sBox.x + sBox.width)} <= ${Math.round(paneBox.x + paneBox.width / 2)})`
);
assert((await sideTreeEl.innerText()).includes('status'), 'tree kiri menampilkan key response');

// filter kolom kiri menyaring node; lalu sembunyikan dan tampilkan lagi
await pane.getByPlaceholder('cari key/nilai…').fill('postmin');
assert((await sideTreeEl.innerText()).includes('postmin-api'), 'filter tree kiri menyaring nilai');
await pane.getByPlaceholder('cari key/nilai…').fill('');
await sideToggle.click();
assert((await sideTreeEl.count()) === 0, 'tree kiri bisa disembunyikan');
await sideToggle.click();
assert((await sideTreeEl.count()) === 1, 'tree kiri bisa dimunculkan lagi');

// ---------- 2. buka beberapa tab lalu tutup semua
await page.getByRole('button', { name: /GET health/ }).click();
await page.getByRole('button', { name: 'Request baru' }).click();
const tabBar = page.locator('main > div').first();
const openTabs = () => tabBar.locator('div.group').count();
assert((await openTabs()) >= 3, `3 tab terbuka (${await openTabs()})`);

await page.getByRole('button', { name: 'Tutup semua tab' }).click();
assert((await openTabs()) === 0, 'semua tab tertutup');
assert(
	(await page.getByText('Belum ada tab terbuka.').count()) === 1,
	'editor kembali ke keadaan kosong'
);
assert(
	(await page.getByRole('button', { name: 'Tutup semua tab' }).count()) === 0,
	'tombol tutup semua hilang saat tidak ada tab'
);

// ---------- 3. buat folder di akar
await page.getByRole('button', { name: '+ Folder' }).click();
await page.waitForTimeout(600);
assert((await page.getByRole('button', { name: /Folder baru/ }).count()) >= 1, 'folder baru muncul di tree');

// ---------- 4. rename folder (klik dua kali header folder)
const newFolder = page.locator('aside nav button.row', { hasText: 'Folder baru' }).first();
await newFolder.dblclick();
const renameInput = page.getByRole('textbox', { name: 'Nama folder' });
await renameInput.waitFor({ timeout: 5000 });
await renameInput.fill('auth');
await renameInput.press('Enter');
await page.waitForTimeout(600);
const names = await page.locator('aside nav button.row').allInnerTexts();
assert(names.some((t) => t.includes('auth')), `folder berganti nama jadi auth (${names.length} baris)`);

// ---------- 5. pindahkan request root ke folder api
await page.getByRole('button', { name: 'Pindahkan request root' }).click({ force: true });
const menu = page.getByRole('menu');
await menu.waitFor({ timeout: 5000 });
await menu.getByRole('menuitem', { name: 'api' }).click();
await page.waitForTimeout(800);

const treeText = await page.locator('aside nav').innerText();
const firstRow = treeText.split('\n').find((l) => l.trim()) ?? '';
assert(!firstRow.includes('root'), `akar koleksi tidak lagi memuat root ("${firstRow.trim()}")`);
const server = await page.evaluate(async () => {
	const ws = (await (await fetch('/api/workspaces', { credentials: 'same-origin' })).json())
		.workspaces[0].id;
	const cols = (await (
		await fetch(`/api/workspaces/${ws}/collections`, { credentials: 'same-origin' })
	).json()).collections;
	const c = await (
		await fetch(`/api/collections/${cols[0].id}`, { credentials: 'same-origin' })
	).json();
	const root = c.collection ?? c;
	return {
		root: root.requests.map((r) => r.name),
		api: (root.folders.find((f) => f.name === 'api')?.requests ?? []).map((r) => r.name)
	};
});
assert(!server.root.includes('root'), `root keluar dari akar koleksi (${server.root.join(',')})`);
assert(server.api.includes('root'), `request pindah ke folder api di server (${server.api.join(',')})`);

// ---------- 6. tombol hapus ada di baris koleksi, bukan di dalam folder
const deleteCollection = page.getByRole('button', { name: 'Hapus', exact: true });
assert(await deleteCollection.isVisible(), 'tombol Hapus koleksi ada di panel koleksi');

assert(errs.length === 0, `tidak ada error console (${errs.length})`);
if (errs.length) console.log(errs.join('\n'));

await browser.close();
console.log('\nSEMUA LULUS');
