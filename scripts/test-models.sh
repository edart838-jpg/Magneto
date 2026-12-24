#!/usr/bin/env bash
# Vérifie que les modèles de models/pack transcrivent vraiment, avant de les mettre dans l'app.
set -euo pipefail
cd "$(dirname "$0")/.."
run() { cargo run -q --release --manifest-path rust/Cargo.toml -p magneto-cli -- transcrire "$1" models/pack "$2"; }
check() { echo "$1"; echo "$1" | grep -qi "$2" || { echo "Transcription inattendue : « $2 » manque" >&2; exit 1; }; }
check "$(run models/cache/fr-leger/test_wavs/0.wav fr)" "votre pays"
check "$(run models/cache/en/test_wavs/0.wav en)" "your country"
if [ "${1:-}" = pro ]; then
  out=$(MAGNETO_PRECIS=models/precise/parakeet run models/cache/fr-leger/test_wavs/0.wav fr 2>&1) || { echo "$out" >&2; exit 1; }
  grep -q "^seconde passe :" <<<"$out" || { echo "La seconde passe n'a pas tourné" >&2; exit 1; }
  check "$out" "pays"
fi
echo "Modèles : OK"
