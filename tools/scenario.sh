#!/usr/bin/env bash
# Run game scenarios on a virtual (headless) Wayland screen, so no window shows up and several
# agents can run checks at the same time.
#
#   tools/scenario.sh smoke hud        # these scenarios
#   tools/scenario.sh all              # every scenario in src/scenario.rs but perf* and PENDING
#
# Most checks are tests in `cargo test` (src/checks); scenarios are for what needs the screen.
# Prints each scenario's PASS/FAIL line and the real seconds it took, saves target/scenario-<name>.png, and exits 1 if any
# failed. Needs weston (headless backend, GPU renderer). Logs: target/scenario-<name>.log.
set -u
cd "$(dirname "$0")/.."

if [ "${1:-}" = "all" ]; then
    # the names in the SCENARIOS list, without the measurements (perf*) and the slow PENDING ones
    pending=$(grep -oP '^const PENDING.*' src/scenario.rs | grep -oP '"\K[a-z0-9_-]+(?=")')
    set -- $(sed -n '/^const SCENARIOS/,/^];/p' src/scenario.rs | grep -oP '^\s*"\K[a-z0-9_-]+(?=",)' | grep -v '^perf' | grep -vxF "$pending")
fi
[ $# -gt 0 ] || { echo "usage: tools/scenario.sh <scenario>... | all"; exit 2; }

cargo build --quiet || exit 1

socket="wl-scenario-$$"
weston --backend=headless --renderer=gl --socket="$socket" --width=1280 --height=720 --idle-time=0 \
    > "target/weston-$$.log" 2>&1 &
weston_pid=$!
trap 'kill $weston_pid 2>/dev/null; rm -f target/weston-$$.log' EXIT
for _ in $(seq 50); do [ -S "$XDG_RUNTIME_DIR/$socket" ] && break; sleep 0.1; done

failed=()
all_start=$SECONDS
for name in "$@"; do
    start=$EPOCHREALTIME
    WAYLAND_DISPLAY="$socket" SCENARIO="$name" timeout 300 cargo run --quiet > "target/scenario-$name.log" 2>&1
    code=$?
    took=$(awk "BEGIN { print $EPOCHREALTIME - $start }")
    verdict=$(grep -h "SCENARIO $name: \(PASS\|FAIL\)" "target/scenario-$name.log" | tail -1)
    printf '%s (%.1f s)\n' "${verdict:-SCENARIO $name: no verdict (exit $code), see target/scenario-$name.log}" "$took"
    [ $code -eq 0 ] && [ -n "$verdict" ] || failed+=("$name")
done

if [ ${#failed[@]} -gt 0 ]; then
    echo "FAILED: ${failed[*]}"
    exit 1
fi
echo "all passed in $((SECONDS - all_start)) s: $*"
