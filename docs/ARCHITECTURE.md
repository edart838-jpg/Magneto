# Architecture

```
Micro 48 kHz ─► fil « micro » ─┬─► encodeur AAC ─► fichier .aac ou .wav
                               └─► copie 16 kHz sur le disque
                                          │
                     fil « transcription » ┴─► Kroko ─► phrases ─► voix estimées ─► écran
                                après l'arrêt ─► pyannote + CAM++ ─► tours de parole ─► base
```

| Dossier | Rôle |
|---|---|
| `rust/core` | États, écriture du son, M4A, fusion mots/voix, base, exports, analyse. Aucune IA, aucun Android. |
| `rust/engine` | Session d'enregistrement, Kroko, voix, reprise après coupure, commandes JSON. |
| `rust/ffi` | Quatre fonctions JNI. |
| `rust/cli` | Essais sur PC, ouverture des fichiers Kroko. |
| `app` | Micro, service, écrans Compose, lecture Media3. |

## Choix importants

- **Le son d'abord.** Le fil du micro n'écrit que sur le disque. La transcription lit la copie 16 kHz à son rythme : si elle est lente, le texte prend du retard, rien n'est perdu et la mémoire n'augmente pas.
- **Coupure brutale.** L'AAC est écrit en ADTS, lisible même tronqué. Au lancement suivant, `Engine::recover` répare le fichier et reprend le texte depuis la copie 16 kHz, effacée une fois le texte prêt.
- **M4A sans réencodage.** `m4a.rs` range les trames dans un M4A dont l'index est au début.
- **Modèles.** Ils restent dans l'APK. Ils sont copiés le temps du chargement, puis effacés : pas de double stockage.
- **Pont JNI, pas UniFFI.** Quatre fonctions et du JSON suffisent, sans bibliothèque de plus, et le pont s'essaie sur une simple machine Java.

## Ajouter un analyseur (résumé, actions…)

L'emplacement est prêt, rien n'est livré et l'app n'affiche rien tant qu'il est vide.

1. Écrire le trait `Analyzer` de `rust/core/src/analysis.rs` : `id`, `name`, `max_chars`, `analyze`, `merge`.
2. L'enregistrer dans `rust/ffi/src/lib.rs`, à l'ouverture : `engine.register_analyzer(Arc::new(MonAnalyseur::new(...)))`.
3. Un bouton « Résumer » apparaît alors sous le titre, et le résultat est gardé dans la base.

Le découpage des longs textes, l'annulation, la vérification des références aux répliques et la sauvegarde sont déjà faits et testés. L'analyseur ne reçoit que du texte.
