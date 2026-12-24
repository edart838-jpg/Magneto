# Confidentialité

- **Pas d'accès au réseau.** L'app ne demande pas `INTERNET` : Android lui interdit d'ouvrir une connexion. Si une bibliothèque réclamait cette permission, le manifeste la retirerait et `scripts/check-privacy.sh` contrôle l'APK final.
- **Pas de sauvegarde automatique.** Les sauvegardes Google et le transfert vers un autre téléphone sont désactivés. Conséquence : désinstaller l'app ou perdre le téléphone fait perdre ce qui n'a pas été exporté.
- **Stockage privé.** Les enregistrements sont dans l'espace de l'app, inaccessible aux autres. Ils sont protégés par le chiffrement du téléphone, sans second mot de passe.
- **Pause.** Le micro est réellement coupé : le voyant d'Android s'éteint.
- **Exports.** Un fichier exporté ou partagé échappe à l'app : l'application choisie peut, elle, l'envoyer en ligne.
- **Suppression.** Corbeille de 30 jours, puis effacement du son, du texte et de l'index de recherche.

Enregistrer une conversation peut demander l'accord des participants. L'app ne le vérifie pas.
