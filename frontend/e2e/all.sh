#!/bin/bash
# Run every E2E suite against a live API and print one line per suite.
# BASE   = alamat UI/API yang dibuka browser (default :8091)
# TARGET = alamat yang dipanggil dari dalam API; untuk container pakai
#          TARGET=http://host.docker.internal:8085
BASE=${BASE:-http://127.0.0.1:8091}
export BASE
export TARGET=${TARGET:-$BASE}
cd "$(dirname "$0")/.." || exit 1
fail=0
for t in smoke response_tabs folders_tree phase3 collection_delete create_collection delete resize_folder search var_autocomplete import_json; do
	out=$(BASE="$BASE" node "e2e/$t.mjs" 2>&1)
	if echo "$out" | grep -q 'SEMUA LULUS'; then
		printf '%-20s LULUS (%s assert)\n' "$t" "$(echo "$out" | grep -c '^ok')"
	else
		printf '%-20s GAGAL\n' "$t"
		echo "$out" | tail -5
		fail=1
	fi
done
exit $fail
