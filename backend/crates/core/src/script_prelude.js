// Postman-ish script API, evaluated inside QuickJS before the user's script runs.
// Everything privileged goes through a `__` function installed by Rust; the rest is
// plain JS so assertions stay cheap and readable.

var __repr = function (v) {
	if (typeof v === 'string') return JSON.stringify(v);
	try {
		return JSON.stringify(v);
	} catch (e) {
		return String(v);
	}
};

// Stable key order so {a:1,b:2} equals {b:2,a:1}: JSON.stringify alone compares insertion order.
var __norm = function (v) {
	if (Array.isArray(v)) return v.map(__norm);
	if (v && typeof v === 'object') {
		var out = {};
		Object.keys(v)
			.sort()
			.forEach(function (k) {
				out[k] = __norm(v[k]);
			});
		return out;
	}
	return v;
};

var __eq = function (a, b) {
	return JSON.stringify(__norm(a)) === JSON.stringify(__norm(b));
};

var __fmt = function (args) {
	var parts = [];
	for (var i = 0; i < args.length; i++) {
		var a = args[i];
		parts.push(typeof a === 'string' ? a : __repr(a));
	}
	return parts.join(' ');
};

var __expect = function (actual, negate) {
	var check = function (pass, what) {
		if (negate) pass = !pass;
		if (!pass) throw new Error(what + (negate ? ' (negated)' : ''));
	};
	var not = ' bukan';
	return {
		toBe: function (exp) {
			check(Object.is(actual, exp), 'diharapkan ' + __repr(actual) + ' = ' + __repr(exp));
		},
		toEqual: function (exp) {
			check(__eq(actual, exp), 'diharapkan ' + __repr(actual) + ' setara ' + __repr(exp));
		},
		toContain: function (exp) {
			var hit =
				typeof actual === 'string' ? actual.indexOf(exp) !== -1 : Array.isArray(actual) && actual.indexOf(exp) !== -1;
			check(hit, 'diharapkan ' + __repr(actual) + ' memuat ' + __repr(exp));
		},
		toMatch: function (re) {
			check(typeof actual === 'string' && re.test(actual), 'diharapkan ' + __repr(actual) + ' cocok ' + re);
		},
		toBeTruthy: function () {
			check(!!actual, 'diharapkan ' + __repr(actual) + ' truthy');
		},
		toBeFalsy: function () {
			check(!actual, 'diharapkan ' + __repr(actual) + ' falsy');
		},
		toBeNull: function () {
			check(actual === null, 'diharapkan ' + __repr(actual) + ' null');
		},
		toBeLessThan: function (n) {
			check(actual < n, 'diharapkan ' + __repr(actual) + ' < ' + __repr(n));
		},
		toBeGreaterThan: function (n) {
			check(actual > n, 'diharapkan ' + __repr(actual) + ' > ' + __repr(n));
		},
		toHaveLength: function (n) {
			check(!!actual && actual.length === n, 'diharapkan panjang ' + __repr(n) + not + ' ' + __repr(actual.length));
		},
		get not() {
			return __expect(actual, !negate);
		}
	};
};

var pm = {
	environment: {
		get: function (k) {
			return __envGet(String(k));
		},
		set: function (k, v) {
			__envSet(String(k), v === undefined || v === null ? '' : String(v));
		},
		unset: function (k) {
			__envUnset(String(k));
		},
		has: function (k) {
			return __envGet(String(k)) !== undefined;
		}
	},
	test: function (name, fn) {
		try {
			fn();
			__test(String(name), true, '');
		} catch (e) {
			__test(String(name), false, String((e && e.message) || e));
		}
	},
	expect: function (v) {
		return __expect(v, false);
	}
};
pm.variables = pm.environment;
pm.collectionVariables = pm.environment;
pm.globals = pm.environment;

var console = {
	log: function () {
		__log('log', __fmt(arguments));
	},
	info: function () {
		__log('info', __fmt(arguments));
	},
	warn: function () {
		__log('warn', __fmt(arguments));
	},
	error: function () {
		__log('error', __fmt(arguments));
	}
};

var req = { method: __ctx.method, url: __ctx.url };

var res = {
	status: __ctx.status,
	headers: __ctx.headers,
	body: __ctx.body,
	responseTime: __ctx.ms,
	text: function () {
		return __ctx.body;
	},
	json: function () {
		if (!__ctx.has_response) throw new Error('belum ada response (script pre-request)');
		return JSON.parse(__ctx.body);
	}
};
pm.response = res;
