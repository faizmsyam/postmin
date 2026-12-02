<script lang="ts">
	import { app, loadWorkspaceData } from '#lib/state.svelte';
	import { shareApi, type Member, type PendingInvite } from '#lib/api';

	let { onclose }: { onclose: () => void } = $props();

	type Tab = 'members' | 'link' | 'transfer';
	let tab = $state<Tab>('members');
	let busy = $state(false);
	let error = $state<string | null>(null);
	let flash = $state<string | null>(null);

	// --- anggota
	let members = $state<Member[]>([]);
	let invites = $state<PendingInvite[]>([]);
	let invEmail = $state('');
	let invRole = $state('viewer');
	let createdToken = $state<string | null>(null);

	// --- link publik
	let linkHours = $state(24);
	let linkPassword = $state('');
	let createdLink = $state<{ url: string; has_password: boolean } | null>(null);

	// --- export / import
	let exportFormat = $state('postman');
	let exportPreview = $state('');
	let importFormat = $state('json');
	let importName = $state('Imported');
	let importContent = $state('');

	const isOwner = $derived(app.workspaces.find((w) => w.id === app.wsId)?.role === 'owner');

	async function loadMembers() {
		if (!app.wsId) return;
		try {
			const r = await shareApi.members(app.wsId);
			members = r.members;
			invites = r.invites;
			error = null;
		} catch (e) {
			error = e instanceof Error ? e.message : String(e);
		}
	}

	async function invite() {
		if (!app.wsId || !invEmail.trim()) return;
		busy = true;
		error = null;
		createdToken = null;
		try {
			const r = await shareApi.invite(app.wsId, invEmail.trim(), invRole);
			createdToken = r.accept_url;
			invEmail = '';
			await loadMembers();
		} catch (e) {
			error = e instanceof Error ? e.message : String(e);
		} finally {
			busy = false;
		}
	}

	async function makeLink() {
		if (!app.activeCollectionId) {
			error = 'Simpan koleksi dulu sebelum membuat link publik.';
			return;
		}
		busy = true;
		error = null;
		createdLink = null;
		try {
			const r = await shareApi.createLink(app.activeCollectionId, linkHours, linkPassword);
			createdLink = { url: r.url, has_password: r.has_password };
			linkPassword = '';
		} catch (e) {
			error = e instanceof Error ? e.message : String(e);
		} finally {
			busy = false;
		}
	}

	async function previewExport() {
		if (!app.activeCollectionId) {
			error = 'Simpan koleksi dulu.';
			return;
		}
		try {
			exportPreview = await shareApi.exportText(app.activeCollectionId, exportFormat);
			flash = `Export ${exportFormat} siap (${new Blob([exportPreview]).size} byte)`;
			error = null;
		} catch (e) {
			error = e instanceof Error ? e.message : String(e);
		}
	}

	function downloadExport() {
		if (!exportPreview) return;
		const ext = exportFormat === 'yaml' ? 'yaml' : 'json';
		const url = URL.createObjectURL(new Blob([exportPreview]));
		const a = document.createElement('a');
		a.href = url;
		a.download = `${app.collection.name}.${ext}`;
		a.click();
		URL.revokeObjectURL(url);
	}

	async function doImport() {
		if (!app.wsId || !importContent.trim()) return;
		busy = true;
		error = null;
		try {
			const r = await shareApi.importCollection(
				app.wsId,
				importFormat,
				importName.trim() || 'Imported',
				importContent
			);
			flash = `Import berhasil: ${r.name} (${r.requests} request)`;
			importContent = '';
			await loadWorkspaceData();
		} catch (e) {
			error = e instanceof Error ? e.message : String(e);
		} finally {
			busy = false;
		}
	}

	/**
	 * Reads a picked file into the textarea instead of posting it as a blob: import is one
	 * endpoint that takes text, and showing what will be imported beats trusting a filename.
	 */
	async function loadFile(e: Event) {
		const input = e.currentTarget as HTMLInputElement;
		const file = input.files?.[0];
		if (!file) return;
		error = null;
		// Matches POSTMIN_MAX_BODY_BYTES (10 MB). Rejecting in the browser gives a clear
		// message instead of a 413 after a long upload.
		if (file.size > 10 * 1024 * 1024) {
			error = `File ${(file.size / 1048576).toFixed(1)} MB terlalu besar (maks 10 MB).`;
			input.value = '';
			return;
		}
		try {
			importContent = await file.text();
			// A filename is the most reliable hint about the intended format. `.json` is the
			// fallback, so it must be the last branch: `insomnia-x.json` is Insomnia, not
			// generic JSON.
			const name = file.name.toLowerCase();
			if (name.includes('insomnia')) importFormat = 'insomnia';
			else if (name.includes('postman')) importFormat = 'postman';
			else if (name.includes('openapi') || name.includes('swagger')) importFormat = 'openapi';
			else if (name.endsWith('.har') || name.includes('har')) importFormat = 'har';
			else if (name.endsWith('.json')) importFormat = 'json';
			// Picking a file is a fresh import: take its name, otherwise the second import
			// collides with the first one's collection name (409 name_taken).
			importName = file.name.replace(/\.(json|txt|har)$/i, '').slice(0, 80);
			flash = `${file.name} dimuat (${(file.size / 1024).toFixed(0)} kB)`;
		} catch (err) {
			error = `Gagal membaca file: ${err instanceof Error ? err.message : String(err)}`;
		} finally {
			input.value = '';
		}
	}

	async function copy(text: string) {
		await navigator.clipboard.writeText(text.startsWith('/') ? location.origin + text : text);
		flash = 'Disalin ke clipboard';
	}

	$effect(() => {
		loadMembers();
	});
