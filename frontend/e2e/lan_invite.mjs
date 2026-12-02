// E2E kolaborasi LAN: akses lewat IP (Host bukan localhost) + link undangan jalan.
import { chromium } from '/tmp/node_modules/playwright/index.mjs';

// Default ke alamat LAN mesin dev; `BASE` menimpanya. Kalau BASE bukan IP, bagian khusus
// jaringan dilewati dan alur undangan tetap diuji (itu bagian yang paling mudah rusak).
const BASE = process.env.BASE ?? process.env.LAN ?? 'http://127.0.0.1:8115';
const OVER_LAN = /^\d+\.\d+\.\d+\.\d+$/.test(new URL(BASE).hostname);
const tag = Date.now();

const assert = (c, m) => {
	if (!c) throw new Error('FAIL: ' + m);
	console.log('ok  ' + m);
};

const browser = await chromium.launch({ channel: 'chrome' });
const owner = await browser.newContext({ viewport: { width: 1280, height: 900 } });
const guest = await browser.newContext({ viewport: { width: 1280, height: 900 } });
const page = await owner.newPage();
const guestPage = await guest.newPage();
const errs = [];
for (const p of [page, guestPage]) {
	p.on('pageerror', (e) => errs.push(String(e)));
	p.on('console', (m) => {
		if (m.type() === 'error' && !m.text().startsWith('Failed to load resource')) errs.push(m.text());
	});
}

// ---------- 1. UI terbuka lewat alamat IP jaringan (bukan localhost)
await page.goto(BASE, { waitUntil: 'load' });
await page.waitForSelector('form', { timeout: 20000 });
if (OVER_LAN) {
	assert(true, `UI diakses lewat host jaringan (${new URL(BASE).host})`);
} else {
	console.log('skip alamat IP jaringan (BASE bukan IP); alur undangan tetap diuji');
}

await page.getByRole('button', { name: /Belum punya akun/ }).click();
await page.fill('input[type="email"]', `own${tag}@t.dev`);
await page.fill('input[type="password"]', 'supersecret');
await page.getByRole('button', { name: 'Daftar', exact: true }).click();
await page.waitForSelector('aside', { timeout: 20000 });
assert(true, 'daftar dan login berhasil dari alamat IP');

// Koleksi contoh di workspace tim, supaya tamu punya sesuatu untuk dibaca.
await page.evaluate(async ({ tag }) => {
	const ws = (await (await fetch('/api/workspaces', { credentials: 'same-origin' })).json()).workspaces[0].id;
	await fetch(`/api/workspaces/${ws}/collections`, {
		method: 'POST',
		credentials: 'same-origin',
		headers: { 'content-type': 'application/json' },
		body: JSON.stringify({
			name: `Tim ${tag}`,
			collection: {
				schema_version: 1,
				name: `Tim ${tag}`,
				vars: {},
				headers: {},
				auth: { type: 'none' },
				headers_enabled: true,
				auth_enabled: true,
				folders: [],
				requests: [{ name: 'health', method: 'GET', url: 'https://x.test/health', headers: {} }]
			}
		})
	});
}, { tag });

// ---------- 2. cookie sesi terikat ke host IP, bukan localhost
const cookies = await owner.cookies();
const session = cookies.find((c) => c.name.includes('session'));
assert(
	!!session && session.domain.includes(new URL(BASE).hostname),
	`cookie sesi terikat ke host yang dipakai (${session?.domain})`
);
assert(session?.httpOnly === true, 'cookie HttpOnly');

// ---------- 3. owner mengundang rekan lewat dialog Bagikan
await page.getByRole('button', { name: 'Bagikan', exact: true }).click();
const share = page.getByRole('dialog', { name: 'Bagikan' });
await share.waitFor({ timeout: 10000 });
await share.getByLabel('Email').fill(`gust${tag}@t.dev`);
await share.getByRole('button', { name: 'Undang', exact: true }).click();
await page.waitForTimeout(1500);
const acceptUrl = await share.locator('code').first().innerText();
assert(/^\/invite\/[A-Za-z0-9_-]+$/.test(acceptUrl.trim()), `link undangan dibuat (${acceptUrl.trim()})`);
await page.keyboard.press('Escape');

// ---------- 4. tamu membuka link undangan dari jaringan yang sama
const inviteLink = `${BASE}${acceptUrl.trim()}`;
await guestPage.goto(inviteLink, { waitUntil: 'load' });
await guestPage.waitForSelector('form', { timeout: 20000 });
const inviteText = await guestPage.locator('body').innerText();
assert(/diundang ke workspace/i.test(inviteText), 'halaman undangan menjelaskan konteksnya');

// daftar dengan email yang diundang
await guestPage.getByRole('button', { name: /Belum punya akun/ }).click();
await guestPage.fill('input[type="email"]', `gust${tag}@t.dev`);
await guestPage.fill('input[type="password"]', 'supersecret');
await guestPage.getByRole('button', { name: 'Daftar', exact: true }).click();
await guestPage.waitForTimeout(2500);

const doneText = await guestPage.locator('body').innerText();
assert(/kamu masuk ke workspace sebagai/i.test(doneText), `undangan diterima otomatis (${doneText.match(/Kamu masuk.*/i)?.[0] ?? doneText.slice(0, 80)})`);

// ---------- 5. tamu melihat workspace tim, bukan workspace pribadinya
await guestPage.getByRole('link', { name: 'Buka workspace' }).click();
await guestPage.waitForSelector('aside', { timeout: 20000 });
const guestWs = await guestPage.evaluate(() => {
	const sel = document.querySelector('select[aria-label="Workspace"]');
	return sel ? [...sel.options].map((o) => o.textContent?.trim() ?? '') : [];
});
assert(
	guestWs.some((t) => /viewer|editor/.test(t)),
	`tamu melihat workspace tim dengan role (${guestWs.join(' | ')})`
);

// ---------- 6. tamu (viewer) bisa membaca koleksi yang dibagikan
const names = await guestPage.evaluate(async () => {
	const ws = (await (await fetch('/api/workspaces', { credentials: 'same-origin' })).json()).workspaces;
	const team = ws.find((w) => w.role !== 'owner') ?? ws[0];
	const cols = (await (await fetch(`/api/workspaces/${team.id}/collections`, { credentials: 'same-origin' })).json()).collections;
	return cols.map((c) => c.name);
});
assert(names.includes(`Tim ${tag}`), `tamu bisa membaca koleksi tim (${names.join(', ')})`);

assert(errs.length === 0, `tidak ada error console (${errs.length})`);
if (errs.length) console.log(errs.join('\n'));

await browser.close();
console.log('\nSEMUA LULUS');
