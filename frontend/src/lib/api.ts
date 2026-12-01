import type {
	ApiKeyLocation,
	Auth,
	AuthType,
	Body,
	Collection,
	CollectionSummary,
	Environment,
	Folder,
	HistoryEntry,
	Method,
	MultipartField,
	ReqDef,
	Result,
	RunDone,
	ScriptRun,
	ScriptLog,
	Var,
	VersionEntry,
	Workspace
} from './types';

const uid = () => crypto.randomUUID().slice(0, 8);

export const noAuth = (): Auth => ({ type: 'none' });
export const noBody = (): Body => ({ type: 'none' });

export function newRequest(name = 'Request baru'): ReqDef {
	return {
		id: uid(),
		name,
		method: 'GET',
		url: 'https://httpbin.org/get',
		headers: [],
		// Default: ikut auth koleksi. Aplikasi baru yang tanpa auth koleksi tidak terpengaruh.
		auth: { type: 'inherit' },
		body: noBody(),
		disabled_headers: []
	};
}

/** Koleksi contoh: dipakai sampai user menyimpan koleksi pertamanya. */
export function demoCollection(): Collection {
	const req = (name: string, method: Method, url: string, extra: Partial<ReqDef> = {}): ReqDef => ({
		...newRequest(name),
		method,
		url,
		...extra
	});

	const folder: Folder = {
		id: uid(),
		name: 'httpbin',
		headers: [],
		auth: { type: 'inherit' },
		headers_enabled: true,
		auth_enabled: true,
		folders: [],
		requests: [
			req('GET query', 'GET', '{{base_url}}/get?hello=world'),
			req('POST json', 'POST', '{{base_url}}/post', {
				headers: [['content-type', 'application/json']],
				body: { type: 'json', content: '{\n  "name": "Budi",\n  "scores": [1, 2, 3]\n}' }
			}),
			req('Bearer auth', 'GET', '{{base_url}}/headers', {
				auth: { type: 'bearer', token: '{{token}}' }
			}),
			req('Status 404', 'GET', '{{base_url}}/status/404'),
			req('Besar (200 KB)', 'GET', '{{base_url}}/bytes/204800')
		]
	};

	return {
		schema_version: 1,
		name: 'Demo',
		headers: [],
		auth: noAuth(),
		headers_enabled: true,
		auth_enabled: true,
		requests: [req('Health API', 'GET', '/api/health')],
		folders: [folder]
	};
}

export const demoEnvironment = (): Environment => ({
	name: 'Local',
	vars: {
		base_url: { value: 'https://httpbin.org' },
		token: { value: 'demo-token', secret: true }
	}
});

// ---------- HTTP helper ----------

export class ApiError extends Error {
	constructor(
		public status: number,
		public code: string,
		message: string
	) {
		super(message);
	}
}

async function jfetch<T>(url: string, init?: RequestInit): Promise<T> {
	const res = await fetch(url, {
		credentials: 'same-origin',
		...init,
		headers: { 'content-type': 'application/json', ...(init?.headers ?? {}) }
	});
	if (res.status === 204) return undefined as T;
	const text = await res.text();
	let data: unknown = null;
	try {
		data = text ? JSON.parse(text) : null;
	} catch {
		data = null;
	}
	if (!res.ok) {
		const e = data as { error?: string; message?: string } | null;
		throw new ApiError(res.status, e?.error ?? 'http_error', e?.message ?? res.statusText);
	}
	return data as T;
}

// ---------- auth ----------

export interface Me {
	user: { id: number; email: string };
}

export const authApi = {
	me: () => jfetch<Me>('/api/auth/me'),
	login: (email: string, password: string) =>
		jfetch<Me>('/api/auth/login', { method: 'POST', body: JSON.stringify({ email, password }) }),
	register: (email: string, password: string) =>
		jfetch<Me>('/api/auth/register', { method: 'POST', body: JSON.stringify({ email, password }) }),
	logout: () => jfetch<void>('/api/auth/logout', { method: 'POST' })
};

// ---------- data ----------

