import { authApi, dataApi, demoCollection, demoEnvironment, scriptApi } from './api';
import type { Collection, Environment, Folder, ReqDef, Result, ScriptRun, Workspace } from './types';

interface AppState {
	user: { id: number; email: string } | null;
	workspaces: Workspace[];
	wsId: number | null;
	collections: { id: number; name: string; version: number }[];
	activeCollectionId: number | null;
	dirty: boolean;
	collection: Collection;
	environments: Environment[];
	envIndex: number;
	tabs: ReqDef[];
	activeId: string | null;
	results: Record<string, Result>;
	tests: Record<string, ScriptRun>;
	sending: Record<string, boolean>;
	sidebar: 'collection' | 'history' | 'env';
	error: string | null;
}

export const app: AppState = $state({
	user: null,
	workspaces: [],
	wsId: null,
	collections: [],
	activeCollectionId: null,
	dirty: false,
	collection: demoCollection(),
	environments: [demoEnvironment()],
	envIndex: 0,
	tabs: [],
	activeId: null,
	results: {},
	tests: {},
	sending: {},
	sidebar: 'collection',
	error: null
});

export const activeEnv = (): Environment => app.environments[app.envIndex] ?? demoEnvironment();

export function activeRequest(): ReqDef | null {
	return app.tabs.find((t) => t.id === app.activeId) ?? null;
}

/**
 * Deep copy that survives Svelte's reactive proxies.
 * `structuredClone` throws DataCloneError on a `$state` proxy, so go through JSON.
 * Request objects are JSON-safe by construction (strings, arrays, plain objects).
 */
function cloneRequest(r: ReqDef): ReqDef {
	return JSON.parse(JSON.stringify(r)) as ReqDef;
}

export function openRequest(r: ReqDef) {
	let tab = app.tabs.find((t) => t.id === r.id);
	if (!tab) {
		tab = cloneRequest(r);
		app.tabs = [...app.tabs, tab];
	}
	app.activeId = r.id;
}

export function closeTab(id: string) {
	app.tabs = app.tabs.filter((t) => t.id !== id);
	if (app.activeId === id) app.activeId = app.tabs.at(-1)?.id ?? null;
}

export function closeAllTabs() {
	app.tabs = [];
	app.activeId = null;
}

/** Tab aktif menggantikan request di koleksi (satu sumber kebenaran tetap koleksi). */
export function persist(r: ReqDef) {
	const swap = (list: ReqDef[]) => list.map((x) => (x.id === r.id ? cloneRequest(r) : x));
	app.collection.requests = swap(app.collection.requests);
	const walk = (list: typeof app.collection.folders) => {
		for (const f of list) {
			f.requests = swap(f.requests);
			walk(f.folders);
		}
	};
	walk(app.collection.folders);
	app.dirty = true;
}

export function addRequest() {
	const r: ReqDef = {
		id: crypto.randomUUID().slice(0, 8),
		name: 'Request baru',
		method: 'GET',
		url: 'https://httpbin.org/get',
		headers: [],
		auth: { type: 'none' },
		body: { type: 'none' }
	};
	app.collection.requests = [...app.collection.requests, r];
	openRequest(r);
}

/**
 * Removes a request from the in-memory collection and closes its tab. Persisting is the
 * caller's job (the tree button saves immediately), so an offline edit still works.
 */
export function deleteRequestLocal(r: ReqDef, path: string[]) {
	const drop = (list: ReqDef[]) => list.filter((x) => x.id !== r.id);
	if (path.length === 0) {
		app.collection.requests = drop(app.collection.requests);
	} else {
		let folders = app.collection.folders;
		for (let i = 0; i < path.length - 1; i++) {
			const next = folders.find((f) => f.name === path[i]);
			if (!next) return;
			folders = next.folders;
		}
		const target = folders.find((f) => f.name === path[path.length - 1]);
		if (!target) return;
		target.requests = drop(target.requests);
	}
	closeTab(r.id);
	delete app.results[r.id];
	delete app.tests[r.id];
	app.dirty = true;
}

