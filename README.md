<p align="center">
  <img src="images/icone.png" alt="Isel Jog" width="128">
</p>

<h1 align="center">Isel Jog</h1>

<p align="center">
  <b>Déplacement manuel et capture des échanges série pour les fraiseuses Isel à contrôleur IMC4.</b><br>
  <i>Manual jog and serial traffic capture for Isel milling machines with an IMC4 controller.</i>
</p>

<p align="center">
  <img src="https://img.shields.io/badge/statut-version%20test%200.1.0%20b%C3%AAta-orange" alt="Statut : version test 0.1.0 bêta">
  <img src="https://img.shields.io/badge/Rust-egui-blue" alt="Rust / egui">
  <img src="https://img.shields.io/badge/licence-GPL--3.0-green" alt="GPL-3.0">
</p>

<p align="center">
  <img src="images/banniere.jpg" alt="Isel Jog" width="800">
</p>

## Présentation / Overview

Isel Jog pilote une fraiseuse Isel à contrôleur IMC4 (Isel CPM 2018-TS) reliée par un cordon
USB-série :

- déplacement des axes X, Y, Z avec des pas de 0,1 / 1 / 5 / 10 mm ;
- origine pièce, positions pièce et machine affichées ;
- **toutes les trames** émises et reçues sont enregistrées, de l'ouverture à la fermeture de
  l'application, pour étudier ensuite les réactions de la machine.

*Isel Jog drives an Isel milling machine with an IMC4 controller over USB-serial: X/Y/Z jog
with selectable steps, work origin, and recording of all serial frames in both directions.
The interface is in French.*

<p align="center">
  <img src="images/capture.png" alt="Capture d'Isel Jog" width="800">
</p>

Outil de la suite MakerCraft (FeBe), Rust + egui, licence GPL-3.0-or-later.

- Site et téléchargements : <https://iseljog.fe-be.fr>
- Contact : <iseljog@fe-be.fr>
- Soutien / Support : [Patreon FeBeSoft](https://www.patreon.com/c/FeBeSoft) (le logiciel est
  et restera gratuit / the software is and will remain free)

> [!CAUTION]
> **Câble série à 3 fils SEULEMENT (TX, RX, masse)** : un câble complet peut abîmer
> l'adaptateur USB-série et l'ordinateur. Voir [Câble série : 3 fils seulement](#câble-série--3-fils-seulement).

> [!WARNING]
> L'arrêt d'urgence physique de la machine reste la seule vraie sécurité. Le bouton
> « Arrêt d'urgence » du logiciel ne s'y substitue jamais.

## Machines supportées

| Machine | Contrôleur | État |
| --- | --- | --- |
| Isel CPM 2018-TS | IMC4 | en cours de test |

D'autres machines Isel à contrôleur IMC4 devraient fonctionner, sans garantie tant qu'elles
n'ont pas été essayées.

Isel Jog écoute le port série et enregistre tout ce qui y passe (voir « Fichiers »). Avec une
autre machine, ou si quelque chose ne se passe pas comme prévu, envoyez le fichier de trames
de la séance à <iseljog@fe-be.fr>, avec le modèle de la machine et ce qu'elle a fait : c'est ce
qui permet de faire progresser le logiciel. Rien n'est envoyé automatiquement.

## Câble série : 3 fils seulement

> [!CAUTION]
> **ATTENTION, DANGER POUR LE MATÉRIEL : câble série à 3 fils SEULEMENT.**
>
> Utilisez un câble à 3 fils : TX, RX et masse (broches 2, 3 et 5 côté prise DB9 de
> l'ordinateur). Sur certaines machines Isel, le connecteur série porte aussi des broches
> d'alimentation pour des accessoires : **un câble complet pourrait envoyer cette tension dans
> l'adaptateur USB-série et jusqu'à l'ordinateur.**
>
> L'adaptateur doit sortir de vrais niveaux **RS-232** (pas un modèle TTL).
>
> *Use a 3-wire serial cable only (TX, RX, ground): some Isel connectors also carry power pins
> that could damage the USB-serial adapter and the computer. Use a true RS-232 adapter, not TTL.*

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

1. Vérifier le câble : 3 fils seulement, adaptateur RS-232 et non TTL (voir plus haut).
2. Machine sous tension, capot fermé, broche arrêtée, main sur l'arrêt d'urgence.
3. Choisir le port COM, « Connecter », puis « Initialiser » : la réponse doit être `0`.
4. « Zéro machine ».
5. Pas de 10 mm en X+, puis mesurer : 40 imp./mm correspond à une vis de 10 mm, 100 imp./mm
   à une vis de 4 mm. Corriger dans Options, machine, Axes.
6. Si un pas est refusé dans le bon sens, inverser les butées de l'axe.

Le plan complet des essais (26 essais, à imprimer) est dans `docs/essais/`.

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
| `src/texte_lie.rs` | texte avec liens intégrés, commun aux logiciels FeBe |

`isel.rs` n'a aucune entrée-sortie : il pourra rejoindre MakerCraft tel quel.

## Remerciements / Credits

Merci à tous ceux dont le travail a rendu Isel Jog possible / Thanks to everyone whose work
made Isel Jog possible:

- isel Germany AG, pour la documentation publique de ses contrôleurs et de la CPM
- AxeMotion et la communauté [LinuxCNC](https://github.com/LinuxCNC/linuxcnc), qui documentent
  encore les cartes IMC4
- les équipes de Rust, d'[egui / eframe](https://github.com/emilk/egui) et de
  [serialport-rs](https://github.com/serialport/serialport-rs)

---

<p align="center">Un projet <a href="https://fe-be.fr">FeBe</a> - logiciels libres pour makers</p>
