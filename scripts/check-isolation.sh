#!/usr/bin/env bash
# Enforces the crate isolation rules of openspec/CONTRACTS.md §1.
set -euo pipefail

fail=0

if cargo tree -p notefy-dsp | grep -Eq 'nih_plug|nih-plug|egui|baseview'; then
    echo "FAIL: notefy-dsp depends on a GUI/plugin crate" >&2
    fail=1
fi

if cargo tree -p notefy-ui | grep -Eq 'nih_plug|nih-plug'; then
    echo "FAIL: notefy-ui depends on nih_plug" >&2
    fail=1
fi

# `cargo tree -d` only lists duplicates, so count distinct versions in the full tree.
egui_versions=$(cargo tree | grep -E '[[:space:]]egui v[0-9]' | sed -E 's/.*[[:space:]]egui v([^ ]+).*/\1/' | sort -u)
egui_count=$(printf '%s\n' "$egui_versions" | grep -c . || true)
if [ "$egui_count" -ne 1 ]; then
    echo "FAIL: expected exactly one egui version, found: ${egui_versions:-none}" >&2
    fail=1
fi

if [ "$fail" -eq 0 ]; then
    echo "crate isolation OK (egui $egui_versions only)"
fi
exit "$fail"
