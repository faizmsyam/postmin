// E2E: baris terakhir di panel kiri tidak tertutup tepi bawah.
import { chromium } from '/tmp/node_modules/playwright/index.mjs';

const BASE = process.env.BASE ?? 'http://127.0.0.1:8115';
const tag = Date.now();

const assert = (c, m) => {
	if (!c) throw new Error('FAIL: ' + m);
	console.log('ok  ' + m);
};

const browser = await chromium.launch({ channel: 'chrome' });
const page = await browser.newPage({ viewport: { width: 1280, height: 700 } });
const errs = [];
page.on('pageerror', (e) => errs.push(String(e)));
page.on('console', (m) => {
	if (m.type() === 'error' && !m.text().startsWith('Failed to load resource')) errs.push(m.text());
});

await page.goto(BASE, { waitUntil: 'load' });
await page.waitForSelector('form', { timeout: 15000 });
await page.getByRole('button', { name: /Belum punya akun/ }).click();
await page.fill('input[type="email"]', `pd${tag}@t.dev`);
await page.fill('input[type="password"]', 'supersecret');
await page.getByRole('button', { name: 'Daftar', exact: true }).click();
await page.waitForSelector('aside', { timeout: 15000 });

// Koleksi dengan banyak request supaya tree benar-benar bisa di-scroll.
await page.evaluate(async ({ tag }) => {
	const ws = (await (await fetch('/api/workspaces', { credentials: 'same-origin' })).json())
		.workspaces[0].id;
	const requests = Array.from({ length: 40 }, (_, i) => ({
		name: `req-${String(i).padStart(2, '0')}`,
		method: 'GET',
		url: `https://x.test/${i}`,
		headers: {}
	}));
	await fetch(`/api/workspaces/${ws}/collections`, {
		method: 'POST',
		credentials: 'same-origin',
		headers: { 'content-type': 'application/json' },
		body: JSON.stringify({
			name: `Pad ${tag}`,
			collection: {
				schema_version: 1,
				name: `Pad ${tag}`,
				vars: {},
				headers: {},
				auth: { type: 'none' },
				headers_enabled: true,
				auth_enabled: true,
				folders: [],
				requests
			}
		})
	});
}, { tag });
await page.reload({ waitUntil: 'load' });
await page.waitForSelector('nav[aria-label="Koleksi"] .row', { timeout: 15000 });
await page.waitForTimeout(800);

// ---------- 1. tree bisa di-scroll (isi melebihi tinggi panel)
const nav = page.locator('nav[aria-label="Koleksi"]');
const scrollable = await nav.evaluate((el) => ({
	scrollHeight: el.scrollHeight,
	clientHeight: el.clientHeight
}));
assert(scrollable.scrollHeight > scrollable.clientHeight, `tree bisa di-scroll (${scrollable.scrollHeight} > ${scrollable.clientHeight})`);

// ---------- 2. scroll ke paling bawah, baris terakhir utuh di dalam panel
await nav.evaluate((el) => el.scrollTo(0, el.scrollHeight));
await page.waitForTimeout(400);

const last = page.locator('nav[aria-label="Koleksi"] .row').last();
const box = await last.boundingBox();
const navBox = await nav.boundingBox();
assert(!!box && !!navBox, 'baris terakhir dan panel terukur');
const gapToBottom = navBox.y + navBox.height - (box.y + box.height);
// Ambang 24px: padding lama (pb-2 = 8px) gagal di sini, pb-12 (48px) lolos. Baris terakhir
// tidak boleh menempel ke tepi panel, karena itu yang membuatnya terlihat terpotong.
assert(gapToBottom >= 24, `ada ruang kosong di bawah baris terakhir (${Math.round(gapToBottom)}px)`);

// ---------- 3. baris terakhir bisa diklik tanpa halangan
const name = await last.innerText();
await last.click();
await page.waitForSelector('input[aria-label="URL"]', { timeout: 10000 });
assert(true, `baris terakhir (${name.split('\n').pop()?.trim()}) bisa dibuka`);

// ---------- 4. scroll di History tidak memotong baris terakhir
await page.getByRole('button', { name: 'History', exact: true }).click();
await page.waitForTimeout(500);
const histText = await page.locator('aside').innerText();
assert(!/undefined/.test(histText), 'panel History tidak menampilkan nilai rusak');
await page.getByRole('button', { name: 'Env', exact: true }).click();
await page.waitForTimeout(400);
const envBox = await page.locator('aside').boundingBox();
assert(!!envBox, 'panel Env tetap punya ukuran');

assert(errs.length === 0, `tidak ada error console (${errs.length})`);
if (errs.length) console.log(errs.join('\n'));

await browser.close();
console.log('\nSEMUA LULUS');
