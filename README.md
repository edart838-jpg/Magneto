# Advanced Magnétophone

Magnétophone Android avec transcription en direct et séparation des voix.
Tout se passe sur le téléphone : l'app n'a pas la permission d'accéder à Internet.

- **Enregistrer** : écran éteint, pause, repères, M4A ou WAV, texte en direct.
- **Relire** : toucher une réplique y amène le son, le mot entendu est en vert, vitesse, saut des silences.
- **Retrouver** : recherche dans le texte, sans tenir compte des accents.
- **Exporter** : son, TXT, SRT, JSON. Rien ne sort sans une action de votre part.

Téléphone : Android 10 ou plus, processeur arm64, 8 Go de RAM conseillés.

## Deux applications

| | Advanced Magnétophone | Professional Magnétophone |
|---|---|---|
| Texte en direct | Kroko | Kroko |
| Après l'arrêt | voix | voix, puis relecture complète par Parakeet |
| Taille de l'APK | environ 300 Mo | environ 950 Mo |

Elles s'installent côte à côte, chacune avec ses propres enregistrements.

## Fabriquer l'APK

### Avec GitHub, sans rien installer

1. Créez un dépôt **privé** et envoyez-y ce dossier.
2. Onglet *Actions* : la tâche « APK » télécharge les modèles, lance les essais et fabrique les deux apps.
3. Téléchargez `Advanced-Magnetophone` ou `Professional-Magnetophone` en bas de la page de la tâche, puis installez l'APK sur le téléphone.

### Sur un PC (Linux ou macOS)

Il faut le SDK Android 35, un NDK 27 ou plus, Java 17, Rust 1.97 et `cargo install cargo-ndk`.

```sh
rustup target add aarch64-linux-android
export ANDROID_HOME=... ANDROID_NDK_HOME=...
scripts/build-android.sh        # Advanced-Magnetophone.apk, environ 300 Mo
scripts/build-android.sh pro    # Professional-Magnetophone.apk, environ 950 Mo
```

`MAGNETO_FR=leger scripts/fetch-models.sh` prend le petit modèle français (71 Mo au lieu de 156).

### Garder la même clé

Android n'accepte une mise à jour que si elle est signée avec la même clé. Sinon il faut désinstaller,
**ce qui efface les enregistrements**. Avant le premier usage sérieux, créez votre clé :

```sh
keytool -genkeypair -keystore magneto.jks -alias magneto -keyalg RSA -keysize 4096 -validity 10000
base64 -w0 magneto.jks          # à coller dans le secret MAGNETO_KEYSTORE_BASE64 du dépôt
```

Ajoutez aussi le secret `MAGNETO_KEYSTORE_PASSWORD`. Gardez une copie de `magneto.jks` ailleurs, et ne la mettez jamais dans le dépôt.

## Essais

```sh
cd rust && cargo test --release                                  # sans modèle
MAGNETO_MODELS=../models/pack MAGNETO_WAV=dialogue.wav cargo test --release -p magneto-engine
cargo run --release -p magneto-cli -- transcrire son.wav ../models/pack fr srt
cargo kani -p magneto-core                                       # preuves, si Kani est installé
```

Voir aussi [l'architecture](docs/ARCHITECTURE.md), [la confidentialité](docs/PRIVACY.md) et [les mesures](docs/BENCHMARKS.md).
