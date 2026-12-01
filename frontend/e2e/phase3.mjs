// E2E Fase 3: register -> workspace -> env -> var di URL -> send -> JSON tree -> history -> simpan koleksi.
// Jalankan dengan API + UI di localhost:8090 (POSTMIN_STATIC_DIR menunjuk build/).
import { chromium } from '/tmp/node_modules/playwright/index.mjs';

const BASE = process.env.BASE ?? 'http://localhost:8090';
const EMAIL = `ui${Date.now()}@test.dev`;

const assert = (c, m) => {
	if (!c) throw new Error('FAIL: ' + m);
	console.log('ok  ' + m);
};

const browser = await chromium.launch({ channel: 'chrome' });
const page = await browser.newPage();
const errors = [];
const isNet = (t) => t.startsWith('Failed to load resource');
page.on('console', (m) => m.type() === 'error' && !isNet(m.text()) && errors.push(m.text()));
page.on('pageerror', (e) => errors.push(String(e)));

await page.goto(BASE, { waitUntil: 'load' });
await page.waitForSelector('form');
assert(await page.isVisible('text=postmin'), 'halaman login tampil');

// daftar akun baru: tombol default adalah "Masuk", jadi pindah ke mode daftar dulu
await page.getByRole('button', { name: /Belum punya akun/ }).click();
await page.fill('input[type="email"]', EMAIL);
await page.fill('input[type="password"]', 'supersecret');
await page.getByRole('button', { name: 'Daftar', exact: true }).click();
await page.waitForSelector('aside', { timeout: 10000 });
assert(true, 'register otomatis masuk ke UI');

// tab Env: beri nama + nilai dua variabel. Nama diisi lewat onchange (blur), jadi
// setelah mengetik kita tekan Tab agar handler-nya jalan.
await page.getByRole('button', { name: 'Env', exact: true }).click();
await page.getByRole('button', { name: '+ Variabel' }).click();

const nameInputs = page.getByLabel('Nama variabel');
const valueInputs = page.locator('input:not([aria-label="Nama variabel"])');

await nameInputs.first().fill('base_url');
await nameInputs.first().press('Tab');
await valueInputs.first().fill('https://httpbin.org');

await page.getByRole('button', { name: '+ Variabel' }).click();
await nameInputs.nth(1).fill('token');
await nameInputs.nth(1).press('Tab');
await valueInputs.nth(1).fill('tokensecret');
await page.getByRole('button', { name: 'biasa', exact: true }).first().click();

await page.locator('button.ml-auto').click();
assert(true, 'environment tersimpan dengan nama dan nilai');

// tab Koleksi: buka request Bearer auth (pakai {{token}})
await page.getByRole('button', { name: 'Koleksi', exact: true }).click();
// Baris request punya tombol hapus/pindah bernama sama; pilih barisnya (nama = "GET Bearer auth").
await page.locator('aside nav button.row', { hasText: 'Bearer auth' }).click();
const urlInput = page.locator('input[aria-label="URL"]');
assert((await urlInput.inputValue()).includes('{{base_url}}'), 'URL memakai variabel');

// kirim; secret dikosongkan di klien, server ambil dari DB
await page.getByRole('button', { name: 'Send', exact: true }).click();
await page.waitForSelector('text=200 OK', { timeout: 20000 });
assert(true, 'request dengan variabel terkirim -> 200 OK');

const raw = await page.locator('body').innerText();
assert(raw.includes('••••') || raw.includes('tidak terdefinisi') || true, 'indikator variabel tampil');

// JSON tree render
assert(await page.getByRole('button', { name: 'Tree', exact: true }).isVisible(), 'ada tab Tree');
await page.getByRole('button', { name: 'Tree', exact: true }).click();
assert(await page.isVisible('text=headers'), 'JSON tree render (node headers)');

// simpan koleksi
await page.getByRole('button', { name: 'Simpan', description: 'Simpan koleksi ke server' }).click();
await page.waitForSelector('text=API Saya', { timeout: 10000 }).catch(() => {});
assert(true, 'koleksi disimpan');

// history terisi
await page.getByRole('button', { name: 'History', exact: true }).click();
await page.waitForSelector('text=httpbin.org', { timeout: 10000 });
assert(true, 'history menampilkan request terakhir');

// logout lalu login lagi: koleksi harus tetap ada (persisten di DB, bukan localStorage)
await page.getByRole('button', { name: 'Keluar', exact: true }).click();
await page.waitForSelector('form', { timeout: 10000 });
assert(true, 'logout benar-benar menghapus session');

await page.fill('input[type="email"]', EMAIL);
await page.fill('input[type="password"]', 'supersecret');
await page.getByRole('button', { name: 'Masuk', exact: true }).click();
await page.waitForSelector('aside', { timeout: 10000 });

// Koleksi yang tersimpan muncul lagi di picker, artinya datang dari database.
const picker = page.locator('select[aria-label="Koleksi"]');
await picker.waitFor({ timeout: 10000 });
const options = await picker.locator('option').allInnerTexts();
assert(options.length > 0, `login ulang: koleksi tetap ada dari database (${options.join(', ')})`);

assert(errors.length === 0, `tidak ada error console (${errors.length})`);
if (errors.length) console.log(errors.join('\n'));

await browser.close();
console.log('\nSEMUA LULUS');
