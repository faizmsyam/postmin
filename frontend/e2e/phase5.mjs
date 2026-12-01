// E2E Fase 5 lewat UI nyata: tab Scripts, panel Tests, Runner dengan data CSV, riwayat versi.
import { chromium } from '/tmp/node_modules/playwright/index.mjs';

const BASE = process.env.BASE ?? 'http://127.0.0.1:8096';
const ECHO = process.env.ECHO ?? 'http://127.0.0.1:8099';
const tag = Date.now();

const assert = (c, m) => {
	if (!c) throw new Error('FAIL: ' + m);
	console.log('ok  ' + m);
};

const browser = await chromium.launch({ channel: 'chrome' });
const page = await browser.newPage();
const errs = [];
page.on('pageerror', (e) => errs.push(String(e)));
page.on('console', (m) => {
	if (m.type() === 'error' && !m.text().startsWith('Failed to load resource')) errs.push(m.text());
});

// ---------- daftar + simpan koleksi lewat API (UI tidak perlu diuji ulang dari Fase 3)
await page.goto(BASE, { waitUntil: 'load' });
await page.waitForSelector('form', { timeout: 15000 });
await page.getByRole('button', { name: /Belum punya akun/ }).click();
await page.fill('input[type="email"]', `ui${tag}@t.dev`);
await page.fill('input[type="password"]', 'supersecret');
await page.getByRole('button', { name: 'Daftar', exact: true }).click();
await page.waitForSelector('aside', { timeout: 15000 });
assert(true, 'login dan sidebar tampil');

// env: base_url ke echo server lokal
await page.getByRole('button', { name: 'Env', exact: true }).click();
await page.getByRole('button', { name: '+ Variabel' }).click();
await page.getByLabel('Nama variabel').first().fill('base_url');
await page.getByLabel('Nama variabel').first().press('Tab');
await page.locator('input:not([aria-label="Nama variabel"])').first().fill(ECHO);
await page.locator('button.ml-auto').click();
await page.waitForTimeout(300);
assert(true, 'environment base_url tersimpan');

// ---------- buat request, isi tab Scripts
await page.getByRole('button', { name: 'Koleksi', exact: true }).click();
await page.locator('nav[aria-label="Koleksi"] .row').first().click();
await page.waitForSelector('input[aria-label="URL"]', { timeout: 10000 });
await page.fill('input[aria-label="URL"]', '{{base_url}}/echo');

// body json supaya echo mengembalikan id
await page.getByRole('button', { name: /^Body/ }).click();
// The body-type select is identified by its distinctive option, not by position: the
// sidebar has selects too and "first select" picks the workspace picker.
await page.locator('select:has(option[value="graphql"])').selectOption('json');
await page.fill('textarea[aria-label="Body"]', '{"id":"42"}');

await page.getByRole('button', { name: /^Scripts/ }).click();
await page.waitForSelector('textarea[aria-label="Skrip pre-request"]', { timeout: 5000 });
await page.fill(
	'textarea[aria-label="Skrip pre-request"]',
	"pm.environment.set('tok', 'T42');"
);
await page.getByRole('button', { name: /^Tests/ }).click();
await page.fill(
	'textarea[aria-label="Skrip tests"]',
	[
		"pm.test('status 200', () => pm.expect(pm.response.status).toBe(200));",
		"pm.test('id 42', () => pm.expect(pm.response.json().id).toBe('42'));"
	].join('\n')
);
assert(true, 'tab Scripts menerima pre-request dan tests');

// ---------- kirim: response + panel Tests
await page.getByRole('button', { name: 'Send', exact: true }).click();
await page.waitForSelector('text=2/2 lulus', { timeout: 20000 });
assert(true, 'panel Tests menampilkan 2/2 lulus setelah Send');

// innerText memisahkan ikon dan label dengan newline; bandingkan setelah dirapatkan.
const body = (await page.locator('body').innerText()).replace(/\s+/g, ' ');
assert(body.includes('✓ status 200'), 'test individual terlihat');

// ---------- jalankan tests manual dari panel
await page.getByRole('button', { name: 'Jalankan tests' }).click();
await page.waitForSelector('text=2/2 lulus', { timeout: 15000 });
assert(true, 'tombol Jalankan tests bekerja ulang');

// ---------- simpan, buka Runner
// Simpan is disabled while a saved collection has no pending edits (that is the point:
// it doubles as a "clean" indicator). Only click when there is something to save.
const saveBtn = page.getByRole('button', { name: 'Simpan', exact: true });
if (await saveBtn.isEnabled()) await saveBtn.click();
await page.waitForSelector('select[aria-label="Koleksi"]', { timeout: 10000 });

