#!/bin/bash
# Run every E2E suite against a live API and print one line per suite.
# BASE   = alamat UI/API yang dibuka browser (default :8091)
# TARGET = alamat yang dipanggil dari dalam API; untuk container pakai
#          TARGET=http://host.docker.internal:8085
BASE=${BASE:-http://127.0.0.1:8091}
export BASE
export TARGET=${TARGET:-$BASE}
# Alamat yang dipakai API untuk memanggil balik echo server milik suite (multipart).
# API di container butuh host.docker.internal; API di host butuh 127.0.0.1.
export ECHO_HOST=${ECHO_HOST:-127.0.0.1}
cd "$(dirname "$0")/.." || exit 1
fail=0
for t in smoke response_tabs response_resize response_single lan_invite folders_tree phase3 collection_delete create_collection rename_request scope_inherit merge_collection rename_collection multipart body_bulk_edit delete resize_folder search search_parents var_autocomplete sidebar_padding folder_order multi_select import_json; do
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
