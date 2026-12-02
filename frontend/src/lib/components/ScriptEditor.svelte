<script lang="ts">
	import type { ReqDef } from '../types';

	let { request, onchange }: { request: ReqDef; onchange: () => void } = $props();

	type Pane = 'pre' | 'tests';

	// One pane at a time keeps the editor small; the tab label marks the pane that has code.
	let pane = $state<Pane>('pre');

	const pre = $derived(request.pre_request_script ?? '');
	const tests = $derived(request.tests ?? '');

	const HINT =
		'Tersedia: pm.environment.get/set/unset, pm.response.status/headers/body/json(), pm.test(name, fn), pm.expect(v).toBe/toEqual/toContain/toMatch/toBeTruthy/not, console.log. Tanpa jaringan, tanpa DOM, batas 5 detik dan 32 MB.';

	function update(value: string) {
		if (pane === 'pre') request.pre_request_script = value;
		else request.tests = value;
		onchange();
	}

	const preTemplate = "pm.environment.set('token', pm.environment.get('token'));";
	const testTemplate =
		"pm.test('status 200', () => pm.expect(pm.response.status).toBe(200));\n" +
		"pm.test('body punya id', () => pm.expect(pm.response.json().id).toBeGreaterThan(0));";
</script>

<div class="flex min-h-0 flex-1 flex-col">
	<div class="flex items-center gap-1 border-b border-edge bg-panel/30 px-2 py-1">
		<button class="tab {pane === 'pre' ? 'tab-on' : ''}" onclick={() => (pane = 'pre')}>
			Pre-request{pre.trim() ? ' •' : ''}
		</button>
		<button class="tab {pane === 'tests' ? 'tab-on' : ''}" onclick={() => (pane = 'tests')}>
			Tests{tests.trim() ? ' •' : ''}
		</button>
		<button
			class="btn ml-auto"
			onclick={() => update(pane === 'pre' ? preTemplate : testTemplate)}
			title="Isi contoh skrip">Contoh</button
		>
	</div>

	<textarea
		class="min-h-0 flex-1 resize-none bg-bg p-3 font-mono text-xs leading-relaxed"
		value={pane === 'pre' ? pre : tests}
		oninput={(e) => update(e.currentTarget.value)}
		spellcheck="false"
		aria-label={pane === 'pre' ? 'Skrip pre-request' : 'Skrip tests'}
		placeholder={pane === 'pre'
			? '// jalan sebelum request dikirim'
			: '// jalan setelah response diterima'}
	></textarea>

	<p class="border-t border-edge px-3 py-1 text-[10px] leading-snug text-dim">{HINT}</p>
</div>
