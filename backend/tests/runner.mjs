// Fase 5 backend E2E: script sandbox lewat /api/script/run, runner koleksi, version history.
const BASE = process.env.BASE ?? 'http://127.0.0.1:8097';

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
	body: JSON.stringify({ email: `f5${tag}@t.dev`, password: 'supersecret' })
});
const ws = (await call('/api/workspaces')).json.workspaces[0].id;

// Scripts are built from line arrays: a nested template literal inside this file's own
// template is a syntax tarpit, and plain strings make the payload readable.
const lines = (...l) => l.join('\n');

// --- 1. script lulus, menulis variabel, dan tidak bisa keluar sandbox
const ok = await call('/api/script/run', {
	method: 'POST',
	body: JSON.stringify({
		script: lines(
			"pm.test('status', () => pm.expect(pm.response.status).toBe(200));",
			"pm.test('json', () => pm.expect(pm.response.json().n).toEqual(3));",
			"pm.test('gagal sengaja', () => pm.expect(1).toBe(2));",
			"pm.environment.set('saved', 'from-script');",
			"console.log('halo');"
		),
		method: 'GET',
		url: 'https://x.test/a',
		status: 200,
		headers: { 'content-type': 'application/json' },
		body: '{"n":3}',
		ms: 12
	})
});
assert(ok.status === 200, 'POST /api/script/run 200');
assert(ok.json.tests.length === 3, 'tiga pm.test tercatat');
assert(ok.json.tests[0].passed && ok.json.tests[1].passed && !ok.json.tests[2].passed, 'pass/fail benar');
assert(ok.json.set.saved === 'from-script', 'variabel hasil script dikembalikan');
assert(ok.json.logs[0].message === 'halo', 'console.log tertangkap');
assert(ok.json.error === null, 'tidak ada error script');

// --- 2. sandbox: tidak ada fetch/require, loop tak berujung diputus
const escape = await call('/api/script/run', {
	method: 'POST',
	body: JSON.stringify({
		script: "fetch('https://evil.test').then(() => pm.environment.set('x','y'))"
	})
});
assert(escape.json.error && escape.json.error.includes('fetch'), 'fetch tidak ada di sandbox');

const loop = await call('/api/script/run', {
	method: 'POST',
	body: JSON.stringify({ script: 'while (true) {}' })
});
assert(loop.status === 200, 'loop tak berujung tidak menggantung server');
assert(!!loop.json.error, 'loop tak berujung diputus dengan error');

// --- 3. secret: nilai tidak pernah balik ke klien, hanya nama
await call(`/api/workspaces/${ws}/environments`, {
	method: 'POST',
	body: JSON.stringify({
		name: 'Local',
		vars: {
			token: { value: 'SECRET-F5', secret: true },
			base_url: { value: process.env.ECHO ?? 'http://127.0.0.1:8099' }
		}
	})
});
const withSecret = await call('/api/script/run', {
	method: 'POST',
	body: JSON.stringify({
		script: "pm.test('secret terbaca', () => pm.expect(pm.environment.get('token')).toBe('SECRET-F5')); pm.environment.set('token', 'SECRET-F5');",
		workspace_id: ws
	})
});
assert(withSecret.json.tests[0].passed, 'script boleh membaca secret dari server');
assert(withSecret.json.set.token === '••••', 'nilai secret tidak dikembalikan ke browser');
assert(!withSecret.text.includes('SECRET-F5'), 'respons tidak memuat secret sama sekali');

// --- 4. runner: dua request, script + test, data CSV
const col = await call(`/api/workspaces/${ws}/collections`, {
	method: 'POST',
	body: JSON.stringify({
		name: 'Runner API',
		collection: {
			schema_version: 1,
			name: 'Runner API',
			vars: {},
			folders: [],
			requests: [
				{
					name: 'echo',
					method: 'POST',
					url: '{{base_url}}/echo',
					headers: { 'content-type': 'application/json' },
					body: { type: 'json', content: '{"id":"{{id}}"}' },
					pre_request_script: "pm.environment.set('echo_token', 'T' + pm.environment.get('id'))",
					tests: "pm.test('ok', () => pm.expect(pm.response.status).toBe(200)); pm.test('id', () => pm.expect(pm.response.json().id).toBe(pm.environment.get('id')));"
				},
				{
					name: 'chained',
					method: 'POST',
					url: '{{base_url}}/echo',
					headers: { 'content-type': 'application/json', 'x-tok': '{{echo_token}}' },
					body: { type: 'json', content: '{"id":"{{id}}"}' },
					tests: "pm.test('chained header', () => pm.expect(pm.response.json().headers['x-tok']).toBe('T' + pm.environment.get('id')));"
				}
			]
		}
	})
});
assert(col.status === 201, 'koleksi runner tersimpan');
const cid = col.json.id;

