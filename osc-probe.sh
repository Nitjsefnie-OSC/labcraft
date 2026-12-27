#!/usr/bin/env bash
# What the canvas says of a gesture beside what the command says, on generated programs. It exits 0 when the comparison ran, whatever
# it found. OSC_PROGRAMS: how many valid programs (1600). OSC_SECONDS: no new batch of programs after this long (720).
set -euo pipefail
cd "$(dirname "$0")"
OSC_NOTCHES="$(mktemp)"
export OSC_NOTCHES
# Both crates in each command, so that the second one builds nothing.
probe() {
    cargo test --locked -p labcraft-engine -p labcraft-editor --lib "$1" -- --nocapture
}
probe osc_canvas_and_commands_agree
# A filter that matches no test passes: the first one wrote the carries.
test -s "$OSC_NOTCHES"
probe osc_the_menu_of_a_carry_and_the_command_agree
rm -f "$OSC_NOTCHES"
