#!/usr/bin/env bash
# Bardwidth v0.15.0 | Isolated audio activity verification by Haytam Elbouhmidi.
set -euo pipefail

fixture=$(mktemp -d)
chmod 700 "$fixture"
pulse_pid=''
cleanup() {
    if [[ -n "$pulse_pid" ]]; then
        kill "$pulse_pid" 2>/dev/null || true
        wait "$pulse_pid" 2>/dev/null || true
    fi
    rm -rf "$fixture"
}
trap cleanup EXIT
export PULSE_SERVER="unix:$fixture/native"
export BARDWIDTH_PULSE_FIXTURE=1
pulseaudio -n --daemonize=no --use-pid-file=no --exit-idle-time=-1 \
    --load="module-native-protocol-unix socket=$fixture/native auth-anonymous=1" \
    --load="module-null-sink sink_name=bardwidth_fixture_015 sink_properties=device.description=BardwidthFixture" \
    >"$fixture/server.log" 2>&1 &
pulse_pid=$!
ready=false
for attempt in {1..50}; do
    if pactl info >/dev/null 2>&1; then
        ready=true
        break
    fi
    if ! kill -0 "$pulse_pid" 2>/dev/null; then
        break
    fi
    sleep 0.1
done
if [[ "$ready" != true ]]; then
    cat "$fixture/server.log" >&2
    printf '%s\n' 'The isolated audio fixture server did not start.' >&2
    exit 1
fi
cargo test --locked system_context::linux::pulse::tests::live_isolated_pulse_levels_calls_and_game_exclusion -- --ignored --exact --nocapture
