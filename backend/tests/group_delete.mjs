// OpenAPI grouping, delete request/collection, dan guard localhost/port.
const BASE = process.env.BASE ?? 'http://127.0.0.1:8110';
const ECHO = process.env.ECHO ?? 'http://127.0.0.1:8099';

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
	body: JSON.stringify({ email: `del${tag}@t.dev`, password: 'supersecret' })
});
const ws = (await call('/api/workspaces')).json.workspaces[0].id;

// ---------- 1. OpenAPI paths dikelompokkan jadi folder
const spec = {
	openapi: '3.0.3',
	info: { title: 'Grouped', version: '1' },
	servers: [{ url: 'https://api.test' }],
	paths: {
		'/users': {
			get: { summary: 'List users', tags: ['Users'] },
			post: { summary: 'Create user', tags: ['Users'] }
		},
		'/users/{id}': { delete: { operationId: 'deleteUser', tags: ['Users'] } },
		'/orders': { get: { summary: 'List orders' } },
		'/orders/{id}/items': { get: { summary: 'Order items' } },
		'/health': { get: { summary: 'Health' } }
	}
};
const imp = await call(`/api/workspaces/${ws}/import`, {
	method: 'POST',
	body: JSON.stringify({ format: 'json', name: `OAS ${tag}`, content: JSON.stringify(spec) })
});
assert(imp.status === 201, 'OpenAPI diterima');
assert(imp.json.requests === 6, `enam operasi terimpor (${imp.json.requests})`);

const got = await call(`/api/collections/${imp.json.id}`);
const c = got.json.collection;
const folderNames = c.folders.map((f) => f.name).sort();
assert(
	JSON.stringify(folderNames) === JSON.stringify(['Users', 'orders']),
	`paths dikelompokkan, folder satu-request dikembalikan ke root (${folderNames.join(', ')})`
);
assert(c.folders.find((f) => f.name === 'Users').requests.length === 3, 'tag Users memuat 3 request');
assert(
	c.folders.find((f) => f.name === 'orders').requests.length === 2,
	'path /orders dan /orders/{id}/items satu grup'
);
assert(c.requests.length === 1 && c.requests[0].url.endsWith('/health'), 'satu path tanpa grup jadi root');
const names = c.folders.flatMap((f) => f.requests.map((r) => r.name));
assert(
	names.some((n) => n.startsWith('GET') && n.includes('List')),
	'nama request menyertakan method'
);

// ---------- 2. hapus satu request (child di dalam folder)
const delReq = await call(`/api/collections/${imp.json.id}/requests/delete`, {
	method: 'POST',
	body: JSON.stringify({ path: ['Users'], name: 'DELETE deleteUser' })
});
assert(delReq.status === 200, `hapus request 200 (${delReq.status})`);
const after = await call(`/api/collections/${imp.json.id}`);
const users = after.json.collection.folders.find((f) => f.name === 'Users');
assert(users.requests.length === 2, 'request benar-benar hilang dari folder');
assert(after.json.version === delReq.json.version, 'versi baru dikembalikan');

// hapus yang tidak ada -> 404, bukan sukses palsu
const missing = await call(`/api/collections/${imp.json.id}/requests/delete`, {
	method: 'POST',
	body: JSON.stringify({ path: ['Users'], name: 'DELETE nope' })
});
assert(missing.status === 404, 'hapus request yang tidak ada -> 404');

// hapus request root
const rootDel = await call(`/api/collections/${imp.json.id}/requests/delete`, {
	method: 'POST',
	body: JSON.stringify({ path: [], name: 'GET Health' })
});
assert(rootDel.status === 200, 'hapus request root 200');
const after2 = await call(`/api/collections/${imp.json.id}`);
// `requests` is skipped in JSON when empty (stable YAML/JSON for Git diffs), so a missing
// field means an empty list, not a bug.
assert((after2.json.collection.requests?.length ?? 0) === 0, 'root kosong setelah dihapus');

// ---------- 3. hapus collection
const doomed = await call(`/api/workspaces/${ws}/collections`, {
	method: 'POST',
	body: JSON.stringify({
		name: `Doomed ${tag}`,
		collection: { schema_version: 1, name: 'Doomed', vars: {}, folders: [], requests: [] }
	})
});
assert(doomed.status === 201, 'koleksi untuk dihapus dibuat');
const delCol = await call(`/api/collections/${doomed.json.id}`, { method: 'DELETE' });
assert(delCol.status === 200, 'DELETE koleksi 200');
const gone = await call(`/api/collections/${doomed.json.id}`);
assert(gone.status === 404, 'koleksi hilang setelah dihapus');

// ---------- 4. localhost + port non-standar diizinkan (default allow_loopback)
const env = await call(`/api/workspaces/${ws}/environments`, {
	method: 'POST',
	body: JSON.stringify({
		name: 'Local',
		vars: { base_url: { value: ECHO }, token: { value: 'T', secret: true } }
	})
});
assert(env.status === 200, 'environment tersimpan');

const loop = await call('/api/proxy/send', {
	method: 'POST',
	body: JSON.stringify({
		method: 'GET',
		url: '{{base_url}}/echo',
		vars: { base_url: { value: ECHO } }
	})
});
// 403 = guard menolak (bug lama). 200 = target terjangkau. 502 = guard MELOLOSKAN tapi tidak
// ada yang listen di alamat itu (kasus wajar saat dijalankan di dalam container, karena
// 127.0.0.1 di sana adalah container itu sendiri, bukan mesin host).
assert(
	loop.status !== 403,
	`localhost:8099 tidak diblokir guard (${loop.status}; 502 = lolos tapi target kosong)`
);
if (loop.status === 200) {
	assert(loop.text.includes('headers'), 'respons nyata dari target lokal');
}

// port 8113 (bukan 80/443/8080/8443) harus lolos guard
const oddPort = await call('/api/proxy/send', {
	method: 'POST',
	body: JSON.stringify({
		method: 'GET',
		url: 'http://127.0.0.1:8113/echo',
		vars: {}
	})
});
assert(
	oddPort.status !== 403 || !oddPort.text.includes('blocked_target'),
	`port 8113 tidak diblokir guard (${oddPort.status})`
);

// 403 = mode strict (guard menolak). 502 = POSTMIN_ALLOW_PRIVATE=true: guard meloloskan,
// alamatnya cuma tidak terjangkau. Yang tidak boleh: 200 dari 192.168.1.1 yang tak ada.
const lan = await call('/api/proxy/send', {
	method: 'POST',
	body: JSON.stringify({ method: 'GET', url: 'http://192.168.1.1/', vars: {} })
});
assert(
	lan.status === 403 || lan.status === 502,
	`LAN privat ditolak (strict) atau diteruskan tanpa target (${lan.status})`
);

console.log('\nSEMUA LULUS');
