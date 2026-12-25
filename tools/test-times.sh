#!/bin/sh
# Measures every `cargo test` test on its own and lists the heaviest, in CPU instructions (millions):
# unlike time, that barely depends on how busy the machine is. Budget: see "Tests must take seconds"
# in AGENTS.md. Without `perf` it falls back to wall time.
# Usage: tools/test-times.sh [how many to show, default 10]
bin=$(cargo test --no-run 2>&1 | grep -oE 'target/debug/deps/geetheeaah2-[0-9a-f]+' | head -1) || exit 1
# dynamic Bevy: the binary needs the deps folder and Rust's own libraries
export LD_LIBRARY_PATH="$PWD/target/debug/deps:$(rustc --print sysroot)/lib/rustlib/$(rustc -vV | sed -n 's/host: //p')/lib"
out=$(mktemp)
# every test runs in its own process here; subtract what starting the binary costs (about 55 M),
# which a normal `cargo test` run pays once, not per test
startup=0
if command -v perf >/dev/null; then
    perf stat -x, -e instructions:u -o "$out" taskset -c 0 "$bin" --exact no_such_test --test-threads=1 >/dev/null 2>&1
    startup=$(awk -F, '/instructions/ { n += $1 } END { printf "%d", n / 1000000 }' "$out")
fi
"$bin" --list 2>/dev/null | sed -n 's/: test$//p' | while read -r t; do
    if command -v perf >/dev/null; then
        # one line per core type (performance and efficiency cores): add them up
        # pinned to one core: on a hybrid CPU a test moving between core types gets two scaled
        # estimates added up (669 M pinned vs 1,000-1,600 M unpinned for the same test)
        perf stat -x, -e instructions:u -o "$out" taskset -c 0 "$bin" --exact "$t" --test-threads=1 >/dev/null 2>&1
        echo "$(awk -F, -v s="$startup" '/instructions/ { n += $1 } END { printf "%d", n / 1000000 - s }' "$out") M  $t"
    else
        s=$(date +%s%N); "$bin" --exact "$t" >/dev/null 2>&1; echo "$(( ($(date +%s%N) - s) / 1000000 )) ms  $t"
    fi
done | sort -rn > "$out.all"
head -n "${1:-10}" "$out.all"
awk -v s="$startup" '{ n += $1 } END { printf "total: %d M instructions (%d tests, %d M on average; start-up of %d M per test not counted)\n", n, NR, n / NR, s }' "$out.all"
rm -f "$out" "$out.all"