/**
 * Drops a folder and everything inside it. Returns the requests that disappeared so the
 * caller can close their tabs (a stale tab would still send a request that no longer exists).
 */
export function deleteFolderLocal(name: string, path: string[]): ReqDef[] {
	// Walk a folder tree and collect every request in it, nested ones included.
	const collect = (f: Folder): ReqDef[] => [
		...f.requests,
		...f.folders.flatMap(collect)
	];

	let removed: ReqDef[] = [];
	const dropFrom = (folders: Folder[]): boolean => {
		const i = folders.findIndex((f) => f.name === name);
		if (i >= 0) {
			removed = collect(folders[i]);
			folders.splice(i, 1);
			return true;
		}
		for (const f of folders) {
			if (dropFrom(f.folders)) return true;
		}
		return false;
	};

	// The path points at the parent folder chain; empty means the collection root.
	if (path.length === 0) {
		dropFrom(app.collection.folders);
	} else {
		let folders = app.collection.folders;
		for (const segment of path) {
			const next = folders.find((f) => f.name === segment);
			if (!next) return [];
			folders = next.folders;
		}
		dropFrom(folders);
	}

	for (const r of removed) {
		closeTab(r.id);
		delete app.results[r.id];
		delete app.tests[r.id];
	}
	if (removed.length) app.dirty = true;
	return removed;
}

// ---------- folder & pindah request ----------

/** Folder terakhir di rantai nama; `null` untuk akar. Rantai yang tidak lengkap -> undefined. */
function folderChain(path: string[]): Folder | null | undefined {
	let folders = app.collection.folders;
	let current: Folder | null = null;
	for (const segment of path) {
		current = folders.find((f) => f.name === segment) ?? null;
		if (!current) return undefined;
		folders = current.folders;
	}
	return current;
}

function siblingsOf(path: string[]): Folder[] | undefined {
	if (path.length === 0) return app.collection.folders;
	return folderChain(path)?.folders;
}

/** Nama folder dipakai sebagai path, jadi harus unik di antara saudaranya. */
function uniqueName(siblings: Folder[], base: string): string {
	const taken = new Set(siblings.map((f) => f.name));
	if (!taken.has(base)) return base;
	let n = 2;
	while (taken.has(`${base} ${n}`)) n++;
	return `${base} ${n}`;
}

export function addFolder(path: string[]): Folder | null {
	const siblings = siblingsOf(path);
	if (!siblings) return null;
	const folder: Folder = {
		id: crypto.randomUUID().slice(0, 8),
		name: uniqueName(siblings, 'Folder baru'),
		folders: [],
		requests: []
	};
	siblings.push(folder);
	app.dirty = true;
	return folder;
}

export function renameFolder(folder: Folder, path: string[], name: string) {
	const next = name.trim();
	const siblings = siblingsOf(path);
	if (!next || !siblings) return;
	folder.name = uniqueName(
		siblings.filter((f) => f.id !== folder.id),
		next
	);
	app.dirty = true;
}

/** Memindahkan request antar folder; tab-nya tetap terbuka karena id tidak berubah. */
export function moveRequest(r: ReqDef, from: string[], to: string[]) {
	if (from.join('/') === to.join('/')) return;
	const src = from.length ? folderChain(from)?.requests : app.collection.requests;
	const dst = to.length ? folderChain(to)?.requests : app.collection.requests;
	if (!src || !dst) return;
	const i = src.findIndex((x) => x.id === r.id);
	if (i < 0) return;
	dst.push(src.splice(i, 1)[0]);
	app.dirty = true;
}

// ---------- bootstrap ----------

export async function boot() {
	try {
		const me = await authApi.me();
		app.user = me.user;
		// Login (ulang) selalu mendarat di koleksi, bukan di tab terakhir sesi sebelumnya.
		app.sidebar = 'collection';
		await loadWorkspaces();
	} catch {
		app.user = null;
	}
}

