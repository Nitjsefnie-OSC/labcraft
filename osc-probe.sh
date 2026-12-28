timeout -k 10 1800 cargo test --release --locked -p labcraft-diagram --lib tests::probe -- --nocapture --test-threads=1 > "$RUNNER_TEMP/out/log.txt" 2> "$RUNNER_TEMP/out/err.txt"
s=$?
tail -30 "$RUNNER_TEMP/out/err.txt"
exit $s
