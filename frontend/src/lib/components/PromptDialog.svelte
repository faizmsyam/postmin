<script lang="ts">
	import { untrack } from 'svelte';
	/**
	 * Satu pertanyaan teks, bukan window.prompt: bisa diberi label, validasi, dan gaya
	 * yang sama dengan dialog lain. Enter mengirim, Escape membatalkan.
	 */
	let {
		title,
		label,
		placeholder = '',
		/** Isi awal; dipakai saat mengganti nama yang sudah ada. */
		initial = '',
		submitLabel = 'Buat',
		onsubmit,
		oncancel
	}: {
		title: string;
		label: string;
		placeholder?: string;
		initial?: string;
		submitLabel?: string;
		onsubmit: (value: string) => void;
		oncancel: () => void;
	} = $props();

	// Dialog selalu di-mount ulang (`{#if}`), jadi nilai awal dibaca sekali di sini; itulah
	// yang diinginkan untuk rename, bukan ikut berubah saat prop berubah.
	let draft = $state(untrack(() => initial));
	let inputEl = $state<HTMLInputElement | null>(null);

	$effect(() => {
		inputEl?.focus();
		inputEl?.select();
	});

	const valid = $derived(draft.trim().length > 0 && draft.trim().length <= 100);

	function submit() {
		if (valid) onsubmit(draft.trim());
	}
</script>

<svelte:window
	onkeydown={(e) => {
		if (e.key === 'Escape') oncancel();
	}}
/>

<div
	class="fixed inset-0 z-30 grid place-items-center bg-black/65 p-4 backdrop-blur-[2px]"
	role="presentation"
	onclick={(e) => {
		if (e.target === e.currentTarget) oncancel();
	}}
>
	<div
		class="w-full max-w-sm rounded-lg border border-edge bg-panel shadow-2xl"
		role="dialog"
		aria-modal="true"
		aria-labelledby="prompt-title"
	>
		<form
			onsubmit={(e) => {
				e.preventDefault();
				submit();
			}}
		>
			<div class="px-4 pt-4">
				<h2 id="prompt-title" class="text-sm font-semibold">{title}</h2>
				<label class="mt-3 block text-[11px] text-dim">
					{label}
					<input
						bind:this={inputEl}
						bind:value={draft}
						maxlength="100"
						{placeholder}
						class="mt-1 block w-full rounded-lg border border-edge bg-bg px-2 py-1.5 text-xs text-ink focus:border-accent focus:outline-none"
					/>
				</label>
			</div>

			<div class="mt-4 flex justify-end gap-2 border-t border-edge px-4 py-3">
				<button type="button" class="btn" onclick={oncancel}>Batal</button>
				<button type="submit" class="btn btn-primary" disabled={!valid}>{submitLabel}</button>
			</div>
		</form>
	</div>
</div>
