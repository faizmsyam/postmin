<script lang="ts">
	import type { Auth } from '../types';

	let {
		auth = $bindable(),
		onchange,
		/** Tampilkan opsi "ikut induk" (dipakai di request dan folder). */
		allowInherit = true
	}: {
		auth: Auth;
		onchange: () => void;
		allowInherit?: boolean;
	} = $props();

	const TYPES = [
		{ id: 'inherit', label: 'Inherit dari induk' },
		{ id: 'none', label: 'No Auth' },
		{ id: 'bearer', label: 'Bearer Token' },
		{ id: 'basic', label: 'Basic Auth' },
		{ id: 'api_key', label: 'API Key' }
	] as const;

	const shown = $derived(TYPES.filter((t) => allowInherit || t.id !== 'inherit'));
</script>

<div class="p-3">
	<label class="mb-2 block text-[11px] text-dim">
		Tipe auth
		<select class="field mt-1.5 block w-56" bind:value={auth.type} onchange={onchange}>
			{#each shown as t (t.id)}<option value={t.id}>{t.label}</option>{/each}
		</select>
	</label>

	{#if auth.type === 'inherit'}
		<p class="text-[11px] text-dim">
			Memakai auth milik koleksi atau folder induknya. Kalau induk juga inherit, naik terus
			sampai ada yang mengisi.
		</p>
	{:else if auth.type === 'bearer'}
		<label class="mb-2 block text-[11px] text-dim">
			Token
			<input
				class="field mt-1.5 block w-full"
				bind:value={auth.token}
				oninput={onchange}
				placeholder="&#123;&#123;token}}"
				spellcheck="false"
			/>
		</label>
		<p class="text-[11px] text-dim">Dikirim sebagai <code>Authorization: Bearer ***</code></p>
	{:else if auth.type === 'basic'}
		<label class="mb-2 block text-[11px] text-dim">
			Username
			<input
				class="field mt-1.5 block w-full"
				bind:value={auth.username}
				oninput={onchange}
				spellcheck="false"
			/>
		</label>
		<label class="mb-2 block text-[11px] text-dim">
			Password
			<input
				class="field mt-1.5 block w-full"
				bind:value={auth.password}
				oninput={onchange}
				type="password"
				spellcheck="false"
			/>
		</label>
	{:else if auth.type === 'api_key'}
		<label class="mb-2 block text-[11px] text-dim">
			Nama
			<input
				class="field mt-1.5 block w-full"
				bind:value={auth.name}
				oninput={onchange}
				placeholder="X-API-Key"
				spellcheck="false"
			/>
		</label>
		<label class="mb-2 block text-[11px] text-dim">
			Value
			<input
				class="field mt-1.5 block w-full"
				bind:value={auth.value}
				oninput={onchange}
				placeholder="&#123;&#123;api_key}}"
				spellcheck="false"
			/>
		</label>
		<label class="mb-2 block text-[11px] text-dim">
			Lokasi
			<select class="field mt-1.5 block w-40" bind:value={auth.location} onchange={onchange}>
				<option value="header">Header</option>
				<option value="query">Query param</option>
			</select>
		</label>
	{/if}
</div>
