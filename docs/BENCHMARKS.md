# Mesures

Faites le 21 décembre 2026 sur un serveur (2 cœurs Intel Xeon à 2,1 GHz), avec le **Kroko français léger** (71 Mo).
Ni le Kroko 64-L ni un vrai téléphone n'ont été mesurés : le modèle n'était pas accessible depuis la machine d'essai.

Son d'essai : une conversation française de 62 s, trois voix **de synthèse**, 182 mots. Une vraie réunion (voix qui se
chevauchent, micro éloigné, accents) donnera de moins bons résultats.

| Essai | Mots faux | Voix trouvées | Mots attribués à la bonne voix |
|---|---|---|---|
| Son propre | 2,7 % | 3 sur 3 | 98,2 % |
| Avec du bruit (15 dB) | 3,8 % | 3 sur 3 | 98,2 % |
| 16 min 30 (la même conversation répétée 16 fois) | 2,4 % | 3 sur 3 | 99,1 % |

| Coût | Mesure |
|---|---|
| Texte | 0,08 s de calcul par seconde de son |
| Voix, après l'arrêt | 0,15 à 0,18 s par seconde de son |
| Mémoire maximale | 395 Mo sur 1 min, 711 Mo sur 16 min 30 (pendant l'identification des voix) |
| Chargement des modèles | 5 à 7 s ; le son est enregistré pendant ce temps |

## À mesurer sur le téléphone

Retard du texte (affiché dans l'app au-delà de 6 s), batterie sur une heure, chauffe, durée de l'identification des voix.

## Seconde passe (Professional)

Mesuré le 24 décembre 2026 sur le même serveur (2 cœurs), Parakeet TDT 0.6B v3 int8, mêmes phrases de synthèse (113 mots, trois voix).

| Son | Kroko léger seul | Après Parakeet |
|---|---|---|
| Propre | 4,4 % | 2,7 % |
| Bruit fort | 4,4 % | 2,7 % |
| Salle qui résonne, micro loin | 3,5 % | 2,7 % |
| Débit rapide | 6,2 % | 4,4 % |

La comparaison est faite avec le Kroko **léger**, pas le 64-L de l'app, et sur des voix de synthèse : l'écart réel sur votre voix reste à mesurer.

Temps de la seconde passe : 0,08 s par seconde de son (5 min 20 s relues en 27 s). Mémoire maximale : 1,4 Go.
Sur un téléphone : à mesurer.
