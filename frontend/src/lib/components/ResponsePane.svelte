<script lang="ts">
	import type { Result } from '../types';
	import JsonTree from './JsonTree.svelte';

	let { result, sending }: { result: Result | null; sending: boolean } = $props();

	type Tab = 'json' | 'tree' | 'raw' | 'headers';
	// JSON terformat adalah tampilan yang paling sering dibaca; default ke situ.
	let tab = $state<Tab>('json');
	let filter = $state('');
	/** Tree JSON sebagai kolom kiri panel response; bisa disembunyikan dari tab bar. */
	let sideTree = $state(true);

	// Di atas ~8 MB, JSON.parse di main thread mulai terasa; tampilkan mentah.
	const TREE_LIMIT = 8 * 1024 * 1024;

	const isJson = $derived(
		!!result &&
			(result.headers.some(([k, v]) => k === 'content-type' && v.includes('json')) ||
				/^\s*[[{]/.test(result.body.slice(0, 64)))
	);
	/** Tree hanya untuk JSON yang masih terjangkau diparse di main thread. */
	const treeOk = $derived(isJson && !!result && result.body.length <= TREE_LIMIT);

	/** Body yang sudah di-pretty-print 2 spasi; `ok: false` kalau bukan JSON valid. */
	const pretty = $derived.by(() => {
		try {
			return { ok: true, text: JSON.stringify(JSON.parse(result?.body ?? ''), null, 2) };
		} catch {
			return { ok: false, text: '' };
		}
	});

	const kb = (n: number) =>
		n < 1024
			? `${n} B`
			: n < 1048576
				? `${(n / 1024).toFixed(1)} kB`
				: `${(n / 1048576).toFixed(1)} MB`;

	/** Tone per status class, so 2xx/3xx/4xx/5xx read differently instead of one color. */
	function statusClass(s: number) {
		if (s === 0) return 'text-danger bg-danger-soft border-danger/30';
		if (s < 300) return 'text-success bg-success-soft border-success/30';
		if (s < 400) return 'text-info bg-info/10 border-info/25';
		if (s < 500) return 'text-warn bg-warn-soft border-warn/30';
		return 'text-danger bg-danger-soft border-danger/30';
	}

	let copied = $state(false);
	async function copy() {
		if (!result) return;
		await navigator.clipboard.writeText(result.body);
		copied = true;
		setTimeout(() => (copied = false), 1200);
	}

	function save() {
		if (!result) return;
		const url = URL.createObjectURL(new Blob([result.body]));
		const a = document.createElement('a');
		a.href = url;
		a.download = 'response.txt';
		a.click();
		URL.revokeObjectURL(url);
	}

	const visibleTabs = $derived(
		[
			{ id: 'json', label: 'JSON' },
			{ id: 'tree', label: 'Tree' },
			{ id: 'raw', label: 'Raw' },
			{ id: 'headers', label: `Headers (${result?.headers.length ?? 0})` }
		] as { id: Tab; label: string }[]
	);
</script>

<section class="flex h-full min-h-0 flex-col" aria-label="Response">
	<!-- Status row: status badge, timings, size, then copy/save on the right. -->
	<div class="flex flex-wrap items-center gap-x-3 gap-y-1.5 border-b border-edge px-3 py-2">
		<span class="caption uppercase">Response</span>
		{#if sending}
			<span class="flex items-center gap-2 text-[11.5px] text-dim">
				<span class="size-3 animate-spin rounded-full border-2 border-edge-strong border-t-accent"
				></span>
				mengirim…
			</span>
		{:else if result}
			<span class="badge-status {statusClass(result.status)}">
				{result.status || 'ERR'}{result.statusText ? ` ${result.statusText}` : ''}
			</span>
			<span class="flex items-center gap-2.5 font-mono text-[10.5px] text-faint">
				<span title="Total waktu"><span class="text-dim">{result.total_ms} ms</span></span>
				{#if result.meta}
					<span title="Time to first byte">ttfb <span class="text-dim"
							>{result.meta.timings.ttfb_ms} ms</span
						></span>
					<span title="DNS resolve">dns <span class="text-dim"
							>{result.meta.timings.resolve_ms} ms</span
						></span>
				{/if}
				<span title="Ukuran body">{kb(result.body_bytes)}</span>
			</span>
			{#if result.meta?.missing_vars?.length}
				<span
					class="rounded-md border border-warn/30 bg-warn-soft px-2 py-0.5 text-[10.5px] text-warn"
					title="Variabel tidak terdefinisi"
				>
					{result.meta.missing_vars.join(', ')} tidak terdefinisi
				</span>
			{/if}
			<div class="ml-auto flex gap-1.5">
				<button class="btn" onclick={copy} title="Salin body response ke clipboard">
					{copied ? '✓ Tersalin' : 'Copy'}
				</button>
				<button class="btn" onclick={save} title="Unduh body response sebagai file">Save</button>
			</div>
		{:else}
			<span class="text-[11.5px] text-faint">
				Belum ada response. Tekan <span class="text-dim">Send</span> atau ⌘/Ctrl + Enter.
			</span>
		{/if}
	</div>

	{#if result}
		<div class="flex flex-none items-center gap-1 overflow-x-auto border-b border-edge px-2 py-1.5">
			{#each visibleTabs as t (t.id)}
				<button
					class="tab {tab === t.id ? 'tab-on' : ''}"
					aria-pressed={tab === t.id}
					onclick={() => (tab = t.id)}
				>
					{t.label}
				</button>
			{/each}
			{#if treeOk && (tab === 'tree' || sideTree)}
				<input
					class="field ml-1.5 w-44 py-0.5"
					bind:value={filter}
					placeholder="cari key/nilai…"
					aria-label="Cari di response"
				/>
			{/if}
			{#if treeOk}
				<button
					class="tab ml-auto {sideTree ? 'tab-on' : ''}"
					aria-pressed={sideTree}
					title="Tampilkan tree JSON di sebelah kiri panel response"
					onclick={() => (sideTree = !sideTree)}>◧ Tree kiri</button
				>
			{/if}
		</div>

		<div class="flex min-h-0 flex-1">
			{#if sideTree && treeOk && tab !== 'headers'}
				<div
					class="w-64 flex-none overflow-auto border-r border-edge bg-panel/40"
					aria-label="Tree response"
				>
					<JsonTree text={result.body} {filter} />
				</div>
			{/if}
			<div class="flex min-h-0 flex-1 flex-col bg-bg">
				{#if tab === 'headers'}
					<div class="flex-1 overflow-auto p-3 font-mono text-[11.5px]">
						{#if result.headers.length === 0}
							<div class="empty"><span>Tidak ada header pada response ini.</span></div>
						{:else}
							<div class="mb-1 flex gap-3 border-b border-edge pb-1">
								<span class="caption w-56 flex-none uppercase">Header</span>
								<span class="caption flex-1 uppercase">Value</span>
							</div>
							{#each result.headers as [k, v] (k + v)}
								<div class="flex gap-3 border-b border-edge/40 py-1 last:border-0">
									<span class="w-56 flex-none break-all text-info/90">{k}</span>
									<span class="min-w-0 flex-1 break-all text-ink/85">{v}</span>
								</div>
							{/each}
						{/if}
					</div>
				{:else if tab === 'json'}
					<pre
						class="flex-1 overflow-auto p-3 font-mono text-[11.5px] leading-relaxed whitespace-pre-wrap break-words">{pretty.ok
							? pretty.text
							: result.body}</pre>
				{:else if tab === 'tree' && treeOk}
					<div class="min-h-0 flex-1 overflow-auto">
						<JsonTree text={result.body} {filter} />
					</div>
				{:else if tab === 'tree'}
					<div
						class="border-b border-warn/25 bg-warn-soft px-3 py-1.5 text-[11px] text-warn"
						role="status"
					>
						Body {kb(result.body.length)} melebihi batas tree (8 MB). Buka tab Raw.
					</div>
				{:else}
					<pre
						class="flex-1 overflow-auto p-3 font-mono text-[11.5px] leading-relaxed whitespace-pre-wrap break-all">{result.body}</pre>
				{/if}
			</div>
		</div>
	{:else if !sending}
		<div class="empty flex-1">
			<span>
				Response akan muncul di sini.<br />Status, waktu, dan body ditampilkan apa adanya dari target.
			</span>
		</div>
	{/if}
</section>