export const dataApi = {
	workspaces: () => jfetch<{ workspaces: Workspace[] }>('/api/workspaces'),
	createWorkspace: (name: string) =>
		jfetch<{ id: number; name: string }>('/api/workspaces', {
			method: 'POST',
			body: JSON.stringify({ name })
		}),
	collections: (ws: number) =>
		jfetch<{ collections: CollectionSummary[] }>(`/api/workspaces/${ws}/collections`),
	collection: (id: number) =>
		jfetch<{ id: number; version: number; collection: unknown }>(`/api/collections/${id}`).then(
			(r) => ({ ...r, collection: fromCoreCollection(r.collection) })
		),
	createCollection: (ws: number, name: string, collection: Collection) =>
		jfetch<{ id: number; version: number }>(`/api/workspaces/${ws}/collections`, {
			method: 'POST',
			body: JSON.stringify({ name, collection: toCoreCollection(collection) })
		}),
	updateCollection: (id: number, name: string, collection: Collection, version: number) =>
		jfetch<{ id: number; version: number }>(`/api/collections/${id}`, {
			method: 'PUT',
			body: JSON.stringify({ name, collection: toCoreCollection(collection), version })
		}),
	environments: (ws: number) =>
		jfetch<{ environments: Environment[] }>(`/api/workspaces/${ws}/environments`),
	saveEnvironment: (ws: number, env: Environment) =>
		jfetch<{ ok: boolean }>(`/api/workspaces/${ws}/environments`, {
			method: 'POST',
			body: JSON.stringify({ name: env.name, vars: env.vars })
		}),
	history: (ws: number) => jfetch<{ history: HistoryEntry[] }>(`/api/workspaces/${ws}/history`),
	deleteCollection: (id: number) =>
		jfetch<{ ok: boolean; id: number }>(`/api/collections/${id}`, { method: 'DELETE' }),
	/** Removes one request from the stored document (the tree edits locally too). */
	deleteRequest: (collectionId: number, path: string[], name: string) =>
		jfetch<{ id: number; version: number; removed: string }>(
			`/api/collections/${collectionId}/requests/delete`,
			{ method: 'POST', body: JSON.stringify({ path, name }) }
		)
};

// ---------- scripting & runner (Fase 5) ----------

export const scriptApi = {
	/** Run a post-response script against a response the browser already holds. */
	run: (p: {
		script: string;
		method: string;
		url: string;
		status: number;
		headers: Record<string, string>;
		body: string;
		ms: number;
		vars: Record<string, Var>;
		workspace_id?: number;
	}) => jfetch<ScriptRun>('/api/script/run', { method: 'POST', body: JSON.stringify(p) })
};

export const runnerApi = {
	start: (
		collectionId: number,
		opts: { data?: string; data_format?: string; environment?: string; scripts?: boolean }
	) =>
		jfetch<{ run_id: string; requests: number; rows: number }>(
			`/api/collections/${collectionId}/run`,
			{ method: 'POST', body: JSON.stringify(opts) }
		),
	/** 202 = still running; 200 = done. */
	poll: async (runId: string): Promise<RunDone | null> => {
		const res = await fetch(`/api/runs/${encodeURIComponent(runId)}`, {
			credentials: 'same-origin'
		});
		const text = await res.text();
		const data = text ? JSON.parse(text) : null;
		if (res.status === 202) return null;
		if (!res.ok) throw new ApiError(res.status, data?.error ?? 'run_failed', data?.message ?? '');
		return data as RunDone;
	},
	junitUrl: (runId: string) => `/api/runs/${encodeURIComponent(runId)}?format=junit`
};

export const versionApi = {
	list: (collectionId: number) =>
		jfetch<{ versions: VersionEntry[] }>(`/api/collections/${collectionId}/versions`),
	restore: (collectionId: number, version: number) =>
		jfetch<{ id: number; version: number; restored_from: number }>(
			`/api/collections/${collectionId}/versions`,
			{ method: 'POST', body: JSON.stringify({ version }) }
		)
};

// ---------- sharing (Fase 4) ----------

export interface Member {
	user_id: number;
	email: string;
	role: 'owner' | 'editor' | 'viewer';
}
export interface PendingInvite {
	email: string;
	role: string;
	expires_at: number;
}
export interface CreatedInvite {
	token: string;
	email: string;
	role: string;
	accept_url: string;
	expires_at: number;
}
export interface CreatedLink {
	token: string;
	url: string;
	has_password: boolean;
	expires_at: number;
}