export async function loadWorkspaces() {
	const { workspaces } = await dataApi.workspaces();
	app.workspaces = workspaces;
	if (workspaces.length && !app.wsId) {
		app.wsId = workspaces[0].id;
	}
	if (app.wsId) await loadWorkspaceData();
}

export async function loadWorkspaceData() {
	if (!app.wsId) return;
	const [{ collections }, { environments }] = await Promise.all([
		dataApi.collections(app.wsId),
		dataApi.environments(app.wsId)
	]);
	app.collections = collections;
	app.environments = environments.length ? environments : [demoEnvironment()];
	app.envIndex = 0;

	// Buka koleksi pertama kalau ada; kalau belum ada, tetap pakai demo di memori.
	if (collections.length) {
		await openCollection(collections[0].id);
	} else {
		app.collection = demoCollection();
		app.activeCollectionId = null;
		app.dirty = true;
	}
}

export async function openCollection(id: number) {
	const { collection, version } = await dataApi.collection(id);
	app.collection = collection;
	app.activeCollectionId = id;
	const idx = app.collections.findIndex((c) => c.id === id);
	if (idx >= 0) app.collections[idx].version = version;
	app.dirty = false;
	app.tabs = [];
	app.activeId = null;
	app.results = {};
	app.tests = {};
}

export async function saveCollection() {
	if (!app.wsId) return;
	try {
		if (app.activeCollectionId) {
			const current = app.collections.find((c) => c.id === app.activeCollectionId);
			const { version } = await dataApi.updateCollection(
				app.activeCollectionId,
				app.collection.name,
				app.collection,
				current?.version ?? 1
			);
			if (current) current.version = version;
		} else {
			const { id, version } = await dataApi.createCollection(
				app.wsId,
				app.collection.name,
				app.collection
			);
			app.collections = [...app.collections, { id, name: app.collection.name, version }];
			app.activeCollectionId = id;
		}
		app.dirty = false;
		app.error = null;
	} catch (e) {
		app.error = e instanceof Error ? e.message : String(e);
	}
}

/**
 * Buat koleksi kosong baru di server lalu buka. Default kosong (bukan demo) supaya
 * koleksi baru tidak menyimpan request contoh httpbin ke workspace tim.
 */
export async function createCollection(name: string): Promise<boolean> {
	if (!app.wsId) return false;
	const trimmed = name.trim();
	if (!trimmed) return false;
	try {
		const fresh: Collection = {
			schema_version: 1,
			name: trimmed,
			requests: [],
			folders: []
		};
		const { id, version } = await dataApi.createCollection(app.wsId, trimmed, fresh);
		app.collections = [...app.collections, { id, name: trimmed, version }];
		await openCollection(id);
		app.error = null;
		return true;
	} catch (e) {
		app.error = e instanceof Error ? e.message : String(e);
		return false;
	}
}

/** Deletes the open collection from the server and clears it from the UI. */
export async function deleteCollection() {
	if (!app.activeCollectionId || !app.wsId) return;
	const id = app.activeCollectionId;
	try {
		await dataApi.deleteCollection(id);
		app.collections = app.collections.filter((c) => c.id !== id);
		app.tabs = [];
		app.activeId = null;
		app.results = {};
		app.tests = {};
		app.dirty = false;
		await loadWorkspaceData();
		app.error = null;
	} catch (e) {
		app.error = e instanceof Error ? e.message : String(e);
	}
}

export async function saveEnvironment() {
	if (!app.wsId) return;
	try {
		await dataApi.saveEnvironment(app.wsId, activeEnv());
		app.error = null;
	} catch (e) {
		app.error = e instanceof Error ? e.message : String(e);
	}
}

export async function logout() {
	await authApi.logout().catch(() => {});
	app.user = null;
	app.tabs = [];
	app.activeId = null;
	app.results = {};
	app.tests = {};
	// Session hilang, jadi data milik user lama tidak boleh tetap tampil.
	app.collections = [];
	app.activeCollectionId = null;
	app.environments = [demoEnvironment()];
	app.envIndex = 0;
	app.dirty = false;
}
