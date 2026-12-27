#!/usr/bin/env bash
# What the canvas says of a gesture beside what the command says, on generated programs: the default ones, then the plain ones, which
# have no `after:` and no name bound twice, each line of theirs after `plain `. It exits 0 when the comparisons ran, whatever they found.
# OSC_PROGRAMS: how many valid programs each time (1600). OSC_SECONDS: no new batch of programs after this long, each time (420).
# OSC_SHOW: the default programs to show, with what the command writes where the canvas alone sees a cycle.
set -euo pipefail
cd "$(dirname "$0")"
OSC_NOTCHES="$(mktemp)"
export OSC_NOTCHES
# Both crates in each command, so that the later ones build nothing.
probe() {
    cargo test --locked -p labcraft-engine -p labcraft-editor --lib "$1" -- --nocapture
}
compare() {
    : > "$OSC_NOTCHES"
    probe osc_canvas_and_commands_agree
    # A filter that matches no test passes: the first one wrote the carries.
    test -s "$OSC_NOTCHES"
    probe osc_the_menu_of_a_carry_and_the_command_agree
}
show="${OSC_SHOW-536,649}"
unset OSC_SHOW OSC_PLAIN
export OSC_SHOW="$show"
compare
unset OSC_SHOW
export OSC_PLAIN=1
compare 2>&1 | sed 's/^/plain /'
rm -f "$OSC_NOTCHES"
