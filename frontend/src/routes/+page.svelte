<script lang="ts">
	import {
		app,
		activeEnv,
		activeRequest,
		addRequest,
		boot,
		closeAllTabs,
		closeTab,
		openRequest,
		persist,
		saveCollection
	} from '#lib/state.svelte';
	import { scriptApi, sendRequest } from '#lib/api';
	import { chainFor, describeAuth, resolveInherited } from '#lib/scope';
	import { METHODS } from '#lib/types';
	import type { Result } from '#lib/types';
	import Sidebar from '#lib/components/Sidebar.svelte';
	import BodyEditor from '#lib/components/BodyEditor.svelte';
	import AuthEditor from '#lib/components/AuthEditor.svelte';
	import ResponsePane from '#lib/components/ResponsePane.svelte';
	import AuthGate from '#lib/components/AuthGate.svelte';

	import ShareDialog from '#lib/components/ShareDialog.svelte';
	import ScriptEditor from '#lib/components/ScriptEditor.svelte';
	import ScriptResults from '#lib/components/ScriptResults.svelte';
	import RunnerDialog from '#lib/components/RunnerDialog.svelte';
	import VersionHistory from '#lib/components/VersionHistory.svelte';
	import VarInput from '#lib/components/VarInput.svelte';

	let ready = $state(false);
	let sharing = $state(false);
	let running = $state(false);
	let history = $state(false);
	let editorTab = $state<'params' | 'headers' | 'auth' | 'body' | 'scripts'>('params');

	// Sidebar width is a preference, not state: keep it across reloads, clamped so the
	// splitter can never hide the panel or eat the editor.
	const MIN_SIDEBAR = 200;
	const MAX_SIDEBAR = 640;
	let sidebarWidth = $state(
		Math.min(
			MAX_SIDEBAR,
			Math.max(MIN_SIDEBAR, Number(localStorage.getItem('postmin.sidebar') ?? 288) || 288)
		)
	);
	let dragging = $state(false);

	// Tinggi area response (persen dari kolom editor). Disimpan seperti lebar sidebar: ini
	// preferensi, bukan state; diklem supaya editor dan response tidak pernah hilang.
	const MIN_RESPONSE = 15;
	const MAX_RESPONSE = 85;
	let responseHeight = $state(
		Math.min(
			MAX_RESPONSE,
			Math.max(MIN_RESPONSE, Number(localStorage.getItem('postmin.response')) || 55)
		)
	);
	let draggingResponse = $state(false);

	// Mobile: the sidebar becomes an overlay drawer instead of a column.
	let drawer = $state(false);

	function startResize(e: PointerEvent) {
		dragging = true;
		(e.currentTarget as HTMLElement).setPointerCapture(e.pointerId);
	}
	function onResize(e: PointerEvent) {
		if (!dragging) return;
		sidebarWidth = Math.min(MAX_SIDEBAR, Math.max(MIN_SIDEBAR, e.clientX));
	}
	function endResize() {
		if (!dragging) return;
		dragging = false;
		localStorage.setItem('postmin.sidebar', String(sidebarWidth));
	}

	/** Splitter horizontal: persen dari tinggi kolom, bukan piksel, supaya ikut resize. */
	let editorCol = $state<HTMLElement | null>(null);

	function startResponseResize(e: PointerEvent) {
		draggingResponse = true;
		(e.currentTarget as HTMLElement).setPointerCapture(e.pointerId);
	}
	function onResponseResize(e: PointerEvent) {
		if (!draggingResponse || !editorCol) return;
		const box = editorCol.getBoundingClientRect();
		const pct = ((box.bottom - e.clientY) / box.height) * 100;
		responseHeight = Math.min(MAX_RESPONSE, Math.max(MIN_RESPONSE, Math.round(pct)));
	}
	function endResponseResize() {
		if (!draggingResponse) return;
		draggingResponse = false;
		localStorage.setItem('postmin.response', String(responseHeight));
	}

	const tab = $derived(activeRequest());
	const result = $derived(tab ? (app.results[tab.id] ?? null) : null);
	const testRun = $derived(tab ? (app.tests[tab.id] ?? null) : null);
	const sending = $derived(tab ? (app.sending[tab.id] ?? false) : false);

	/**
	 * Rantai warisan untuk tab aktif: koleksi → folder… Folder ikut menyumbang header/auth,
	 * jadi server perlu seluruh rantai, bukan hanya koleksi.
	 */
	const chain = $derived(tab ? chainFor(app.collection, tab.id) : []);
	const inherited = $derived(resolveInherited(chain));
	/** Header warisan yang belum dimatikan di request ini. */
	const inheritedOn = $derived(
		inherited.headers.filter(
			(h) => !(tab?.disabled_headers ?? []).some((d) => d.trim().toLowerCase() === h.name.trim().toLowerCase())
		)
	);
	let testing = $state(false);

	const queryPairs = $derived.by(() => {
		if (!tab) return [];
		const q = tab.url.split('?')[1] ?? '';
		return q
			.split('&')
			.filter(Boolean)
			.map((kv) => {
				const i = kv.indexOf('=');
				return i === -1 ? [kv, ''] : [kv.slice(0, i), kv.slice(i + 1)];
			});
	});

	const missing = $derived(result?.meta?.missing_vars ?? []);
	const urlVars = $derived.by(() => {
		if (!tab) return [];
		return [...tab.url.matchAll(/\{\{([^}]+)\}\}/g)].map((m) => m[1].trim());
	});

	function setQuery(i: number, k: string, v: string) {
		if (!tab) return;
		const next = queryPairs.map((p, idx) =>
			idx === i ? [k, v] : [p[0], p[1]]
		);
		rebuildUrl(next);
	}
	function addQuery() {
		rebuildUrl([...queryPairs, ['', '']]);
	}
	function removeQuery(i: number) {
		rebuildUrl(queryPairs.filter((_, idx) => idx !== i));
	}
	function rebuildUrl(pairs: string[][]) {
		if (!tab) return;
		const base = tab.url.split('?')[0];
		const q = pairs
			.filter(([k]) => k.trim() !== '')
			.map(([k, v]) => (v === '' ? k : `${k}=${v}`))
			.join('&');
		tab.url = q ? `${base}?${q}` : base;
		persist(tab);
	}

	async function send() {
		if (!tab || app.sending[tab.id]) return;
		persist(tab);
		app.sending[tab.id] = true;
		app.tests[tab.id] = { tests: [], logs: [], set: {}, unset: [], error: null };
		try {
			const r = await sendRequest(tab, activeEnv().vars, app.wsId ?? undefined, {
				// Hanya yang tidak di-uncheck: penyaringan dilakukan di sini karena browser yang
				// tahu rantai folder-nya, bukan server.
				headers: inheritedOn.map((h) => [h.name, h.value] as [string, string]),
				auth: inherited.auth.auth,
				headers_enabled: true,
				auth_enabled: true
			});
			app.results[tab.id] = r;
			// Variables a pre-request script set become real environment values, immediately
			// usable by the next request in this session. Secret values never come back from
			// the server, so they are left untouched (the env keeps its own copy).
			const env = activeEnv();
			for (const [k, v] of Object.entries(r.script?.set ?? {})) {
				if (r.script?.masked?.includes(k)) continue;
				env.vars[k] = { ...env.vars[k], value: v };
			}
			for (const k of r.script?.unset ?? []) delete env.vars[k];

			// Post-response tests run in the sandbox on the response the browser holds.
			if ((tab.tests ?? '').trim()) await runTests(tab.id, r, tab.tests ?? '');
		} finally {
			app.sending[tab.id] = false;
		}
	}

	/** Runs the tab's `tests` script against a response we already have. */
	async function runTests(id: string, r: Result, script: string) {
		if (!script.trim() || r.error) return;
		testing = true;
		try {
			const headers: Record<string, string> = {};
			for (const [k, v] of r.headers) headers[k] = v;
			app.tests[id] = await scriptApi.run({
				script,
				method: tab?.method ?? 'GET',
				url: tab?.url ?? '',
				status: r.status,
				headers,
				body: r.body,
				ms: r.total_ms,
				vars: activeEnv().vars,
				workspace_id: app.wsId ?? undefined
			});
			// A test script may also set variables for the next request.
			const env = activeEnv();
			for (const [k, v] of Object.entries(app.tests[id].set ?? {})) {
				env.vars[k] = { ...env.vars[k], value: v };
			}
			for (const k of app.tests[id].unset ?? []) delete env.vars[k];
		} catch (e) {
			app.tests[id] = {
				tests: [],
				logs: [],
				set: {},
				unset: [],
				error: e instanceof Error ? e.message : String(e)
			};
		} finally {
			testing = false;
		}
	}

	function onKey(e: KeyboardEvent) {
		if ((e.metaKey || e.ctrlKey) && e.key === 'Enter') {
			e.preventDefault();
			send();
		}
		if ((e.metaKey || e.ctrlKey) && e.key === 's') {
			e.preventDefault();
			saveCollection();
		}
	}

	function addHeader() {
		if (tab) tab.headers = [...tab.headers, ['', '']];
	}
	function removeHeader(i: number) {
		if (tab) tab.headers = tab.headers.filter((_: [string, string], idx: number) => idx !== i);
	}
	/** Checkbox header warisan: menulis ke `disabled_headers`, bukan menghapus dari induk. */
	function toggleInheritedHeader(name: string, on: boolean) {
		if (!tab) return;
		const key = name.trim().toLowerCase();
		const now = (tab.disabled_headers ?? []).filter((d) => d.trim().toLowerCase() !== key);
		tab.disabled_headers = on ? now : [...now, name];
		persist(tab);
	}

	const CONFIG_TABS = $derived(
		tab
			? [
					{ id: 'params', label: 'Params', count: queryPairs.length, mark: false },
					{ id: 'headers', label: 'Headers', count: tab.headers.length, mark: false },
					{
						id: 'auth',
						label: 'Auth',
						count: 0,
						mark: tab.auth.type !== 'none'
					},
					{ id: 'body', label: 'Body', count: 0, mark: tab.body.type !== 'none' },
					{
						id: 'scripts',
						label: 'Scripts',
						count: 0,
						mark: !!((tab.pre_request_script ?? '') || (tab.tests ?? ''))
					}
				]
			: []
	);

	const methodTone: Record<string, string> = {
		GET: 'text-success',
		POST: 'text-warn',
		PUT: 'text-accent',
		PATCH: 'text-violet',
		DELETE: 'text-danger',
		HEAD: 'text-dim',
		OPTIONS: 'text-dim'
	};

	$effect(() => {
		window.addEventListener('keydown', onKey);
		boot().finally(() => (ready = true));
		return () => window.removeEventListener('keydown', onKey);
	});
