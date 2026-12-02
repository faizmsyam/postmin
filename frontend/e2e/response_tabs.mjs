// Cek tab response: default JSON ter-pretty, plus Tree/Raw/Headers dan penerusan ke kanan.
import { chromium } from '/tmp/node_modules/playwright/index.mjs';

const BASE = process.env.BASE ?? 'http://127.0.0.1:8091';
// Alamat yang dipanggil *dari dalam* API. Saat BASE menunjuk container, 127.0.0.1 di sana
// bukan mesin ini: pakai TARGET=http://host.docker.internal:8085.
const TARGET = process.env.TARGET ?? BASE;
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
await page.fill('input[type="email"]', `r${Date.now()}@t.dev`);
await page.fill('input[type="password"]', 'supersecret');
await page.getByRole('button', { name: 'Daftar', exact: true }).click();
await page.waitForSelector('aside', { timeout: 15000 });

await page.locator('aside nav button.row', { hasText: 'Health API' }).click();
await page.fill('input[aria-label="URL"]', `${TARGET}/api/health`);
await page.getByRole('button', { name: 'Send', exact: true }).click();
await page.waitForSelector('text=200 OK', { timeout: 25000 });

const pane = page.getByRole('region', { name: 'Response', exact: true });
const tabs = await pane.locator('button.tab').allInnerTexts();
assert(
	tabs.slice(0, 3).join('|') === 'JSON|Tree|Raw',
	`tab berurutan JSON, Tree, Raw (${tabs.join('|')})`
);

// default: tab JSON aktif dan body ter-pretty (baris baru + indentasi 2 spasi)
const jsonTab = pane.getByRole('button', { name: 'JSON', exact: true });
assert((await jsonTab.getAttribute('class')).includes('tab-on'), 'JSON aktif saat default');

const bodyOf = async () => {
	const pres = pane.locator('pre');
	return (await pres.first().innerText()).trim();
};
const jsonText = await bodyOf();
assert(jsonText.includes('\n') && jsonText.includes('  "'), 'body ter-pretty, bukan satu baris mentah');
assert(JSON.parse(jsonText).status === 'ok', 'JSON terformat tetap valid dan berisi isi response');

// tree tetap bekerja
await pane.getByRole('button', { name: 'Tree', exact: true }).click();
assert(
	(await pane.locator('div[aria-label="Tree response"]').count()) === 1,
	'tab Tree menampilkan tree dalam satu jendela'
);
assert((await pane.locator('button.tab-on').first().innerText()) === 'Tree', 'pindah ke Tree');

// raw menampilkan body apa adanya
await pane.getByRole('button', { name: 'Raw', exact: true }).click();
const rawText = await bodyOf();
assert(!rawText.includes('\n'), 'Raw menampilkan body asli (satu baris)');

// headers
await pane.getByRole('button', { name: /^Headers/ }).click();
assert(
	(await pane.innerText()).includes('content-type'),
	'tab Headers menampilkan header response'
);

assert(errs.length === 0, `tidak ada error console (${errs.length})`);
if (errs.length) console.log(errs.join('\n'));
await browser.close();
console.log('\nSEMUA LULUS');
