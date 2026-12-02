<script lang="ts">
	import type { Folder, ReqDef } from '../types';

	interface Props {
		collection: import('../types').Collection;
		activeId: string | null;
		onopen: (r: ReqDef) => void;
		/** Delete a request in place; the caller persists and removes the tab. */
		ondelete?: (r: ReqDef, path: string[]) => void;
		/** Delete a whole folder (header + every request inside it). */
		ondeletefolder?: (name: string, path: string[], count: number) => void;
		/** Buat folder kosong di dalam `path` (path kosong = akar). */
		onaddfolder?: (path: string[]) => void;
		/** Ganti nama folder; `path` adalah path induknya. */
		onrenamefolder?: (folder: Folder, path: string[], name: string) => void;
		/** Ganti nama request; `path` adalah folder tempatnya (kosong = akar). */
		onrenamerequest?: (r: ReqDef, path: string[], name: string) => void;
		/** Buka setelan header/auth sebuah folder; `path` termasuk nama folder itu. */
		onscopefolder?: (path: string[]) => void;
		/** Pindahkan request dari `from` ke `to` (path kosong = akar koleksi). */
		onmove?: (r: ReqDef, from: string[], to: string[]) => void;
		/** Pindahkan banyak request sekaligus (hasil shift/ctrl-klik). */
		onmovemany?: (items: { r: ReqDef; path: string[] }[], to: string[]) => void;
		/** Hapus banyak request sekaligus. */
		ondeletemany?: (items: { r: ReqDef; path: string[] }[]) => void;
	}
	let {
		collection,
		activeId,
		onopen,
		ondelete,
		ondeletefolder,
		onaddfolder,
		onrenamefolder,
		onrenamerequest,
		onscopefolder,
		onmove,
		onmovemany,
		ondeletemany
	}: Props = $props();

	const open = $state<Record<string, boolean>>({});
	let searchEl = $state<HTMLInputElement | null>(null);

	// Ctrl/Cmd+K focuses the search box. The shortcut lives here (not in the page) so the
	// tree owns its own affordance and does not fight other key handlers.
	$effect(() => {
		const onKey = (e: KeyboardEvent) => {
			if ((e.metaKey || e.ctrlKey) && e.key.toLowerCase() === 'k') {
				e.preventDefault();
				searchEl?.focus();
				searchEl?.select();
			}
		};
		window.addEventListener('keydown', onKey);
		return () => window.removeEventListener('keydown', onKey);
	});
	// Search matches name, method and URL, case-insensitively. Folders count too, so typing
	// a folder name narrows to that branch instead of hiding it.
	let query = $state('');

	interface Hit {
		req: ReqDef;
		path: string[];
	}

	/** Satu grup hasil: folder induk (opsional) + request yang cocok di dalamnya. */
	interface HitGroup {
		/** null = request di akar koleksi (tidak ada baris folder di atasnya). */
		folder: Folder | null;
		/** Path folder itu sendiri; kosong untuk akar. */
		path: string[];
		reqs: ReqDef[];
	}

	/**
	 * Hasil pencarian dikelompokkan per folder induk supaya header folder ikut tampil
	 * bersama tombol ⚙ / + / ×-nya, dan tiap request tetap punya ⇢ dan × sendiri.
	 */
	const hitGroups = $derived.by((): HitGroup[] => {
		const q = query.trim().toLowerCase();
		if (!q) return [];
		const groups: HitGroup[] = [];
		const groupFor = (folder: Folder | null, path: string[]) => {
			const found = groups.find((g) => g.path.join('/') === path.join('/') && g.folder?.id === folder?.id);
			if (found) return found;
			const g: HitGroup = { folder, path, reqs: [] };
			groups.push(g);
			return g;
		};
		const matches = (r: ReqDef) => `${r.method} ${r.name} ${r.url}`.toLowerCase().includes(q);

		for (const r of collection.requests) {
			if (matches(r)) groupFor(null, []).reqs.push(r);
		}
		const walk = (folders: Folder[], path: string[]) => {
			for (const f of folders) {
				const here = [...path, f.name];
				const nameHit = f.name.toLowerCase().includes(q);
				for (const r of f.requests) {
					// Nama folder cocok -> semua isinya ikut tampil, bukan hanya yang namanya cocok.
					if (nameHit || matches(r)) groupFor(f, here).reqs.push(r);
				}
				walk(f.folders, here);
				// Folder yang namanya cocok tetap muncul walau isinya tidak ada yang cocok.
				if (nameHit) groupFor(f, here);
			}
		};
		walk(collection.folders, []);
		return groups;
	});

	const hitCount = $derived(hitGroups.reduce((n, g) => n + g.reqs.length, 0));

	/** Cari objek folder dari path, untuk merender header dengan aksi lengkapnya. */
	function folderAt(path: string[]): Folder | null {
		let folders = collection.folders;
		let found: Folder | null = null;
		for (const name of path) {
			found = folders.find((f) => f.name === name) ?? null;
			if (!found) return null;
			folders = found.folders;
		}
		return found;
	}

	/**
	 * Badge per method. GET green, POST orange, PUT blue, PATCH violet, DELETE red:
	 * one glance tells you the verb, independent of the row text.
	 */
	const METHOD_STYLE: Record<string, string> = {
		GET: 'text-success bg-success-soft border-success/25',
		POST: 'text-warn bg-warn-soft border-warn/25',
		PUT: 'text-accent bg-accent-soft border-accent/25',
		PATCH: 'text-violet bg-violet/10 border-violet/25',
		DELETE: 'text-danger bg-danger-soft border-danger/25',
		HEAD: 'text-dim bg-white/5 border-edge',
		OPTIONS: 'text-dim bg-white/5 border-edge'
	};

	/** Requests in this folder plus everything nested under it, for the header count. */
	function countAll(f: Folder): number {
		return f.requests.length + f.folders.reduce((n, sub) => n + countAll(sub), 0);
	}

	/** Semua folder, untuk menu "Pindahkan ke…". */
	const allFolders = $derived.by(() => {
		const out: { path: string[]; label: string }[] = [];
		const walk = (folders: Folder[], path: string[]) => {
			for (const f of folders) {
				out.push({ path: [...path, f.name], label: [...path, f.name].join(' / ') });
				walk(f.folders, [...path, f.name]);
			}
		};
		walk(collection.folders, []);
		return out;
	});

	/**
	 * Menu pindah satu per satu. `fixed` + koordinat tombol: nav ini `overflow-y-auto`,
	 * jadi panel absolute akan terpotong di baris paling bawah.
	 */
	let moving = $state<{ req: ReqDef; path: string[]; x: number; y: number } | null>(null);

	function startMove(e: MouseEvent, req: ReqDef, path: string[]) {
		const r = (e.currentTarget as HTMLElement).getBoundingClientRect();
		moving = { req, path, x: Math.min(r.left, window.innerWidth - 220), y: r.bottom + 4 };
	}

	function go(to: string[]) {
		if (moving && onmove) onmove(moving.req, moving.path, to);
		moving = null;
	}

	/** Rename inline: folder yang sedang diedit menyimpan input di barisnya sendiri. */
	let renaming = $state<Folder | null>(null);
	let renameDraft = $state('');
	let renameEl = $state<HTMLInputElement | null>(null);

	// Fokus + seleksi setelah input terpasang. `autofocus` dilarang aturan a11y.
	$effect(() => {
		if (renaming) renameEl?.select();
	});

	function beginRename(f: Folder) {
		renaming = f;
		renameDraft = f.name;
	}

	function commitRename(f: Folder, path: string[]) {
		if (renaming !== f) return;
		renaming = null;
		onrenamefolder?.(f, path, renameDraft);
	}

	/**
	 * Seleksi banyak request. Shift+klik menandai rentang dari jangkar terakhir, Ctrl/Cmd+klik
	 * menambah/mencabut satu baris. Aksi massal memakai daftar ini, bukan tab yang terbuka.
	 */
	let marked = $state<string[]>([]);
	let anchorId = $state<string | null>(null);

	/** Semua request dalam urutan tampil, untuk menghitung rentang shift+klik. */
	const flatOrder = $derived.by(() => {
		const out: { r: ReqDef; path: string[] }[] = [];
		const walk = (list: ReqDef[], path: string[]) => {
			for (const r of list) out.push({ r, path });
		};
		const walkFolders = (folders: Folder[], path: string[]) => {
			for (const f of folders) {
				walk(f.requests, [...path, f.name]);
				walkFolders(f.folders, [...path, f.name]);
			}
		};
		walk(collection.requests, []);
		walkFolders(collection.folders, []);
		return out;
	});

	const markedItems = $derived(flatOrder.filter((x) => marked.includes(x.r.id)));

	function toggleMark(r: ReqDef, e: MouseEvent) {
		if (e.shiftKey && anchorId) {
			const ids = flatOrder.map((x) => x.r.id);
			const a = ids.indexOf(anchorId);
			const b = ids.indexOf(r.id);
			if (a >= 0 && b >= 0) {
				const [from, to] = a <= b ? [a, b] : [b, a];
				marked = [...new Set([...marked, ...ids.slice(from, to + 1)])];
				return;
			}
		}
		marked = marked.includes(r.id) ? marked.filter((id) => id !== r.id) : [...marked, r.id];
		anchorId = r.id;
	}

	function clearMarks() {
		marked = [];
		anchorId = null;
	}

	/** Menu pindah untuk seleksi: satu entri per folder, plus akar koleksi. */
	let movingMany = $state<{ x: number; y: number } | null>(null);

	function startMoveMany(e: MouseEvent) {
		const r = (e.currentTarget as HTMLElement).getBoundingClientRect();
		movingMany = { x: Math.min(r.left, window.innerWidth - 220), y: r.bottom + 4 };
	}

	function moveManyTo(to: string[]) {
		onmovemany?.(markedItems, to);
		movingMany = null;
		clearMarks();
	}

	/** Rename request: pola sama dengan folder, input menggantikan barisnya. */
	let renamingReq = $state<ReqDef | null>(null);
	let reqRenameDraft = $state('');
	let reqRenameEl = $state<HTMLInputElement | null>(null);

	$effect(() => {
		if (renamingReq) reqRenameEl?.select();
	});

	function beginRenameReq(r: ReqDef) {
		renamingReq = r;
		reqRenameDraft = r.name;
	}

	function commitRenameReq(r: ReqDef, path: string[]) {
		if (renamingReq !== r) return;
		renamingReq = null;
		onrenamerequest?.(r, path, reqRenameDraft);
	}
