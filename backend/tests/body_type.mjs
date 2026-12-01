// Body JSON dari UI harus sampai ke target dengan Content-Type: application/json.
// Dulu body selalu dikirim sebagai `raw`, jadi target JSON menerima body tanpa Content-Type.
// Butuh API dengan POSTMIN_ALLOW_PRIVATE=1 (target lokal).
import { createServer } from 'node:http';

const BASE = process.env.BASE ?? 'http://127.0.0.1:8096';
// Saat BASE menunjuk container (8085), `127.0.0.1` di dalamnya adalah container itu sendiri:
// pakai ECHO_HOST=host.docker.internal agar echo server di mesin ini terjangkau.
const ECHO_HOST = process.env.ECHO_HOST ?? '127.0.0.1';
const assert = (c, m) => {
	if (!c) throw new Error('FAIL: ' + m);
	console.log('ok  ' + m);
};

// Echo server: mengembalikan header yang diterima sebagai JSON.
const echo = createServer((req, res) => {
	let body = '';
	req.on('data', (c) => (body += c));
	req.on('end', () => {
		res.setHeader('content-type', 'application/json');
		res.end(JSON.stringify({ headers: req.headers, body }));
	});
});
await new Promise((r) => echo.listen(0, '127.0.0.1', r));
const target = `http://${ECHO_HOST}:${echo.address().port}/`;

const send = async (payload) => {
	const res = await fetch(BASE + '/api/proxy/send', {
		method: 'POST',
		headers: { 'content-type': 'application/json' },
		body: JSON.stringify({ url: target, timeout_ms: 10000, ...payload })
	});
	const text = await res.text();
	assert(res.status === 200, `proxy 200 untuk ${payload.body_type ?? 'tanpa tipe'} (${res.status}: ${text.slice(0, 120)})`);
	return JSON.parse(text);
};

try {
	const json = await send({ method: 'POST', body: '{"a":1}', body_type: 'json', headers: [] });
	assert(
		json.headers['content-type'] === 'application/json',
		`body_type=json -> Content-Type application/json (dapat ${json.headers['content-type']})`
	);
	assert(json.body === '{"a":1}', 'body JSON tidak diubah');

	const explicit = await send({
		method: 'POST',
		body: '{"a":1}',
		body_type: 'json',
		headers: [['content-type', 'text/plain']]
	});
	assert(
		explicit.headers['content-type'] === 'text/plain',
		'header manual menang atas yang di-derive'
	);

	const raw = await send({ method: 'POST', body: 'hello', body_type: 'raw', headers: [] });
	assert(
		raw.headers['content-type'] === undefined,
		'body_type=raw tidak menambah Content-Type'
	);

	// Form fields dikirim mentah + vars: resolver harus mengisi {{token}} lalu encode.
	const formVars = await send({
		method: 'POST',
		body_type: 'form_urlencoded',
		body_fields: { q: '{{token}}', 'a b': 'x&y', empty: '' },
		vars: { token: { value: 'tok en/+', secret: false } },
		headers: []
	});
	assert(
		formVars.headers['content-type'] === 'application/x-www-form-urlencoded',
		`form + vars -> x-www-form-urlencoded (dapat ${formVars.headers['content-type']})`
	);
	const got = Object.fromEntries(new URLSearchParams(formVars.body));
	assert(
		got.q === 'tok en/+' && got['a b'] === 'x&y' && got.empty === '',
		`{{var}} resolusi lalu field di-encode (dapat ${formVars.body})`
	);

	const form = await send({
		method: 'POST',
		body: 'a=1&b=2',
		body_type: 'form_urlencoded',
		headers: []
	});
	assert(
		form.headers['content-type'] === 'application/x-www-form-urlencoded',
		`body_type=form_urlencoded -> x-www-form-urlencoded (dapat ${form.headers['content-type']})`
	);

	const noBody = await send({ method: 'POST', body_type: 'json', headers: [] });
	assert(
		noBody.headers['content-type'] === undefined,
		'tanpa body tidak menambah Content-Type'
	);

	console.log('\nSEMUA LULUS');
} finally {
	echo.close();
}
