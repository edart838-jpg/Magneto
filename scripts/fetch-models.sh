#!/usr/bin/env bash
# Télécharge les modèles sur le PC et les range dans models/pack. L'app, elle, ne télécharge rien.
set -euo pipefail
cd "$(dirname "$0")/.."
. models/manifest.sh
CACHE=models/cache; PACK=models/pack
mkdir -p "$CACHE"

get() { # adresse, empreinte, nom
  local file="$CACHE/$3"
  if [ ! -s "$file" ]; then
    echo "Téléchargement : $3"
    curl -fL --retry 3 -o "$file.part" "$1"
    mv "$file.part" "$file"
  fi
  local sum; sum=$(sha256sum "$file" | cut -d' ' -f1)
  if [ -z "$2" ]; then echo "Empreinte à figer dans models/manifest.sh pour $3 : $sum"
  elif [ "$sum" != "$2" ]; then echo "Empreinte inattendue pour $3 : $sum" >&2; rm -f "$file"; exit 1; fi
}
untar() { mkdir -p "$CACHE/$2"; tar xjf "$CACHE/$1" -C "$CACHE/$2" --strip-components=1; }
model() { mkdir -p "$PACK/$2"; cp "$CACHE/$1"/{encoder,decoder,joiner}.onnx "$CACHE/$1/tokens.txt" "$PACK/$2/"; }

get "$EN_URL" "$EN_SHA" en.tar.bz2
get "$SEG_URL" "$SEG_SHA" segmentation.tar.bz2
get "$EMB_URL" "$EMB_SHA" embedding.onnx
get "$FRL_URL" "$FRL_SHA" fr-leger.tar.bz2
rm -rf "$PACK"
untar en.tar.bz2 en; model en en
untar segmentation.tar.bz2 segmentation
mkdir -p "$PACK/voices"
cp "$CACHE/segmentation/model.onnx" "$PACK/voices/segmentation.onnx"
cp "$CACHE/embedding.onnx" "$PACK/voices/embedding.onnx"
untar fr-leger.tar.bz2 fr-leger
if [ "${MAGNETO_FR:-64-L}" = leger ]; then
  model fr-leger fr
else
  get "$FR_URL" "$FR_SHA" kroko-fr-64-L.data
  cargo run -q --release --manifest-path rust/Cargo.toml -p magneto-cli -- deballer "$CACHE/kroko-fr-64-L.data" "$PACK/fr"
fi
if [ "${1:-}" = pro ]; then
  get "$PRO_URL" "$PRO_SHA" parakeet.tar.bz2
  untar parakeet.tar.bz2 parakeet
  rm -rf models/precise; mkdir -p models/precise/parakeet
  cp "$CACHE"/parakeet/{encoder,decoder,joiner}.int8.onnx "$CACHE/parakeet/tokens.txt" models/precise/parakeet/
  du -sh models/precise/parakeet
fi
du -sh "$PACK"/*
