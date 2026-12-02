//! Id pendek untuk baris UI. `crypto.randomUUID` hanya ada di secure context (https /
//! localhost), jadi saat aplikasi dibuka lewat `http://IP-LAN` fungsi itu tidak ada dan
//! seluruh halaman gagal render. Fallback di bawah tetap unik untuk satu sesi.

/** 8 karakter acak; id ini hanya dipakai di memori, tidak pernah jadi kunci di server. */
export function uid(len = 8): string {
	const c = globalThis.crypto;
	if (c && typeof c.randomUUID === 'function') return c.randomUUID().slice(0, len);
	const bytes = new Uint8Array(8);
	if (c && typeof c.getRandomValues === 'function') {
		c.getRandomValues(bytes);
	} else {
		// Lingkungan tanpa crypto sama sekali: cukup untuk membedakan baris dalam satu sesi.
		for (let i = 0; i < bytes.length; i++) bytes[i] = Math.floor(Math.random() * 256);
	}
	return Array.from(bytes, (b) => b.toString(16).padStart(2, '0')).join('').slice(0, len);
}
