// E2E: panel response bisa ditarik ke atas/bawah, tersimpan, dan ada alternatif keyboard.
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
await page.fill('input[type="email"]', `rz${tag}@t.dev`);
await page.fill('input[type="password"]', 'supersecret');
await page.getByRole('button', { name: 'Daftar', exact: true }).click();
await page.waitForSelector('aside', { timeout: 15000 });

await page.locator('nav[aria-label="Koleksi"] .row').first().click();
await page.waitForSelector('input[aria-label="URL"]', { timeout: 10000 });

const splitter = page.getByRole('button', { name: /Ubah tinggi panel response/ });
await splitter.waitFor({ timeout: 5000 });
const heightOf = async () => {
	const label = await splitter.getAttribute('aria-label');
	return Number(label?.match(/\((\d+)%\)/)?.[1] ?? -1);
};

// ---------- 1. splitter ada dengan nilai awal
const initial = await heightOf();
assert(initial === 55, `tinggi awal 55% (${initial}%)`);

// ---------- 2. drag ke atas memperbesar response
const box = await splitter.boundingBox();
assert(!!box, 'splitter punya posisi');
await page.mouse.move(box.x + box.width / 2, box.y + box.height / 2);
await page.mouse.down();
await page.mouse.move(box.x + box.width / 2, box.y - 160, { steps: 8 });
await page.mouse.up();
await page.waitForTimeout(300);
const taller = await heightOf();
assert(taller > initial + 10, `drag ke atas memperbesar response (${initial}% -> ${taller}%)`);

// ---------- 3. drag ke bawah mengecilkan lagi
const box2 = await splitter.boundingBox();
await page.mouse.move(box2.x + box2.width / 2, box2.y + box2.height / 2);
await page.mouse.down();
await page.mouse.move(box2.x + box2.width / 2, box2.y + 220, { steps: 8 });
await page.mouse.up();
await page.waitForTimeout(300);
const shorter = await heightOf();
assert(shorter < taller, `drag ke bawah mengecilkan response (${taller}% -> ${shorter}%)`);

// ---------- 4. tidak bisa menutup panel sepenuhnya (klem)
const box3 = await splitter.boundingBox();
await page.mouse.move(box3.x + box3.width / 2, box3.y + box3.height / 2);
await page.mouse.down();
await page.mouse.move(box3.x + box3.width / 2, 880, { steps: 6 });
await page.mouse.up();
await page.waitForTimeout(300);
const clamped = await heightOf();
assert(clamped >= 15, `tinggi tidak turun di bawah 15% (${clamped}%)`);

// ---------- 5. keyboard: panah atas memperbesar
await splitter.focus();
await page.keyboard.press('ArrowUp');
await page.waitForTimeout(200);
assert((await heightOf()) > clamped, 'panah atas memperbesar dari keyboard');

// ---------- 6. klik dua kali reset ke 55%
await splitter.dblclick();
await page.waitForTimeout(300);
assert((await heightOf()) === 55, 'klik dua kali reset ke 55%');

// ---------- 7. pilihan bertahan setelah reload
const box4 = await splitter.boundingBox();
await page.mouse.move(box4.x + box4.width / 2, box4.y + box4.height / 2);
await page.mouse.down();
await page.mouse.move(box4.x + box4.width / 2, box4.y - 120, { steps: 6 });
await page.mouse.up();
await page.waitForTimeout(400);
const chosen = await heightOf();
await page.reload({ waitUntil: 'load' });
await page.waitForSelector('aside', { timeout: 15000 });
await page.locator('nav[aria-label="Koleksi"] .row').first().click();
await splitter.waitFor({ timeout: 5000 });
assert((await heightOf()) === chosen, `tinggi bertahan setelah reload (${chosen}%)`);

assert(errs.length === 0, `tidak ada error console (${errs.length})`);
if (errs.length) console.log(errs.join('\n'));

await browser.close();
console.log('\nSEMUA LULUS');
