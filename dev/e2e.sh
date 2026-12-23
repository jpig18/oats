#!/bin/bash
# End-to-end test against dev/mock_granola.py with fake audio, on a private X
# display and bus: it never touches the real desktop, microphone, keyring or a
# Granola account. Needs Xvfb, a debug build, the base model and some speech.
#
# usage: OATS_FAKE_SPEECH=speech.raw OATS_TEST_MODEL=ggml-base.bin dev/e2e.sh OUTDIR
set -u
cd "$(dirname "$0")/.."
OUT=$(realpath -m "$1"); mkdir -p "$OUT"; rm -f "$OUT"/{mock.log,url,app.log}
: "${OATS_FAKE_SPEECH:?}" "${OATS_TEST_MODEL:?}"
export OATS_FAKE_SPEECH
XROOT="${OATS_XVFB_ROOT:-$HOME/.local/xvfb/root}"
XVFB=$(command -v Xvfb || echo "$XROOT/usr/bin/Xvfb")
RT=$(mktemp -d); chmod 700 "$RT"; PIDS=()
trap 'kill "${PIDS[@]}" 2>/dev/null; wait 2>/dev/null; rm -rf "$RT"' EXIT

mkdir -p "$RT/bin" "$RT/data/rusty-oats/models" "$RT/config/rusty-oats"
ln -s "$PWD/dev/fake-pw-record" "$RT/bin/pw-record"
ln -s "$(realpath "$OATS_TEST_MODEL")" "$RT/data/rusty-oats/models/ggml-base.bin"
echo '{"model":"base","language":"en"}' > "$RT/config/rusty-oats/settings.json"
# A bus with no activatable services: no keyring prompt, no portals.
cat > "$RT/bus.conf" <<'X'
<!DOCTYPE busconfig PUBLIC "-//freedesktop//DTD D-Bus Bus Configuration 1.0//EN" "http://www.freedesktop.org/standards/dbus/1.0/busconfig.dtd">
<busconfig><type>session</type><listen>unix:tmpdir=/tmp</listen><auth>EXTERNAL</auth>
<policy context="default"><allow send_destination="*" eavesdrop="true"/><allow eavesdrop="true"/><allow own="*"/></policy></busconfig>
X
D=$((200 + RANDOM % 300)); PORT=$((20000 + RANDOM % 20000))
LD_LIBRARY_PATH="$XROOT/usr/lib/x86_64-linux-gnu" "$XVFB" ":$D" -screen 0 1200x800x24 -nolisten tcp >/dev/null 2>&1 & PIDS+=($!)
python3 dev/mock_granola.py "$PORT" "$OUT/mock.log" 2>"$OUT/mock.err" & PIDS+=($!)
sleep 1
env -u WAYLAND_DISPLAY DISPLAY=":$D" GDK_BACKEND=x11 XDG_RUNTIME_DIR="$RT" XDG_DATA_HOME="$RT/data" XDG_CONFIG_HOME="$RT/config" \
  XDG_CACHE_HOME="$RT/cache" PATH="$RT/bin:$PATH" OATS_MCP_URL="http://127.0.0.1:$PORT/mcp" OATS_SIGN_IN_URL_FILE="$OUT/url" \
  OATS_DEBUG_SCRIPT="$PWD/dev/e2e.js" nice -n 10 dbus-run-session --config-file="$RT/bus.conf" -- target/debug/rusty-oats >"$OUT/app.log" 2>&1 & PIDS+=($!)

shot() { DISPLAY=":$D" gst-launch-1.0 -q ximagesrc num-buffers=1 use-damage=0 ! videoconvert ! pngenc ! filesink location="$OUT/$1.png" 2>/dev/null; }
sleep 4; shot welcome
for _ in $(seq 1 100); do [ -s "$OUT/url" ] && break; sleep 0.2; done
curl -sSL -o "$OUT/callback.html" "$(cat "$OUT/url")"
# Take each picture the script asks for, until it signs out.
taken=" "
for _ in $(seq 1 500); do
  for name in $(grep -o 'SHOT [a-z-]*' "$OUT/mock.log" 2>/dev/null | cut -d' ' -f2); do
    case "$taken" in *" $name "*) ;; *) shot "$name"; taken="$taken$name ";; esac
  done
  grep -q '"revoked"' "$OUT/mock.log" 2>/dev/null && break
  sleep 0.2
done
sleep 1; shot final
cp -r "$RT/data/rusty-oats/recordings" "$OUT/" 2>/dev/null
ls -l "$RT/data/rusty-oats/"
grep -q '"revoked"' "$OUT/mock.log" && echo "E2E PASS" || { echo "E2E FAIL (see $OUT)"; exit 1; }
