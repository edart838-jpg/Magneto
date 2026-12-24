#!/usr/bin/env bash
# Compile le moteur pour Android, ajoute les modèles et fabrique l'APK.
#   build-android.sh            Advanced Magnétophone
#   build-android.sh pro        Professional Magnétophone (seconde passe Parakeet)
set -euo pipefail
cd "$(dirname "$0")/.."
ROOT=$PWD
EDITION=${1:-advanced}
case $EDITION in
  advanced) NAME=Advanced-Magnetophone; TASK=Advanced ;;
  pro) NAME=Professional-Magnetophone; TASK=Pro ;;
  *) echo "usage : $0 [advanced|pro]" >&2; exit 2 ;;
esac
[ -d models/pack/fr ] && { [ "$EDITION" != pro ] || [ -d models/precise/parakeet ]; } || scripts/fetch-models.sh "$EDITION"
command -v cargo-ndk >/dev/null || { echo "Il manque cargo-ndk : cargo install cargo-ndk" >&2; exit 1; }

LIBS=app/src/main/jniLibs/arm64-v8a
rm -rf app/src/main/jniLibs app/src/main/assets/models app/src/pro/assets
mkdir -p "$LIBS" app/src/main/assets
(cd rust && cargo ndk -t arm64-v8a -P 29 build --release -p magneto-ffi)
# sherpa-onnx-sys copie ses bibliothèques à côté du moteur compilé.
OUT=rust/target/aarch64-linux-android/release
for lib in libmagneto.so libonnxruntime.so libsherpa-onnx-c-api.so; do
  [ -f "$OUT/$lib" ] || { echo "$lib introuvable dans $OUT" >&2; exit 1; }
  cp "$OUT/$lib" "$LIBS/"
done
cp -r models/pack app/src/main/assets/models
if [ "$EDITION" = pro ]; then
  mkdir -p app/src/pro/assets/models
  cp -r models/precise/parakeet app/src/pro/assets/models/
fi

# Le gros modèle demande plus de mémoire à l'assemblage.
./gradlew --no-daemon -Dorg.gradle.jvmargs="-Xmx8g -Dfile.encoding=UTF-8" ":app:assemble${TASK}Release"
cp "app/build/outputs/apk/$EDITION/release/app-$EDITION-release.apk" "$NAME.apk"
scripts/check-privacy.sh "$NAME.apk"
ls -lh "$NAME.apk"
