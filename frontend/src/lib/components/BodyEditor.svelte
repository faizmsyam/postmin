<script lang="ts">
	import type { Body, ReqDef } from '../types';
	import VarInput from './VarInput.svelte';

	let { request, onchange }: { request: ReqDef; onchange: () => void } = $props();

	const TYPES = [
		{ id: 'none', label: 'None' },
		{ id: 'json', label: 'JSON' },
		{ id: 'raw', label: 'Raw' },
		{ id: 'graphql', label: 'GraphQL' },
		{ id: 'form_urlencoded', label: 'x-www-form-urlencoded' },
		{ id: 'multipart', label: 'form-data' }
	] as const;

	const fieldPairs = $derived(Object.entries(request.body.fields ?? {}));
	const parts = $derived(request.body.multipart ?? []);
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

	/**
	 * Bulk edit ala Postman: satu field per baris, format `key: value`. Pemisahnya titik dua,
	 * bukan `=`, supaya nilai yang berisi `=` (URL, query) tidak ikut terpotong.
	 */
	let bulk = $state(false);
	let bulkText = $state('');
	let bulkError = $state<string | null>(null);

	const BULK_HINT = 'user: budi\npage: 2\nredirect: https://x.test/a?b=1';

	/** Tampilkan field sekarang sebagai teks; dipakai saat membuka panel. */
	function openBulk() {
		bulkText = fieldPairs.map(([k, v]) => `${k}: ${v}`).join('\n');
		bulkError = null;
		bulk = true;
	}

	/**
	 * Satu baris = satu field, `key: value`. Pemisah diambil dari titik dua PERTAMA, jadi
	 * `redirect: https://x.test/a?b=1` menyimpan URL utuh. Baris kosong dilewati; baris
	 * tanpa titik dua ditolak (bukan ditebak), supaya `user=budi` tidak jadi key aneh.
	 * Nilai tidak di-decode: teks di panel adalah nilai mentah yang akan dikirim.
	 */
	function applyBulk() {
		const next: Record<string, string> = {};
		const lines = bulkText.split(/\r?\n/);
		for (let i = 0; i < lines.length; i++) {
			const line = lines[i];
			if (!line.trim()) continue;
			const sep = line.indexOf(':');
			if (sep === -1) {
				bulkError = `Baris ${i + 1}: pakai format "key: value".`;
				return;
			}
			const key = line.slice(0, sep).trim();
			const value = line.slice(sep + 1).trim();
			if (!key) {
				bulkError = `Baris ${i + 1}: nama field kosong.`;
				return;
			}
			// Duplikat ditolak, bukan ditimpa diam-diam: form-urlencoded bisa mengirim
			// key berulang, tapi model kita memakai map, jadi lebih baik terlihat.
			if (key in next) {
				bulkError = `Baris ${i + 1}: "${key}" sudah dipakai di atasnya.`;
				return;
			}
			next[key] = value;
		}
		if (!Object.keys(next).length) {
			bulkError = 'Isi minimal satu field.';
			return;
		}
		request.body.fields = next;
		bulkError = null;
		bulk = false;
		onchange();
	}

	// ---------- multipart ----------
	function addPart(file = false) {
		const next = [...parts, file ? { name: '', file: { file_name: '', content_type: '', data: '' } } : { name: '', value: '' }];
		request.body.multipart = next;
		onchange();
	}
	function removePart(i: number) {
		request.body.multipart = parts.filter((_, idx) => idx !== i);
		onchange();
	}
	/**
	 * File dibaca di browser dan disimpan base64 di dokumen koleksi: satu jalur untuk UI,
	 * runner, dan CLI, tanpa server menyentuh filesystem pengguna.
	 */
	async function pickFile(i: number, e: Event) {
		const input = e.currentTarget as HTMLInputElement;
		const file = input.files?.[0];
		if (!file) return;
		const buf = new Uint8Array(await file.arrayBuffer());
		let bin = '';
		for (const b of buf) bin += String.fromCharCode(b);
		request.body.multipart = parts.map((p, idx) =>
			idx === i
				? {
						name: p.name || file.name.replace(/\.[^.]+$/, ''),
						file: {
							file_name: file.name,
							content_type: file.type || 'application/octet-stream',
							data: btoa(bin)
						}
					}
				: p
		);
		input.value = '';
		onchange();
	}
	function toTextPart(i: number) {
		request.body.multipart = parts.map((p, idx) => (idx === i ? { name: p.name, value: '' } : p));
		onchange();
	}
	function setPartName(i: number, name: string) {
		request.body.multipart = parts.map((p, idx) => (idx === i ? { ...p, name } : p));
		onchange();
	}
	function setPartValue(i: number, value: string) {
		request.body.multipart = parts.map((p, idx) => (idx === i ? { ...p, value } : p));
		onchange();
	}
