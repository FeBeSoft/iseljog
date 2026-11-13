# Galaad Jog

Pilotage manuel de la fraiseuse **Isel CPM 2018-TS** (contrôleur IMC4 intégré) par un cordon
USB-série, avec le **journal de toutes les trames** émises et reçues.

Projet satellite de MakerCraft (FeBe), Rust + egui, licence GPL-3.0-or-later.
Référence du protocole : `docs/reference/galaad-protocole.md` du dépôt MakerCraft.

> L'arrêt d'urgence physique de la machine reste la seule vraie sécurité. Le bouton STOP du
> logiciel ne s'y substitue jamais.

## Fonctions

- Port série 19 200 ou 9 600 bauds, 8N1, sans contrôle de flux ; RTS et DTR réglables.
- Mode **Émulateur** : un IMC4 simulé pour essayer l'interface sans la machine
  (choisi d'office avec `galaad-jog.exe --emulateur`).
- Initialisation (`@07`, `@0V`, `@0d`), référence Z puis Y puis X (`@0R4`, `@0R2`, `@0R1`),
  lecture de position (`@0P`), retour au zéro (Z d'abord).
- Jog par pas de **0,1 / 1 / 5 / 10 mm** (`@0A`), un seul pas en vol, butées logicielles.
  Bouton maintenu : pas répétés. Clavier en option (flèches, Page préc./suiv.).
- **STOP** (bouton ou touche Échap) : octet 253, attente de `F`, repli sur 255 comme Galaad ;
  puis broche coupée et position relue.
- Broche marche / arrêt, avec un **sélecteur de sortie** (candidats A à D ou saisie libre)
  dans la fenêtre « Test E/S », et lecture cyclique d'un port d'entrée.
- Mode **déblocage** (`@0T1`) pour sortir d'un contact de fin de course.
- Console de trame libre pour le plan de capture.
- **Journal** : chaque octet émis (`S>`) et reçu (`R<`), horodaté à la milliseconde, en texte
  ou en hexadécimal, plus les changements des lignes CTS, DSR, DCD et RI (`L:`).
  Enregistré au fil de l'eau dans `%APPDATA%\FeBe\GalaadJog\journaux`.
- Profil machine éditable (impulsions par mm, butées, sens, vitesses, délais), enregistré
  dans `%APPDATA%\FeBe\GalaadJog\profil.toml`. Aucune valeur machine codée en dur.

## Premier essai sur la machine

Les valeurs du profil par défaut sont prudentes mais **à confirmer** :

1. Vérifier que le cordon sort de vrais niveaux RS-232 (prise DB9).
2. Machine sous tension, capot fermé, broche arrêtée, main sur l'arrêt d'urgence.
3. Choisir le port COM, « Connecter », puis « Initialiser » : la réponse doit être `0`.
4. « Référence (Z, Y, X) ».
5. Pas de 1 mm en X+, puis mesurer : 40 imp./mm correspond à une vis de 10 mm, 100 imp./mm
   à une vis de 4 mm. Corriger le profil si besoin.
6. Si un pas est refusé dans le bon sens, inverser les butées de l'axe dans le profil.

Le plan complet des essais est à la section 15 de la spécification.

## Compiler

```
cargo build --release
cargo clippy --all-targets -- -D warnings
cargo test
```

## Organisation

| Fichier | Rôle |
| --- | --- |
| `src/isel.rs` | protocole IMC4 pur : trames, réponses, codes d'erreur, position 24 bits |
| `src/profile.rs` | profil machine, conversions mm / impulsions, butées, pas de jog |
| `src/journal.rs` | journal horodaté et son fichier |
| `src/port.rs` | port série réel |
| `src/emulator.rs` | émulateur IMC4 |
| `src/link.rs` | fil de liaison : une commande à la fois, espion, séquence d'arrêt |
| `src/main.rs` | interface egui |

`isel.rs` n'a aucune entrée-sortie : il pourra rejoindre MakerCraft (`protocol_galaad`) tel quel.
