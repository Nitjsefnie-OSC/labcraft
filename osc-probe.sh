#!/usr/bin/env bash
# Times three builds of `labcraft-cli` on large files: `main` as the branch has it, the old head, and this checkout. Everything goes to the log.
#
# Made for the workflow `osc-adv-955c.yml`, whose job has 30 minutes: about 120 s to start, 320 s for the three builds side by side, 600 s for
# the rows.
#
# Exit status: 1 when a row of this checkout is over 512 MiB or slower than 1.5 times `main` plus 0.2 s, or when a command answers an error; 2
# when the probe itself could not work; 0 otherwise.
#
# OSC_SECONDS: the time that the whole script takes at most, builds included; a row that does not fit is said in the log.
set -euo pipefail

started=$SECONDS
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
main=1729200e985d44b6f8474493f120d5d44b25245d
old=56316c5d22e26bb8765e369ee479f76f84e3d012
upstream=https://github.com/corail-labs/labcraft
limit=${OSC_SECONDS:-1560}
work=$(mktemp -d "${RUNNER_TEMP:-/tmp}/osc-probe-XXXXXX")

fail() {
    echo "THE PROBE COULD NOT WORK: $*"
    exit 2
}

cd "$here"
echo "== Commits"
# A checkout of one commit does not hold its parent.
git cat-file -e 'HEAD^^{commit}' 2>/dev/null || git fetch --quiet --deepen=1 origin "$(git rev-parse HEAD)" || fail "the parent of HEAD cannot be fetched"
# This checkout is built as it is: only the files of the probe may tell it from the commit under test.
changed=$(git diff --name-only 'HEAD^' HEAD)
if grep -v '^osc' <<<"$changed"; then fail "the last commit changes more than the probe"; fi
for commit in "$main" "$old"; do
    git cat-file -e "$commit^{commit}" 2>/dev/null || git fetch --quiet --depth=1 origin "$commit" || git fetch --quiet --depth=1 "$upstream" "$commit" ||
        fail "$commit cannot be fetched"
done
echo "main: $(git log -1 --format='%H %s' "$main")"
echo "old:  $(git log -1 --format='%H %s' "$old")"
echo "new:  $(git log -1 --format='%H %s' 'HEAD^')"

echo "== Builds"
export CARGO_TERM_COLOR=never CARGO_INCREMENTAL=0
declare -A tree=([main]=$work/main [old]=$work/old [new]=$here) builder
for build in main old; do
    git worktree add --quiet --detach "${tree[$build]}" "${!build}" || fail "no worktree for $build"
    (cd "${tree[$build]}" && rustup toolchain install --no-self-update) >/dev/null 2>&1 || fail "no toolchain for $build"
done
for build in main old new; do
    (cd "${tree[$build]}" && timeout "$((limit - 300))" cargo build --release --locked --package labcraft-cli) >"$work/$build.log" 2>&1 &
    builder[$build]=$!
done
for build in main old new; do
    wait "${builder[$build]}" || {
        tail -n 80 "$work/$build.log"
        fail "no build of $build"
    }
    echo "$build: built, $((SECONDS - started)) s after the start"
done

status=0
python3 -I -B -u "$here/osc_times.py" --work "$work/run" --seconds "$((limit - (SECONDS - started)))" \
    --main "$work/main/target/release/labcraft-cli" --old "$work/old/target/release/labcraft-cli" --new "$here/target/release/labcraft-cli" || status=$?
echo "$((SECONDS - started)) s in all."
exit "$status"
