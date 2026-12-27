#!/usr/bin/env bash
# Times `node.reframe` on large files with three builds of `labcraft-cli`, side by side: `main`, an old head, and the parent of the commit that
# carries this script. Everything goes to the log.
#
# Exit status: 1 when a row of the head is slower than 1.5 times `main` plus 0.2 s; 2 when the probe itself could not work; 0 otherwise.
#
# OSC_BASE (`main`), OSC_OLD, OSC_HEAD: other commits. OSC_WORK: an empty folder to work in. OSC_SECONDS: the time that the whole script takes
# at most, builds included; what does not fit is said in the log.
set -euo pipefail

started=$SECONDS
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
main=${OSC_BASE:-32fbf4062527bb90bd5c43c3e7e302591f1c0a54}
old=${OSC_OLD:-de7650e27176fec89fae4ac4c898582a5d1479fc}
upstream=https://github.com/corail-labs/labcraft
fork=https://github.com/Nitjsefnie-OSC/labcraft
limit=${OSC_SECONDS:-1500}
builds=(main old head)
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
git cat-file -e "$main^{commit}" 2>/dev/null || git fetch --quiet --depth=1 "$upstream" "$main" || fail "\`main\`, $main, cannot be fetched"
git cat-file -e "$old^{commit}" 2>/dev/null || git fetch --quiet --depth=1 "$fork" "$old" || fail "the old head $old cannot be fetched"
main=$(git rev-parse --verify --quiet "$main^{commit}") || fail "no commit for \`main\`"
old=$(git rev-parse --verify --quiet "$old^{commit}") || fail "no commit for the old head"
for build in "${builds[@]}"; do
    echo "$build: $(git log -1 --format='%H %s' "${!build}")"
done
echo "files that the commit of the probe changes: $(git diff --name-only "$head" HEAD | tr '\n' ' ')"
[[ $main != "$head" ]] || echo "\`main\` AND THE HEAD ARE ONE COMMIT: this run compares a build with itself."

heading "Builds"
for build in "${builds[@]}"; do
    git worktree add --quiet --detach "$work/$build-tree" "${!build}" || fail "no worktree for the $build"
    (cd "$work/$build-tree" && rustup toolchain install --no-self-update) >"$work/$build-build.log" 2>&1 || {
        tail -n 40 "$work/$build-build.log"
        fail "no toolchain for the $build"
    }
done
# Side by side, so that the end of each, which uses one core, does not leave the others idle.
declare -A builder
for build in "${builds[@]}"; do
    (
        cd "$work/$build-tree"
        CARGO_TARGET_DIR="$work/$build-target" CARGO_TERM_COLOR=never CARGO_INCREMENTAL=0 \
            timeout "$((limit - 120))" cargo build --release --locked --package labcraft-cli
    ) >>"$work/$build-build.log" 2>&1 &
    builder[$build]=$!
done
failed=
for build in "${builds[@]}"; do
    if wait "${builder[$build]}"; then
        echo "$build: built, $((SECONDS - started)) s after the start"
    else
        failed="$failed $build"
        echo "$build: the build failed, the end of its log:"
        tail -n 80 "$work/$build-build.log"
    fi
done
[[ -z $failed ]] || fail "no build of:$failed"
for build in "${builds[@]}"; do
    [[ -x $work/$build-target/release/labcraft-cli ]] || fail "no labcraft-cli of the $build"
    echo "$build: $("$work/$build-target/release/labcraft-cli" version)"
done
echo "$(left) s are left for the large files."
[[ $(left) -ge 240 ]] || fail "the builds took the time of the rest: OSC_SECONDS is $limit"

# A row that has begun ends after the time given: two minutes are kept for it.
seconds=$(($(left) - 120))
status=0
python3 -I -B -u "$here/osc_large.py" --main "$work/main-target/release/labcraft-cli" --old "$work/old-target/release/labcraft-cli" \
    --head "$work/head-target/release/labcraft-cli" --work "$work/large" --seconds "$seconds" || status=$?

heading "Verdict"
case $status in
    0) echo "nothing against the head" ;;
    1) echo "THE HEAD IS SLOWER on a row: read the verdict above" ;;
    *) echo "THE PROBE COULD NOT WORK (status $status)" ;;
esac
echo "$((SECONDS - started)) s in all."
[[ $status == 0 || $status == 1 ]] || exit 2
exit "$status"
