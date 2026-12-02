<script lang="ts">
	import { authApi } from '#lib/api';
	import { app, boot } from '#lib/state.svelte';

	let mode = $state<'login' | 'register'>('login');
	let email = $state('');
	let password = $state('');
	let busy = $state(false);
	let error = $state<string | null>(null);

	async function submit(e: SubmitEvent) {
		e.preventDefault();
		busy = true;
		error = null;
		try {
			const fn = mode === 'login' ? authApi.login : authApi.register;
			const me = await fn(email, password);
			app.user = me.user;
			await boot();
		} catch (err) {
			error = err instanceof Error ? err.message : String(err);
		} finally {
			busy = false;
		}
	}
</script>

<div class="grid h-dvh place-items-center bg-bg px-4">
	<form
		class="w-full max-w-80 rounded-xl border border-edge bg-panel p-6 shadow-[0_24px_60px_-12px_#000000aa,0_0_0_1px_#ffffff08]"
		onsubmit={submit}
	>
		<img
			src="/logo-512.png"
			alt=""
			class="mb-3 size-12 rounded-lg object-cover shadow-md ring-1 ring-edge"
			aria-hidden="true"
		/>
		<h1 class="mb-1 text-lg font-semibold tracking-tight">postmin</h1>
		<p class="mb-4 text-[11.5px] text-dim">
			{mode === 'login' ? 'Masuk untuk menyinkronkan koleksi.' : 'Buat akun baru.'}
		</p>

		<label class="mb-2 block text-[11px] text-dim">
			Email
			<input
				class="field mt-1.5 block w-full"
				type="email"
				bind:value={email}
				required
				autocomplete="username"
			/>
		</label>
		<label class="mb-3 block text-[11px] text-dim">
			Password
			<input
				class="field mt-1.5 block w-full"
				type="password"
				bind:value={password}
				required
				minlength="8"
				autocomplete={mode === 'login' ? 'current-password' : 'new-password'}
			/>
			{#if mode === 'register'}
				<span class="text-[10px]">minimal 8 karakter</span>
			{/if}
		</label>

		{#if error}
			<p
				class="mb-3 rounded-lg border border-danger/30 bg-danger-soft px-2.5 py-1.5 text-[11px] text-danger"
				role="status">{error}</p
			>
		{/if}

		<button
			class="btn btn-primary w-full py-2"
			type="submit"
			disabled={busy}
		>
			{busy ? '…' : mode === 'login' ? 'Masuk' : 'Daftar'}
		</button>

		<button
			class="mt-3 w-full text-[11.5px] text-dim transition-colors hover:text-ink"
			type="button"
			onclick={() => {
				mode = mode === 'login' ? 'register' : 'login';
				error = null;
			}}
		>
			{mode === 'login' ? 'Belum punya akun? Daftar' : 'Sudah punya akun? Masuk'}
		</button>
	</form>
</div>
