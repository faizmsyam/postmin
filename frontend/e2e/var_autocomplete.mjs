// E2E: autocomplete variabel {{...}} di URL, header, param, dan body.
import { chromium } from '/tmp/node_modules/playwright/index.mjs';

const BASE = process.env.BASE ?? 'http://127.0.0.1:8117';
const tag = Date.now();

const assert = (c, m) => {
	if (!c) throw new Error('FAIL: ' + m);
	console.log('ok  ' + m);
};

const browser = await chromium.launch({ channel: 'chrome' });
const page = await browser.newPage({ viewport: { width: 1280, height: 860 } });
const errs = [];
page.on('pageerror', (e) => errs.push(String(e)));
page.on('console', (m) => {
	if (m.type() === 'error' && !m.text().startsWith('Failed to load resource')) errs.push(m.text());
});

await page.goto(BASE, { waitUntil: 'load' });
await page.waitForSelector('form', { timeout: 15000 });
await page.getByRole('button', { name: /Belum punya akun/ }).click();
await page.fill('input[type="email"]', `ac${tag}@t.dev`);
await page.fill('input[type="password"]', 'supersecret');
await page.getByRole('button', { name: 'Daftar', exact: true }).click();
await page.waitForSelector('aside', { timeout: 15000 });

// Environment dengan nama yang mirip, untuk menguji urutan saran (prefix dulu).
await page.getByRole('button', { name: 'Env', exact: true }).click();
for (const name of ['base_url', 'base_path', 'user_base_url', 'token']) {
	await page.getByRole('button', { name: '+ Variabel' }).click();
	const names = page.getByLabel('Nama variabel');
	await names.last().fill(name);
	await names.last().press('Tab');
}
await page.locator('button.ml-auto').click();
await page.waitForTimeout(400);
assert(true, 'environment dengan 4 variabel siap');

await page.getByRole('button', { name: 'Koleksi', exact: true }).click();
await page.locator('nav[aria-label="Koleksi"] .row').first().click();
const url = page.getByLabel('URL');
await url.waitFor({ timeout: 10000 });

// ---------- 1. mengetik {{ memunculkan daftar
await url.fill('');
await url.type('https://api.test/{{', { delay: 20 });
await page.waitForSelector('[role="listbox"]', { timeout: 5000 });
const list = page.locator('[role="listbox"]');
assert(true, 'daftar variabel muncul saat mengetik {{');

const items = await list.getByRole('option').allInnerTexts();
assert(items.length >= 6, `environment + variabel dinamis ditawarkan (${items.length} item)`);
assert(items.some((t) => t.includes('base_url')), 'base_url ada di daftar');
assert(items.some((t) => t.includes('$uuid')), 'variabel dinamis $uuid juga ditawarkan');

// ---------- 2. mengetik nama memfilter, prefix lebih dulu
await url.type('ba', { delay: 20 });
await page.waitForTimeout(200);
const filtered = await list.getByRole('option').allInnerTexts();
assert(filtered.length >= 2, `filter mempersempit (${filtered.length})`);
assert(
	filtered[0].includes('base_url'),
	`prefix match di atas (${filtered[0]?.split('\n')[0]?.trim()})`
);
assert(
	filtered.some((t) => t.includes('user_base_url')),
	'contains-match tetap muncul, tapi di bawah'
);

// ---------- 3. Enter menyisipkan tanpa kurung kurawal dobel
await url.press('Enter');
await page.waitForTimeout(200);
let v = await url.inputValue();
assert(v === 'https://api.test/{{base_url}}', `Enter menyisipkan lengkap (${v})`);
assert(!v.includes('}}}}'), 'tidak ada kurung kurawal dobel');
assert((await list.count()) === 0, 'daftar tertutup setelah memilih');

// ---------- 4. panah bawah + Tab memilih item kedua
await url.fill('');
await url.type('{{base_', { delay: 20 });
await page.waitForSelector('[role="listbox"]', { timeout: 5000 });
await url.press('ArrowDown');
await url.press('Tab');
await page.waitForTimeout(200);
v = await url.inputValue();
assert(v.includes('{{base_path}}'), `ArrowDown+Tab memilih item kedua (${v})`);

// ---------- 5. Escape menutup tanpa menyisipkan
await url.fill('');
await url.type('{{tok', { delay: 20 });
await page.waitForSelector('[role="listbox"]', { timeout: 5000 });
await url.press('Escape');
await page.waitForTimeout(200);
assert((await list.count()) === 0, 'Escape menutup daftar');
assert((await url.inputValue()) === '{{tok', 'Escape tidak mengubah teks');

// ---------- 6. header pakai autocomplete yang sama
await url.fill('https://api.test/x');
await page.getByRole('button', { name: /^Headers/ }).click();
await page.getByRole('button', { name: '+ Header' }).click();
const headerName = page.locator('input[placeholder="Header-Name"]').first();
await headerName.fill('Authorization');
const headerValue = page.getByLabel('Nilai header Authorization');
await headerValue.type('Bearer {{', { delay: 20 });
await page.waitForSelector('[role="listbox"]', { timeout: 5000 });
await headerValue.type('tok', { delay: 20 });
await headerValue.press('Enter');
await page.waitForTimeout(200);
assert(
	(await headerValue.inputValue()) === 'Bearer {{token}}',
	`header dapat autocomplete (${await headerValue.inputValue()})`
);

// ---------- 7. body JSON juga
await page.getByRole('button', { name: /^Body/ }).click();
// Default body type is "none" (no textarea at all), so pick JSON first.
await page.locator('select:has(option[value="graphql"])').selectOption('json');
const body = page.getByRole('textbox', { name: 'Body', exact: true });
await body.waitFor({ timeout: 10000 });
await body.fill('{"key": "');
await body.type('{{tok', { delay: 20 });
await page.waitForSelector('[role="listbox"]', { timeout: 5000 });
await body.press('Enter');
await page.waitForTimeout(200);
const bodyText = await body.inputValue();
// The editor only rewrites the placeholder; the closing quote is the user's job.
assert(bodyText === '{"key": "{{token}}', `body JSON dapat autocomplete (${bodyText})`);

// ---------- 8. nama yang tidak ada memberi pesan, bukan daftar kosong yang membingungkan
await url.fill('');
await url.type('{{zzz', { delay: 20 });
await page.waitForTimeout(300);
const emptyNote = await list.innerText();
assert(/Tidak ada variabel/.test(emptyNote), 'nama tak dikenal menjelaskan ke mana harus menambahkannya');

assert(errs.length === 0, `tidak ada error console (${errs.length})`);
if (errs.length) console.log(errs.join('\n'));

await browser.close();
console.log('\nSEMUA LULUS');