</script>

{#snippet req(r: ReqDef, depth: number, path: string[])}
	<div class="group flex items-center">
		{#if renamingReq === r}
			<input
				class="mx-1 min-w-0 flex-1 rounded border border-edge bg-bg px-1 py-0.5 text-[11px]"
				bind:value={reqRenameDraft}
				bind:this={reqRenameEl}
				maxlength="100"
				aria-label="Nama request"
				onblur={() => commitRenameReq(r, path)}
				onkeydown={(e) => {
					if (e.key === 'Enter') commitRenameReq(r, path);
					if (e.key === 'Escape') renamingReq = null;
				}}
			/>
		{:else}
			<button
				class="row {activeId === r.id && !marked.includes(r.id) ? 'row-on' : ''} {marked.includes(r.id)
					? 'row-mark'
					: ''}"
				style="padding-left: {depth * 12 + 10}px"
				onclick={(e) => {
					// Shift/Ctrl/Cmd = pilih, bukan buka. Klik biasa tetap membuka tab.
					if (e.shiftKey || e.metaKey || e.ctrlKey) {
						e.preventDefault();
						toggleMark(r, e);
						return;
					}
					onopen(r);
				}}
				ondblclick={() => onrenamerequest && beginRenameReq(r)}
				title={onrenamerequest
					? 'Klik dua kali untuk ganti nama · Shift/Ctrl+klik untuk menandai'
					: 'Shift/Ctrl+klik untuk menandai'}
				aria-pressed={marked.includes(r.id)}
				aria-current={activeId === r.id ? 'true' : undefined}
			>
				{#if marked.includes(r.id)}
					<span class="flex-none text-[10px] text-accent" aria-hidden="true">✓</span>
				{/if}
				<span class="badge-method {METHOD_STYLE[r.method] ?? METHOD_STYLE.GET}">{r.method}</span>
				<span class="truncate">{r.name}</span>
			</button>
		{/if}
		{#if onmove}
			<button
				class="mr-1 flex-none rounded px-1 text-dim opacity-0 group-hover:opacity-100 hover:text-accent focus:opacity-100"
				title="Pindahkan {r.name} ke folder lain"
				aria-label="Pindahkan request {r.name}"
				onclick={(e) => startMove(e, r, path)}>⇢</button
			>
		{/if}
		{#if ondelete}
			<button
				class="mr-1 flex-none rounded px-1 text-dim opacity-0 group-hover:opacity-100 hover:text-danger focus:opacity-100"
				title="Hapus {r.name}"
				aria-label="Hapus request {r.name}"
				onclick={() => ondelete(r, path)}
				>×</button
			>
		{/if}
	</div>
{/snippet}

{#snippet folderhead(f: Folder, depth: number, path: string[])}
	<div class="group flex items-center">
		{#if renaming === f}
			<input
				class="mx-1 min-w-0 flex-1 rounded border border-edge bg-bg px-1 py-0.5 text-[11px]"
				bind:value={renameDraft}
				bind:this={renameEl}
				aria-label="Nama folder"
				onblur={() => commitRename(f, path)}
				onkeydown={(e) => {
					if (e.key === 'Enter') commitRename(f, path);
					if (e.key === 'Escape') renaming = null;
				}}
			/>
		{:else}
			<button
				class="row row-folder"
				style="padding-left: {depth * 12 + 10}px"
				onclick={() => (open[f.id] = !open[f.id])}
				ondblclick={() => onrenamefolder && beginRename(f)}
				aria-expanded={open[f.id] ?? true}
			>
				<span class="chev" aria-hidden="true">{open[f.id] === false ? '▸' : '▾'}</span>
				<span class="truncate">{f.name}</span>
				{#if (f.headers?.length ?? 0) || (f.auth && f.auth.type !== 'inherit')}
					<span class="flex-none rounded px-1 text-[9px] text-accent" title="Folder ini punya header/auth sendiri">h</span>
				{/if}
				<span class="ml-auto flex-none text-[10px] tabular-nums text-faint">{countAll(f)}</span>
			</button>
			{#if onscopefolder}
				<button
					class="flex-none rounded px-1 text-dim opacity-0 group-hover:opacity-100 hover:text-accent focus:opacity-100"
					title="Header & auth folder {f.name}"
					aria-label="Setelan folder {f.name}"
					onclick={() => onscopefolder([...path, f.name])}>⚙</button
				>
			{/if}
			{#if onaddfolder}
				<button
					class="flex-none rounded px-1 text-dim opacity-0 group-hover:opacity-100 hover:text-accent focus:opacity-100"
					title="Folder baru di dalam {f.name}"
					aria-label="Folder baru di dalam {f.name}"
					onclick={() => onaddfolder([...path, f.name])}>+</button
				>
			{/if}
			{#if ondeletefolder}
				<button
					class="mr-1 flex-none rounded px-1 text-dim opacity-0 group-hover:opacity-100 hover:text-danger focus:opacity-100"
					title="Hapus folder {f.name} beserta isinya"
					aria-label="Hapus folder {f.name}"
					onclick={() => ondeletefolder(f.name, path, countAll(f))}
					>×</button
				>
			{/if}
		{/if}
	</div>

{/snippet}

{#snippet folder(f: Folder, depth: number, path: string[])}
	{@render folderhead(f, depth, path)}
	{#if open[f.id] !== false}
		{#each f.folders as sub (sub.id)}
			{@render folder(sub, depth + 1, [...path, f.name])}
		{/each}
		{#each f.requests as r (r.id)}
			{@render req(r, depth + 1, [...path, f.name])}
		{/each}
	{/if}
{/snippet}

{#snippet hitreq(r: ReqDef, path: string[])}
	<div class="group flex items-center">
		<button
			class="row {activeId === r.id && !marked.includes(r.id) ? 'row-on' : ''} {marked.includes(r.id)
				? 'row-mark'
				: ''}"
			onclick={(e) => {
				if (e.shiftKey || e.metaKey || e.ctrlKey) {
					e.preventDefault();
					toggleMark(r, e);
					return;
				}
				onopen(r);
			}}
			title={path.length ? `Di ${path.join(' / ')}` : 'Di akar koleksi'}
			aria-pressed={marked.includes(r.id)}
			aria-current={activeId === r.id ? 'true' : undefined}
		>
			{#if marked.includes(r.id)}
				<span class="flex-none text-[10px] text-accent" aria-hidden="true">✓</span>
			{/if}
			<span class="badge-method {METHOD_STYLE[r.method] ?? METHOD_STYLE.GET}">{r.method}</span>
			<span class="min-w-0 flex-1">
				<span class="block truncate">{r.name}</span>
				<span class="block truncate text-[10px] text-dim"
					>{path.length ? path.join(' / ') + ' / ' : ''}{r.url}</span
				>
			</span>
		</button>
		{#if onmove}
			<button
				class="mr-1 flex-none rounded px-1 text-dim opacity-0 group-hover:opacity-100 hover:text-accent focus:opacity-100"
				title="Pindahkan {r.name} ke folder lain"
				aria-label="Pindahkan request {r.name}"
				onclick={(e) => startMove(e, r, path)}>⇢</button
			>
		{/if}
		{#if ondelete}
			<button
				class="mr-1 flex-none rounded px-1 text-dim opacity-0 group-hover:opacity-100 hover:text-danger focus:opacity-100"
				title="Hapus {r.name}"
				aria-label="Hapus request {r.name}"
				onclick={() => ondelete(r, path)}>×</button
			>
		{/if}
	</div>
{/snippet}

<nav class="h-full overflow-y-auto pb-12" aria-label="Koleksi">
	<div class="sticky top-0 z-10 flex gap-1.5 bg-sidebar px-2.5 pb-2 pt-2.5 shadow-[0_1px_0_var(--color-edge)]">
		<div class="relative min-w-0 flex-1">
			<span class="pointer-events-none absolute left-2 top-1/2 -translate-y-1/2 text-[11px] text-faint"
				aria-hidden="true">⌕</span
			>
			<input
				bind:this={searchEl}
				class="field w-full py-1 pl-6 pr-2"
				bind:value={query}
				placeholder="Cari endpoint…  (⌘K)"
				spellcheck="false"
				aria-label="Cari di koleksi"
				onkeydown={(e) => {
					// Enter membuka hasil pertama: lebih cepat daripada mengarahkan ke baris.
					if (e.key === 'Enter') {
						const first = hitGroups.flatMap((g) => g.reqs.map((r) => ({ r, path: g.path })))[0];
						if (first) onopen(first.r);
					}
					if (e.key === 'Escape') query = '';
				}}
			/>
		</div>
		{#if onaddfolder}
			<button
				class="btn flex-none px-2"
				title="Buat folder baru di akar koleksi"
				aria-label="+ Folder"
				onclick={() => onaddfolder?.([])}
			>
				<span class="text-[13px] leading-none" aria-hidden="true">＋</span>
				Folder
			</button>
		{/if}
	</div>

{#if marked.length > 0}
	<div
		class="sticky top-[52px] z-10 mx-2 mb-1 flex items-center gap-1.5 rounded-lg border border-accent/40 bg-accent-soft px-2 py-1.5 shadow-lg"
		role="region"
		aria-label="Aksi untuk {marked.length} request terpilih"
	>
		<span class="text-[11px] text-ink">{marked.length} dipilih</span>
		<button class="btn ml-auto px-2 py-0.5" onclick={startMoveMany}>⇢ Pindah…</button>
		{#if ondeletemany}
			<button
				class="btn btn-danger px-2 py-0.5"
				onclick={() => {
					ondeletemany(markedItems);
					clearMarks();
				}}>Hapus</button
			>
		{/if}
		<button class="icon-btn" aria-label="Batalkan pilihan" title="Batalkan pilihan" onclick={clearMarks}
			>×</button
		>
	</div>
{/if}

	{#if query.trim()}
		{#if hitGroups.length === 0}
			<div class="empty">
				<span>
					Tidak ada yang cocok dengan<br /><span class="font-mono text-ink">"{query.trim()}"</span>
				</span>
			</div>
		{:else}
			<p class="px-3 pb-1.5 text-[10.5px] text-faint">
				{hitCount} request · {hitGroups.length} folder
			</p>
			{#each hitGroups as g (g.path.join('/') + (g.folder?.id ?? 'root'))}
				{#if g.folder}
					<!-- folderhead menerima path INDUK (dia menambahkan f.name sendiri). -->
					{@render folderhead(g.folder, 0, g.path.slice(0, -1))}
				{/if}
				<div class={g.folder ? 'pl-3' : ''}>
					{#each g.reqs as r (r.id)}
						{@render hitreq(r, g.path)}
					{/each}
					{#if g.reqs.length === 0}
						<p class="px-3 pb-1 text-[10.5px] text-faint">Folder ini belum punya request.</p>
					{/if}
				</div>
			{/each}
		{/if}
	{:else}
		{#each collection.requests as r (r.id)}
			{@render req(r, 0, [])}
		{/each}
		{#each collection.folders as f (f.id)}
			{@render folder(f, 0, [])}
		{/each}
		{#if collection.requests.length === 0 && collection.folders.length === 0}
			<div class="empty gap-3">
				<span>
					Koleksi ini kosong.<br />Buat folder lalu tambahkan request di dalamnya.
				</span>
				{#if onaddfolder}
					<button class="btn" onclick={() => onaddfolder?.([])}>+ Folder pertama</button>
				{/if}
			</div>
		{/if}
	{/if}


</nav>

{#if movingMany}
	<button
		class="fixed inset-0 z-20 cursor-default"
		aria-label="Tutup menu pindah"
		onclick={() => (movingMany = null)}></button
	>
	<div
		class="fixed z-30 max-h-72 w-52 overflow-y-auto rounded border border-edge bg-panel py-1 shadow-2xl"
		style="left: {movingMany.x}px; top: {movingMany.y}px"
		role="menu"
		aria-label="Pindahkan {marked.length} request"
	>
		{#each allFolders as f (f.label)}
			<button
				class="block w-full truncate px-2 py-1 text-left text-[11px] hover:bg-white/10"
				role="menuitem"
				onclick={() => moveManyTo(f.path)}>{f.label}</button
			>
		{:else}
			<p class="px-2 py-1 text-[11px] text-dim">Belum ada folder.</p>
		{/each}
		<button
			class="mt-1 block w-full border-t border-edge px-2 py-1 text-left text-[11px] hover:bg-white/10"
			role="menuitem"
			onclick={() => moveManyTo([])}>↑ Akar koleksi</button
		>
	</div>
{/if}

{#if moving}
	<!-- Backdrop transparan: klik di mana pun menutup menu. -->
	<button
		class="fixed inset-0 z-20 cursor-default"
		aria-label="Tutup menu pindah"
		onclick={() => (moving = null)}></button
	>
	<div
		class="fixed z-30 max-h-72 w-52 overflow-y-auto rounded border border-edge bg-panel py-1 shadow-2xl"
		style="left: {moving.x}px; top: {moving.y}px"
		role="menu"
		aria-label="Pindahkan {moving.req.name}"
	>
		{#each allFolders as f (f.label)}
			<button
				class="block w-full truncate px-2 py-1 text-left text-[11px] hover:bg-white/10 disabled:opacity-40"
				role="menuitem"
				disabled={f.path.join('/') === moving.path.join('/')}
				onclick={() => go(f.path)}>{f.label}</button
			>
		{:else}
			<p class="px-2 py-1 text-[11px] text-dim">Belum ada folder.</p>
		{/each}
		{#if moving.path.length}
			<button
				class="mt-1 block w-full border-t border-edge px-2 py-1 text-left text-[11px] hover:bg-white/10"
				role="menuitem"
				onclick={() => go([])}>↑ Akar koleksi</button
			>
		{/if}
	</div>
{/if}

<style>
	.row {
		display: flex;
		align-items: center;
		gap: 7px;
		width: 100%;
		padding: 5px 10px;
		margin: 0 4px;
		border: 0;
		border-radius: var(--radius-sm);
		background: none;
		color: var(--color-dim);
		font: inherit;
		font-size: 12px;
		text-align: left;
		cursor: pointer;
		transition:
			background-color 120ms ease,
			color 120ms ease;
	}
	.row:hover {
		background: color-mix(in srgb, var(--color-ink) 7%, transparent);
		color: var(--color-ink);
	}
	/* Active endpoint: readable at a glance without turning the tree into a stripe of color. */
	.row-on,
	.row-on:hover {
		background: var(--color-accent-soft);
		box-shadow: inset 2px 0 0 var(--color-accent);
		color: var(--color-ink);
	}
	/* Baris yang ditandai untuk aksi massal: jelas beda dari tab aktif, tetap terbaca. */
	.row-mark,
	.row-mark:hover {
		background: color-mix(in srgb, var(--color-accent) 30%, transparent);
		box-shadow: inset 2px 0 0 var(--color-accent);
		color: var(--color-ink);
	}
	.row-folder {
		font-weight: 600;
		color: var(--color-ink);
	}
	.chev {
		width: 10px;
		flex: none;
		font-size: 9px;
		color: var(--color-faint);
	}
</style>
