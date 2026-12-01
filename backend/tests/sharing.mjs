// Uji Fase 4 lewat HTTP nyata: undangan, role, link publik, export/import, secret terenkripsi.
const BASE = process.env.BASE ?? 'http://localhost:8091';

const jar = {};
const call = async (who, path, opts = {}) => {
	const res = await fetch(BASE + path, {
		...opts,
		headers: {
			'content-type': 'application/json',
			...(jar[who] ? { cookie: jar[who] } : {}),
			...(opts.headers ?? {})
		}
	});
	const sc = res.headers.get('set-cookie');
	if (sc) jar[who] = sc.split(';')[0];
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
const owner = `own${tag}@t.dev`;
const guest = `gst${tag}@t.dev`;

// --- dua akun
await call('owner', '/api/auth/register', {
	method: 'POST',
	body: JSON.stringify({ email: owner, password: 'supersecret' })
});
await call('guest', '/api/auth/register', {
	method: 'POST',
	body: JSON.stringify({ email: guest, password: 'supersecret' })
});
const ws = (await call('owner', '/api/workspaces')).json.workspaces[0].id;

// --- koleksi dengan secret
const col = {
	schema_version: 1,
	name: 'Shared API',
	requests: [
		{
			name: 'Get profile',
			method: 'GET',
			url: '{{base_url}}/get',
			headers: {},
			auth: { type: 'bearer', token: '{{token}}' }
		}
	],
	folders: []
};
const created = await call('owner', `/api/workspaces/${ws}/collections`, {
	method: 'POST',
	body: JSON.stringify({ name: 'Shared API', collection: col })
});
assert(created.status === 201, 'koleksi dibuat');
const colId = created.json.id;

await call('owner', `/api/workspaces/${ws}/environments`, {
	method: 'POST',
	body: JSON.stringify({
		name: 'Local',
		vars: {
			base_url: { value: 'https://httpbin.org' },
			token: { value: 'TOPSECRET-XYZ', secret: true }
		}
	})
});

// --- undangan: owner mengundang guest sebagai viewer
const inv = await call('owner', `/api/workspaces/${ws}/invites`, {
	method: 'POST',
	body: JSON.stringify({ email: guest, role: 'viewer' })
});
assert(inv.status === 201 && inv.json.token, 'owner bisa mengundang anggota');
const inviteToken = inv.json.token;

// guest tidak bisa menerima undangan milik orang lain
const wrong = await call('owner', '/api/invites/accept', {
	method: 'POST',
	body: JSON.stringify({ token: inviteToken })
});
assert(wrong.status === 403, 'undangan hanya untuk email yang dituju');

const accepted = await call('guest', '/api/invites/accept', {
	method: 'POST',
	body: JSON.stringify({ token: inviteToken })
});
assert(accepted.status === 200 && accepted.json.role === 'viewer', 'guest menerima undangan sebagai viewer');

const reused = await call('guest', '/api/invites/accept', {
	method: 'POST',
	body: JSON.stringify({ token: inviteToken })
});
assert(reused.status === 404, 'token undangan sekali pakai');

// --- guest (viewer) bisa membaca, tidak bisa menulis
const read = await call('guest', `/api/collections/${colId}`);
assert(read.status === 200, 'viewer bisa membaca koleksi');

const write = await call('guest', `/api/collections/${colId}`, {
	method: 'PUT',
	body: JSON.stringify({ name: 'Shared API', version: 1, collection: col })
});
assert(write.status === 403, 'viewer tidak bisa menulis');

const members = await call('owner', `/api/workspaces/${ws}/members`);
assert(members.json.members.length === 2, 'daftar anggota berisi owner dan viewer');

// --- link publik tanpa password
const link = await call('owner', `/api/collections/${colId}/links`, {
	method: 'POST',
	body: JSON.stringify({ hours: 24 })
});
assert(link.status === 201 && link.json.token, 'link publik dibuat');
const pubToken = link.json.token;

// akses publik tanpa cookie sama sekali
const anon = await fetch(`${BASE}/api/public/${pubToken}`).then(async (r) => ({
	status: r.status,
	text: await r.text()
}));
assert(anon.status === 200, 'link publik bisa dibuka tanpa login');
assert(!anon.text.includes('TOPSECRET-XYZ'), 'link publik tidak membocorkan secret');
assert(anon.text.includes('{{secret}}'), 'nilai secret diganti placeholder di link publik');

// --- link berpassword
const locked = await call('owner', `/api/collections/${colId}/links`, {
	method: 'POST',
	body: JSON.stringify({ hours: 1, password: 'buka123' })
});
const lockedToken = locked.json.token;
const noPw = await fetch(`${BASE}/api/public/${lockedToken}`);
assert(noPw.status === 401, 'link berpassword menolak tanpa password');
const withPw = await fetch(`${BASE}/api/public/${lockedToken}?password=buka123`);
assert(withPw.status === 200, 'link berpassword terbuka dengan password benar');
const badPw = await fetch(`${BASE}/api/public/${lockedToken}?password=salah`);
assert(badPw.status === 401, 'password salah ditolak');

// --- export: tidak boleh ada secret, semua format jalan
for (const fmt of ['yaml', 'folder', 'postman', 'openapi', 'curl']) {
	const r = await call('owner', `/api/collections/${colId}/export?format=${fmt}`);
	assert(r.status === 200, `export ${fmt} -> 200`);
	assert(!r.text.includes('TOPSECRET-XYZ'), `export ${fmt} tidak mengandung secret`);
}
const pm = await call('owner', `/api/collections/${colId}/export?format=postman`);
assert(pm.json.info.schema.includes('v2.1.0'), 'export postman memakai schema v2.1');

// --- import balik dari postman
const imported = await call('owner', `/api/workspaces/${ws}/import`, {
	method: 'POST',
	body: JSON.stringify({
		format: 'postman',
		name: 'Imported PM',
		content: JSON.stringify(pm.json)
	})
});
assert(imported.status === 201 && imported.json.requests === 1, 'import postman berhasil');

// --- import cURL
const curl = await call('owner', `/api/workspaces/${ws}/import`, {
	method: 'POST',
	body: JSON.stringify({
		format: 'curl',
		name: 'Imported curl',
		content: "curl 'https://api.test/x' -H 'X-Test: 1' --data-raw '{\"a\":1}'"
	})
});
assert(curl.status === 201, 'import cURL berhasil');

// --- secret benar-benar terenkripsi: pakai token lewat proxy dan pastikan terkirim
const sent = await call('owner', '/api/proxy/send', {
	method: 'POST',
	body: JSON.stringify({
		method: 'GET',
		url: 'https://httpbin.org/headers',
		headers: [['x-token', '{{token}}']],
		vars: { token: { value: '', secret: true } },
		workspace_id: ws,
		request_name: 'cek enkripsi'
	})
});
assert(sent.status === 200, 'proxy mengirim dengan secret terenkripsi');
assert(sent.text.includes('TOPSECRET-XYZ'), 'secret hasil dekripsi benar-benar sampai ke target');
assert(!(await call('owner', `/api/workspaces/${ws}/environments`)).text.includes('TOPSECRET-XYZ'),
	'GET environments tidak membocorkan secret');

console.log('\nSEMUA LULUS');