export const shareApi = {
	members: (ws: number) =>
		jfetch<{ members: Member[]; invites: PendingInvite[] }>(`/api/workspaces/${ws}/members`),
	invite: (ws: number, email: string, role: string) =>
		jfetch<CreatedInvite>(`/api/workspaces/${ws}/invites`, {
			method: 'POST',
			body: JSON.stringify({ email, role })
		}),
	acceptInvite: (token: string) =>
		jfetch<{ workspace_id: number; role: string }>('/api/invites/accept', {
			method: 'POST',
			body: JSON.stringify({ token })
		}),
	createLink: (collectionId: number, hours: number, password?: string) =>
		jfetch<CreatedLink>(`/api/collections/${collectionId}/links`, {
			method: 'POST',
			body: JSON.stringify({ hours, password: password || null })
		}),
	importCollection: (ws: number, format: string, name: string, content: string) =>
		jfetch<{ id: number; name: string; requests: number }>(`/api/workspaces/${ws}/import`, {
			method: 'POST',
			body: JSON.stringify({ format, name, content })
		}),
	// Export mengembalikan teks mentah (yaml/curl) atau JSON, jadi tidak lewat jfetch.
	exportUrl: (collectionId: number, format: string) =>
		`/api/collections/${collectionId}/export?format=${format}`,
	exportText: async (collectionId: number, format: string): Promise<string> => {
		const res = await fetch(shareApi.exportUrl(collectionId, format), {
			credentials: 'same-origin'
		});
		if (!res.ok) throw new ApiError(res.status, 'export_failed', res.statusText);
		return res.text();
	}
};

/** Halaman publik: tanpa session, tanpa cookie. */
export async function fetchPublicCollection(
	token: string,
	password?: string
): Promise<{ collection: unknown }> {
	const q = password ? `?password=${encodeURIComponent(password)}` : '';
	const res = await fetch(`/api/public/${encodeURIComponent(token)}${q}`);
	const text = await res.text();
	let data: unknown = null;
	try {
		data = text ? JSON.parse(text) : null;
	} catch {
		data = null;
	}
	if (!res.ok) {
		const e = data as { error?: string; message?: string } | null;
		throw new ApiError(res.status, e?.error ?? 'http_error', e?.message ?? res.statusText);
	}
	return data as { collection: unknown };
}

// ---------- send ----------

export async function sendRequest(
	r: ReqDef,
	vars: Record<string, Var>,
	workspaceId?: number,
	defaults?: { headers: [string, string][]; auth: Auth; headers_enabled: boolean; auth_enabled: boolean }
): Promise<Result> {
	const started = performance.now();
	const bodyText = buildBody(r);
	try {
		const res = await fetch('/api/proxy/send', {
			method: 'POST',
			credentials: 'same-origin',
			headers: { 'content-type': 'application/json' },
			body: JSON.stringify({
				method: r.method,
				url: r.url,
				headers: r.headers.filter(([k]) => k.trim() !== ''),
				body: bodyText,
				body_type: r.body.type,
				// Dikirim mentah: server yang resolve {{var}} lalu encode. Kalau di-encode di
				// sini, placeholder jadi %7B%7B...%7D%7D dan resolver tidak melihatnya.
				body_fields: r.body.type === 'form_urlencoded' ? (r.body.fields ?? {}) : null,
				multipart: r.body.type === 'multipart' ? (r.body.multipart ?? []) : null,
				vars,
				auth: toCoreAuth(r.auth) ?? { type: 'inherit' },
				disabled_headers: r.disabled_headers ?? [],
				// Default koleksi dikirim apa adanya: request yang sedang diedit mungkin belum
				// tersimpan, jadi server tidak bisa membacanya sendiri dari database.
				collection_headers: defaults?.headers_enabled === false ? {} : headersToMap(defaults?.headers ?? []),
				collection_auth:
					defaults?.auth_enabled === false
						? { type: 'none' }
						: (toCoreAuth(defaults?.auth ?? noAuth()) ?? { type: 'none' }),
				pre_request: r.pre_request_script ?? '',
				workspace_id: workspaceId ?? null,
				request_name: r.name,
				timeout_ms: 30000
			})
		});
		const total_ms = Math.round(performance.now() - started);
		// Values a pre-request script set. Kept on the header, returned to the caller so the
		// UI can apply them explicitly instead of the backend silently mutating the env.
		const scriptHeader = res.headers.get('x-postmin-script');
		let script: {
			set?: Record<string, string>;
			masked?: string[];
			unset?: string[];
			logs?: ScriptLog[];
		} | null = null;
		if (scriptHeader) {
			try {
				script = JSON.parse(scriptHeader);
			} catch {
				script = null;
			}
		}

		// Guard/rate-limit errors come back as JSON, not as the target's response.
		if (res.headers.get('content-type')?.includes('application/json') && !res.headers.get('x-postmin-meta')) {
			const e = await res.json().catch(() => null);
			if (e?.error) {
				return {
					status: res.status,
					statusText: res.statusText,
					headers: [],
					body: JSON.stringify(e, null, 2),
					meta: null,
					total_ms,
					body_bytes: 0,
					error: e.message
				};
			}
		}

		const body = await res.text();
		const metaRaw = res.headers.get('x-postmin-meta');
		const headers: [string, string][] = [];
		res.headers.forEach((v, k) => {
			if (k !== 'x-postmin-meta') headers.push([k, v]);
		});
		let meta = null;
		if (metaRaw) {
			try {
				meta = JSON.parse(metaRaw);
			} catch {
				meta = null;
			}
		}
		return {
			status: res.status,
			statusText: res.statusText,
			headers,
			body,
			meta,
			total_ms,
			body_bytes: new Blob([body]).size,
			script
		};
	} catch (e) {
		return {
			status: 0,
			statusText: 'Network error',
			headers: [],
			body: String(e),
			meta: null,
			total_ms: Math.round(performance.now() - started),
			body_bytes: 0,
			error: 'Tidak bisa menghubungi backend. Jalankan: cd backend && cargo run -p postmin-api'
		};
	}
}

