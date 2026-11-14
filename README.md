# Isel Jog

Pilotage manuel des fraiseuses **Isel à contrôleur IMC4** (Isel CPM 2018-TS) par un cordon
USB-série. **Toutes les trames** émises et reçues sont enregistrées, de l'ouverture à la
fermeture de l'application, pour étudier ensuite les réactions de la machine.

Outil de la suite MakerCraft (FeBe), Rust + egui, licence GPL-3.0-or-later.
Référence du protocole : `docs/reference/galaad-protocole.md` du dépôt MakerCraft.

- Site et téléchargements : <https://iseljog.fe-be.fr>
- Contact : <iseljog@fe-be.fr>

> L'arrêt d'urgence physique de la machine reste la seule vraie sécurité. Le bouton
> « Arrêt d'urgence » du logiciel ne s'y substitue jamais.

## La fenêtre

- **En haut** : port COM et « Connecter », état de la liaison, enregistrement des trames
  (nom du fichier, octets, bouton pause / reprise), bouton Options.
- **Positions** : pour X, Y et Z, la coordonnée pièce (en grand) et la coordonnée machine
  (mm et impulsions). X0, Y0, Z0 et XYZ 0 fixent l'origine pièce (`@0n`).
- **Déplacement manuel** : 4 pas (clic droit sur un pas pour le modifier, les pas restent
  triés), pavé X / Y avec le retour à l'origine pièce au centre, Z+ / Z-, broche (marche,
  arrêt, autorisation), vitesse en mm/s. Bouton maintenu : pas répétés, un seul en vol.
- **Barre d'outils** : Initialiser (`@07 @0V @0d`), Zéro machine (`@0R4 @0R2 @0R1`),
  Lire position (`@0P`), Déblocage (`@0T1`), Test E/S (sorties broche, entrées).
- **Vue de la machine** : la CPM 2018 et une flèche sur la pièce qui bouge (la broche pour X
  et Z, la table pour Y), avec le trièdre de la pièce.
- **Arrêt d'urgence** (ou touche Échap) : octet 253, attente de `F`, repli sur 255 comme
  Galaad, puis broche coupée et position relue.
- **Options** : Général, Trames, réglages de la machine (axes, mouvements, broche, liaison
  série) et À propos.

## Fichiers

- Réglages : `%APPDATA%\FeBe\IselJog\profil.toml`
- Trames : `%APPDATA%\FeBe\IselJog\trames\AAAA-MM-JJ_HHhMMmSS.txt`, une ligne par échange :
  heure à la milliseconde, sens (`S>` émis, `R<` reçu, `L:` lignes de contrôle), texte
  lisible et hexadécimal.

## Premier essai sur la machine

1. Vérifier que le cordon sort de vrais niveaux RS-232 (prise DB9).
2. Machine sous tension, capot fermé, broche arrêtée, main sur l'arrêt d'urgence.
3. Choisir le port COM, « Connecter », puis « Initialiser » : la réponse doit être `0`.
4. « Zéro machine ».
5. Pas de 10 mm en X+, puis mesurer : 40 imp./mm correspond à une vis de 10 mm, 100 imp./mm
   à une vis de 4 mm. Corriger dans Options, machine, Axes.
6. Si un pas est refusé dans le bon sens, inverser les butées de l'axe.

Le plan complet des essais est à la section 15 de la spécification.

## Compiler

```
cargo build --release
cargo clippy --all-targets -- -D warnings
cargo test
```

Pour les captures d'écran automatiques : `ISEL_JOG_TAILLE=1180x760` (taille de départ) et
`ISEL_JOG_ECRAN=options|apropos|test-es|pas` (fenêtre ouverte au démarrage).

## Organisation

| Fichier | Rôle |
| --- | --- |
| `src/isel.rs` | protocole IMC4 pur : trames, réponses, codes d'erreur, position 24 bits |
| `src/profile.rs` | réglages de la machine, conversions mm / impulsions, butées, pas |
| `src/journal.rs` | enregistrement horodaté des trames |
| `src/port.rs` | port série |
| `src/link.rs` | fil de liaison : une commande à la fois, enregistrement, séquence d'arrêt |
| `src/emulator.rs` | émulateur IMC4, pour les tests automatiques seulement |
| `src/main.rs` | fenêtre principale |
| `src/widgets.rs`, `src/view.rs`, `src/options.rs` | éléments graphiques, vue de la machine, Options |

`isel.rs` n'a aucune entrée-sortie : il pourra rejoindre MakerCraft (`protocol_galaad`) tel quel.
