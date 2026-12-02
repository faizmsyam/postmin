<script lang="ts">
	import {
		app,
		addFolder,
		createCollection,
		deleteCollection,
		deleteFolderLocal,
		deleteRequestLocal,
		deleteRequestsLocal,
		loadWorkspaces,
		logout,
		moveRequest,
		moveRequests,
		openCollection,
		renameCollection,
		renameFolder,
		renameRequest,
		saveCollection
	} from '#lib/state.svelte';
	import { dataApi } from '#lib/api';
	import type { Folder, HistoryEntry, ReqDef } from '#lib/types';
	import Tree from '#lib/components/Tree.svelte';
	import EnvEditor from '#lib/components/EnvEditor.svelte';
	import ConfirmDialog from '#lib/components/ConfirmDialog.svelte';
	import PromptDialog from '#lib/components/PromptDialog.svelte';
	import ScopeDialog from '#lib/components/ScopeDialog.svelte';
	import MergeDialog from '#lib/components/MergeDialog.svelte';

	let {
		onopen,
		onshare,
		onrun,
		onhistory,
		onclose,
		width = 288
	}: {
		onopen: (r: ReqDef) => void;
		onshare: () => void;
		onrun: () => void;
		onhistory: () => void;
		/** Tutup drawer di layar kecil. */
		onclose?: () => void;
		/** Lebar dalam px; pemilik halaman yang mengatur lewat splitter. */
		width?: number;
	} = $props();

	let history = $state<HistoryEntry[]>([]);
	let loadingHistory = $state(false);

	/**
	 * One pending destructive action at a time. Building the prompt here keeps the wording
	 * (and the item name) next to the code that knows what will be lost.
	 */
	type Pending = {
		title: string;
		message: string;
		detail?: string;
		confirmLabel: string;
		run: () => Promise<void> | void;
	};
	let pending = $state<Pending | null>(null);

	/** Non-destructive prompt: creating a collection never needs an "are you sure". */
	let creating = $state(false);

	async function submitCreate(name: string) {
		creating = false;
		await createCollection(name);
	}

	let merging = $state(false);
	let renamingCollection = $state(false);

	/** Setelan header/auth satu level: `null` = koleksi, array = path folder. */
	let scopePath = $state<string[] | null | undefined>(undefined);

	const scopeTarget = $derived.by(() => {
		if (scopePath === undefined) return null;
		if (scopePath === null) {
			return { level: app.collection, title: 'Koleksi', subtitle: app.collection.name };
		}
		let folders = app.collection.folders;
		let found: Folder | null = null;
		for (const name of scopePath) {
			found = folders.find((x) => x.name === name) ?? null;
			if (!found) return null;
			folders = found.folders;
		}
		return found
			? { level: found, title: 'Folder', subtitle: scopePath.join(' / ') }
			: null;
	});

	/** Setelan yang diwarisi request aktif, untuk ditampilkan di tab Headers. */
	async function saveScope() {
		await saveCollection();
	}

	async function refreshHistory() {
		if (!app.wsId) return;
		loadingHistory = true;
		try {
			history = (await dataApi.history(app.wsId)).history;
		} catch {
			history = [];
		} finally {
			loadingHistory = false;
		}
	}

	function fmtTime(unix: number) {
		return new Date(unix * 1000).toLocaleTimeString('id-ID', { hour: '2-digit', minute: '2-digit' });
	}

	async function switchWorkspace(id: number) {
		app.wsId = id;
		await loadWorkspaces();
	}

	/**
	 * Delete = remove locally, then persist. The endpoint is the source of truth, but a
	 * failed save leaves the tree correct and shows the error, instead of silently
	 * resurrecting the request on reload.
	 */
	function removeRequest(r: ReqDef, path: string[]) {
		pending = {
			title: 'Hapus request?',
			message: `"${r.name}" akan dihapus dari koleksi.`,
			detail: path.length ? `Folder: ${path.join(' / ')}` : 'Berada di akar koleksi.',
			confirmLabel: 'Hapus request',
			run: async () => {
				deleteRequestLocal(r, path);
				await saveCollection();
			}
		};
	}

	function removeFolder(name: string, path: string[], count: number) {
		pending = {
			title: 'Hapus folder?',
			message: `Folder "${name}" beserta ${count} request di dalamnya akan dihapus.`,
			detail: path.length ? `Lokasi: ${path.join(' / ')}` : 'Berada di akar koleksi.',
			confirmLabel: `Hapus ${count} request`,
			run: async () => {
				deleteFolderLocal(name, path);
				await saveCollection();
			}
		};
	}

	function removeCollection() {
		const name = app.collection.name;
		const requests =
			app.collection.requests.length +
			app.collection.folders.reduce((n, f) => n + countIn(f), 0);
		pending = {
			title: 'Hapus koleksi?',
			message: `"${name}" (${requests} request) akan dihapus permanen.`,
			detail: 'Riwayat versi dan link publik koleksi ini ikut hilang.',
			confirmLabel: 'Hapus koleksi',
			run: async () => {
				await deleteCollection();
			}
		};
	}

	function countIn(f: { requests: unknown[]; folders: unknown[] }): number {
		return (
			f.requests.length +
			(f.folders as { requests: unknown[]; folders: unknown[] }[]).reduce(
				(n, sub) => n + countIn(sub),
				0
			)
		);
	}

	// Folder/pindah = perubahan struktur koleksi. Simpan langsung, sama seperti hapus:
	// kalau simpan gagal, tree tetap benar dan errornya tampil di app.error.
	async function createFolder(path: string[]) {
		if (addFolder(path)) await saveCollection();
	}
	async function commitRename(folder: Folder, path: string[], name: string) {
		renameFolder(folder, path, name);
		await saveCollection();
	}
	async function move(r: ReqDef, from: string[], to: string[]) {
		moveRequest(r, from, to);
		await saveCollection();
	}

	/** Aksi massal dari seleksi di tree: ubah dulu di memori, lalu simpan sekali. */
	async function moveMany(items: { r: ReqDef; path: string[] }[], to: string[]) {
		if (moveRequests(items, to)) await saveCollection();
	}

	function removeMany(items: { r: ReqDef; path: string[] }[]) {
		pending = {
			title: 'Hapus request terpilih?',
			message: `${items.length} request akan dihapus dari koleksi.`,
			detail: items
				.slice(0, 5)
				.map((x) => x.r.name)
				.join(', ') + (items.length > 5 ? ', …' : ''),
			confirmLabel: `Hapus ${items.length} request`,
			run: async () => {
				deleteRequestsLocal(items);
				await saveCollection();
			}
		};
	}

	/** Sama seperti rename folder: ubah dulu, lalu simpan; gagal simpan tetap menampilkan error. */
	async function renameReq(r: ReqDef, _path: string[], name: string) {
		if (renameRequest(r, name)) await saveCollection();
	}

	const TABS = [
		{ id: 'collection', label: 'Koleksi' },
		{ id: 'history', label: 'History' },
		{ id: 'env', label: 'Env' }
	] as const;

	function pickTab(id: (typeof TABS)[number]['id']) {
		app.sidebar = id;
		if (id === 'history') refreshHistory();
	}

	const requestCount = $derived(
		app.collection.requests.length + app.collection.folders.reduce((n, f) => n + countIn(f), 0)
	);
