<script lang="ts">
	/**
	 * Text input that suggests `{{variables}}` while typing.
	 *
	 * Trigger: typing `{{` (or pressing Ctrl/Cmd+Space inside a `{{`). The list filters as
	 * you type the name, ↑/↓ moves, Enter/Tab inserts, Escape closes. Insertion replaces the
	 * partial name, so `{{ba` + Enter becomes `{{base_url}}` — no retyping, no typo.
	 *
	 * Why a component and not a rich editor: the app never parses or highlights these
	 * inputs, it only stores a string. An input plus a popup keeps that contract and works
	 * for URL, header values, query params and body alike.
	 */
	import { app, activeEnv } from '#lib/state.svelte';

	let {
		value = $bindable(''),
		vars,
		placeholder = '',
		label,
		multiline = false,
		rows = 4,
		onchange,
		class: klass = ''
	}: {
		value?: string;
		/** Variable names available; defaults to the active environment. */
		vars?: string[];
		placeholder?: string;
		label?: string;
		multiline?: boolean;
		rows?: number;
		/** Called with the new text; also fires after an autocomplete insertion. */
		onchange?: (next?: string) => void;
		class?: string;
	} = $props();

	const DYNAMIC: { name: string; hint: string }[] = [
		{ name: '$uuid', hint: 'UUID v4 acak' },
		{ name: '$timestamp', hint: 'Unix time (detik)' },
		{ name: '$isoTimestamp', hint: 'Waktu ISO-8601' },
		{ name: '$randomInt', hint: 'Bilangan acak 0-999' }
	];

	/** Names from the environment, plus the ones the backend resolves itself. */
	const available = $derived.by(() => {
		const fromEnv = vars ?? Object.keys(activeEnv().vars ?? {});
		const names = fromEnv.map((n) => ({
			name: n,
			hint: activeEnv().vars?.[n]?.secret ? 'secret' : 'environment'
		}));
		return [...names, ...DYNAMIC];
	});

	let el = $state<HTMLInputElement | HTMLTextAreaElement | null>(null);
	let open = $state(false);
	let query = $state('');
	let active = $state(0);
	/** Character index where the inserted name starts (just after `{{`). */
	let replaceFrom = $state(0);

	const matches = $derived.by(() => {
		const q = query.toLowerCase();
		if (!q) return available;
		// Prefix matches first: typing "ba" should put base_url above user_base_url.
		const starts = available.filter((v) => v.name.toLowerCase().startsWith(q));
		const contains = available.filter(
			(v) => !v.name.toLowerCase().startsWith(q) && v.name.toLowerCase().includes(q)
		);
		return [...starts, ...contains];
	});

	/** Finds an unclosed `{{...` before the caret and opens the popup for it. */
	function syncTrigger() {
		if (!el) return;
		const caret = el.selectionStart ?? 0;
		const before = value.slice(0, caret);
		const openIdx = before.lastIndexOf('{{');
		if (openIdx === -1) {
			open = false;
			return;
		}
		const tail = before.slice(openIdx + 2);
		// A `}}` already closed this one, so we are not inside a placeholder.
		if (tail.includes('}}') || tail.includes('\n')) {
			open = false;
			return;
		}
		replaceFrom = openIdx + 2;
		query = tail;
		active = 0;
		open = true;
	}

	function insert(name: string) {
		if (!el) return;
		const caret = el.selectionStart ?? value.length;
		const after = value.slice(caret);
		// Drop closing braces the user already typed: `{{tok}}` + insert must not become
		// `{{token}}}}`. One or two stray `}` are both plausible after typing.
		const rest = after.startsWith('}}') ? after.slice(2) : after.startsWith('}') ? after.slice(1) : after;
		// `replaceFrom` sits right after `{{`. Everything between it and the caret is the
		// partial name being replaced and must be dropped, not kept: `{{tok` + `token`
		// would otherwise become `{{tok` + `token}}`.
		value = `${value.slice(0, replaceFrom)}${name}}}${rest}`;
		open = false;
		const pos = replaceFrom + name.length + 2;
		queueMicrotask(() => {
			el?.focus();
			el?.setSelectionRange(pos, pos);
			onchange?.(value);
		});
	}

	function onKey(e: KeyboardEvent) {
		if (!open) {
			// Ctrl/Cmd+Space is the familiar "complete something" shortcut.
			if ((e.metaKey || e.ctrlKey) && e.key === ' ') {
				e.preventDefault();
				const caret = el?.selectionStart ?? 0;
				const before = value.slice(0, caret);
				const at = before.lastIndexOf('{{');
				if (at !== -1 && !before.slice(at + 2).includes('}}')) {
					syncTrigger();
				} else {
					replaceFrom = caret;
					value = `${before}{{${value.slice(caret)}`;
					query = '';
					active = 0;
					open = true;
				}
			}
			return;
		}
		if (e.key === 'ArrowDown') {
			e.preventDefault();
			active = (active + 1) % Math.max(matches.length, 1);
		} else if (e.key === 'ArrowUp') {
			e.preventDefault();
			active = (active - 1 + matches.length) % Math.max(matches.length, 1);
		} else if (e.key === 'Enter' || e.key === 'Tab') {
			if (!matches.length) return;
			e.preventDefault();
			insert(matches[Math.min(active, matches.length - 1)].name);
		} else if (e.key === 'Escape') {
			e.preventDefault();
			open = false;
		}
	}
</script>

<div class="relative min-w-0 {klass}">
	{#if multiline}
		<textarea
			bind:this={el}
			bind:value
			{placeholder}
			{rows}
			aria-label={label}
			spellcheck="false"
			class="field min-h-0 w-full flex-1 resize-none"
			oninput={() => {
				syncTrigger();
				onchange?.(value);
			}}
			onkeydown={onKey}
			onclick={syncTrigger}
			onblur={() => setTimeout(() => (open = false), 120)}
		></textarea>
	{:else}
		<input
			bind:this={el}
			bind:value
			{placeholder}
			aria-label={label}
			spellcheck="false"
			autocomplete="off"
			class="field w-full"
			oninput={() => {
				syncTrigger();
				onchange?.(value);
			}}
			onkeydown={onKey}
			onclick={syncTrigger}
			onblur={() => setTimeout(() => (open = false), 120)}
		/>
	{/if}

	{#if open}
		<ul
			class="absolute left-0 top-full z-30 mt-1 max-h-56 w-full min-w-56 overflow-auto rounded-lg border border-edge bg-panel-2 py-1 shadow-2xl"
			role="listbox"
			aria-label="Pilih variabel"
		>
			{#if matches.length === 0}
				<li class="px-2 py-1 text-[11px] text-dim">
					Tidak ada variabel "{query}". Tambahkan di tab Env.
				</li>
			{:else}
				{#each matches as m, i (m.name)}
					<li role="option" aria-selected={i === active}>
						<button
							type="button"
							class="flex w-full items-center gap-2 px-2.5 py-1.5 text-left text-[11.5px] transition-colors {i === active
								? 'bg-accent-soft text-ink'
								: 'hover:bg-white/5'}"
							onmousedown={(e) => {
								e.preventDefault();
								insert(m.name);
							}}
						>
							<span class="font-mono">{'{'}{'{'}{m.name}{'}'}{'}'}</span>
							<span class="ml-auto text-[10px] text-dim">{m.hint}</span>
						</button>
					</li>
				{/each}
				<li class="mt-1 border-t border-edge px-2 pt-1 text-[10px] text-faint">
					↑↓ pilih · Enter sisipkan · Esc tutup
				</li>
			{/if}
		</ul>
	{/if}
</div>
