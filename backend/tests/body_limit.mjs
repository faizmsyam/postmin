// Batas ukuran body: 2 MB harus lolos (dulu 413), tepat di atas 10 MB harus 413 berformat JSON.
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
	body: JSON.stringify({ email: `big${tag}@t.dev`, password: 'supersecret' })
});
const ws = (await call('/api/workspaces')).json.workspaces[0].id;

/** Builds an import request of roughly `target` bytes without O(n^2) stringify churn. */
function payloadOf(target) {
	// One request carries a ~256 kB URL, so a handful covers multi-MB payloads.
	const filler = 'x'.repeat(256 * 1024);
	const requests = [];
	let approx = 0;
	while (approx < target) {
		requests.push({
			name: `Req ${requests.length}`,
			method: 'GET',
			url: `https://api.test/${filler}`
		});
		approx += filler.length;
	}
	return {
		name: `Big ${target}`,
		format: 'json',
		content: JSON.stringify({ schema_version: 1, name: 'Big', requests, folders: [] })
	};
}

// --- 1. ~3 MB: dulu 413 (batas axum 2 MB), sekarang harus 201
const body3 = payloadOf(3 * 1024 * 1024);
const bytes3 = new Blob([JSON.stringify(body3)]).size;
const r3 = await call(`/api/workspaces/${ws}/import`, {
	method: 'POST',
	body: JSON.stringify(body3)
});
assert(bytes3 > 2 * 1024 * 1024, `payload ${(bytes3 / 1048576).toFixed(1)} MB memang di atas batas lama 2 MB`);
assert(r3.status === 201, `3 MB diterima (${r3.status})`);
assert(r3.json.requests === 12, `semua ${r3.json.requests} request terimpor (tidak terpotong)`);

// --- 2. ~11 MB: harus 413 dengan JSON yang bisa dibaca UI
const body11 = payloadOf(11 * 1024 * 1024);
const r11 = await call(`/api/workspaces/${ws}/import`, {
	method: 'POST',
	body: JSON.stringify(body11)
});
assert(r11.status === 413, `11 MB ditolak 413 (${r11.status})`);
assert(r11.json?.error === 'payload_too_large', `body 413 berformat JSON (${r11.text.slice(0, 80)})`);
assert(r11.json?.message?.includes('10 MB'), `pesan menyebut batas 10 MB (${r11.json?.message})`);

// --- 3. batas bisa dinaikkan lewat env (dicek di server terpisah, lihat docs)
console.log('\nSEMUA LULUS');
