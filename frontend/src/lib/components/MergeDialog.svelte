<script lang="ts">
	import { app, mergeCollection } from '#lib/state.svelte';

	let { onclose }: { onclose: () => void } = $props();

	/** Koleksi lain di workspace ini; koleksi yang sedang terbuka tidak bisa digabung ke diri sendiri. */
	const others = $derived(app.collections.filter((c) => c.id !== app.activeCollectionId));

	let chosen = $state<number | null>(null);
	let busy = $state(false);
	let error = $state<string | null>(null);

	async function merge() {
		if (chosen === null) return;
		busy = true;
		error = null;
		try {
			const added = await mergeCollection(chosen);
			if (added > 0) onclose();
			else error = 'Koleksi itu tidak berisi request atau folder.';
		} catch (e) {
			error = e instanceof Error ? e.message : String(e);
		} finally {
			busy = false;
		}
	}
</script>

<div
	class="fixed inset-0 z-30 grid place-items-center bg-black/65 p-4 backdrop-blur-[2px]"
	role="presentation"
	onclick={(e) => {
		if (e.target === e.currentTarget) onclose();
	}}
>
	<div class="w-full max-w-sm rounded-xl border border-edge bg-panel shadow-[0_24px_60px_-12px_#000000aa]" role="dialog" aria-modal="true" aria-label="Gabung koleksi">
		<div class="px-4 pt-4">
			<h2 class="text-sm font-semibold">Gabung koleksi</h2>
			<p class="mt-1 text-[11px] text-dim">
				Folder dan request dari koleksi yang dipilih ditambahkan ke
				<span class="text-ink">{app.collection.name}</span>. Koleksi asal tidak diubah.
			</p>

			{#if others.length === 0}
				<p class="mt-3 text-[11px] text-faint">
					Belum ada koleksi lain di workspace ini. Buat koleksi baru dulu.
				</p>
			{:else}
				<label class="mt-3 block text-[11px] text-dim">
					Koleksi yang digabung
					<select
						class="field mt-1.5 block w-full"
						value={chosen ?? ''}
						onchange={(e) => (chosen = e.currentTarget.value ? Number(e.currentTarget.value) : null)}
						aria-label="Koleksi yang digabung"
					>
						<option value="">— pilih koleksi —</option>
						{#each others as c (c.id)}<option value={c.id}>{c.name}</option>{/each}
					</select>
				</label>
			{/if}

			{#if error}
				<p class="mt-3 rounded-lg border border-danger/30 bg-danger-soft px-2 py-1 text-[11px] text-danger" role="alert">
					{error}
				</p>
			{/if}
			<p class="mt-3 text-[10.5px] text-faint">
				Nama folder yang bentrok diberi akhiran angka; header digabung tanpa menimpa milik
				koleksi ini; auth diambil hanya bila koleksi ini belum punya.
			</p>
		</div>

		<div class="mt-4 flex justify-end gap-2 border-t border-edge px-4 py-3">
			<button class="btn" onclick={onclose}>Batal</button>
			<button class="btn btn-primary" onclick={merge} disabled={busy || chosen === null}>
				{busy ? 'Menggabung…' : 'Gabung'}
			</button>
		</div>
	</div>
</div>
