#!/usr/bin/env bash
# Capture the current mainnet state into mainnet.json. A public RPC can be slow
# or refuse some requests, so this tries a few times.
set -euo pipefail
cd "$(dirname "$0")/.."

cargo test --locked --no-run
attempts=5
for attempt in $(seq "$attempts"); do
  echo "Capturing mainnet, attempt $attempt of $attempts: up to several minutes"
  if output=$(REHEARSAL_CAPTURE=1 cargo test --locked --test upgrade -- --nocapture 2>&1); then
    echo "Captured into mainnet.json"
    exit 0
  fi
  if ! grep -q "Transport" <<<"$output"; then
    # Not the network: the state or the code changed
    echo "$output" >&2
    exit 1
  fi
  echo "The RPC did not answer every request" >&2
  if [ "$attempt" -lt "$attempts" ]; then sleep 30; fi
done
echo "Set MAINNET_RPC_URL to use another RPC" >&2
exit 1
