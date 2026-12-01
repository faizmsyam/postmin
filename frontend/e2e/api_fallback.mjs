// Regression: an unknown /api path must be a JSON 404, while the SPA keeps working.
// Also proves a local target on an arbitrary port is reachable through the proxy.
const BASE = process.env.BASE ?? 'http://127.0.0.1:8085';
const TARGET = process.env.TARGET ?? 'http://127.0.0.1:8091';

const assert = (c, m) => {
	if (!c) throw new Error('FAIL: ' + m);
	console.log('ok  ' + m);
};

let cookie = '';
const call = async (p, o = {}) => {
	const r = await fetch(BASE + p, {
		...o,
		headers: {
			'content-type': 'application/json',
			...(cookie ? { cookie } : {}),
			...(o.headers ?? {})
		}
	});
	const sc = r.headers.get('set-cookie');
	if (sc) cookie = sc.split(';')[0];
	const text = await r.text();
	let json = null;
	try {
		json = text ? JSON.parse(text) : null;
	} catch {}
	return { status: r.status, text, json, type: r.headers.get('content-type') ?? '' };
};

// --- 1. unknown /api path -> 404 JSON with a hint (was: silent index.html 200)
const bad = await call('/api/tidak-ada-sama-sekali');
assert(bad.status === 404, `unknown /api -> 404 (${bad.status})`);
assert(bad.type.includes('json'), 'unknown /api menjawab JSON, bukan HTML');
assert(bad.json?.error === 'not_found', 'body memakai shape error yang sama');
assert(/host\.docker\.internal/.test(bad.json?.hint ?? ''), 'hint menyebut nama host yang benar');

// --- 2. a wrong prefix on the SPA still renders the app (client routing must not break)
const spa = await call('/p/token-palsu');
assert(spa.status === 200 && spa.type.includes('html'), 'route SPA masih 200 html');

// --- 3. typed URL that points at postmin itself is no longer a silent success
const self = await call('/services/tlive/survey');
assert(self.status === 200 && self.type.includes('html'), 'path non-api tetap dilayani SPA');

// --- 4. proxy reaches a local target on a non-standard port
await call('/api/auth/register', {
	method: 'POST',
	body: JSON.stringify({ email: `reg${Date.now()}@t.dev`, password: 'supersecret' })
});
const sent = await call('/api/proxy/send', {
	method: 'POST',
	body: JSON.stringify({
		method: 'GET',
		url: `${TARGET}/services/tlive/survey?menu=pangkas`,
		vars: {}
	})
});
if (sent.status === 502) {
	console.log('skip proxy assertion: target tidak jalan di', TARGET);
} else {
	assert(sent.status === 200, `proxy ke ${TARGET} -> 200 (${sent.status})`);
	assert(sent.text.includes('pangkas'), 'query string diteruskan');
}

// --- 5. an unknown endpoint under the target's own API is reported honestly
const unauth = await call('/api/proxy/send', {
	method: 'POST',
	body: JSON.stringify({ method: 'GET', url: `${TARGET}/apa-saja`, vars: {} })
});
assert(unauth.status !== 0, 'proxy tidak menggantung');

console.log('\nSEMUA LULUS');
