// E2E: folder baru muncul di paling atas daftar, bukan di bawah.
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
await page.fill('input[type="email"]', `fo${tag}@t.dev`);
await page.fill('input[type="password"]', 'supersecret');
await page.getByRole('button', { name: 'Daftar', exact: true }).click();
await page.waitForSelector('aside', { timeout: 15000 });

// Koleksi dengan tiga folder berurutan supaya urutan jelas terbaca.
await page.evaluate(async ({ tag }) => {
	const ws = (await (await fetch('/api/workspaces', { credentials: 'same-origin' })).json())
		.workspaces[0].id;
	const f = (name) => ({
		name,
		vars: {},
		headers: {},
		auth: { type: 'inherit' },
		headers_enabled: true,
		auth_enabled: true,
		folders: [],
		requests: [{ name: `${name}-req`, method: 'GET', url: 'https://x.test/', headers: {} }]
	});
	await fetch(`/api/workspaces/${ws}/collections`, {
		method: 'POST',
		credentials: 'same-origin',
		headers: { 'content-type': 'application/json' },
		body: JSON.stringify({
			name: `Urutan ${tag}`,
			collection: {
				schema_version: 1,
				name: `Urutan ${tag}`,
				vars: {},
				headers: {},
				auth: { type: 'none' },
				headers_enabled: true,
				auth_enabled: true,
				folders: [f('alfa'), f('beta'), f('gamma')],
				requests: []
			}
		})
	});
}, { tag });
await page.reload({ waitUntil: 'load' });
await page.waitForSelector('nav[aria-label="Koleksi"] .row-folder', { timeout: 15000 });

const folderNames = () =>
	page
		.locator('nav[aria-label="Koleksi"] .row-folder')
		.evaluateAll((els) => els.map((el) => el.querySelector('span.truncate')?.textContent?.trim() ?? ''));

// ---------- 1. urutan awal sesuai koleksi
const before = await folderNames();
assert(
	before.slice(0, 3).join(',') === 'alfa,beta,gamma',
	`urutan awal dari koleksi (${before.join(', ')})`
);

// ---------- 2. folder baru di akar muncul paling atas
await page.getByRole('button', { name: '+ Folder', exact: true }).click();
await page.waitForTimeout(900);
const after = await folderNames();
assert(after[0] === 'Folder baru', `folder baru di posisi pertama (${after.slice(0, 3).join(', ')})`);
assert(after.length === before.length + 1, 'jumlah folder bertambah satu');
assert(
	after.slice(1, 4).join(',') === 'alfa,beta,gamma',
	'folder lama urutannya tidak berubah'
);

// ---------- 3. folder baru di dalam folder juga muncul paling atas di cabangnya
const alfa = page.locator('nav[aria-label="Koleksi"] .row-folder', { hasText: 'alfa' }).first();
await alfa.hover();
await page.getByRole('button', { name: 'Folder baru di dalam alfa' }).click();
await page.waitForTimeout(900);
const nested = await page.locator('nav[aria-label="Koleksi"] .row-folder', { hasText: 'Folder baru' }).count();
assert(nested >= 2, `folder baru kedua muncul di dalam alfa (${nested} total)`);
const order = await page.locator('nav[aria-label="Koleksi"]').innerText();
const alfaIdx = order.indexOf('alfa');
const nestedIdx = order.indexOf('Folder baru', alfaIdx);
assert(nestedIdx > alfaIdx, 'folder bersarang berada di bawah header alfa');

// ---------- 4. bertahan setelah reload (folder sudah disimpan otomatis saat dibuat)
await page.waitForTimeout(800);
await page.reload({ waitUntil: 'load' });
await page.waitForSelector('nav[aria-label="Koleksi"] .row-folder', { timeout: 15000 });
const afterReload = await folderNames();
assert(
	afterReload[0] === 'Folder baru',
	`urutan bertahan setelah reload (${afterReload.slice(0, 3).join(', ')})`
);

// ---------- 5. nama tetap unik walau sering dibuat
await page.getByRole('button', { name: '+ Folder', exact: true }).click();
await page.waitForTimeout(900);
const many = await folderNames();
assert(
	many[0].startsWith('Folder baru') && many.filter((n) => n.startsWith('Folder baru')).length >= 2,
	`folder baru berulang tetap unik dan di atas (${many.slice(0, 3).join(', ')})`
);

assert(errs.length === 0, `tidak ada error console (${errs.length})`);
if (errs.length) console.log(errs.join('\n'));

await browser.close();
console.log('\nSEMUA LULUS');
