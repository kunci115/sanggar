#!/bin/sh
# Builds Sanggar.app with the engine inside. Usage: desktop/build.sh <folder with sd-server>
set -eu
here=$(cd "$(dirname "$0")" && pwd)
engine=${1:?folder that holds sd-server and libstable-diffusion.dylib}
for file in sd-server libstable-diffusion.dylib stable-diffusion.cpp.txt ggml.txt; do
    cp "$engine/$file" "$here/engine/"
done
cd "$here"
command -v cargo-tauri >/dev/null || cargo install tauri-cli --version '^2' --locked
cargo tauri build --bundles app