</script>

{#if !ready}
	<div class="grid h-dvh place-items-center gap-3 bg-bg">
		<div class="flex items-center gap-2.5 text-dim">
			<span class="size-4 animate-spin rounded-full border-2 border-edge-strong border-t-accent"></span>
			<span class="text-xs">memuat…</span>
		</div>
	</div>
{:else if !app.user}
	<AuthGate />
{:else}
	<!-- Sidebar + splitter; di layar kecil sidebar jadi drawer lewat kelas fixed/absolute. -->
	<div class="relative flex h-dvh overflow-hidden bg-bg">
		{#if drawer}
			<button
				class="fixed inset-0 z-30 bg-black/60 md:hidden"
				aria-label="Tutup panel"
				onclick={() => (drawer = false)}></button
			>
		{/if}
		<div
			class="z-40 flex-none {drawer
				? 'fixed inset-y-0 left-0 shadow-2xl md:static md:shadow-none'
				: 'hidden md:flex'}"
		>
			<Sidebar
				onopen={(r) => {
					openRequest(r);
					drawer = false;
				}}
				onshare={() => (sharing = true)}
				onrun={() => (running = true)}
				onhistory={() => (history = true)}
				onclose={() => (drawer = false)}
				width={sidebarWidth}
			/>
		</div>
		<!-- Splitter: pointer capture keeps the drag alive over the editor.
		     Double click resets, which is the fastest way back from a bad width. -->
		<button
			type="button"
			aria-label="Ubah lebar panel kiri ({sidebarWidth} piksel)"
			title="Geser untuk mengubah lebar panel, klik dua kali untuk reset"
			class="group relative hidden w-1.5 flex-none cursor-col-resize border-0 bg-transparent p-0 transition-colors hover:bg-accent/50 md:block {dragging
				? 'bg-accent/70'
				: ''}"
			onpointerdown={startResize}
			onpointermove={onResize}
			onpointerup={endResize}
			onpointercancel={endResize}
			ondblclick={() => {
				sidebarWidth = 288;
				localStorage.setItem('postmin.sidebar', '288');
			}}
			onkeydown={(e) => {
				if (e.key === 'ArrowLeft' || e.key === 'ArrowRight') {
					e.preventDefault();
					const next = sidebarWidth + (e.key === 'ArrowLeft' ? -24 : 24);
					sidebarWidth = Math.min(MAX_SIDEBAR, Math.max(MIN_SIDEBAR, next));
					localStorage.setItem('postmin.sidebar', String(sidebarWidth));
				}
			}}
		></button>
		{#if sharing}
			<ShareDialog onclose={() => (sharing = false)} />
		{/if}
		{#if running}
			<RunnerDialog onclose={() => (running = false)} />
		{/if}
		{#if history}
			<VersionHistory onclose={() => (history = false)} />
		{/if}

		<main class="flex min-w-0 flex-1 flex-col overflow-hidden">
			<!-- Request tabs, browser style: method dot, name, close, then + -->
			<div
				class="flex flex-none items-stretch overflow-x-auto border-b border-edge bg-panel/40"
				aria-label="Request terbuka"
			>
				<button
					class="icon-btn my-auto ml-2 flex-none md:hidden"
					aria-label="Buka panel koleksi"
					onclick={() => (drawer = true)}>☰</button
				>
				{#each app.tabs as t (t.id)}
					{@const on = app.activeId === t.id}
					<div
						class="group relative flex flex-none items-center gap-1.5 border-r border-edge/70 pl-3 pr-1.5 transition-colors {on
							? 'bg-bg'
							: 'text-dim hover:bg-white/[0.03]'}"
					>
						{#if on}
							<!-- Active indicator: a hairline in the brand color, not a full border. -->
							<span class="absolute inset-x-0 top-0 h-0.5 bg-accent" aria-hidden="true"></span>
						{/if}
						<span
							class="size-1.5 flex-none rounded-full {methodTone[t.method] ?? 'text-dim'} bg-current"
							title={t.method}
							aria-hidden="true"
						></span>
						<button
							class="max-w-40 truncate py-2.5 text-[12px] {on ? 'font-medium text-ink' : ''}"
							aria-pressed={on}
							onclick={() => (app.activeId = t.id)}>{t.name}</button
						>
						<button
							class="icon-btn flex-none opacity-0 group-hover:opacity-100 focus-visible:opacity-100"
							aria-label="Tutup {t.name}"
							onclick={() => closeTab(t.id)}>×</button
						>
					</div>
				{/each}
				<button
					class="icon-btn my-auto ml-1.5 flex-none"
					onclick={addRequest}
					aria-label="Request baru"
					title="Request baru"
					>+</button
				>
				{#if app.tabs.length > 1}
					<button
						class="ml-auto flex-none px-3 text-[11px] text-dim transition-colors hover:text-ink"
						onclick={closeAllTabs}
						title="Tutup semua tab"
						aria-label="Tutup semua tab">Tutup semua</button
					>
				{/if}
			</div>

			{#if tab}
				<!-- Request builder: method + URL + Send, one row. -->
				<div class="flex flex-none items-center gap-2 border-b border-edge bg-panel/30 px-3 py-2">
					<div class="relative flex-none">
						<select
							class="appearance-none rounded-md border border-edge bg-panel-2 py-2 pl-3 pr-7 font-mono text-[11.5px] font-bold {methodTone[
								tab.method
							] ?? 'text-ink'} transition-colors hover:border-edge-strong focus:border-accent focus:outline-none"
							bind:value={tab.method}
							onchange={() => persist(tab)}
							aria-label="HTTP method"
						>
							{#each METHODS as m (m)}<option value={m} class="text-ink">{m}</option>{/each}
						</select>
						<span class="pointer-events-none absolute right-2 top-1/2 -translate-y-1/2 text-[9px] text-faint"
							>▾</span
						>
					</div>
					<VarInput
						class="flex-1 {missing.length ? 'ring-1 ring-warn/60 rounded-md' : ''}"
						bind:value={tab.url}
						onchange={() => persist(tab)}
						placeholder="https://api.example.com/users"
						label="URL"
					/>
					<button
						class="btn btn-primary min-w-24 px-4 py-2"
						onclick={send}
						disabled={sending}
						title="Kirim request (⌘/Ctrl + Enter)"
					>
						{#if sending}
							<span
								class="size-3 animate-spin rounded-full border-2 border-white/40 border-t-white"
							></span>
							Mengirim…
						{:else}
							Send
						{/if}
					</button>
				</div>

				{#if missing.length}
					<p
						class="flex flex-none items-start gap-2 border-b border-warn/25 bg-warn-soft px-3 py-1.5 text-[11px] text-warn"
						role="status"
					>
						<span aria-hidden="true">⚠</span>
						<span>
							Variabel tidak terdefinisi: <span class="font-mono">{missing.join(', ')}</span>. Tambahkan di
							tab Env.
						</span>
					</p>
				{/if}

				<!-- Editor (config) above, response below: the split that matches how the
				     request is read (what I send -> what came back). -->
				<div
					bind:this={editorCol}
					class="grid min-h-0 flex-1"
					style="grid-template-rows: minmax(0, {100 - responseHeight}fr) 6px minmax(0, {responseHeight}fr)"
				>
					<div class="flex min-h-0 flex-col border-b border-edge">
						<div
							class="flex flex-none items-center gap-1 overflow-x-auto border-b border-edge bg-panel/20 px-2 py-1.5"
							role="tablist"
							aria-label="Konfigurasi request"
						>
							{#each CONFIG_TABS as t (t.id)}
								<button
									class="tab {editorTab === t.id ? 'tab-on' : ''}"
									aria-pressed={editorTab === t.id}
									onclick={() => (editorTab = t.id as typeof editorTab)}
								>
									{t.label}{#if t.count > 0}<span class="ml-1 tabular-nums opacity-70"
											>({t.count})</span
										>{/if}{#if t.mark}<span class="ml-1 text-accent" aria-label="terisi">•</span>{/if}
								</button>
							{/each}
							<span class="ml-auto hidden flex-none pr-1 text-[10.5px] text-faint sm:block">
								⌘/Ctrl + Enter untuk kirim
							</span>
						</div>

						{#if editorTab === 'params'}
							<div class="min-h-0 flex-1 overflow-auto p-2.5">
								{#if queryPairs.length === 0}
									<div class="empty">
										<span>
											Belum ada parameter query.<br />Tambahkan key/value, atau tulis langsung di URL.
										</span>
									</div>
								{:else}
									<div class="mb-1 flex gap-1.5 pl-6 pr-7">
										<span class="caption flex-1 uppercase">Key</span>
										<span class="caption flex-1 uppercase">Value</span>
									</div>
								{/if}
								{#each queryPairs as [k, v], i (i)}
									<div class="mb-1 flex items-center gap-1.5">
										<span
											class="w-5 flex-none text-center font-mono text-[10px] text-faint"
											aria-hidden="true">{i + 1}</span
										>
										<input
											class="field w-56"
											value={k}
											oninput={(e) => setQuery(i, e.currentTarget.value, v)}
											placeholder="key"
											spellcheck="false"
											aria-label="Key param {i + 1}"
										/>
										<VarInput
											class="flex-1"
											value={v}
											onchange={(next) => setQuery(i, k, next ?? v)}
											placeholder="value"
											label="Nilai param {k}"
										/>
										<button
											class="icon-btn flex-none"
											aria-label="Hapus param {k || i + 1}"
											onclick={() => removeQuery(i)}>×</button
										>
									</div>
								{/each}
								<button class="btn mt-1.5 ml-6" onclick={addQuery}>+ Param</button>
								{#if urlVars.length}
									<p class="mt-2 ml-6 text-[11px] text-dim">
										Variabel di URL: <span class="font-mono text-ink/80">{urlVars.join(', ')}</span>
									</p>
								{/if}
							</div>
						{:else if editorTab === 'headers'}
							<div class="min-h-0 flex-1 overflow-auto p-2.5">
								{#if inherited.headers.length}
									<div class="mb-3 rounded-lg border border-edge bg-panel-2/60 p-2">
										<p class="caption mb-1.5 uppercase">
											Warisan — {inherited.headers.length} header, {describeAuth(inherited.auth.auth)}
											{#if inherited.auth.from && inherited.auth.auth.type !== 'none'}
												<span class="text-faint">(dari {inherited.auth.from})</span>
											{/if}
										</p>
										{#each inherited.headers as h (h.name.toLowerCase())}
											{@const off = !inheritedOn.some((x) => x.name === h.name)}
											<label class="flex items-center gap-2 py-0.5 text-[11px]">
												<input
													type="checkbox"
													checked={!off}
													onchange={(e) => toggleInheritedHeader(h.name, e.currentTarget.checked)}
													aria-label="Pakai header warisan {h.name}"
												/>
												<span class="w-56 truncate font-mono {off ? 'text-faint line-through' : 'text-dim'}"
													>{h.name}</span
												>
												<span class="min-w-0 flex-1 truncate font-mono {off ? 'text-faint' : 'text-ink/80'}">{h.value}</span
												>
												<span class="flex-none text-[10px] text-faint">{h.from}</span>
											</label>
										{/each}
										<p class="mt-1 text-[10.5px] text-faint">
											Uncheck untuk tidak mengirim header itu dari request ini. Request di bawah juga
											ikut memakai pilihan ini.
										</p>
									</div>
								{/if}
								{#if tab.headers.length === 0}
									<div class="empty">
										<span>
											Belum ada header tambahan.<br />Header dasar (Host, User-Agent) diisi otomatis.
										</span>
									</div>
								{:else}
									<div class="mb-1 flex gap-1.5 pl-6 pr-7">
										<span class="caption w-56 uppercase">Header</span>
										<span class="caption flex-1 uppercase">Value</span>
									</div>
								{/if}
								{#each tab.headers as h, i (i)}
									<div class="mb-1 flex items-center gap-1.5">
										<span
											class="w-5 flex-none text-center font-mono text-[10px] text-faint"
											aria-hidden="true">{i + 1}</span
										>
										<input
											class="field w-56"
											bind:value={h[0]}
											onchange={() => persist(tab)}
											placeholder="Header-Name"
											spellcheck="false"
											aria-label="Nama header {i + 1}"
										/>
										<VarInput
											class="flex-1"
											bind:value={h[1]}
											onchange={() => persist(tab)}
											placeholder="value"
											label="Nilai header {h[0]}"
										/>
										<button
											class="icon-btn flex-none"
											aria-label="Hapus header {h[0] || i + 1}"
											onclick={() => removeHeader(i)}>×</button
										>
									</div>
								{/each}
								<button class="btn mt-1.5 ml-6" onclick={addHeader}>+ Header</button>
							</div>
						{:else if editorTab === 'auth'}
							<div class="flex min-h-0 flex-col">
								<AuthEditor auth={tab.auth} onchange={() => persist(tab)} />
								{#if tab.auth.type === 'inherit' || (tab.auth.type === 'none' && inherited.auth.auth.type !== 'none')}
									<p class="border-t border-edge px-3 py-2 text-[11px] text-dim">
										{#if tab.auth.type === 'inherit'}
											Efektif: <span class="text-ink">{describeAuth(inherited.auth.auth)}</span>
											<span class="text-faint">dari {inherited.auth.from}</span>
										{:else}
											Auth warisan ({describeAuth(inherited.auth.auth)} dari {inherited.auth.from})
											<span class="text-faint">dimatikan untuk request ini.</span>
										{/if}
									</p>
								{/if}
							</div>
						{:else if editorTab === 'body'}
							<BodyEditor request={tab} onchange={() => persist(tab)} />
						{:else}
							<ScriptEditor request={tab} onchange={() => persist(tab)} />
						{/if}
					</div>

					<!-- Splitter vertikal: geser untuk mengatur tinggi response, klik dua kali reset. -->
					<button
						type="button"
						aria-label="Ubah tinggi panel response ({responseHeight}%)"
						title="Geser untuk mengubah tinggi response, klik dua kali untuk reset"
						class="group relative w-full cursor-row-resize border-0 border-b border-edge bg-transparent p-0 transition-colors hover:bg-accent/50 {draggingResponse
							? 'bg-accent/70'
							: ''}"
						onpointerdown={startResponseResize}
						onpointermove={onResponseResize}
						onpointerup={endResponseResize}
						onpointercancel={endResponseResize}
						ondblclick={() => {
							responseHeight = 55;
							localStorage.setItem('postmin.response', '55');
						}}
						onkeydown={(e) => {
							// Keyboard: panah atas memperbesar response, panah bawah mengecilkan.
							if (e.key === 'ArrowUp' || e.key === 'ArrowDown') {
								e.preventDefault();
								const step = e.shiftKey ? 10 : 5;
								responseHeight = Math.min(
									MAX_RESPONSE,
									Math.max(MIN_RESPONSE, responseHeight + (e.key === 'ArrowUp' ? step : -step))
								);
								localStorage.setItem('postmin.response', String(responseHeight));
							}
						}}
					>
						<span
							class="pointer-events-none absolute left-1/2 top-1/2 h-0.5 w-10 -translate-x-1/2 -translate-y-1/2 rounded-full bg-edge-strong group-hover:bg-accent"
							aria-hidden="true"></span>
					</button>

					<div class="flex min-h-0 flex-col">
						<div class="min-h-0 flex-1">
							<ResponsePane {result} {sending} />
						</div>
						<ScriptResults
							{result}
							run={testRun}
							running={testing}
							onrun={() => tab && result && runTests(tab.id, result, tab.tests ?? '')}
						/>
					</div>
				</div>
			{:else}
				<div class="grid flex-1 place-items-center px-6">
					<div class="max-w-sm text-center">
						<p
							class="mx-auto mb-4 grid size-12 place-items-center rounded-xl border border-edge bg-panel text-lg text-dim shadow-lg"
							aria-hidden="true"
						>
							⇥
						</p>
						<p class="mb-1 text-[13px] font-medium">Belum ada tab terbuka.</p>
						<p class="mb-4 text-[11.5px] text-dim">
							Pilih endpoint di panel kiri, atau buat request baru.
						</p>
						<button class="btn btn-primary mx-auto" onclick={addRequest}>Buat request baru</button>
					</div>
				</div>
			{/if}
		</main>
	</div>
{/if}
