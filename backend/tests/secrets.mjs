// Verifikasi kebocoran secret: key tidak boleh muncul di respons HTTP mana pun,
// tapi harus tetap terpakai saat proxy mengirim request.
const BASE = process.env.BASE ?? 'http://localhost:8090';
const SECRET = 'rahasia123';
let jar = '';

const call = async (path, opts = {}) => {
	const res = await fetch(BASE + path, {
		...opts,
		headers: { 'content-type': 'application/json', cookie: jar, ...(opts.headers ?? {}) }
	});
	const setCookie = res.headers.get('set-cookie');
	if (setCookie) jar = setCookie.split(';')[0];
	const text = await res.text();
	return { status: res.status, text };
};

const assert = (c, m) => {
	if (!c) throw new Error('FAIL: ' + m);
	console.log('ok  ' + m);
};

await call('/api/auth/register', {
	method: 'POST',
	body: JSON.stringify({
		email: `leak${Date.now()}@test.dev`,
		password: 'supersecret'
	})
});
const ws = JSON.parse((await call('/api/workspaces')).text).workspaces[0].id;

const saved = await call(`/api/workspaces/${ws}/environments`, {
	method: 'POST',
	body: JSON.stringify({
		name: 'Local',
		vars: {
			base_url: { value: 'https://httpbin.org' },
			token: { value: SECRET, secret: true }
		}
	})
});
assert(saved.status === 200, 'environment tersimpan');

const listed = await call(`/api/workspaces/${ws}/environments`);
assert(!listed.text.includes(SECRET), 'GET /environments tidak membocorkan nilai secret');
assert(listed.text.includes('"token"'), 'nama variabel secret tetap terlihat (untuk UI)');

const rendered = await call('/api/render', {
	method: 'POST',
	body: JSON.stringify({
		request: { name: 't', method: 'GET', url: 'https://httpbin.org/get?t={{token}}', headers: {} },
		vars: { token: { value: SECRET, secret: true } }
	})
});
assert(rendered.text.includes('••••'), '/render me-mask nilai secret');
assert(!rendered.text.includes(SECRET), '/render tidak mengembalikan nilai secret');

// Reveal tidak ada lagi; mengirim flag itu tidak boleh membuka nilai.
const revealed = await call('/api/render', {
	method: 'POST',
	body: JSON.stringify({
		request: { name: 't', method: 'GET', url: 'https://httpbin.org/get?t={{token}}', headers: {} },
		vars: { token: { value: SECRET, secret: true } },
		reveal: true
	})
});
assert(!revealed.text.includes(SECRET), '/render mengabaikan permintaan reveal');

// Secret kosong dari browser harus diganti server dari DB, lalu benar-benar terpakai.
const sent = await call('/api/proxy/send', {
	method: 'POST',
	body: JSON.stringify({
		method: 'GET',
		url: 'https://httpbin.org/headers',
		headers: [['x-token', '{{token}}']],
		vars: { token: { value: '', secret: true } },
		workspace_id: ws,
		request_name: 'cek secret'
	})
});
assert(sent.status === 200, 'proxy mengirim request');
assert(sent.text.includes(SECRET), 'secret dari DB benar-benar terkirim ke target');
assert(!sent.text.includes('"value":""'), 'placeholder kosong tidak ikut terkirim');

// History harus menyimpan URL ter-mask, bukan nilai secret.
const hist = await call(`/api/workspaces/${ws}/history`);
assert(!hist.text.includes(SECRET), 'history tidak menyimpan nilai secret');

console.log('\nSEMUA LULUS');