</script>

<div class="fixed inset-0 z-20 grid place-items-center bg-black/60 p-4" role="dialog" aria-modal="true" aria-label="Bagikan">
	<div class="flex max-h-[85vh] w-full max-w-2xl flex-col rounded-xl border border-edge bg-panel shadow-[0_24px_60px_-12px_#000000aa]">
		<div class="flex items-center gap-2 border-b border-edge px-4 py-2.5">
			<span class="font-semibold">Bagikan</span>
			<span class="text-[11px] text-dim">{app.collection.name}</span>
			<button class="ml-auto text-dim hover:text-ink" onclick={onclose} aria-label="Tutup">×</button>
		</div>

		<div class="flex gap-1 border-b border-edge bg-panel/30 px-3 py-1">
			{#each [{ id: 'members', label: 'Anggota' }, { id: 'link', label: 'Link publik' }, { id: 'transfer', label: 'Export / Import' }] as t (t.id)}
				<button class="tab {tab === t.id ? 'tab-on' : ''}" onclick={() => (tab = t.id as Tab)}>
					{t.label}
				</button>
			{/each}
		</div>

		{#if error}
			<p class="mx-4 mt-3 rounded-md border border-danger/30 bg-danger-soft px-2 py-1 text-[11px] text-danger">{error}</p>
		{/if}
		{#if flash}
			<p class="mx-4 mt-3 rounded-md border border-success/30 bg-success-soft px-2 py-1 text-[11px] text-success">{flash}</p>
		{/if}

		<div class="min-h-0 flex-1 overflow-auto p-4">
			{#if tab === 'members'}
				<ul class="mb-4 space-y-1">
					{#each members as m (m.user_id)}
						<li class="flex items-center gap-2 text-xs">
							<span class="flex-1 truncate">{m.email}</span>
							<span class="rounded bg-white/10 px-2 py-0.5 text-[10px]">{m.role}</span>
						</li>
					{:else}
						<li class="text-[11px] text-dim">Memuat…</li>
					{/each}
				</ul>

				{#if invites.length}
					<p class="mb-1 text-[11px] text-dim">Undangan menunggu</p>
					<ul class="mb-4 space-y-1">
						{#each invites as i (i.email)}
							<li class="flex items-center gap-2 text-xs text-dim">
								<span class="flex-1 truncate">{i.email}</span>
								<span>{i.role}</span>
								<span class="text-[10px]">kedaluwarsa {new Date(i.expires_at * 1000).toLocaleDateString('id-ID')}</span>
							</li>
						{/each}
					</ul>
				{/if}

				{#if isOwner}
					<div class="flex flex-wrap items-end gap-2 border-t border-edge pt-3">
						<label class="text-[11px] text-dim">
							Email
							<input
								class="mt-1 block w-56 rounded border border-edge bg-bg px-2 py-1 text-xs"
								bind:value={invEmail}
								type="email"
								placeholder="rekan@tim.dev"
							/>
						</label>
						<label class="text-[11px] text-dim">
							Role
							<select
								class="mt-1 block rounded border border-edge bg-bg px-2 py-1 text-xs"
								bind:value={invRole}
							>
								<option value="viewer">viewer (baca saja)</option>
								<option value="editor">editor (bisa ubah)</option>
							</select>
						</label>
						<button class="btn" onclick={invite} disabled={busy || !invEmail.trim()}>Undang</button>
					</div>
					{#if createdToken}
						<div class="mt-3 rounded border border-edge bg-bg p-2">
							<p class="mb-1 text-[11px] text-dim">
								Bagikan link ini ke yang diundang. Token hanya ditampilkan sekali.
							</p>
							<div class="flex gap-2">
								<code class="min-w-0 flex-1 truncate text-[11px]">{createdToken}</code>
								<button class="btn" onclick={() => copy(createdToken!)}>Copy</button>
							</div>
						</div>
					{/if}
				{:else}
					<p class="text-[11px] text-dim">Hanya owner yang bisa mengundang anggota.</p>
				{/if}
			{:else if tab === 'link'}
				<div class="flex flex-wrap items-end gap-2">
					<label class="text-[11px] text-dim">
						Kedaluwarsa (jam)
						<input
							class="mt-1 block w-24 rounded border border-edge bg-bg px-2 py-1 text-xs"
							type="number"
							min="1"
							max="8760"
							bind:value={linkHours}
						/>
					</label>
					<label class="text-[11px] text-dim">
						Password (opsional)
						<input
							class="mt-1 block w-48 rounded border border-edge bg-bg px-2 py-1 text-xs"
							type="password"
							bind:value={linkPassword}
							placeholder="kosongkan bila tidak perlu"
						/>
					</label>
					<button class="btn" onclick={makeLink} disabled={busy}>Buat link</button>
				</div>

				{#if createdLink}
					<div class="mt-3 rounded border border-edge bg-bg p-2">
						<p class="mb-1 text-[11px] text-dim">
							Link read-only{createdLink.has_password ? ' (butuh password)' : ''}. Secret tidak
							ikut: nilainya diganti placeholder.
						</p>
						<div class="flex gap-2">
							<code class="min-w-0 flex-1 truncate text-[11px]">{location.origin}{createdLink.url}</code>
							<button class="btn" onclick={() => copy(createdLink!.url)}>Copy</button>
							<a class="btn" href={createdLink.url} target="_blank" rel="noreferrer">Buka</a>
						</div>
					</div>
				{/if}
			{:else}
				<div class="mb-4">
					<p class="mb-1 text-[11px] uppercase tracking-wide text-dim">Export</p>
					<div class="flex flex-wrap items-center gap-2">
						<select
							class="rounded border border-edge bg-bg px-2 py-1 text-xs"
							bind:value={exportFormat}
						>
							<option value="json">JSON postmin</option>
							<option value="postman">Postman v2.1</option>
							<option value="insomnia">Insomnia</option>
							<option value="openapi">OpenAPI 3</option>
							<option value="yaml">YAML</option>
							<option value="folder">YAML per request</option>
							<option value="curl">cURL</option>
						</select>
						<button class="btn" onclick={previewExport}>Pratinjau</button>
						<button class="btn" onclick={downloadExport} disabled={!exportPreview}>Unduh</button>
					</div>
					{#if exportPreview}
						<pre class="mt-2 max-h-40 overflow-auto rounded border border-edge bg-bg p-2 text-[10px]">{exportPreview.slice(0, 4000)}</pre>
					{/if}
				</div>

				<div class="border-t border-edge pt-3">
					<p class="mb-1 text-[11px] uppercase tracking-wide text-dim">Import</p>
					<div class="mb-2 flex flex-wrap items-center gap-2">
						<select
							class="rounded border border-edge bg-bg px-2 py-1 text-xs"
							bind:value={importFormat}
							aria-label="Format import"
						>
							<option value="json">JSON (deteksi otomatis)</option>
							<option value="postman">Postman v2.1</option>
							<option value="insomnia">Insomnia</option>
							<option value="openapi">OpenAPI 3</option>
							<option value="har">HAR</option>
							<option value="curl">cURL</option>
						</select>
						<input
							class="w-48 rounded border border-edge bg-bg px-2 py-1 text-xs"
							bind:value={importName}
							placeholder="Nama koleksi"
						/>
						<label class="btn cursor-pointer">
							Pilih file…
							<input
								type="file"
								accept=".json,.txt,application/json,text/plain"
								class="hidden"
								onchange={loadFile}
							/>
						</label>
					</div>
					<textarea
						class="h-32 w-full resize-none rounded border border-edge bg-bg p-2 font-mono text-[11px]"
						bind:value={importContent}
						placeholder={importFormat === 'curl'
							? "curl 'https://api.test/x' -H 'X-Test: 1'"
							: 'tempel JSON di sini, atau pilih file'}
						spellcheck="false"
						aria-label="Isi import"
					></textarea>
					<button class="btn mt-2" onclick={doImport} disabled={busy || !importContent.trim()}>
						Import
					</button>
				</div>
			{/if}
		</div>
	</div>
</div>
