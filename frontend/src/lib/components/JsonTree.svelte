<script lang="ts">
	// JSON tree: collapse/expand + search, tanpa dependensi. Untuk body sangat besar
	// root-nya dirender malas per kedalaman supaya tidak memblokir UI.

	let {
		text,
		filter = ''
	}: {
		text: string;
		filter?: string;
	} = $props();

	interface Parsed {
		ok: boolean;
		root: unknown;
	}

	const parsed = $derived.by<Parsed>(() => {
		try {
			return { ok: true, root: JSON.parse(text) };
		} catch {
			return { ok: false, root: null };
		}
	});

	// Depth di atas 2 dilipat default; membuka ribuan node sekaligus mematikan scroll.
	let collapsed = $state<Set<string>>(new Set());

	const isOpen = (path: string, depth: number) =>
		!collapsed.has(path) && (depth < 2 || filter !== '');

	function toggle(path: string) {
		const next = new Set(collapsed);
		next.has(path) ? next.delete(path) : next.add(path);
		collapsed = next;
	}

	function typeOf(v: unknown): string {
		if (v === null) return 'null';
		if (Array.isArray(v)) return 'array';
		return typeof v;
	}

	/**
	 * Bracket preview for containers, literal preview for scalars. Strings are quoted so a
	 * value like "null" cannot be confused with the JSON null it is not.
	 */
	function preview(v: unknown): string {
		const t = typeOf(v);
		if (t === 'array') return `[${(v as unknown[]).length}]`;
		if (t === 'object') return `{${Object.keys(v as object).length}}`;
		if (t === 'string') return `"${v as string}"`;
		return String(v);
	}

	/** Node cocok kalau filter kosong, atau key/value-nya mengandung filter. */
	function matches(key: string | null, value: unknown): boolean {
		if (!filter) return true;
		const f = filter.toLowerCase();
		if (key?.toLowerCase().includes(f)) return true;
		return preview(value).toLowerCase().includes(f);
	}

	/** Menampilkan kedalaman maksimum 200 baris per pass, sisanya lewat tombol. */
	let limit = $state(200);

	/** One place for the value palette: key, string, number, boolean, null, container. */
	function valueClass(v: unknown): string {
		const t = typeOf(v);
		if (t === 'string') return 'text-success';
		if (t === 'number') return 'text-warn';
		if (t === 'boolean') return 'text-violet';
		if (t === 'null') return 'text-faint italic';
		if (t === 'array' || t === 'object') return 'text-info';
		return 'text-ink';
	}
</script>

{#if !parsed.ok}
	<pre class="p-3 font-mono text-[11.5px] whitespace-pre-wrap break-all">{text}</pre>
{:else}
	<div class="overflow-auto p-2 font-mono text-[11.5px] leading-relaxed">
		{#snippet node(key: string | null, value: unknown, depth: number, path: string)}
			{@const container = typeOf(value) === 'object' || typeOf(value) === 'array'}
			{#if container}
				{@const entries = Object.entries(value as Record<string, unknown>)}
				{@const open = isOpen(path, depth)}
				<div
					style="padding-left: {depth * 14}px"
					class="rounded transition-colors hover:bg-white/[0.04]"
				>
					<button
						class="flex w-full items-baseline gap-1 text-left"
						onclick={() => toggle(path)}
						aria-expanded={open}
					>
						<span class="w-2.5 flex-none text-[9px] text-faint" aria-hidden="true"
							>{open ? '▾' : '▸'}</span
						>
						{#if key !== null}<span class="text-info">{key}</span><span class="text-faint">:</span>{/if}
						<span class="text-faint">{open ? (typeOf(value) === 'array' ? '[' : '{') : preview(value)}</span>
					</button>
				</div>
				{#if open}
					{#each entries.slice(0, limit) as [k, v] (k)}
						{@render node(k, v, depth + 1, `${path}.${k}`)}
					{/each}
					{#if entries.length > limit}
						<button
							class="text-faint transition-colors hover:text-accent"
							style="padding-left: {(depth + 1) * 14 + 12}px"
							onclick={() => (limit += 500)}
						>
							… {entries.length - limit} node lagi
						</button>
					{/if}
					<div style="padding-left: {depth * 14 + 12}px" class="text-faint">
						{typeOf(value) === 'array' ? ']' : '}'}
					</div>
				{/if}
			{:else if matches(key, value)}
				<div
					style="padding-left: {depth * 14}px"
					class="rounded transition-colors hover:bg-white/[0.04]"
				>
					<span class="inline-flex items-baseline gap-1">
						<span class="w-2.5 flex-none" aria-hidden="true"></span>
						{#if key !== null}<span class="text-info">{key}</span><span class="text-faint">:</span>{/if}
						<span class={valueClass(value)}>{preview(value)}</span>
					</span>
				</div>
			{/if}
		{/snippet}

		{@render node(null, parsed.root, 0, '$')}
	</div>
{/if}