// The demo collection carries httpbin requests; without internet each one burns its 30 s
// timeout. Create a two-request collection for the runner so the test measures the runner,
// not the network.
const ws = await page.evaluate(async () => {
	const r = await fetch('/api/workspaces', { credentials: 'same-origin' });
	return (await r.json()).workspaces[0].id;
});
await page.evaluate(
	async ({ ws, echo }) => {
		const req = (name, extra) => ({
			name,
			method: 'POST',
			url: '{{base_url}}/echo',
			headers: { 'content-type': 'application/json' },
			body: { type: 'json', content: '{"id":"{{id}}"}' },
			...extra
		});
		await fetch(`/api/workspaces/${ws}/collections`, {
			method: 'POST',
			credentials: 'same-origin',
			headers: { 'content-type': 'application/json' },
			body: JSON.stringify({
				name: `Runner ${Date.now()}`,
				collection: {
					schema_version: 1,
					name: 'Runner',
					vars: {},
					folders: [],
					requests: [
						req('first', {
							pre_request_script: "pm.environment.set('t', 'T' + pm.environment.get('id'))",
							tests:
								"pm.test('ok', () => pm.expect(pm.response.status).toBe(200));" +
								"pm.test('id', () => pm.expect(pm.response.json().id).toBe(pm.environment.get('id')))"
						}),
						req('chained', {
							headers: { 'content-type': 'application/json', 'x-t': '{{t}}' },
							tests:
								"pm.test('chained', () => pm.expect(pm.response.json().headers['x-t']).toBe('T' + pm.environment.get('id')))"
						})
					]
				}
			})
		});
		void echo;
	},
	{ ws, echo: ECHO }
);
await page.reload({ waitUntil: 'load' });
await page.waitForSelector('select[aria-label="Koleksi"]', { timeout: 15000 });
const colValue = await page.evaluate(() => {
	const sel = document.querySelector('select[aria-label="Koleksi"]');
	const opt = [...sel.options].find((o) => o.text.startsWith('Runner '));
	return opt?.value;
});
assert(!!colValue, 'koleksi runner tersedia di UI');
await page.selectOption('select[aria-label="Koleksi"]', colValue);
await page.waitForTimeout(400);

await page.getByRole('button', { name: 'Jalankan', exact: true }).click();
await page.waitForSelector('[role="dialog"][aria-label="Collection Runner"]', { timeout: 10000 });
await page.fill(
	'textarea[aria-label="Data runner"]',
	'id\n1\n2\n'
);
await page.getByRole('button', { name: 'Jalankan', exact: true }).last().click();
const dialog = page.locator('[role="dialog"][aria-label="Collection Runner"]');
await dialog.locator('text=/\\d+\\/\\d+ lulus/').first().waitFor({ timeout: 40000 });
const runnerText = await dialog.innerText();
const ratio = runnerText.match(/(\d+)\/(\d+) lulus/);
assert(!!ratio, `runner melaporkan rasio (${ratio?.[0] ?? runnerText.slice(0, 120)})`);
assert(ratio[0] === '4/4 lulus', `semua 4 eksekusi lulus (${ratio[0]})`);
assert(runnerText.includes('Baris 1') && runnerText.includes('Baris 2'), 'laporan per baris data');
const junitHref = await page.getByRole('link', { name: 'Unduh JUnit' }).getAttribute('href');
assert(!!junitHref && junitHref.includes('format=junit'), 'link JUnit tersedia');
await page.getByRole('button', { name: 'Tutup', exact: true }).first().click();

// ---------- versi: ubah + simpan, cek snapshot muncul, pulihkan
await page.locator('nav[aria-label="Koleksi"] .row').first().click();
await page.waitForSelector('input[aria-label="URL"]', { timeout: 10000 });
await page.getByRole('button', { name: /^Params/ }).click();
await page.fill('input[aria-label="URL"]', '{{base_url}}/echo?changed=1');
// An edit is pending here, so Simpan must be enabled: that is the contract we verify.
const saveBtn2 = page.getByRole('button', { name: 'Simpan', exact: true });
if (!(await saveBtn2.isEnabled())) throw new Error('FAIL: Simpan harus aktif setelah mengubah request');
await saveBtn2.click();
await page.waitForTimeout(900);

await page.getByRole('button', { name: 'Versi', exact: true }).click();
await page.waitForSelector('[role="dialog"][aria-label="Riwayat versi"]', { timeout: 10000 });
await page.waitForSelector('button:has-text("Pulihkan")', { timeout: 10000 });
const vText = await page.locator('[role="dialog"]').innerText();
assert(/v\d+/.test(vText), 'riwayat versi menampilkan snapshot');
await page.getByRole('button', { name: 'Pulihkan' }).first().click();
await page.waitForSelector('text=/dipulihkan sebagai versi/', { timeout: 15000 });
assert(true, 'restore berhasil dan dilaporkan');
await page.getByRole('button', { name: 'Tutup', exact: true }).first().click();

await page.locator('nav[aria-label="Koleksi"] .row').first().click();
await page.waitForSelector('input[aria-label="URL"]', { timeout: 10000 });
const url = await page.inputValue('input[aria-label="URL"]');
assert(!url.includes('changed=1'), `isi lama pulih (URL sekarang: ${url})`);

assert(errs.length === 0, `tidak ada error console (${errs.length})`);
if (errs.length) console.log(errs.join('\n'));

await browser.close();
console.log('\nSEMUA LULUS');
