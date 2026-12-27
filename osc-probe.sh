#!/usr/bin/env bash
# What the canvas says of nodes dragged over another frame beside what `node.reframe` says at the drop, on generated programs in four parts:
# `default`, with `after:` and names bound twice, `plain`, with neither, `ordered`, with `after:` and labels alone, and `named`, with names
# bound twice alone. It exits 0 when the comparison ran, whatever it found. `osc_join.py` joins the logs of two versions.
# OSC_PROGRAMS: how many valid programs in each part (2000). OSC_SECONDS: no new batch of programs after this long, in each part (210).
# OSC_SHOW: the programs to print whole, with what the command writes (`default:536,plain:12`).
set -euo pipefail
cd "$(dirname "$0")"
# The two functions of the window that choose the `through` of a drop, from the sources of this version.
copy() {
    sed -n "/^\(pub(crate) \)\?fn $1(/,/^}/p" "$2" | sed '1s/^\(pub(crate) \)\?fn /pub(super) fn /' > "crates/engine/src/edits/osc_probe/$1.in"
    grep -q "^pub(super) fn $1(" "crates/engine/src/edits/osc_probe/$1.in" || { echo "no function $1 in $2" >&2; exit 1; }
}
copy passages crates/editor/src/wiring.rs
copy leaving_through crates/editor/src/lib.rs
cargo test --locked -p labcraft-engine --lib osc_the_canvas_and_node_reframe_agree -- --nocapture | tee osc-probe.log
# A filter that matches no test passes.
grep -q '^programs | named | ' osc-probe.log
