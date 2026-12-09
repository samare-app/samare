#!/usr/bin/env bash
# SPDX-License-Identifier: GPL-3.0-or-later
#
# Fuzzes every target, or the ones named, for the same number of seconds
# each. Writes the seeds first. Used by the CI and by hand:
#
#   core/fuzz/run.sh 60
#   core/fuzz/run.sh 600 plaintext
#
# A crash stops the script with a non-zero status. The input is saved in
# core/fuzz/artifacts/<target>/. See core/fuzz/README.md.

set -euo pipefail

if [ $# -lt 1 ]; then
    echo "usage: $0 <seconds per target> [target...]" >&2
    exit 2
fi
seconds=$1
shift

cd "$(dirname "$0")/.."

# One line per target: name and -max_len.
list=$(cargo run --manifest-path fuzz/Cargo.toml --locked --quiet \
    --no-default-features --example seeds)

while read -r target max_len; do
    if [ $# -gt 0 ] && [[ " $* " != *" $target "* ]]; then
        continue
    fi
    echo "== $target: ${seconds}s"
    # -timeout: one input takes at most 1 s. Each allocation is capped at
    # 1 MiB by the targets themselves (src/lib.rs). -rss_limit_mb caps the
    # whole process.
    cargo fuzz run --sanitizer none "$target" -- \
        -max_total_time="$seconds" \
        -timeout=1 \
        -rss_limit_mb=512 \
        -max_len="$max_len" \
        -print_final_stats=1 </dev/null
done <<< "$list"
