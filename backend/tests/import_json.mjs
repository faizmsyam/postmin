// Import JSON: auto-detect (postmin/postman/insomnia/openapi/har) + export json round-trip.
const BASE = process.env.BASE ?? 'http://127.0.0.1:8098';
let cookie = '';
const call = async (path, opts = {}) => {
	const res = await fetch(BASE + path, {
		...opts,
		headers: {
			'content-type': 'application/json',
			...(cookie ? { cookie } : {}),
			...(opts.headers ?? {})
		}
	});
	const sc = res.headers.get('set-cookie');
	if (sc) cookie = sc.split(';')[0];
	const text = await res.text();
	let json = null;
	try {
		json = text ? JSON.parse(text) : null;
	} catch {}
	return { status: res.status, text, json };
};
const assert = (c, m) => {
	if (!c) throw new Error('FAIL: ' + m);
	console.log('ok  ' + m);
};

const tag = Date.now();
await call('/api/auth/register', {
	method: 'POST',
	body: JSON.stringify({ email: `imp${tag}@t.dev`, password: 'supersecret' })
});
const ws = (await call('/api/workspaces')).json.workspaces[0].id;

const importJson = (name, content, format = 'json') =>
	call(`/api/workspaces/${ws}/import`, {
		method: 'POST',
		body: JSON.stringify({ format, name, content })
	});

// --- 1. postmin native
const native = {
	schema_version: 1,
	name: 'Native',
	requests: [
		{
			name: 'Create User',
			method: 'POST',
			url: '{{base_url}}/users',
			headers: { 'content-type': 'application/json' },
			body: { type: 'json', content: '{"name":"Budi"}' },
			tests: "pm.test('201', () => pm.expect(pm.response.status).toBe(201));"
		}
	],
	folders: []
};
const r1 = await importJson(`Native ${tag}`, JSON.stringify(native));
assert(r1.status === 201, 'JSON postmin diterima');
assert(r1.json.requests === 1, 'satu request terhitung');
const got = await call(`/api/collections/${r1.json.id}`);
const req0 = got.json.collection.requests[0];
assert(req0.name === 'Create User', 'nama request dipertahankan');
assert((req0.tests ?? '').includes('toBe(201)'), 'skrip tests ikut terbawa');
assert(req0.body.type === 'json', 'body JSON dipertahankan');

// --- 2. postman dideteksi tanpa memilih format
const postman = {
	info: { name: 'P', schema: 'https://schema.getpostman.com/json/collection/v2.1.0/collection.json' },
	item: [
		{
			name: 'Folder',
			item: [
				{ name: 'Get', request: { method: 'GET', url: { raw: 'https://api.test/get' }, header: [] } }
			]
		}
	]
};
const r2 = await importJson(`Postman ${tag}`, JSON.stringify(postman));
assert(r2.status === 201 && r2.json.requests === 1, 'Postman terdeteksi lewat format=json');

// --- 3. insomnia
const insomnia = {
	_type: 'export',
	__export_format: 4,
	name: 'Insomnia WS',
	resources: [
		{ _id: 'wrk', _type: 'workspace', name: 'Insomnia WS' },
		{ _id: 'fld', _type: 'request_group', name: 'Users', parentId: 'wrk' },
		{
			_id: 'rq1',
			_type: 'request',
			name: 'Create',
			method: 'POST',
			url: 'https://api.test/users',
			parent_id: 'fld',
			headers: [{ name: 'Accept', value: 'application/json' }],
			body: { mimeType: 'application/json', text: '{"n":1}' }
		},
		{ _id: 'rq2', _type: 'request', name: 'Health', method: 'GET', url: 'https://api.test/h', parent_id: 'wrk' }
	]
};
const r3 = await importJson(`Insomnia ${tag}`, JSON.stringify(insomnia));
assert(r3.status === 201 && r3.json.requests === 2, 'Insomnia: dua request');
const ins = await call(`/api/collections/${r3.json.id}`);
assert(ins.json.collection.folders.length === 1, 'Insomnia: folder terbentuk');
assert(ins.json.collection.folders[0].requests.length === 1, 'Insomnia: request di folder benar');
assert(ins.json.collection.requests.length === 1, 'Insomnia: request root tetap di root');
assert(
	ins.json.collection.folders[0].requests[0].headers.Accept === 'application/json',
	'Insomnia: header terbawa'
);

// --- 4. format insomnia eksplisit juga jalan
const r4 = await importJson(`Insomnia2 ${tag}`, JSON.stringify(insomnia), 'insomnia');
assert(r4.status === 201, 'format=insomnia eksplisit diterima');

// --- 5. HAR dan OpenAPI lewat deteksi otomatis
const har = {
	log: {
		creator: { name: 'Chrome' },
		entries: [{ request: { method: 'GET', url: 'https://api.test/har', headers: [] } }]
	}
};
assert((await importJson(`HAR ${tag}`, JSON.stringify(har))).status === 201, 'HAR terdeteksi');

const openapi = {
	openapi: '3.0.3',
	info: { title: 'O', version: '1' },
	paths: { '/x': { get: { operationId: 'getX', responses: { '200': { description: 'ok' } } } } }
};
assert((await importJson(`OAS ${tag}`, JSON.stringify(openapi))).status === 201, 'OpenAPI terdeteksi');

// --- 6. JSON asing ditolak dengan pesan jelas, bukan 500
const junk = await importJson(`Junk ${tag}`, JSON.stringify({ hello: 1 }));
assert(junk.status === 400, 'JSON tak dikenal -> 400');
assert(junk.json.message.includes('format tidak dikenal'), 'pesan menyebut format yang didukung');

// --- 7. export json lalu import lagi: round-trip
const exp = await fetch(`${BASE}/api/collections/${r1.json.id}/export?format=json`, {
	headers: { cookie }
});
const expText = await exp.text();
assert(exp.status === 200, 'export format=json 200');
assert(exp.headers.get('content-type')?.includes('json'), 'export json punya content-type JSON');
const back = await importJson(`Roundtrip ${tag}`, expText);
assert(back.status === 201 && back.json.requests === 1, 'export json bisa diimpor kembali');

// --- 8. secret tidak ikut di export json
const withSecret = {
	schema_version: 1,
	name: 'Secret',
	vars: { token: { value: 'TOPSECRET-XYZ', secret: true } },
	requests: [{ name: 'r', method: 'GET', url: 'https://x.test' }],
	folders: []
};
const rs = await importJson(`Secret ${tag}`, JSON.stringify(withSecret));
const exp2 = await (await fetch(`${BASE}/api/collections/${rs.json.id}/export?format=json`, {
	headers: { cookie }
})).text();
assert(!exp2.includes('TOPSECRET-XYZ'), 'export JSON tidak memuat nilai secret');
assert(exp2.includes('{{secret}}'), 'secret diganti placeholder');

console.log('\nSEMUA LULUS');
