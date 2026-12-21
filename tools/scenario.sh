#!/usr/bin/env bash
# Run game scenarios on a virtual (headless) Wayland screen, so no window shows up and several
# agents can run checks at the same time.
#
#   tools/scenario.sh smoke hud        # these scenarios
#   tools/scenario.sh all              # every scenario in src/scenario.rs
#
# Prints each scenario's PASS/FAIL line, saves target/scenario-<name>.png, and exits 1 if any
# failed. Needs weston (headless backend, GPU renderer). Logs: target/scenario-<name>.log.
set -u
cd "$(dirname "$0")/.."

if [ "${1:-}" = "all" ]; then
    # the names in the SCENARIOS list
    set -- $(sed -n '/^const SCENARIOS/,/^];/p' src/scenario.rs | grep -oP '^\s*"\K[a-z0-9_-]+(?=",)')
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
for name in "$@"; do
    WAYLAND_DISPLAY="$socket" SCENARIO="$name" timeout 300 cargo run --quiet > "target/scenario-$name.log" 2>&1
    code=$?
    verdict=$(grep -h "SCENARIO $name: \(PASS\|FAIL\)" "target/scenario-$name.log" | tail -1)
    echo "${verdict:-SCENARIO $name: no verdict (exit $code), see target/scenario-$name.log}"
    [ $code -eq 0 ] && [ -n "$verdict" ] || failed+=("$name")
done

if [ ${#failed[@]} -gt 0 ]; then
    echo "FAILED: ${failed[*]}"
    exit 1
fi
echo "all passed: $*"
