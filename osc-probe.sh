#!/usr/bin/env bash
# Compares two builds of `labcraft-cli`: a base, and the parent of the commit that carries this script. It runs `structure.surround`,
# `function.extract` and `node.reframe` on generated programs, judges what each writes, then times large files. Everything goes to the log.
#
# Exit status: 1 when the head has a place that reads another value, a false refusal that the base does not give, or a row slower than 1.5
# times the base plus 0.2 s; 2 when the probe itself could not work; 0 otherwise.
#
# OSC_BASE, OSC_HEAD: other commits. OSC_WORK: an empty folder to work in. OSC_COUNT: programs for each command. OSC_SEED: their seed.
# OSC_JOBS: programs at a time. OSC_SECONDS: the time that the whole script takes at most, builds included; what does not fit is said in the log.
set -euo pipefail

started=$SECONDS
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
base=${OSC_BASE:-b23a6ed0f04306c4193de6db1ff2178ec12eecdd}
upstream=https://github.com/corail-labs/labcraft
limit=${OSC_SECONDS:-1380}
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
echo "$(left) s are left for the programs and the large files."
[[ $(left) -ge 120 ]] || fail "the builds took the time of the rest: OSC_SECONDS is $limit"

clis=(--base "$work/base-target/release/labcraft-cli" --head "$work/head-target/release/labcraft-cli")
programs=0
python3 -I -B -u "$here/osc_run.py" "${clis[@]}" --work "$work/run" --count "${OSC_COUNT:-1500}" --seed "${OSC_SEED:-1051}" \
    --jobs "${OSC_JOBS:-$(nproc)}" --seconds "$(($(left) * 2 / 5))" || programs=$?
# The rows are timed alone, after the programs.
large=0
seconds=$(($(left) - 30))
python3 -I -B -u "$here/osc_large.py" "${clis[@]}" --work "$work/large" --seconds "$((seconds > 0 ? seconds : 0))" || large=$?

heading "Verdict"
say() {
    case $2 in
        0) echo "$1: nothing against the head" ;;
        1) echo "$1: THE HEAD IS WORSE, read the verdict of that part" ;;
        *) echo "$1: THE PROBE COULD NOT WORK (status $2)" ;;
    esac
}
say programs "$programs"
say "large files" "$large"
echo "$((SECONDS - started)) s in all."
if [[ $programs == 1 || $large == 1 ]]; then
    exit 1
fi
[[ $programs == 0 && $large == 0 ]] || exit 2
