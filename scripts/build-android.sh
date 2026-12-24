#!/usr/bin/env bash
# Compile le moteur pour Android, ajoute les modèles et fabrique l'APK.
set -euo pipefail
cd "$(dirname "$0")/.."
ROOT=$PWD
[ -d models/pack/fr ] || scripts/fetch-models.sh
command -v cargo-ndk >/dev/null || { echo "Il manque cargo-ndk : cargo install cargo-ndk" >&2; exit 1; }

LIBS=app/src/main/jniLibs/arm64-v8a
rm -rf app/src/main/jniLibs app/src/main/assets/models
mkdir -p "$LIBS" app/src/main/assets
(cd rust && cargo ndk -t arm64-v8a -P 29 build --release -p magneto-ffi)
cp rust/target/aarch64-linux-android/release/libmagneto.so "$LIBS/"
# sherpa-onnx-sys copie ses bibliothèques à côté du moteur compilé.
OUT=rust/target/aarch64-linux-android/release
for lib in libonnxruntime.so libsherpa-onnx-c-api.so; do
  [ -f "$OUT/$lib" ] || { echo "$lib introuvable dans $OUT" >&2; exit 1; }
  cp "$OUT/$lib" "$LIBS/"
done
cp -r models/pack app/src/main/assets/models

./gradlew --no-daemon :app:assembleRelease
cp app/build/outputs/apk/release/app-release.apk Advanced-Magnetophone.apk
scripts/check-privacy.sh Advanced-Magnetophone.apk
ls -lh Advanced-Magnetophone.apk
