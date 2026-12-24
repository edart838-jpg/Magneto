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

  # Liste fermée : toute permission nouvelle doit être examinée avant d'être ajoutée ici.
  ALLOWED='RECORD_AUDIO|POST_NOTIFICATIONS|FOREGROUND_SERVICE|FOREGROUND_SERVICE_MICROPHONE|FOREGROUND_SERVICE_MEDIA_PLAYBACK|FOREGROUND_SERVICE_DATA_SYNC|WAKE_LOCK|ACCESS_NOTIFICATION_POLICY'
  EXTRA=$(sed -n "s/^uses-permission: name='\([^']*\)'.*/\1/p" <<<"$PERMS" | grep -vE "^android\.permission\.($ALLOWED)$|\.DYNAMIC_RECEIVER_NOT_EXPORTED_PERMISSION$" || true)
  [ -z "$EXTRA" ] || { echo "Permission non prévue : $EXTRA" >&2; exit 1; }

  # Portes ouvertes aux autres applications : l'écran principal, ou un composant protégé par une permission.
  TREE=$("$AAPT" dump xmltree --file AndroidManifest.xml "$1")
  if grep -qE ':(debuggable|allowBackup)\([^)]*\)=(true|.*0xffffffff)' <<<"$TREE"; then echo "APK débogable ou sauvegardable" >&2; exit 1; fi
  OPEN=$(awk '
    function flush() { if (open) print name, (guard ? "protege" : "libre"); name=""; open=0; guard=0 }
    /^ *E: / { flush() }
    /android:name\(/ && name=="" { split($0, q, "\""); name=q[2] }
    /android:exported\(/ && /=true|0xffffffff/ { open=1 }
    /android:permission\(/ { guard=1 }
    END { flush() }' <<<"$TREE")
  echo "Composants ouverts :" >&2; echo "$OPEN" >&2
  grep -q '\.MainActivity libre$' <<<"$OPEN" || { echo "Lecture du manifeste impossible" >&2; exit 1; }
  if grep ' libre$' <<<"$OPEN" | grep -v '\.MainActivity libre$'; then echo "Composant ouvert sans protection" >&2; exit 1; fi

  # Aucune bibliothèque embarquée ne doit appeler les fonctions réseau du système.
  TMP=$(mktemp -d); unzip -q "$1" 'lib/*' -d "$TMP"
  for lib in "$TMP"/lib/*/*.so; do
    CALLS=$(readelf --dyn-syms -W "$lib" | awk '$7 == "UND" { sub(/@.*/, "", $8); print $8 }' | grep -xE 'socket|connect|getaddrinfo|gethostbyname|sendto|sendmsg' || true)
    echo "${lib##*/} : ${CALLS:-aucun appel réseau}" | tr '\n' ' ' >&2; echo >&2
    [ -z "$CALLS" ] || { echo "Appel réseau dans ${lib##*/}" >&2; rm -rf "$TMP"; exit 1; }
  done
  rm -rf "$TMP"
fi
echo "Confidentialité : OK"
