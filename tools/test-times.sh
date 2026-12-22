#!/bin/sh
# Times every `cargo test` test on its own and lists the slowest (budget: 0.5 s each; see AGENTS.md).
# Usage: tools/test-times.sh [how many to show, default 10]
bin=$(cargo test --no-run 2>&1 | grep -oE 'target/debug/deps/geetheeaah2-[0-9a-f]+' | head -1) || exit 1
# dynamic Bevy: the binary needs the deps folder and Rust's own libraries
export LD_LIBRARY_PATH="$PWD/target/debug/deps:$(rustc --print sysroot)/lib/rustlib/$(rustc -vV | sed -n 's/host: //p')/lib"
"$bin" --list 2>/dev/null | sed -n 's/: test$//p' | while read -r t; do
    s=$(date +%s%N); "$bin" --exact "$t" >/dev/null 2>&1; echo "$(( ($(date +%s%N) - s) / 1000000 )) ms  $t"
done | sort -rn | head -n "${1:-10}"
echo "load: $(cut -d' ' -f1 /proc/loadavg) (times grow with load)"