/**
 * UI menyimpan header sebagai array pasangan (enak diedit, urutan stabil), sedangkan
 * `postmin_core::Request` memakai map (format YAML di readme: `headers: {k: v}`).
 * Konversi di satu tempat ini.
 */
function headersToMap(pairs: [string, string][]): Record<string, string> {
	const out: Record<string, string> = {};
	for (const [k, v] of pairs) {
		if (k.trim() !== '') out[k] = v;
	}
	return out;
}

function toCoreRequest(r: ReqDef) {
	return {
		name: r.name,
		method: r.method,
		url: r.url,
		headers: headersToMap(r.headers),
		auth: toCoreAuth(r.auth),
		body: toCoreBody(r.body),
		pre_request_script: r.pre_request_script ?? '',
		tests: r.tests ?? '',
		disabled_headers: r.disabled_headers ?? []
	};
}

function toCoreBody(b: Body) {
	switch (b.type) {
		case 'json':
			return { type: 'json', content: b.content ?? '' };
		case 'raw':
			return { type: 'raw', content: b.content ?? '' };
		case 'graphql':
			return { type: 'graphql', query: b.query ?? '', variables: b.variables ?? '{}' };
		case 'form_urlencoded':
			return { type: 'form_urlencoded', fields: b.fields ?? {} };
		case 'multipart':
			return { type: 'multipart', fields: b.multipart ?? [] };
		default:
			return null;
	}
}

/** Server -> UI: map header kembali jadi array pasangan, auth/body dinormalkan. */
function fromCoreCollection(raw: unknown): Collection {
	const c = raw as {
		schema_version?: number;
		name?: string;
		requests?: unknown[];
		folders?: unknown[];
		headers?: Record<string, string>;
		auth?: unknown;
		headers_enabled?: boolean;
		auth_enabled?: boolean;
	};
	const mapFolder = (f: unknown): Folder => {
		const x = f as {
			name?: string;
			folders?: unknown[];
			requests?: unknown[];
			headers?: Record<string, string>;
			auth?: unknown;
			headers_enabled?: boolean;
			auth_enabled?: boolean;
		};
		return {
			id: crypto.randomUUID().slice(0, 8),
			name: x.name ?? '',
			headers: Object.entries(x.headers ?? {}),
			auth: fromCoreAuth(x.auth ?? { type: 'inherit' }),
			headers_enabled: x.headers_enabled !== false,
			auth_enabled: x.auth_enabled !== false,
			folders: (x.folders ?? []).map(mapFolder),
			requests: (x.requests ?? []).map(fromCoreRequest)
		};
	};
	return {
		schema_version: c.schema_version ?? 1,
		name: c.name ?? 'Untitled',
		headers: Object.entries(c.headers ?? {}),
		auth: fromCoreAuth((c as { auth?: unknown }).auth),
		headers_enabled: (c as { headers_enabled?: boolean }).headers_enabled !== false,
		auth_enabled: (c as { auth_enabled?: boolean }).auth_enabled !== false,
		requests: (c.requests ?? []).map(fromCoreRequest),
		folders: (c.folders ?? []).map(mapFolder)
	};
}

