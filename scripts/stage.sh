#!/bin/sh
# Installs the 3D program beside the studio.
# usage: scripts/stage.sh [Blender executable]
# Blender is https://www.blender.org (GPL); the studio only runs it.
set -eu
root=$(cd "$(dirname "$0")/.." && pwd)
blender=${1:-/Applications/Blender.app/Contents/MacOS/Blender}
[ -x "$blender" ] || { echo "no Blender at $blender" >&2; exit 1; }
mkdir -p "$root/target/release"
cat > "$root/target/release/sanggar-stage" <<WRAPPER
#!/bin/sh
exec "$blender" -b --factory-startup --python-exit-code 1 -P "$root/helpers/stage/stage.py" -- "\$@"
WRAPPER
chmod +x "$root/target/release/sanggar-stage"
echo "installed $root/target/release/sanggar-stage"
