#!/bin/sh
# Builds the photo cutter beside the application. Needs macOS 14 and the Swift compiler.
# Usage: scripts/vision.sh [output folder, default target/release]
set -eu
here=$(cd "$(dirname "$0")/.." && pwd)
out=${1:-$here/target/release}
mkdir -p "$out"
swiftc -O "$here/helpers/vision/main.swift" -o "$out/sanggar-vision"
echo "built $out/sanggar-vision"
