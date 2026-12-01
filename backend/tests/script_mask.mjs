// /proxy/send must not echo a script-set SECRET value back in x-postmin-script.
//
// Header values are ISO-8859-1 on the wire, so the server reports secret names in `masked`
// rather than a non-ASCII mask. This test asserts on that contract, not on a glyph.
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
	return res;
};
const fail = (m) => {
	console.error('FAIL: ' + m);
	process.exit(1);
};

const tag = Date.now();
await call('/api/auth/register', {
	method: 'POST',
	body: JSON.stringify({ email: `mask${tag}@t.dev`, password: 'supersecret' })
});
const ws = (await (await call('/api/workspaces')).json()).workspaces[0].id;

// `token` is declared secret in the environment
await call(`/api/workspaces/${ws}/environments`, {
	method: 'POST',
	body: JSON.stringify({
		name: 'Local',
		vars: {
			token: { value: 'ORIGINAL-SECRET', secret: true },
			base_url: { value: 'http://127.0.0.1:8099' }
		}
	})
});

// The pre-request overwrites the secret with a NEW value and also sets a plain variable.
const res = await call('/api/proxy/send', {
	method: 'POST',
	body: JSON.stringify({
		method: 'GET',
		url: '{{base_url}}/echo',
		// The request must actually reference the variable, or there is nothing to send.
		headers: [['x-secret', '{{token}}']],
		vars: {
			token: { value: '', secret: true },
			base_url: { value: 'http://127.0.0.1:8099' }
		},
		pre_request:
			"pm.environment.set('token', 'LEAKME-XYZ'); pm.environment.set('plain', 'visible');",
		workspace_id: ws
	})
});
const header = res.headers.get('x-postmin-script');
const body = await res.text();
if (!header) fail('header x-postmin-script hilang');

const parsed = JSON.parse(header);
if (header.includes('LEAKME')) fail('nilai secret bocor di header: ' + header);
if (!Array.isArray(parsed.masked) || !parsed.masked.includes('token'))
	fail('token harus dilaporkan di `masked`, dapat: ' + JSON.stringify(parsed));
if ('token' in parsed.set) fail('nilai secret tidak boleh ada di `set`: ' + JSON.stringify(parsed.set));
if (parsed.set.plain !== 'visible') fail('variabel non-secret harus tampil apa adanya');
if (!body.includes('LEAKME')) fail('secret hasil script harus tetap TERKIRIM ke target (header x-secret)');
if (!/leakme-xyz/i.test(body)) fail('secret harus muncul di target, dapat: ' + body.slice(0, 200));

// The whole header must be ASCII: any non-ASCII byte is a client-encoding bug waiting.
if ([...header].some((c) => c.codePointAt(0) > 127)) fail('header memuat byte non-ASCII');

console.log('ok  secret tidak ada di header klien, hanya namanya di `masked`');
console.log('ok  variabel non-secret tetap terbaca klien');
console.log('ok  secret hasil script tetap sampai ke target');
console.log('ok  header seluruhnya ASCII');
console.log('payload =', JSON.stringify(parsed));
