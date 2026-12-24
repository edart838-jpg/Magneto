#!/usr/bin/env bash
# Refuse toute app capable d'accéder au réseau.
#   check-privacy.sh            contrôle le projet
#   check-privacy.sh app.apk    contrôle aussi l'APK final, bibliothèques comprises
set -euo pipefail
cd "$(dirname "$0")/.."
FORBIDDEN='android\.permission\.(INTERNET|ACCESS_NETWORK_STATE|ACCESS_WIFI_STATE|CHANGE_NETWORK_STATE|BLUETOOTH|NEARBY_WIFI_DEVICES)|com\.google\.android\.gms'
MANIFEST=app/src/main/AndroidManifest.xml

if grep -E "$FORBIDDEN" "$MANIFEST" | grep -v 'tools:node="remove"'; then echo "Permission réseau dans le manifeste" >&2; exit 1; fi
grep -q 'android:allowBackup="false"' "$MANIFEST" || { echo "La sauvegarde Android doit rester désactivée" >&2; exit 1; }
if grep -rnE 'java\.net\.(URL|Socket|Http)|okhttp|android\.webkit' app/src/main/kotlin; then echo "Code réseau dans l'app" >&2; exit 1; fi
if grep -rnE 'std::net|TcpStream|UdpSocket' rust/*/src; then echo "Code réseau dans le moteur" >&2; exit 1; fi

if [ $# -gt 0 ]; then
  AAPT=$(find "${ANDROID_HOME:?variable absente}/build-tools" -name aapt2 | sort -V | tail -1)
  # Lu à part : si aapt2 échoue, le contrôle échoue au lieu de passer en silence.
  PERMS=$("$AAPT" dump permissions "$1")
  echo "$PERMS" >&2
  if grep -qE "$FORBIDDEN" <<<"$PERMS"; then echo "L'APK demande un accès réseau" >&2; exit 1; fi
fi
echo "Confidentialité : OK"
