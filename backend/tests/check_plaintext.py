import sqlite3, sys

path = sys.argv[1] if len(sys.argv) > 1 else '/tmp/pm5.db'
target = sys.argv[2] if len(sys.argv) > 2 else 'TOPSECRET-XYZ'

db = sqlite3.connect(path)
hits = []
for (tbl,) in db.execute("SELECT name FROM sqlite_master WHERE type='table'"):
    cols = [r[1] for r in db.execute(f"PRAGMA table_info({tbl})")]
    for c in cols:
        try:
            n = db.execute(
                f"SELECT count(*) FROM {tbl} WHERE cast({c} as text) LIKE ?", (f'%{target}%',)
            ).fetchone()[0]
        except Exception:
            continue
        if n:
            hits.append(f"{tbl}.{c} ({n} baris)")

print("plaintext ditemukan di:", hits if hits else "TIDAK ADA (bersih)")
print()
print("kolom vars (harus hanya nilai non-secret):")
for name, v in db.execute("SELECT name, vars FROM environments"):
    print("  ", name, "->", v)
print()
print("secret_vars (ciphertext):")
for name, ct in db.execute("SELECT name, substr(ciphertext,1,32) FROM secret_vars"):
    print(f"   {name}: {ct}...")