const run = await call(`/api/collections/${cid}/run`, {
	method: 'POST',
	body: JSON.stringify({ data: 'id\n1\n2\n', data_format: 'csv', timeout_ms: 5000 })
});
assert(run.status === 202, 'run diterima (202)');
assert(run.json.rows === 2 && run.json.requests === 2, 'mengetahui 2 baris x 2 request');
const runId = run.json.run_id;

let done = null;
for (let i = 0; i < 50; i++) {
	const poll = await call(`/api/runs/${runId}`);
	if (poll.json?.status === 'done') {
		done = poll.json;
		break;
	}
	await new Promise((r) => setTimeout(r, 100));
}
assert(!!done, 'run selesai dalam 5 detik');
assert(done.ok === true, 'semua request lulus');
assert(done.report.total === 4, 'total 4 eksekusi (2 request x 2 baris)');
assert(
	done.report.rows[1].requests[1].tests[0].passed,
	'request chaining: token dari pre-request request sebelumnya terpakai'
);

const junit = await fetch(`${BASE}/api/runs/${runId}?format=junit`, { headers: { cookie } });
const xml = await junit.text();
assert(junit.status === 200 && xml.includes('<testsuites'), 'export JUnit XML tersedia');
assert(xml.includes('tests="4"') && xml.includes('failures="0"'), 'JUnit memuat hitungan benar');

// --- 5. run yang gagal harus melaporkan kegagalan, bukan 200 kosong
const bad = await call(`/api/workspaces/${ws}/collections`, {
	method: 'POST',
	body: JSON.stringify({
		name: `Gagal ${tag}`,
		collection: {
			schema_version: 1,
			name: 'Gagal',
			vars: {},
			folders: [],
			requests: [
				{
					name: 'salah',
					method: 'GET',
					url: '{{base_url}}/echo',
					tests: "pm.test('must fail', () => pm.expect(1).toBe(2));"
				}
			]
		}
	})
});
const badRun = await call(`/api/collections/${bad.json.id}/run`, {
	method: 'POST',
	body: JSON.stringify({ timeout_ms: 5000 })
});
let badDone = null;
for (let i = 0; i < 50; i++) {
	const poll = await call(`/api/runs/${badRun.json.run_id}`);
	if (poll.json?.status === 'done') {
		badDone = poll.json;
		break;
	}
	await new Promise((r) => setTimeout(r, 100));
}
assert(badDone.ok === false && badDone.failures.length === 1, 'tes gagal terlaporkan sebagai failure');

// --- 6. version history: update menulis versi, restore membuat versi baru
const v1 = await call(`/api/collections/${cid}`);
const upd = await call(`/api/collections/${cid}`, {
	method: 'PUT',
	body: JSON.stringify({
		name: 'Runner API',
		version: v1.json.version,
		collection: { ...v1.json.collection, requests: [] }
	})
});
assert(upd.status === 200, 'update koleksi (versi 2)');
const versions = await call(`/api/collections/${cid}/versions`);
assert(versions.status === 200 && versions.json.versions.length >= 1, 'daftar versi berisi snapshot');
const target = versions.json.versions[0].version;
const restore = await call(`/api/collections/${cid}/versions`, {
	method: 'POST',
	body: JSON.stringify({ version: target })
});
assert(restore.status === 200, 'restore versi berhasil');
const after = await call(`/api/collections/${cid}`);
assert(after.json.version === restore.json.version, 'versi baru dipakai klien');
assert(after.json.collection.requests.length === 2, 'isi koleksi kembali seperti snapshot');

console.log('\nSEMUA LULUS');
