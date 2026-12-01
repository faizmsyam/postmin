import adapter from '@sveltejs/adapter-static';
import { sveltekit } from '@sveltejs/kit/vite';
import tailwindcss from '@tailwindcss/vite';
import { defineConfig } from 'vite';

export default defineConfig({
	// SvelteKit 3: konfigurasi lewat plugin, bukan svelte.config.js.
	plugins: [
		tailwindcss(),
		sveltekit({
			// SPA: seluruh UI jalan di browser, backend tetap sumber kebenaran untuk data.
			adapter: adapter({ fallback: 'index.html' }),
			// SvelteKit tahu hash script inline bootstrap-nya sendiri; kita tidak.
			// CSP-nya ditulis sebagai <meta> di index.html, jadi header server tidak
			// boleh menetapkan script-src (kalau keduanya ada, yang lebih ketat menang).
			csp: {
				mode: 'hash',
				directives: {
					'default-src': ['self'],
					'script-src': ['self'],
					'style-src': ['self', 'unsafe-inline'],
					'img-src': ['self', 'data:'],
					'connect-src': ['self']
				}
			}
		})
	],
	server: {
		proxy: {
			// Dev: teruskan /api ke postmin-api supaya tidak kena CORS.
			// 8085 = port docker compose di mesin ini (8080 sudah dipakai container lain).
			'/api': { target: 'http://127.0.0.1:8085', changeOrigin: true }
		}
	}
});