function fromCoreAuth(raw: unknown): Auth {
	const a = (raw ?? {}) as {
		type?: AuthType;
		token?: string;
		username?: string;
		password?: string;
		name?: string;
		value?: string;
		location?: ApiKeyLocation;
	};
	return {
		type: a.type ?? 'none',
		token: a.token,
		username: a.username,
		password: a.password,
		name: a.name,
		value: a.value,
		location: a.location
	};
}

function fromCoreRequest(raw: unknown): ReqDef {
	const r = raw as {
		name?: string;
		method?: Method;
		url?: string;
		headers?: Record<string, string>;
		auth?: Record<string, string>;
		body?: Record<string, string>;
	};
	const auth = r.auth ?? {};
	const body = r.body ?? {};
	return {
		id: crypto.randomUUID().slice(0, 8),
		name: r.name ?? 'Request',
		method: r.method ?? 'GET',
		url: r.url ?? '',
		headers: Object.entries(r.headers ?? {}),
		disabled_headers: (raw as { disabled_headers?: string[] }).disabled_headers ?? [],
		pre_request_script: (raw as { pre_request_script?: string }).pre_request_script ?? '',
		tests: (raw as { tests?: string }).tests ?? '',
		auth: {
			type: (auth.type as Auth['type']) ?? 'none',
			token: auth.token,
			username: auth.username,
			password: auth.password,
			name: auth.name,
			value: auth.value,
			location: auth.location as Auth['location']
		},
		body: {
			type: (body.type as Body['type']) ?? 'none',
			content: body.content,
			query: body.query,
			variables: body.variables,
			fields: body.fields as unknown as Record<string, string>,
			// Core memakai `fields` untuk multipart juga (array), UI memakai `multipart`.
			multipart:
				body.type === 'multipart'
					? ((body.fields as unknown as MultipartField[]) ?? [])
					: undefined
		}
	};
}

function toCoreCollection(c: Collection) {
	const mapFolder = (f: Folder): unknown => ({
		name: f.name,
		headers: headersToMap(f.headers ?? []),
		auth: toCoreAuth(f.auth ?? { type: 'inherit' }) ?? { type: 'inherit' },
		headers_enabled: f.headers_enabled !== false,
		auth_enabled: f.auth_enabled !== false,
		folders: f.folders.map(mapFolder),
		requests: f.requests.map(toCoreRequest)
	});
	return {
		schema_version: c.schema_version ?? 1,
		name: c.name,
		headers: headersToMap(c.headers ?? []),
		auth: toCoreAuth(c.auth ?? noAuth()) ?? { type: 'none' },
		headers_enabled: c.headers_enabled !== false,
		auth_enabled: c.auth_enabled !== false,
		requests: c.requests.map(toCoreRequest),
		folders: c.folders.map(mapFolder)
	};
}

/** Map UI auth ke bentuk yang dibaca `postmin_core::Auth` (tagged by `type`). */
function toCoreAuth(a: Auth): unknown {
	switch (a.type) {
		case 'inherit':
			return { type: 'inherit' };
		// `noauth` eksplisit, bukan null: null berarti "warisi koleksi".
		case 'none':
			return { type: 'none' };
		case 'bearer':
			return { type: 'bearer', token: a.token ?? '' };
		case 'basic':
			return { type: 'basic', username: a.username ?? '', password: a.password ?? '' };
		case 'api_key':
			return {
				type: 'api_key',
				name: a.name ?? '',
				value: a.value ?? '',
				location: a.location ?? 'header'
			};
		default:
			return null;
	}
}

/** Body dikirim sebagai teks; auth dan header diterapkan server-side oleh /proxy/send. */
function buildBody(r: ReqDef): string | null {
	switch (r.body.type) {
		case 'json':
		case 'raw':
			return r.body.content?.trim() ? r.body.content : null;
		case 'graphql':
			return JSON.stringify({
				query: r.body.query ?? '',
				variables: safeJson(r.body.variables ?? '{}')
			});
		case 'form_urlencoded':
			return Object.entries(r.body.fields ?? {})
				.map(([k, v]) => `${encodeURIComponent(k)}=${encodeURIComponent(v)}`)
				.join('&');
		default:
			return null;
	}
}

function safeJson(s: string): unknown {
	try {
		return JSON.parse(s);
	} catch {
		return {};
	}
}

export function flatten(c: Collection): ReqDef[] {
	const out: ReqDef[] = [...c.requests];
	const walk = (f: Folder) => {
		out.push(...f.requests);
		f.folders.forEach(walk);
	};
	c.folders.forEach(walk);
	return out;
}
