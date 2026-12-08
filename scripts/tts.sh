#!/bin/sh
# Installs the voice program beside the studio.
# usage: scripts/tts.sh <folder holding the VoxCPM2 MLX model> [python venv folder] [Whisper folder]
# The model is https://huggingface.co/mlx-community/VoxCPM2-8bit (3.2 GB, Apache 2.0).
# With https://huggingface.co/mlx-community/whisper-large-v3-turbo-asr-fp16 (1.6 GB, MIT)
# captions follow the words as they are heard; without it their timing is estimated.
set -eu
root=$(cd "$(dirname "$0")/.." && pwd)
model=$(cd "$1" && pwd)
venv=${2:-$root/target/tts-venv}
asr=${3:+$(cd "$3" && pwd)}
[ -x "$venv/bin/python" ] || python3 -m venv "$venv"
"$venv/bin/python" -c "import mlx_audio" 2>/dev/null || "$venv/bin/pip" install -q mlx-audio
venv=$(cd "$venv" && pwd)
mkdir -p "$root/target/release"
cat > "$root/target/release/sanggar-tts" <<WRAPPER
#!/bin/sh
SANGGAR_TTS_MODEL="$model" SANGGAR_ASR_MODEL="$asr" HF_HUB_OFFLINE=1 exec "$venv/bin/python" "$root/helpers/tts/speak.py" "\$@"
WRAPPER
chmod +x "$root/target/release/sanggar-tts"
echo "installed $root/target/release/sanggar-tts"
