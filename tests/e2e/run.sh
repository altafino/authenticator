#!/usr/bin/env bash
# End-to-end tests: drive the real app through WebKitWebDriver (Linux only).
#
# Isolation: temp XDG dirs and the in-memory secret store. Nothing touches your
# real database or keyring.
#
# Usage: tests/e2e/run.sh            (builds first)
#        E2E_NO_BUILD=1 tests/e2e/run.sh
set -euo pipefail
cd "$(dirname "$0")/../.."

command -v WebKitWebDriver >/dev/null || { echo "WebKitWebDriver not found (webkit2gtk-4.1 driver package)" >&2; exit 1; }
command -v oathtool >/dev/null || { echo "oathtool not found (oath-toolkit)" >&2; exit 1; }
command -v xclip >/dev/null || { echo "xclip not found (xclip)" >&2; exit 1; }

if [ -z "${E2E_NO_BUILD:-}" ]; then
  pnpm --dir ui build >/dev/null
  cargo build -p authenticator --features custom-protocol --quiet
fi

# The single-instance guard uses the D-Bus session bus on Linux. Headless (CI): start a
# private bus. Desktop: use yours, but a running copy of the app would take over the launch.
if [ -z "${DBUS_SESSION_BUS_ADDRESS:-}" ] && [ -z "${E2E_IN_DBUS:-}" ]; then
  E2E_IN_DBUS=1 E2E_NO_BUILD=1 exec dbus-run-session -- "$0"
fi
# On a private bus (E2E_IN_DBUS) a running copy cannot interfere.
if [ -z "${E2E_IN_DBUS:-}" ] && { pgrep -x altafino-authen >/dev/null || pgrep -x authenticator >/dev/null; }; then
  echo "Close the running Authenticator first: single-instance would hand the test launch to it." >&2
  exit 1
fi

WORK=$(mktemp -d "${TMPDIR:-/tmp}/authenticator-e2e.XXXXXX")
cleanup() {
  kill "${WD_PID:-}" 2>/dev/null || true
  chmod -R u+w "$WORK" 2>/dev/null || true
  if [ -n "${E2E_KEEP:-}" ]; then echo "kept $WORK"; else rm -rf "$WORK"; fi
}
trap cleanup EXIT
mkdir -p "$WORK/config" "$WORK/data" "$WORK/cache" "$WORK/shots"

export XDG_CONFIG_HOME="$WORK/config" XDG_DATA_HOME="$WORK/data" XDG_CACHE_HOME="$WORK/cache"
export AUTHENTICATOR_SECRET_BACKEND=memory
export TAURI_WEBVIEW_AUTOMATION=true
export E2E_WORK="$WORK" E2E_BIN="$PWD/target/debug/authenticator"
PORT=${E2E_PORT:-4445}
export E2E_WD="http://127.0.0.1:$PORT"

WebKitWebDriver --port="$PORT" >"$WORK/webdriver.log" 2>&1 &
WD_PID=$!
for _ in $(seq 50); do curl -fs "$E2E_WD/status" >/dev/null 2>&1 && break; sleep 0.1; done
python3 -u tests/e2e/e2e.py
