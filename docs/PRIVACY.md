# Confidentialité et sécurité

Les deux applications, Advanced et Professional, suivent les mêmes règles.

## Le son reste sur le téléphone

- **Pas d'accès au réseau.** L'app ne demande pas la permission `INTERNET` : Android lui interdit d'ouvrir une connexion. La transcription et la séparation des voix se font entièrement sur l'appareil.
- **Aucun composant ouvert.** Les autres applications ne peuvent ni lire les enregistrements ni piloter les services. Seul l'écran principal se lance de l'extérieur.
- **Pas de sauvegarde automatique.** Les sauvegardes Google et le transfert vers un autre téléphone sont désactivés. Conséquence : désinstaller l'app ou perdre le téléphone fait perdre ce qui n'a pas été exporté.
- **Stockage privé.** Protégé par le chiffrement du téléphone, sans second mot de passe.
- **Pause.** Le micro est réellement coupé : le voyant d'Android s'éteint.
- **Suppression.** Corbeille de 30 jours, puis effacement du son, du texte et de l'index de recherche.

## Contrôles faits à chaque fabrication

`scripts/check-privacy.sh` examine le code, puis l'APK final, et arrête tout si :

- une permission hors de la liste prévue apparaît ;
- l'app est débogable ou sauvegardable ;
- un composant est ouvert aux autres apps sans protection ;
- une bibliothèque embarquée appelle les fonctions réseau du système.

## Ce que l'app ne peut pas empêcher

- **Exporter ou partager** fait sortir le fichier : l'application choisie peut l'envoyer en ligne.
- **Les commandes de lecture** (écran verrouillé, montre, casque) reçoivent le titre de l'enregistrement, pas le son.
- **Un téléphone compromis** (accès root, logiciel espion avec accès à l'écran) reste hors de portée de toute application.
- **Professional** garde une copie 16 kHz du son dans le stockage privé jusqu'à la fin de la relecture précise.

Enregistrer une conversation peut demander l'accord des participants. L'app ne le vérifie pas.
