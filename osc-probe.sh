#!/usr/bin/env bash
# The time of `reframing` alone, for one node dragged over another frame of a large file, at a base and at this version, on one machine
# (`crates/diagram/examples/osc_times.rs`). It exits 0 when it measured, whatever the times and the verdicts.
# OSC_BASE: the version to compare with. OSC_ROW_SECONDS: a row is given up after this long (120), its check and drawing included.
# OSC_SECONDS: no new row after this long, the builds included (1080).
set -euo pipefail
cd "$(dirname "$0")"
base="${OSC_BASE:-61771c7f000f2c67392672fb902735cacaf609fb}"
row_seconds="${OSC_ROW_SECONDS:-120}"
seconds="${OSC_SECONDS:-1080}"
work="$(mktemp -d)"
git cat-file -e "$base^{commit}" 2> /dev/null || git fetch --quiet --no-tags --depth 1 origin "$base"
git worktree add --quiet --detach "$work/base" "$base"
mkdir -p "$work/base/crates/diagram/examples"
cp crates/diagram/examples/osc_times.rs "$work/base/crates/diagram/examples/"

# A target directory for each version: the two have packages of the same names.
build() {
    (cd "$1" && CARGO_PROFILE_RELEASE_LTO=off CARGO_TARGET_DIR="$work/$2" \
        cargo build --locked --release -p labcraft-diagram --example osc_times)
}
build "$work/base" of-base
build "$PWD" of-head

# The line of a row at one version, or why there is none.
measure() {
    local code=0 line
    line="$(timeout "$row_seconds" "$work/$1/release/examples/osc_times" "$2")" || code=$?
    if [ "$code" = 124 ]; then
        line="$2|no result in $row_seconds s|||||||"
    elif [ "$code" != 0 ]; then
        line="$2|ended with $code|||||||"
    fi
    printf '%s\n' "$line"
}

echo "cores $(nproc) | base $(git rev-parse --short "$base") | head $(git rev-parse --short HEAD) | milliseconds, the least and the middle of 3"
format='%-24s | %-22s | %10s | %10s | %-22s | %10s | %10s | %8s | %7s | %7s | %6s | %s\n'
# shellcheck disable=SC2059
printf "$format" row 'base says' 'base least' middle 'head says' 'head least' middle lines bodies ports MiB 'check and drawing, s'
missing=0
measured=0
for row in $("$work/of-head/release/examples/osc_times"); do
    if [ "$SECONDS" -gt "$seconds" ]; then
        echo "STOPPED before $row, after $seconds s"
        break
    fi
    of_base="$(measure of-base "$row")"
    of_head="$(measure of-head "$row")"
    # What the files hold is the same at both versions: shown once, from the one that has it.
    awk -F '|' -v format="$format" '
        function ms(micros) { return micros == "" ? "-" : sprintf("%.3f", micros / 1000) }
        NR == 1 { split($0, base, "|") }
        NR == 2 {
            split($0, head, "|")
            for (at = 5; at <= 9; at++) about[at] = head[at] == "" ? base[at] : head[at]
            printf format, base[1], base[2], ms(base[3]), ms(base[4]), head[2], ms(head[3]), ms(head[4]), about[5], about[6], about[7], \
                about[8] == "" ? "-" : sprintf("%.1f", about[8] / 1048576), about[9] == "" ? "-" : sprintf("%.1f", about[9] / 1000)
        }' <<< "$of_base"$'\n'"$of_head"
    if [ -n "$(cut -d '|' -f 3 <<< "$of_base")" ] && [ -n "$(cut -d '|' -f 3 <<< "$of_head")" ]; then
        measured=$((measured + 1))
    else
        missing=$((missing + 1))
    fi
    if [ "$(cut -d '|' -f 2 <<< "$of_base")" != "$(cut -d '|' -f 2 <<< "$of_head")" ]; then
        echo "VERDICT DIFFERS: $row"
    fi
done
git worktree remove --force "$work/base"
echo "$measured rows measured, $missing without a time"
[ "$measured" -gt 0 ]
