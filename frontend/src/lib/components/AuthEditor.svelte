<script lang="ts">
	import type { ReqDef } from '../types';

	let {
		request,
		onchange
	}: {
		request: ReqDef;
		onchange: () => void;
	} = $props();

	const TYPES = [
		{ id: 'none', label: 'No Auth' },
		{ id: 'bearer', label: 'Bearer Token' },
		{ id: 'basic', label: 'Basic Auth' },
		{ id: 'api_key', label: 'API Key' }
	] as const;
</script>

<div class="p-3">
	<label class="mb-2 block text-[11px] text-dim">
		Tipe auth
		<select
			class="field mt-1.5 block w-56"
			bind:value={request.auth.type}
			onchange={onchange}
		>
			{#each TYPES as t (t.id)}<option value={t.id}>{t.label}</option>{/each}
		</select>
	</label>

	{#if request.auth.type === 'bearer'}
		<label class="mb-2 block text-[11px] text-dim">
			Token
			<input
				class="field mt-1.5 block w-full"
				bind:value={request.auth.token}
				oninput={onchange}
				placeholder="&#123;&#123;token}}"
				spellcheck="false"
			/>
		</label>
		<p class="text-[11px] text-dim">Dikirim sebagai <code>Authorization: Bearer …</code></p>
	{:else if request.auth.type === 'basic'}
		<label class="mb-2 block text-[11px] text-dim">
			Username
			<input
				class="field mt-1.5 block w-full"
				bind:value={request.auth.username}
				oninput={onchange}
				spellcheck="false"
			/>
		</label>
		<label class="mb-2 block text-[11px] text-dim">
			Password
			<input
				class="field mt-1.5 block w-full"
				bind:value={request.auth.password}
				oninput={onchange}
				type="password"
				spellcheck="false"
			/>
		</label>
	{:else if request.auth.type === 'api_key'}
		<label class="mb-2 block text-[11px] text-dim">
			Nama
			<input
				class="field mt-1.5 block w-full"
				bind:value={request.auth.name}
				oninput={onchange}
				placeholder="X-API-Key"
				spellcheck="false"
			/>
		</label>
		<label class="mb-2 block text-[11px] text-dim">
			Value
			<input
				class="field mt-1.5 block w-full"
				bind:value={request.auth.value}
				oninput={onchange}
				placeholder="&#123;&#123;api_key}}"
				spellcheck="false"
			/>
		</label>
		<label class="mb-2 block text-[11px] text-dim">
			Lokasi
			<select
				class="field mt-1.5 block w-40"
				bind:value={request.auth.location}
				onchange={onchange}
			>
				<option value="header">Header</option>
				<option value="query">Query param</option>
			</select>
		</label>
	{/if}
</div>
