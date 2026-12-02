<script lang="ts">
	import { app, activeEnv, saveEnvironment } from '#lib/state.svelte';
	import { demoEnvironment } from '#lib/api';

	const env = $derived(activeEnv());
	const pairs = $derived(Object.entries(env.vars));

	// Ditulis sebagai string supaya `{{...}}` tidak dibaca Svelte sebagai ekspresi.
	const HINT = 'Variabel dinamis: {{$uuid}} {{$timestamp}} {{$randomInt}} {{$isoTimestamp}}';

	function setVar(key: string, value: string) {
		env.vars[key] = { ...env.vars[key], value };
	}
	function renameVar(oldKey: string, nextKey: string) {
		if (oldKey === nextKey) return;
		const key = nextKey.trim();
		if (key === '') return;
		if (env.vars[key]) return; // jangan timpa variabel lain
		const entries = Object.entries(env.vars).map(([k, v]) =>
			k === oldKey ? [key, v] : [k, v]
		);
		env.vars = Object.fromEntries(entries);
	}
	function toggleSecret(key: string) {
		env.vars[key] = { ...env.vars[key], secret: !env.vars[key].secret };
	}
	function removeVar(key: string) {
		delete env.vars[key];
	}
	function addVar() {
		let n = 1;
		while (env.vars[`var${n}`]) n++;
		env.vars[`var${n}`] = { value: '' };
	}
</script>

<div class="flex h-full min-h-0 flex-col">
	<div class="flex items-center gap-2 border-b border-edge bg-panel/30 px-3 py-2">
		<select
			class="field px-2 py-1 text-[11px]"
			bind:value={app.envIndex}
			aria-label="Environment aktif"
		>
			{#each app.environments as e, i (e.name + i)}<option value={i}>{e.name}</option>{/each}
		</select>
		<button class="btn" onclick={addVar}>+ Variabel</button>
		<button class="btn ml-auto" onclick={saveEnvironment}>Simpan</button>
	</div>

	<div class="min-h-0 flex-1 overflow-auto p-3 pb-12">
		{#if pairs.length === 0}
			<p class="text-xs text-dim">
				Belum ada variabel. Tambahkan misalnya <code>base_url</code> lalu pakai
				<code>&#123;&#123;base_url}}</code> di URL.
			</p>
		{:else}
			<div class="mb-1 flex gap-1.5 pl-0.5">
				<span class="caption w-40 flex-none uppercase">Nama</span>
				<span class="caption flex-1 uppercase">Value</span>
			</div>
			{#each pairs as [key, v] (key)}
				<div class="mb-1 flex items-center gap-1">
					<input
						class="field w-40"
						value={key}
						spellcheck="false"
						aria-label="Nama variabel"
						onchange={(e) => renameVar(key, e.currentTarget.value)}
					/>
					<input
						class="field min-w-0 flex-1"
						type={v.secret ? 'password' : 'text'}
						value={v.value}
						oninput={(e) => setVar(key, e.currentTarget.value)}
						spellcheck="false"
					/>
					<button
						class="btn {v.secret ? 'border-accent text-accent' : ''}"
						onclick={() => toggleSecret(key)}
						title="Tandai sebagai secret (di-mask, tidak ikut export)"
						aria-pressed={v.secret}
					>
						{v.secret ? 'secret' : 'biasa'}
					</button>
					<button class="btn" aria-label="Hapus variabel {key}" onclick={() => removeVar(key)}>×</button>
				</div>
			{/each}
		{/if}
		<p class="mt-3 text-[11px] text-dim">{HINT}</p>
	</div>
</div>
