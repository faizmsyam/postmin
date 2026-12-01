import type { Auth, Collection, Folder, ReqDef } from './types';

/** Satu level rantai: koleksi atau folder. */
export interface ScopeLevel {
	label: string;
	headers: [string, string][];
	headers_enabled: boolean;
	auth: Auth;
	auth_enabled: boolean;
	path: string[];
}

export interface Inherited {
	/** Header efektif, urut dari level teratas; yang terakhir menang. */
	headers: { name: string; value: string; from: string }[];
	auth: { auth: Auth; from: string };
}

const norm = (s: string) => s.trim().toLowerCase();

/** Rantai `koleksi → folder → …` yang memuat request ini. Kosong kalau id tidak ada. */
export function chainFor(c: Collection, reqId: string): ScopeLevel[] {
	const level = (label: string, src: { headers: [string, string][]; headers_enabled: boolean; auth: Auth; auth_enabled: boolean }, path: string[]): ScopeLevel => ({
		label,
		headers: src.headers ?? [],
		headers_enabled: src.headers_enabled !== false,
		auth: src.auth ?? { type: 'inherit' },
		auth_enabled: src.auth_enabled !== false,
		path
	});
	const root = level(c.name, c, []);
	const walk = (folders: Folder[], path: string[]): ScopeLevel[] | null => {
		for (const f of folders) {
			const at = [...path, f.name];
			const self = level(f.name, f, at);
			if (f.requests.some((r: ReqDef) => r.id === reqId)) return [self];
			const deeper = walk(f.folders, at);
			if (deeper) return [self, ...deeper];
		}
		return null;
	};
	if (c.requests.some((r) => r.id === reqId)) return [root];
	return [root, ...(walk(c.folders, []) ?? [])];
}

/**
 * Gabungan header + auth dari rantai. Aturannya sama dengan backend (`Defaults::push`):
 * header menang per nama (case-insensitive), `auth.type === 'inherit'` tidak mengubah apa pun.
 */
export function resolveInherited(chain: ScopeLevel[]): Inherited {
	const headers = new Map<string, { name: string; value: string; from: string }>();
	let auth: { auth: Auth; from: string } = { auth: { type: 'none' }, from: 'koleksi' };
	for (const lv of chain) {
		if (lv.headers_enabled) {
			for (const [k, v] of lv.headers) {
				if (!k.trim()) continue;
				headers.delete(norm(k));
				headers.set(norm(k), { name: k, value: v, from: lv.label });
			}
		}
		if (lv.auth_enabled && lv.auth.type !== 'inherit') {
			auth = { auth: lv.auth, from: lv.label };
		}
	}
	return { headers: [...headers.values()], auth };
}

/** Ringkasan auth untuk ditampilkan: "Bearer dari koleksi", "tidak ada". */
export function describeAuth(a: Auth): string {
	switch (a.type) {
		case 'bearer':
			return `Bearer ${a.token ? '(token diisi)' : '(token kosong)'}`;
		case 'basic':
			return `Basic ${a.username || '(username kosong)'}`;
		case 'api_key':
			return `API Key ${a.name || '(nama kosong)'} di ${a.location ?? 'header'}`;
		case 'inherit':
			return 'ikut induk';
		default:
			return 'tanpa auth';
	}
}
