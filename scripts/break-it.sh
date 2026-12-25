#!/usr/bin/env bash
# Show that the rehearsal can fail. Adds one field to the stored struct
# `Project`, runs Tansu's own tests, then the rehearsal, and restores the tree.
set -euo pipefail
cd "$(dirname "$0")/.."

./scripts/build-tansu.sh
[ -f mainnet.json ] || ./scripts/capture.sh
if [ -n "$(git -C tansu status --porcelain)" ]; then
  echo "tansu/ has local changes: remove it and run again" >&2
  exit 1
fi

restore() {
  git -C tansu checkout -q -- .
  # so that Tansu's tests do not find the broken build
  rm -f tansu/target/wasm32v1-none/release/tansu.wasm build/tansu-broken.wasm
}
trap restore EXIT
git -C tansu apply ../scripts/project-field.patch
git -C tansu --no-pager diff
./scripts/build-tansu.sh tansu-broken.wasm

echo "== Tansu's own tests, with the added field"
(cd tansu && CARGO_TARGET_DIR="$PWD/target" cargo test --locked --package tansu) | tail -n 3

echo "== The rehearsal, with the added field"
cargo fetch --locked
if output=$(TANSU_WASM=build/tansu-broken.wasm cargo test --locked --offline -- --nocapture 2>&1); then
  echo "$output"
  echo "The rehearsal passed: it should have failed" >&2
  exit 1
fi
if ! grep -E "reads compared|Unexpected|^  (before|after):|^test result: FAILED" <<<"$output"; then
  echo "$output"
  echo "The rehearsal failed for another reason" >&2
  exit 1
fi
grep -q "Unexpected" <<<"$output" || { echo "$output"; exit 1; }
echo "As expected: Tansu's tests pass, the rehearsal fails. The change is undone."
