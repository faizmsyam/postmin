// E2E: hapus koleksi lewat dialog konfirmasi (bukan window.confirm), plus cek aksesibilitas.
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
// Any native confirm() means we regressed to the old behaviour.
let nativeDialog = false;
page.on('dialog', async (d) => {
	nativeDialog = true;
	await d.dismiss();
});

await page.goto(BASE, { waitUntil: 'load' });
await page.waitForSelector('form', { timeout: 15000 });
await page.getByRole('button', { name: /Belum punya akun/ }).click();
await page.fill('input[type="email"]', `hc${tag}@t.dev`);
await page.fill('input[type="password"]', 'supersecret');
await page.getByRole('button', { name: 'Daftar', exact: true }).click();
await page.waitForSelector('aside', { timeout: 15000 });

// Koleksi dengan folder, supaya pesan konfirmasi menyebut jumlah yang benar.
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
				name: `Hapus ${tag}`,
				collection: {
					schema_version: 1,
					name: `Hapus ${tag}`,
					vars: {},
					folders: [
						{
							name: 'users',
							requests: [
								{ name: 'a', method: 'GET', url: 'https://x.test/a', headers: {} },
								{ name: 'b', method: 'GET', url: 'https://x.test/b', headers: {} }
							],
							folders: []
						}
					],
					requests: [{ name: 'root', method: 'GET', url: 'https://x.test/r', headers: {} }]
				}
			})
		});
	},
	{ ws, tag }
);
await page.reload({ waitUntil: 'load' });
await page.waitForSelector('select[aria-label="Koleksi"]', { timeout: 15000 });

// ---------- 1. tombol Hapus membuka dialog, bukan window.confirm
const before = await page.locator('select[aria-label="Koleksi"] option').count();
await page.getByRole('button', { name: 'Hapus', exact: true }).click();
const dialog = page.getByRole('alertdialog');
await dialog.waitFor({ timeout: 10000 });
assert(true, 'dialog konfirmasi muncul (alertdialog)');
assert(!nativeDialog, 'tidak memakai window.confirm bawaan browser');

const dialogText = await dialog.innerText();
assert(dialogText.includes('Hapus koleksi?'), 'judul menyebut aksi');
assert(dialogText.includes(`Hapus ${tag}`), 'pesan menyebut nama koleksi');
assert(/3 request/.test(dialogText), `pesan menyebut jumlah request (${dialogText.match(/\d+ request/)?.[0]})`);
assert(/riwayat versi/i.test(dialogText), 'menyebut apa lagi yang hilang (versi/link)');

// ---------- 2. fokus awal ada di tombol aman (Batal)
const focused = await page.evaluate(() => document.activeElement?.textContent?.trim());
assert(focused === 'Batal', `fokus awal di tombol aman (${focused})`);

// ---------- 3. Escape membatalkan, data utuh
await page.keyboard.press('Escape');
await dialog.waitFor({ state: 'detached', timeout: 5000 });
const stillThere = await page.locator('select[aria-label="Koleksi"] option').count();
assert(stillThere === before, 'Escape membatalkan, koleksi tetap ada');

// ---------- 4. Batal juga membatalkan
await page.getByRole('button', { name: 'Hapus', exact: true }).click();
await page.getByRole('button', { name: 'Batal', exact: true }).click();
await dialog.waitFor({ state: 'detached', timeout: 5000 });
assert(
	(await page.locator('select[aria-label="Koleksi"] option').count()) === before,
	'tombol Batal membatalkan'
);

// ---------- 5. konfirmasi benar-benar menghapus (dan server setuju)
await page.getByRole('button', { name: 'Hapus', exact: true }).click();
await dialog.waitFor({ timeout: 5000 });
await page.getByRole('button', { name: 'Hapus koleksi', exact: true }).click();
await page.waitForTimeout(1500);
const after = await page.locator('select[aria-label="Koleksi"] option').count();
assert(after < before, `koleksi terhapus dari daftar (${before} -> ${after})`);

const serverNames = await page.evaluate(async () => {
	const ws = (await (await fetch('/api/workspaces', { credentials: 'same-origin' })).json()).workspaces[0].id;
	const cols = (await (await fetch(`/api/workspaces/${ws}/collections`, { credentials: 'same-origin' })).json()).collections;
	return cols.map((c) => c.name);
});
assert(!serverNames.includes(`Hapus ${tag}`), 'koleksi hilang di server, bukan hanya di UI');

// ---------- 6. harga mati: kontras teks utama & ukuran target sentuh
const contrast = await page.evaluate(() => {
	const lum = (c) => {
		const [r, g, b] = c.match(/\d+(\.\d+)?/g).slice(0, 3).map(Number).map((v) => {
			v /= 255;
			return v <= 0.03928 ? v / 12.92 : ((v + 0.055) / 1.055) ** 2.4;
		});
		return 0.2126 * r + 0.7152 * g + 0.0722 * b;
	};
	const body = getComputedStyle(document.body);
	const fg = lum(body.color);
	const bg = lum(body.backgroundColor);
	const ratio = (Math.max(fg, bg) + 0.05) / (Math.min(fg, bg) + 0.05);
	const btn = document.querySelector('.btn');
	const h = btn ? btn.getBoundingClientRect().height : 0;
	return { ratio: Math.round(ratio * 100) / 100, buttonHeight: Math.round(h) };
});
assert(contrast.ratio >= 4.5, `kontras teks utama >= 4.5:1 (${contrast.ratio})`);
assert(contrast.buttonHeight >= 24, `tombol punya tinggi layak klik (${contrast.buttonHeight}px)`);

assert(errs.length === 0, `tidak ada error console (${errs.length})`);
if (errs.length) console.log(errs.join('\n'));

await browser.close();
console.log('\nSEMUA LULUS');
