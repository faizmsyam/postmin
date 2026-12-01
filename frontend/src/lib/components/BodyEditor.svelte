<script lang="ts">
	import type { Body, ReqDef } from '../types';
	import VarInput from './VarInput.svelte';

	let { request, onchange }: { request: ReqDef; onchange: () => void } = $props();

	const TYPES = [
		{ id: 'none', label: 'None' },
		{ id: 'json', label: 'JSON' },
		{ id: 'raw', label: 'Raw' },
		{ id: 'graphql', label: 'GraphQL' },
		{ id: 'form_urlencoded', label: 'x-www-form-urlencoded' }
	] as const;

	const fieldPairs = $derived(Object.entries(request.body.fields ?? {}));
	const jsonHint = '{\n  "name": "Budi"\n}';
	const gqlHint = 'query { me { id email } }';

	function addField() {
		request.body.fields = { ...(request.body.fields ?? {}), '': '' };
		onchange();
	}
	function removeField(k: string) {
		const next = { ...(request.body.fields ?? {}) };
		delete next[k];
		request.body.fields = next;
		onchange();
	}
	function renameField(old: string, next: string) {
		const entries = Object.entries(request.body.fields ?? {});
		request.body.fields = Object.fromEntries(entries.map(([k, v]) => (k === old ? [next, v] : [k, v])));
		onchange();
	}
</script>

<div class="flex min-h-0 flex-1 flex-col">
	<div class="flex items-center gap-2 border-b border-edge px-3 py-1.5">
		<select
			class="field px-2 py-1 text-[11px]"
			value={request.body.type}
			aria-label="Tipe body"
			onchange={(e) => {
				// Explicit handler instead of `bind:value`: the body object is replaced, not
				// mutated, so binding would keep pointing at a stale object and the select
				// would disappear after choosing a type.
				const type = e.currentTarget.value as Body['type'];
				request.body = {
					type,
					content: request.body.content ?? '',
					query: request.body.query ?? '',
					variables: request.body.variables ?? '{}',
					fields: request.body.fields ?? {}
				};
				onchange();
			}}
		>
			{#each TYPES as t (t.id)}<option value={t.id}>{t.label}</option>{/each}
		</select>
		{#if request.body.type === 'form_urlencoded'}
			<span class="text-[11px] text-dim">Content-Type diset otomatis oleh server</span>
		{/if}
	</div>

	{#if request.body.type === 'none'}
		<p class="p-3 text-xs text-dim">Request ini tidak mengirim body.</p>
	{:else if request.body.type === 'graphql'}
		<div class="grid min-h-0 flex-1 grid-rows-2">
			<textarea
				class="min-h-0 resize-none border-b border-edge bg-bg p-3 font-mono text-xs outline-none"
				bind:value={request.body.query}
				oninput={onchange}
				placeholder={gqlHint}
				spellcheck="false"
				aria-label="GraphQL query"
			></textarea>
			<textarea
				class="min-h-0 flex-1 resize-none bg-bg p-3 font-mono text-[11.5px] leading-relaxed outline-none"
				bind:value={request.body.variables}
				oninput={onchange}
				placeholder={jsonHint}
				spellcheck="false"
				aria-label="GraphQL variables"
			></textarea>
		</div>
	{:else if request.body.type === 'form_urlencoded'}
		<div class="min-h-0 flex-1 overflow-auto p-2">
			{#each fieldPairs as [k, v] (k)}
				<div class="mb-1 flex gap-1">
					<input
						class="field w-56"
						value={k}
						onchange={(e) => renameField(k, e.currentTarget.value)}
						placeholder="field"
						spellcheck="false"
					/>
					<input
						class="field min-w-0 flex-1"
						bind:value={request.body.fields![k]}
						oninput={onchange}
						placeholder="value"
						spellcheck="false"
					/>
					<button class="btn" aria-label="Hapus field" onclick={() => removeField(k)}>×</button>
				</div>
			{/each}
			<button class="btn mt-1" onclick={addField}>+ Field</button>
		</div>
	{:else}
		<div class="flex min-h-0 flex-1 flex-col">
			<VarInput
				class="flex min-h-0 flex-1 flex-col [&_textarea]:bg-bg [&_textarea]:p-3"
				bind:value={request.body.content}
				onchange={onchange}
				multiline
				placeholder={request.body.type === 'json' ? jsonHint : 'raw body'}
				label="Body"
			/>
		</div>
	{/if}
</div>
