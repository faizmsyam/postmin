<script lang="ts">
	import { app, openCollection } from '#lib/state.svelte';
	import { versionApi } from '#lib/api';
	import type { VersionEntry } from '#lib/types';

	let { onclose }: { onclose: () => void } = $props();

	let versions = $state<VersionEntry[]>([]);
	let busy = $state(false);
	let error = $state<string | null>(null);
	let flash = $state<string | null>(null);

	async function load() {
		if (!app.activeCollectionId) return;
		try {
			versions = (await versionApi.list(app.activeCollectionId)).versions;
			error = null;
		} catch (e) {
			error = e instanceof Error ? e.message : String(e);
		}
	}

	async function restore(v: number) {
		if (!app.activeCollectionId) return;
		// Restoring replaces the doc in the DB. Unsaved edits would be lost, so say so.
		if (app.dirty && !confirm('Ada perubahan belum disimpan yang akan hilang. Lanjut restore?')) {
			return;
		}
		busy = true;
		error = null;
		flash = null;
		try {
			const r = await versionApi.restore(app.activeCollectionId, v);
			flash = `Versi ${v} dipulihkan sebagai versi ${r.version}`;
			await openCollection(app.activeCollectionId);
			await load();
		} catch (e) {
			error = e instanceof Error ? e.message : String(e);
		} finally {
			busy = false;
		}
	}

	function fmt(unix: number) {
		return new Date(unix * 1000).toLocaleString('id-ID');
	}

	function kb(n: number) {
		return n < 1024 ? `${n} B` : `${(n / 1024).toFixed(1)} kB`;
	}

	$effect(() => {
		load();
	});
</script>

<div
	class="fixed inset-0 z-20 grid place-items-center bg-black/60 p-4"
	role="dialog"
	aria-modal="true"
	aria-label="Riwayat versi"
>
	<div class="flex max-h-[80vh] w-full max-w-xl flex-col rounded-xl border border-edge bg-panel shadow-[0_24px_60px_-12px_#000000aa]">
		<div class="flex items-center gap-2 border-b border-edge px-4 py-2.5">
			<span class="font-semibold">Riwayat versi</span>
			<span class="text-[11px] text-dim">{app.collection.name}</span>
			<button class="ml-auto text-dim hover:text-ink" onclick={onclose} aria-label="Tutup">×</button>
		</div>

		{#if error}
			<p class="mx-4 mt-3 rounded-md border border-danger/30 bg-danger-soft px-2 py-1 text-[11px] text-danger">{error}</p>
		{/if}
		{#if flash}
			<p class="mx-4 mt-3 rounded-md border border-success/30 bg-success-soft px-2 py-1 text-[11px] text-success">{flash}</p>
		{/if}

		<div class="min-h-0 flex-1 overflow-auto p-4">
			{#if !app.activeCollectionId}
				<p class="text-[11px] text-dim">Simpan koleksi dulu: riwayat hanya ada untuk koleksi tersimpan.</p>
			{:else if versions.length === 0}
				<p class="text-[11px] text-dim">
					Belum ada versi lama. Setiap simpan menyimpan snapshot versi sebelumnya, jadi ubah lalu
					simpan sekali untuk melihatnya di sini.
				</p>
			{:else}
				<ul class="space-y-1">
					{#each versions as v (v.id)}
						<li class="flex items-center gap-2 rounded border border-edge px-2 py-1 text-xs">
							<span class="font-mono font-bold">v{v.version}</span>
							<span class="min-w-0 flex-1 truncate text-dim">
								{fmt(v.created_at)}{v.author ? ` · ${v.author}` : ''}
							</span>
							<span class="text-[10px] text-dim">{kb(v.size)}</span>
							<button class="btn" onclick={() => restore(v.version)} disabled={busy}>Pulihkan</button>
						</li>
					{/each}
				</ul>
				<p class="mt-3 text-[11px] text-dim">
					Memulihkan membuat versi baru (bukan menimpa), jadi restore pun bisa dibatalkan dengan
					memulihkan versi sesudahnya.
				</p>
			{/if}
		</div>
	</div>
</div>
