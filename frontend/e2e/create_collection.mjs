// E2E: tombol "Koleksi baru" membuat koleksi kosong di server dan langsung membukanya.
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
await page.fill('input[type="email"]', `cc${tag}@t.dev`);
await page.fill('input[type="password"]', 'supersecret');
await page.getByRole('button', { name: 'Daftar', exact: true }).click();
await page.waitForSelector('aside', { timeout: 15000 });

const listNames = () =>
	page.evaluate(async () => {
		const ws = (await (await fetch('/api/workspaces', { credentials: 'same-origin' })).json())
			.workspaces[0].id;
		const cols = (
			await (await fetch(`/api/workspaces/${ws}/collections`, { credentials: 'same-origin' })).json()
		).collections;
		return cols.map((c) => c.name);
	});

const before = await page.locator('select[aria-label="Koleksi"] option').count();

// ---------- 1. tombol ada dan membuka dialog
const addBtn = page.getByRole('button', { name: 'Koleksi baru', exact: true });
await addBtn.waitFor({ timeout: 10000 });
assert(await addBtn.isVisible(), 'tombol "Koleksi baru" terlihat');
await addBtn.click();
const dialog = page.getByRole('dialog');
await dialog.waitFor({ timeout: 5000 });
const focused = await page.evaluate(() => document.activeElement?.tagName);
assert(focused === 'INPUT', `fokus langsung di input nama (${focused})`);

// ---------- 2. nama kosong tidak bisa disubmit
const submit = page.getByRole('button', { name: 'Buat koleksi', exact: true });
assert(await submit.isDisabled(), 'tombol Buat nonaktif selama nama kosong');

// ---------- 3. Escape membatalkan, tidak membuat apa pun
await page.keyboard.press('Escape');
await dialog.waitFor({ state: 'detached', timeout: 5000 });
assert(
	(await page.locator('select[aria-label="Koleksi"] option').count()) === before,
	'Escape membatalkan tanpa membuat koleksi'
);

// ---------- 4. buat koleksi nyata
const name = `Baru ${tag}`;
await addBtn.click();
await dialog.waitFor({ timeout: 5000 });
await dialog.locator('input').fill(name);
await submit.click();
await dialog.waitFor({ state: 'detached', timeout: 10000 });
await page.waitForTimeout(800);

const after = await page.locator('select[aria-label="Koleksi"] option').count();
assert(after === before + 1, `daftar koleksi bertambah (${before} -> ${after})`);

const names = await listNames();
assert(names.includes(name), 'koleksi benar-benar tersimpan di server');

const selected = await page.locator('select[aria-label="Koleksi"]').inputValue();
const selectedName = await page
	.locator('select[aria-label="Koleksi"] option:checked')
	.textContent();
assert(selectedName?.trim() === name, `koleksi baru langsung aktif (${selectedName?.trim()})`);

// ---------- 5. koleksi baru kosong, bukan salinan demo
const count = await page.locator('.row').count();
const emptyText = await page.locator('.empty').first().innerText();
assert(/kosong/i.test(emptyText), `koleksi baru kosong (${count} row, "${emptyText.split('\n')[0]}")`);

// ---------- 6. nama duplikat ditolak server dengan pesan, bukan diam
await addBtn.click();
await dialog.waitFor({ timeout: 5000 });
await dialog.locator('input').fill(name);
await submit.click();
await dialog.waitFor({ state: 'detached', timeout: 10000 });
await page.waitForTimeout(800);
const err = await page.locator('aside p[role="status"]').innerText().catch(() => '');
assert(/sudah ada/i.test(err), `nama duplikat memberi pesan jelas ("${err}")`);
assert(
	(await page.locator('select[aria-label="Koleksi"] option').count()) === after,
	'tidak ada koleksi duplikat yang terbuat'
);

assert(errs.length === 0, `tidak ada error console (${errs.length})`);
if (errs.length) console.log(errs.join('\n'));

await browser.close();
console.log('\nSEMUA LULUS');