</script>

<aside
	class="flex flex-none flex-col border-r border-edge bg-sidebar"
	style="width: min({width}px, 100vw)"
	aria-label="Panel koleksi"
>
	<!-- Header: brand + workspace. Two stacked rows, never wrapping into the tree below. -->
	<header class="flex flex-col gap-2.5 border-b border-edge px-3 py-3">
		<div class="flex items-center gap-2">
			<img
				src="/logo.png"
				alt=""
				class="size-7 flex-none rounded-lg object-cover shadow-md ring-1 ring-edge"
				aria-hidden="true"
			/>
			<span class="text-[15px] font-semibold tracking-tight">postmin</span>
			<span class="ml-auto flex items-center gap-1">
				{#if app.user}
					<button
						class="icon-btn"
						title="Keluar dari {app.user.email}"
						aria-label="Keluar"
						onclick={logout}>⏻</button
					>
				{/if}
				{#if onclose}
					<button class="icon-btn md:hidden" aria-label="Tutup panel" onclick={onclose}>×</button>
				{/if}
			</span>
		</div>

		{#if app.user}
				<div class="flex items-center gap-1.5">
					<div class="relative min-w-0 flex-1">
						<select
							class="w-full appearance-none rounded-md border border-edge bg-panel-2 py-1.5 pl-2.5 pr-7 text-[11.5px] text-ink transition-colors hover:border-edge-strong focus:border-accent focus:outline-none"
						value={app.wsId ?? ''}
						onchange={(e) => switchWorkspace(Number(e.currentTarget.value))}
						aria-label="Workspace"
					>
						{#each app.workspaces as w (w.id)}
							<!-- `personal` milik pembuatnya, bukan penonton: bagi anggota lain yang
							     informatif adalah role-nya, bukan label "pribadi". -->
							<option value={w.id}>
								{w.name}{w.role === 'owner' ? (w.personal ? ' (pribadi)' : '') : ` · ${w.role}`}
							</option>
						{/each}
					</select>
					<span class="pointer-events-none absolute right-2 top-1/2 -translate-y-1/2 text-[9px] text-faint"
						>▾</span
					>
				</div>
				<button
					class="btn btn-primary {app.dirty || !app.activeCollectionId ? 'ring-1 ring-accent/50' : ''}"
					onclick={saveCollection}
					title="Simpan koleksi ke server (⌘S)"
					disabled={!app.dirty && !!app.activeCollectionId}>Simpan</button
				>
				<button class="btn" onclick={onshare} title="Bagikan koleksi">Bagikan</button>
			</div>

			<div class="flex items-center gap-1">
				<button class="btn flex-1 px-2" onclick={onrun} title="Jalankan semua request koleksi ini">
					<span aria-hidden="true">▶</span> Jalankan
				</button>
				<button class="btn flex-1 px-2" onclick={onhistory} title="Riwayat versi koleksi">
					<span aria-hidden="true">⟲</span> Versi
				</button>
				<button
					class="btn btn-danger px-2"
					onclick={removeCollection}
					title="Hapus koleksi ini beserta riwayat versinya"
					disabled={!app.activeCollectionId}>Hapus</button
				>
			</div>
		{/if}

		{#if app.error}
			<p
				class="rounded-lg border border-danger/30 bg-danger-soft px-2.5 py-1.5 text-[11px] text-danger"
				role="status"
			>
				{app.error}
			</p>
		{/if}
	</header>

	<!-- Section tabs -->
	<div class="flex gap-1 border-b border-edge bg-panel/30 px-2 py-1.5" role="group" aria-label="Bagian sidebar">
		{#each TABS as t (t.id)}
			<button
				class="flex-1 rounded-sm py-1.5 text-[11.5px] font-medium transition-colors {app.sidebar ===
				t.id
					? 'bg-panel-2 text-ink shadow-sm'
					: 'text-dim hover:bg-white/5 hover:text-ink'}"
				aria-current={app.sidebar === t.id ? 'page' : undefined}
				onclick={() => pickTab(t.id)}
			>
				{t.label}
			</button>
		{/each}
	</div>

	<div class="min-h-0 flex-1">
		{#if app.sidebar === 'collection'}
			<div class="flex items-center justify-between gap-2 px-3 pb-1 pt-2.5">
				<button
					class="caption min-w-0 truncate rounded px-1 text-left uppercase hover:bg-white/5 hover:text-ink focus:text-ink"
					title="Ganti nama koleksi"
					aria-label="Ganti nama koleksi"
					onclick={() => (renamingCollection = true)}
					disabled={!app.activeCollectionId}
				>
					{app.collection.name}{app.dirty ? ' •' : ''}
				</button>
				<span class="flex flex-none items-center gap-1.5">
					<span class="text-[10px] tabular-nums text-faint">{requestCount}</span>
					{#if app.collections.length}
						<select
							class="max-w-28 rounded-md border border-edge bg-panel-2 px-1.5 py-0.5 text-[10px] text-dim hover:border-edge-strong focus:border-accent focus:outline-none"
							value={app.activeCollectionId ?? ''}
							onchange={(e) => openCollection(Number(e.currentTarget.value))}
							aria-label="Koleksi"
						>
							{#each app.collections as c (c.id)}<option value={c.id}>{c.name}</option>{/each}
						</select>
					{/if}
					<button
						class="icon-btn"
						title="Header & auth koleksi"
						aria-label="Setelan koleksi"
						onclick={() => (scopePath = null)}>⚙</button
					>
					<button
						class="icon-btn"
						title="Gabung koleksi lain ke koleksi ini"
						aria-label="Gabung koleksi"
						disabled={app.collections.length < 2 || !app.activeCollectionId}
						onclick={() => (merging = true)}>⇄</button
					>
					<button
						class="icon-btn"
						title="Buat koleksi baru"
						aria-label="Koleksi baru"
						onclick={() => (creating = true)}>＋</button
					>
				</span>
			</div>
			<Tree
				collection={app.collection}
				activeId={app.activeId}
				{onopen}
				ondelete={removeRequest}
				ondeletefolder={removeFolder}
				onaddfolder={createFolder}
				onrenamefolder={commitRename}
				onrenamerequest={renameReq}
				onscopefolder={(path) => (scopePath = path)}
				onmove={move}
				onmovemany={moveMany}
				ondeletemany={removeMany}
			/>
			{:else if app.sidebar === 'history'}
				<div class="h-full overflow-y-auto py-1.5 pb-12">
					{#if loadingHistory}
						<div class="flex items-center gap-2 px-3 py-2 text-[11px] text-dim">
							<span class="size-3 animate-spin rounded-full border border-edge-strong border-t-accent"
							></span>
							memuat…
						</div>
					{:else if history.length === 0}
						<div class="empty">
							<span>
								Belum ada history.<br />Kirim request dan hasilnya akan tercatat di sini.
							</span>
						</div>
					{:else}
						{#each history as h (h.id)}
							<div
								class="group flex items-center gap-2 border-b border-edge/40 px-3 py-1.5 text-[11px] transition-colors hover:bg-white/5"
							>
								<span class="w-12 flex-none font-mono text-[10px] font-bold text-dim">{h.method}</span>
								<span class="min-w-0 flex-1 truncate" title={h.url}>{h.url}</span>
								<span
									class="font-mono tabular-nums {h.status && h.status < 400
										? 'text-success'
										: 'text-danger'}">{h.status ?? 'ERR'}</span
								>
								<span class="tabular-nums text-faint">{fmtTime(h.created_at)}</span>
							</div>
						{/each}
					{/if}
				</div>
		{:else}
			<EnvEditor />
		{/if}
	</div>
</aside>

{#if scopeTarget}
	<ScopeDialog
		bind:headers={scopeTarget.level.headers}
		bind:auth={scopeTarget.level.auth}
		bind:headersEnabled={scopeTarget.level.headers_enabled}
		bind:authEnabled={scopeTarget.level.auth_enabled}
		title={scopeTarget.title}
		subtitle={scopeTarget.subtitle}
		onchange={saveScope}
		onclose={() => (scopePath = undefined)}
	/>
{/if}

{#if renamingCollection}
	<PromptDialog
		title="Ganti nama koleksi"
		label="Nama koleksi"
		initial={app.collection.name}
		submitLabel="Simpan nama"
		onsubmit={async (name) => {
			renamingCollection = false;
			await renameCollection(name);
		}}
		oncancel={() => (renamingCollection = false)}
	/>
{/if}

{#if merging}
	<MergeDialog onclose={() => (merging = false)} />
{/if}

{#if creating}
	<PromptDialog
		title="Koleksi baru"
		label="Nama koleksi"
		placeholder="mis. API Pembayaran"
		submitLabel="Buat koleksi"
		onsubmit={submitCreate}
		oncancel={() => (creating = false)}
	/>
{/if}

{#if pending}
	<ConfirmDialog
		title={pending.title}
		message={pending.message}
		detail={pending.detail}
		confirmLabel={pending.confirmLabel}
		onconfirm={() => {
			const action = pending?.run;
			pending = null;
			void action?.();
		}}
		oncancel={() => (pending = null)}
	/>
{/if}
