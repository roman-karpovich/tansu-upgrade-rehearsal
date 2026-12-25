#!/usr/bin/env bash
# Fetch Tansu at the pinned commit into tansu/ and build its contract into
# build/tansu.wasm. Needs the Stellar CLI.
set -euo pipefail
cd "$(dirname "$0")/.."

commit=73e6fea598b312a7553de0e211ec656c6914f39f
# The project lives on Radicle, and this is the seed of its maintainer. GitHub
# is the project's mirror: used only when the seed does not answer. Either way
# the commit hash fixes the content.
sources=(
  https://radicle.consulting-manao.com/zssaAF91kxuquZmZCV2SiK2FNX6s.git
  https://github.com/Consulting-Manao/tansu.git
)

if [ "$(git -C tansu rev-parse --verify -q HEAD 2>/dev/null)" != "$commit" ] || [ ! -d tansu/.git ]; then
  rm -rf tansu
  git init -q tansu
  for source in "${sources[@]}"; do
    if git -C tansu fetch -q --depth 1 "$source" "$commit"; then
      git -C tansu checkout -q --detach "$commit"
      echo "Tansu ${commit:0:7} from $source"
      break
    fi
    echo "$source did not serve the commit" >&2
  done
  [ "$(git -C tansu rev-parse --verify -q HEAD)" = "$commit" ]
fi

# Tansu's own tests read the WASM from tansu/target
(cd tansu && CARGO_TARGET_DIR="$PWD/target" stellar contract build --locked --optimize --package tansu)
mkdir -p build
cp tansu/target/wasm32v1-none/release/tansu.wasm "build/${1:-tansu.wasm}"
echo "Built build/${1:-tansu.wasm}"
