<script lang="ts">
	/**
	 * Destructive confirmation that names the item and focuses the safe choice.
	 *
	 * Replaces `window.confirm`, which cannot say what will be lost, cannot be styled to
	 * show danger, and blocks the main thread. Enter activates the focused (cancel) button,
	 * so a stray Enter never deletes anything; the danger button needs a deliberate click.
	 */
	let {
		title,
		message,
		detail,
		confirmLabel = 'Hapus',
		cancelLabel = 'Batal',
		onconfirm,
		oncancel
	}: {
		title: string;
		message: string;
		/** Optional second line: what exactly disappears (counts, paths). */
		detail?: string;
		confirmLabel?: string;
		cancelLabel?: string;
		onconfirm: () => void;
		oncancel: () => void;
	} = $props();

	let cancelEl = $state<HTMLButtonElement | null>(null);
	let dialogEl = $state<HTMLDivElement | null>(null);

	// Focus the cancel button on open so the default action is non-destructive.
	$effect(() => {
		cancelEl?.focus();
	});

	function onKey(e: KeyboardEvent) {
		if (e.key === 'Escape') {
			e.preventDefault();
			oncancel();
			return;
		}
		// Keep focus inside the dialog while it is open.
		if (e.key === 'Tab' && dialogEl) {
			const items = dialogEl.querySelectorAll<HTMLElement>('button');
			if (!items.length) return;
			const first = items[0];
			const last = items[items.length - 1];
			if (e.shiftKey && document.activeElement === first) {
				e.preventDefault();
				last.focus();
			} else if (!e.shiftKey && document.activeElement === last) {
				e.preventDefault();
				first.focus();
			}
		}
	}
</script>

<svelte:window onkeydown={onKey} />

<div
	class="fixed inset-0 z-30 grid place-items-center bg-black/65 p-4 backdrop-blur-[2px]"
	role="presentation"
	onclick={(e) => {
		if (e.target === e.currentTarget) oncancel();
	}}
>
	<div
		bind:this={dialogEl}
		class="w-full max-w-sm rounded-lg border border-edge bg-panel shadow-2xl"
		role="alertdialog"
		aria-modal="true"
		aria-labelledby="confirm-title"
		aria-describedby="confirm-message"
	>
		<div class="flex items-start gap-3 px-4 pt-4">
			<span
				class="mt-0.5 grid h-7 w-7 flex-none place-items-center rounded-full text-sm font-bold"
				style="background: var(--color-danger-soft); color: var(--color-danger)"
				aria-hidden="true">!</span
			>
			<div class="min-w-0">
				<h2 id="confirm-title" class="text-sm font-semibold">{title}</h2>
				<p id="confirm-message" class="mt-1 break-words text-xs text-dim">{message}</p>
				{#if detail}
					<p class="mt-1 text-[11px] text-faint">{detail}</p>
				{/if}
			</div>
		</div>

		<div class="mt-4 flex justify-end gap-2 border-t border-edge px-4 py-3">
			<button bind:this={cancelEl} class="btn" onclick={oncancel}>{cancelLabel}</button>
			<button class="btn btn-danger-solid" onclick={onconfirm}>{confirmLabel}</button>
		</div>
	</div>
</div>
