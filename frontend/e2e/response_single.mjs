// E2E: panel response hanya satu jendela; isinya berganti mengikuti tab yang dipilih.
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
await page.fill('input[type="email"]', `rs${tag}@t.dev`);
await page.fill('input[type="password"]', 'supersecret');
await page.getByRole('button', { name: 'Daftar', exact: true }).click();
await page.waitForSelector('aside', { timeout: 15000 });

// Kirim ke API postmin sendiri: body JSON kecil, deterministik.
await page.locator('nav[aria-label="Koleksi"] .row').first().click();
await page.waitForSelector('input[aria-label="URL"]', { timeout: 10000 });
const origin = new URL(BASE).origin;
await page.fill('input[aria-label="URL"]', `${origin}/api/health`);
await page.getByRole('button', { name: 'Send', exact: true }).click();
await page.waitForSelector('text=200 OK', { timeout: 20000 });

const pane = page.getByRole('region', { name: 'Response', exact: true });
const bodyArea = pane.locator('pre, div[aria-label="Tree response"]');

// ---------- 1. tidak ada kolom kedua
assert(
	(await pane.getByRole('button', { name: '◧ Tree kiri' }).count()) === 0,
	'tidak ada tombol untuk membuka kolom kedua'
);
assert(
	(await pane.locator('div[aria-label="Tree response"]').count()) === 0,
	'tab JSON aktif tanpa kolom tree di samping'
);

// ---------- 2. satu area body saja yang terlihat
const visibleAreas = await bodyArea.evaluateAll(
	(els) => els.filter((e) => e.getBoundingClientRect().width > 0).length
);
assert(visibleAreas === 1, `tepat satu area body terlihat (${visibleAreas})`);

// ---------- 3. tiap tab mengganti isi area yang sama
const areaBox = async () => {
	const el = bodyArea.first();
	const b = await el.boundingBox();
	return b ? { x: Math.round(b.x), y: Math.round(b.y), w: Math.round(b.width) } : null;
};
const jsonBox = await areaBox();
assert(!!jsonBox, 'area JSON terukur');

await pane.getByRole('button', { name: 'Raw', exact: true }).click();
await page.waitForTimeout(300);
const rawBox = await areaBox();
assert(JSON.stringify(rawBox) === JSON.stringify(jsonBox), 'tab Raw memakai area yang sama');
const rawText = (await bodyArea.first().innerText()).trim();
assert(rawText.startsWith('{') && !rawText.includes('\n  "'), `Raw menampilkan body mentah (${rawText.slice(0, 40)}…)`);

await pane.getByRole('button', { name: 'Tree', exact: true }).click();
await page.waitForTimeout(300);
const treeBox = await bodyArea.first().boundingBox();
assert(
	treeBox && Math.abs(treeBox.x - jsonBox.x) < 2 && Math.abs(treeBox.width - jsonBox.w) < 2,
	'tab Tree memakai area yang sama, bukan kolom tambahan'
);
assert((await bodyArea.first().innerText()).includes('postmin-api'), 'tab Tree menampilkan isi response');

await pane.getByRole('button', { name: /^Headers/ }).click();
await page.waitForTimeout(300);
assert((await pane.innerText()).includes('content-type'), 'tab Headers tetap bekerja di area yang sama');
assert(
	(await bodyArea.count()) === 0,
	'tab Headers tidak menyisakan area body lain di sampingnya'
);

// ---------- 4. filter hanya muncul di tab Tree
await pane.getByRole('button', { name: 'JSON', exact: true }).click();
await page.waitForTimeout(200);
assert(
	(await pane.getByPlaceholder('cari key/nilai…').count()) === 0,
	'input filter tidak tampil di tab JSON'
);
await pane.getByRole('button', { name: 'Tree', exact: true }).click();
await page.waitForTimeout(200);
assert(
	(await pane.getByPlaceholder('cari key/nilai…').count()) === 1,
	'input filter tampil di tab Tree'
);

assert(errs.length === 0, `tidak ada error console (${errs.length})`);
if (errs.length) console.log(errs.join('\n'));

await browser.close();
console.log('\nSEMUA LULUS');