</script>

<div class="flex min-h-0 flex-1 flex-col">
	<div class="flex items-center gap-2 border-b border-edge bg-panel/30 px-3 py-1.5">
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
		{#if request.body.type === 'form_urlencoded' || request.body.type === 'multipart'}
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
			<div class="mt-1 flex gap-1.5">
				<button class="btn" onclick={addField}>+ Field</button>
				<button class="btn ml-auto" onclick={openBulk} aria-label="Bulk edit field">
					Bulk edit
				</button>
			</div>

			{#if bulk}
				<div class="mt-2 rounded-lg border border-edge bg-panel-2/60 p-2">
					<p class="mb-1.5 text-[11px] text-dim">
						Satu field per baris, format <code class="text-ink">key: value</code>. Baris kosong
						diabaikan; nilai <code class="text-ink">&#123;&#123;var}}</code> tetap di-resolve server.
					</p>
					<textarea
						class="h-40 w-full resize-y rounded border border-edge bg-bg p-2 font-mono text-[11.5px]"
						bind:value={bulkText}
						placeholder={BULK_HINT}
						spellcheck="false"
						aria-label="Bulk edit x-www-form-urlencoded"
					></textarea>
					{#if bulkError}
						<p class="mt-1 text-[11px] text-danger" role="alert">{bulkError}</p>
					{/if}
					<div class="mt-1.5 flex gap-1.5">
						<button class="btn btn-primary" onclick={applyBulk} aria-label="Terapkan bulk edit">
							Terapkan
						</button>
						<button class="btn" onclick={() => (bulk = false)}>Batal</button>
					</div>
				</div>
			{/if}
		</div>
	{:else if request.body.type === 'multipart'}
		<div class="min-h-0 flex-1 overflow-auto p-2">
			{#if parts.length}
				<div class="mb-1 flex gap-1.5 pl-1">
					<span class="caption w-56 uppercase">Field</span>
					<span class="caption flex-1 uppercase">Value / File</span>
				</div>
			{/if}
			{#each parts as p, i (i)}
				<div class="mb-1 flex items-center gap-1.5">
					<input
						class="field w-56"
						value={p.name}
						oninput={(e) => setPartName(i, e.currentTarget.value)}
						placeholder="field"
						spellcheck="false"
						aria-label="Nama field multipart {i + 1}"
					/>
					{#if p.file}
						<span class="min-w-0 flex-1 truncate font-mono text-[11px] text-dim" title={p.file.file_name}>
							{p.file.file_name || '(belum ada file)'}
							<span class="text-faint">· {p.file.content_type}</span>
						</span>
						<label class="btn flex-none cursor-pointer">
							Ganti…
							<input type="file" class="hidden" onchange={(e) => pickFile(i, e)} />
						</label>
						<button
							class="btn flex-none"
							aria-label="Jadikan field teks {p.name || i + 1}"
							title="Ganti isi file dengan teks"
							onclick={() => toTextPart(i)}>Teks</button
						>
					{:else}
						<VarInput
							class="flex-1"
							value={p.value ?? ''}
							onchange={(v) => setPartValue(i, v ?? '')}
							placeholder="value"
							label="Nilai field {p.name || i + 1}"
						/>
						<label class="btn flex-none cursor-pointer">
							File…
							<input type="file" class="hidden" onchange={(e) => pickFile(i, e)} />
						</label>
					{/if}
					<button class="icon-btn flex-none" aria-label="Hapus field {p.name || i + 1}" onclick={() => removePart(i)}
						>×</button
					>
				</div>
			{/each}
			<div class="mt-1 flex gap-1.5">
				<button class="btn" onclick={() => addPart(false)}>+ Field</button>
				<button class="btn" onclick={() => addPart(true)}>+ File</button>
			</div>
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
