// E2E: import JSON lewat UI (deteksi otomatis, pilih file, error jelas).
import { chromium } from '/tmp/node_modules/playwright/index.mjs';
import { writeFileSync } from 'node:fs';

const BASE = process.env.BASE ?? 'http://127.0.0.1:8096';
const tag = Date.now();

const assert = (c, m) => {
	if (!c) throw new Error('FAIL: ' + m);
	console.log('ok  ' + m);
};

// A real file on disk: the point is that the browser reads it, not a pasted string.
const filePath = `/tmp/fase5/insomnia-${tag}.json`;
writeFileSync(
	filePath,
	JSON.stringify({
		_type: 'export',
		__export_format: 4,
		name: 'Dari File',
		resources: [
			{ _id: 'w', _type: 'workspace', name: 'Dari File' },
			{ _id: 'g', _type: 'request_group', name: 'Folder File', parentId: 'w' },
			{
				_id: 'r',
				_type: 'request',
				name: 'Request Dari File',
				method: 'PATCH',
				url: 'https://api.test/dari-file',
				parent_id: 'g',
				headers: [{ name: 'X-File', value: 'ya' }],
				body: { mimeType: 'application/json', text: '{"a":1}' }
			}
		]
	})
);

const browser = await chromium.launch({ channel: 'chrome' });
const page = await browser.newPage();
const errs = [];
page.on('pageerror', (e) => errs.push(String(e)));
page.on('console', (m) => {
	if (m.type() === 'error' && !m.text().startsWith('Failed to load resource')) errs.push(m.text());
});

await page.goto(BASE, { waitUntil: 'load' });
await page.waitForSelector('form', { timeout: 15000 });
await page.getByRole('button', { name: /Belum punya akun/ }).click();
await page.fill('input[type="email"]', `imp${tag}@t.dev`);
await page.fill('input[type="password"]', 'supersecret');
await page.getByRole('button', { name: 'Daftar', exact: true }).click();
await page.waitForSelector('aside', { timeout: 15000 });

await page.getByRole('button', { name: 'Bagikan', exact: true }).click();
await page.waitForSelector('[role="dialog"]', { timeout: 10000 });
await page.getByRole('button', { name: 'Export / Import', exact: true }).click();

// default sudah JSON (deteksi otomatis)
const importSelect = page.locator('select[aria-label="Format import"]');
assert((await importSelect.inputValue()) === 'json', 'format import default = JSON otomatis');

// paste postman JSON, biarkan deteksi bekerja
const postman = JSON.stringify({
	info: { name: 'Paste Postman' },
	item: [
		{ name: 'Pasted', request: { method: 'GET', url: { raw: 'https://api.test/pasted' } } },
		{ name: 'Pasted 2', request: { method: 'POST', url: { raw: 'https://api.test/pasted2' } } }
	]
});
await page.fill('input[placeholder="Nama koleksi"]', `Paste ${tag}`);
await page.fill('textarea[aria-label="Isi import"]', postman);
await page.getByRole('button', { name: 'Import', exact: true }).click();
await page.waitForSelector('text=Import berhasil', { timeout: 20000 });
const flash = await page.locator('text=Import berhasil').innerText();
assert(/Paste /.test(flash) && /2 request/.test(flash), `postman via paste: ${flash}`);

// unggah file Insomnia
await page.setInputFiles('input[type="file"]', filePath);
await page.waitForSelector(`text=insomnia-${tag}.json dimuat`, { timeout: 10000 });
assert(true, 'file terbaca dan format ditebak dari nama');
assert(
	(await importSelect.inputValue()) === 'insomnia',
	'nama file insomnia membuat format terpilih otomatis'
);

await page.getByRole('button', { name: 'Import', exact: true }).click();
await page.waitForSelector(`text=Import berhasil`, { timeout: 20000 });
const flash2 = await page.locator('text=Import berhasil').innerText();
assert(/1 request/.test(flash2), `file Insomnia masuk: ${flash2}`);

// JSON asing: pesan error yang jelas, dialog tetap terbuka
// Format must be switched back to auto-detect: after a file pick it still says insomnia, and
// "insomnia: tidak ada `resources`" is the correct (but different) message for that mode.
await importSelect.selectOption('json');
await page.fill('input[placeholder="Nama koleksi"]', `Junk ${tag}`);
await page.fill('textarea[aria-label="Isi import"]', JSON.stringify({ apa: 'ini' }));
await page.getByRole('button', { name: 'Import', exact: true }).click();
await page.waitForSelector('text=format tidak dikenal', { timeout: 15000 });
assert(true, 'JSON tak dikenal menampilkan pesan yang menyebut format yang didukung');

// dan mode eksplisit yang salah memberi pesan spesifik format itu
await importSelect.selectOption('insomnia');
await page.getByRole('button', { name: 'Import', exact: true }).click();
await page.waitForSelector('text=tidak ada `resources`', { timeout: 15000 });
assert(true, 'mode insomnia pada JSON asing menyebut field yang hilang');

await page.getByRole('button', { name: 'Tutup', exact: true }).first().click();

// koleksi hasil import muncul di UI
await page.waitForSelector('select[aria-label="Koleksi"]', { timeout: 10000 });
const options = await page.locator('select[aria-label="Koleksi"] option').allInnerTexts();
assert(options.some((o) => o.startsWith('Paste ')), `koleksi paste ada (${options.join(' | ')})`);
assert(options.some((o) => o.includes(`insomnia-${tag}`)), 'koleksi file ada');

assert(errs.length === 0, `tidak ada error console (${errs.length})`);
if (errs.length) console.log(errs.join('\n'));

await browser.close();
console.log('\nSEMUA LULUS');
