#!/usr/bin/env bash
# Compares two builds of `labcraft-cli`: a base, and the parent of the commit that carries this script. It runs `node.reframe` on generated
# programs that have `wire` entries in `layout`, and judges the diagnostics and the routes of what each writes. Everything goes to the log.
#
# Exit status: 1 when the head is worse than the base in a count, or loses or shifts one route wrongly; 2 when the probe itself could not
# work; 0 otherwise.
#
# OSC_BASE, OSC_HEAD: other commits. OSC_WORK: an empty folder to work in. OSC_COUNT: programs made. OSC_MOVES: commands for each.
# OSC_SEED: their seed. OSC_JOBS: commands at a time. OSC_SECONDS: the time that the whole script takes at most, builds included; what does
# not fit is said in the log.
set -euo pipefail

started=$SECONDS
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
base=${OSC_BASE:-8eb5cc809b3433fd74d76d50d19e46fc700043b7}
upstream=https://github.com/corail-labs/labcraft
limit=${OSC_SECONDS:-1320}
work=${OSC_WORK:-$(mktemp -d "${RUNNER_TEMP:-/tmp}/osc-probe-XXXXXX")}

fail() {
    echo "THE PROBE COULD NOT WORK: $*"
    exit 2
}

heading() {
    printf '\n%s\n== %s\n%s\n' "$(printf '=%.0s' {1..100})" "$1" "$(printf '=%.0s' {1..100})"
}

left() {
    echo $((limit - (SECONDS - started)))
}

cd "$here"
heading "The tests of the probe"
python3 -I -B osc_test.py 2>&1 || fail "its own tests fail"

heading "Commits"
if [[ -n ${OSC_HEAD:-} ]]; then
    head=$(git rev-parse --verify --quiet "$OSC_HEAD^{commit}") || fail "no commit $OSC_HEAD"
else
    [[ $(git cat-file commit HEAD | grep -c '^parent ') == 1 ]] || fail "HEAD must have one parent: check out the head of the branch, not a merge"
    # A checkout of one commit does not hold its parent.
    git cat-file -e 'HEAD^^{commit}' 2>/dev/null || git fetch --quiet --deepen=1 origin "$(git rev-parse HEAD)" ||
        fail "the parent of HEAD cannot be fetched"
    head=$(git rev-parse --verify --quiet 'HEAD^^{commit}') || fail "HEAD has no parent"
fi
if git cat-file -e "$head:osc-probe.sh" 2>/dev/null; then
    fail "$head carries the probe: the commit that adds it must be the last one"
fi
git cat-file -e "$base^{commit}" 2>/dev/null || git fetch --quiet --depth=1 "$upstream" "$base" || fail "the base $base cannot be fetched"
base=$(git rev-parse --verify --quiet "$base^{commit}") || fail "no commit $base"
echo "base: $(git log -1 --format='%H %s' "$base")"
echo "head: $(git log -1 --format='%H %s' "$head")"
echo "files that the commit of the probe changes: $(git diff --name-only "$head" HEAD | tr '\n' ' ')"
[[ $base != "$head" ]] || echo "THE TWO COMMITS ARE THE SAME: this run compares a build with itself."

heading "Builds"
for build in base head; do
    git worktree add --quiet --detach "$work/$build-tree" "${!build}" || fail "no worktree for the $build"
    (cd "$work/$build-tree" && rustup toolchain install --no-self-update) >"$work/$build-build.log" 2>&1 || {
        tail -n 40 "$work/$build-build.log"
        fail "no toolchain for the $build"
    }
done
# Side by side, so that the end of each, which uses one core, does not leave the others idle.
declare -A builder
for build in base head; do
    (
        cd "$work/$build-tree"
        CARGO_TARGET_DIR="$work/$build-target" CARGO_TERM_COLOR=never CARGO_INCREMENTAL=0 \
            timeout "$((limit - 120))" cargo build --release --locked --package labcraft-cli
    ) >>"$work/$build-build.log" 2>&1 &
    builder[$build]=$!
done
failed=
for build in base head; do
    if wait "${builder[$build]}"; then
        echo "$build: built, $((SECONDS - started)) s after the start"
    else
        failed="$failed $build"
        echo "$build: the build failed, the end of its log:"
        tail -n 80 "$work/$build-build.log"
    fi
done
[[ -z $failed ]] || fail "no build of:$failed"
for build in base head; do
    [[ -x $work/$build-target/release/labcraft-cli ]] || fail "no labcraft-cli of the $build"
    echo "$build: $("$work/$build-target/release/labcraft-cli" version)"
done
echo "$(left) s are left for the programs."
[[ $(left) -ge 120 ]] || fail "the builds took the time of the rest: OSC_SECONDS is $limit"

status=0
python3 -I -B -u "$here/osc_run.py" --base "$work/base-target/release/labcraft-cli" --head "$work/head-target/release/labcraft-cli" \
    --work "$work/run" --count "${OSC_COUNT:-3000}" --moves "${OSC_MOVES:-3}" --seed "${OSC_SEED:-1023}" --jobs "${OSC_JOBS:-$(nproc)}" \
    --seconds "$(($(left) - 30))" || status=$?

heading "Verdict"
case $status in
    0) echo "nothing against the head" ;;
    1) echo "THE HEAD IS WORSE, or loses or shifts a route wrongly: read the verdict above" ;;
    *) echo "THE PROBE COULD NOT WORK (status $status)" ;;
esac
echo "$((SECONDS - started)) s in all."
[[ $status == 0 || $status == 1 ]] || exit 2
exit "$status"
