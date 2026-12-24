<p align="center">
  <img src="images/icone.png" alt="Isel Jog" width="128">
</p>

<h1 align="center">Isel Jog</h1>

<p align="center">
  <b>Déplacement manuel et capture des échanges série pour les fraiseuses Isel à contrôleur IMC4.</b><br>
  <i>Manual jog and serial traffic capture for Isel milling machines with an IMC4 controller.</i>
</p>

<p align="center">
  <img src="https://img.shields.io/badge/statut-version%20test%200.1.1%20b%C3%AAta-orange" alt="Statut : version test 0.1.1 bêta">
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
- Auteur / Author : FIRRE Emmanuel (FeBe, [@FeBeSoft](https://github.com/FeBeSoft))
- Contact : <iseljog@fe-be.fr>
- Soutien / Support : [Patreon FeBeSoft](https://www.patreon.com/c/FeBeSoft) (le logiciel est
  et restera gratuit / the software is and will remain free)

> [!CAUTION]
> **Câble série Isel à 3 fils, brochage spécial** : masse sur la broche 1 côté machine.
> Jamais de câble série standard. Voir [Câble série : brochage Isel](#câble-série--brochage-isel).

> [!WARNING]
> L'arrêt d'urgence physique de la machine reste la seule vraie sécurité. Le bouton
> « Arrêt d'urgence » du logiciel ne s'y substitue jamais.

## Machines supportées

| Machine | Contrôleur | État |
| --- | --- | --- |
| Isel CPM 2018-TS | IMC4 V2.1 (1997) | liaison, prises d'origine, déplacements 3 axes et broche validés les 03 et 08/12/2026, 100 imp./mm ; derniers essais en cours |

D'autres machines Isel à contrôleur IMC4 devraient fonctionner, sans garantie tant qu'elles
n'ont pas été essayées.

Isel Jog écoute le port série et enregistre tout ce qui y passe (voir « Fichiers »). Avec une
autre machine, ou si quelque chose ne se passe pas comme prévu, envoyez le fichier de trames
de la séance à <iseljog@fe-be.fr>, avec le modèle de la machine et ce qu'elle a fait : c'est ce
qui permet de faire progresser le logiciel. Rien n'est envoyé automatiquement.

### Testeurs recherchés : capteur de porte et clé / Testers wanted: door sensor and key switch

Sur la CPM 2018-TS qui sert au développement, le capteur de porte a été shunté et la clé
AUTO / TEST manque. Isel Jog ne peut donc pas encore être vérifié sur ces deux points. Si votre
machine a son capteur de porte et sa clé, cet essai de quelques minutes nous aiderait beaucoup.
Il se fait sans déplacement, outil retiré, broche arrêtée :

1. Dans Isel Jog : « Connecter », puis « Initialiser ».
2. « Test E/S », partie « Entrées » : port 0, activer la lecture « cyclique ».
3. Porte fermée 5 secondes, ouverte 5 secondes, refermée.
4. Clé sur AUTO 5 secondes, sur TEST 5 secondes, puis de nouveau sur AUTO.
5. Fermer Isel Jog et envoyer le fichier le plus récent de `%APPDATA%\FeBe\IselJog\trames` à
   <iseljog@fe-be.fr>, avec le modèle de la machine et l'ordre de vos gestes.

Ne shuntez aucune sécurité pour faire cet essai, et ne maintenez jamais STOP à la mise sous
tension avec la clé sur TEST : cette combinaison efface la mémoire du contrôleur.

*On our development CPM 2018-TS the door sensor has been bypassed and the AUTO / TEST key is
missing, so these two inputs are still untested. If your machine has both, please help (no axis
movement, tool removed, spindle off): click « Connecter », « Initialiser », then « Test E/S »; under
« Entrées » choose port 0 and turn on « cyclique ». Keep the door closed for 5 s, open it for 5 s,
close it, then turn the key AUTO, TEST, AUTO, 5 s each. Close Isel Jog and email the latest file
from `%APPDATA%\FeBe\IselJog\trames` to <iseljog@fe-be.fr> with your machine model and the order of
your actions. Do not bypass any safety device, and never hold STOP while powering on with the key
on TEST: it erases the controller memory.*

## Câble série : brochage Isel

> [!CAUTION]
> **ATTENTION, DANGER POUR LE MATÉRIEL : jamais de câble série standard.**
>
> Le câble Isel n'a que 3 fils, avec un brochage propre à Isel (manuel de la CPM, chapitre
> 7.2.1). **La masse est sur la broche 1 côté machine** : un câble 3 fils ordinaire
> (2-3, 3-2, 5-5) ne relie pas la masse et met la broche 5 de la machine sur la masse de
> l'ordinateur.
>
> L'adaptateur doit sortir de vrais niveaux **RS-232** (pas un modèle TTL).
>
> *Never use a standard serial cable. The Isel cable has 3 wires with an Isel-specific pinout:
> ground is on pin 1 on the machine side. Use a true RS-232 adapter, not TTL.*

![Câble série Isel CPM 2018 - 3 fils](images/cable-serie-isel-cpm2018.png)

| Fil | Côté machine | Côté ordinateur (DB9 femelle) | Rôle |
| --- | --- | --- | --- |
| vert | 1 | 5 | masse |
| blanc | 2 | 3 | ordinateur vers machine |
| marron | 3 | 2 | machine vers ordinateur |
| - | 5 | rien | rôle inconnu : ne rien y relier |
| pont | - | 4 avec 6 | DTR et DSR |
| pont | - | 7 avec 8 | RTS et CTS |

La tresse de blindage relie les capots des deux connecteurs. Avant de souder, se fier aux
numéros moulés sur chaque connecteur : la numérotation s'inverse côté soudures.

Débit : 19200 bauds par défaut sur la CPM (cavalier H1 de la carte ouvert), 9600 bauds avec
un cavalier entre ses broches 1 et 2. Le réglage est lu à la mise sous tension.

### Adaptateur USB-série

Il faut un adaptateur à **puce FTDI** qui sort de **vrais niveaux RS-232** (environ ±5 à ±12 V).

- **Adaptateur testé** avec la CPM 2018-TS : DTECH DT-5011, puce FTDI FT232RL et transceiver
  SP213 ([fiche Amazon, ASIN B09LTTWMZR](https://www.amazon.fr/dp/B09LTTWMZR)). Sa DB9 mâle se
  branche sur la fiche rouge « PC/AT » du câble Isel. Pilote FTDI officiel (Windows Update),
  latency timer réglé à 1 ms dans le Gestionnaire de périphériques.
- Un adaptateur à puce CH340 essayé sur la même machine ne sortait pas de vrais niveaux RS-232 :
  la machine ne recevait rien. Les utilisateurs de Charlyrobot rapportent aussi des liaisons
  instables avec ces câbles.

Pour vérifier un adaptateur : port ouvert dans Isel Jog, la broche 3 de sa DB9 (TX) doit être
nettement négative par rapport à la broche 5 (masse).

## La fenêtre

- **En haut** : port COM et « Connecter », état de la liaison, enregistrement des trames
  (nom du fichier, octets, bouton pause / reprise), bouton Options.
- **Positions** : pour X, Y et Z, la coordonnée pièce (en grand) et la coordonnée machine
  (mm et impulsions). X0, Y0, Z0 et XYZ 0 fixent l'origine pièce (`@0n`).
- **Déplacement manuel** : 4 pas (clic droit sur un pas pour le modifier, les pas restent
  triés), pavé X / Y avec le retour à l'origine pièce au centre, Z+ / Z-, broche (marche,
  arrêt, autorisation), vitesse en mm/s. Bouton maintenu : pas répétés, un seul en vol ;
  la répétition s'arrête à la première réponse autre que `0`, jusqu'au relâchement du bouton.
  « Butées logicielles » les active ou les désactive. Désactivées, seuls les contacts de fin de
  course de la machine arrêtent les axes. « Impulsions par mm » règle chaque axe, au besoin
  d'après un trajet mesuré au réglet.
- **Barre d'outils** : Initialiser (`@07 @0V @0d`), Zéro machine (`@0R4 @0R2 @0R1`),
  Lire position (`@0P`), Déblocage (`@0T1` : pas de 1 mm, 10 mm de course maxi par axe, un
  sens qui répond `2` est refusé ensuite), Test E/S (sorties broche, entrées).
- **Messages de la machine** : le code `2` cite le fin de course, l'arrêt d'urgence, la touche
  STOP et le capot ; `9` signale l'arrêt d'urgence ou la remise sous tension, `8` une commande
  numérique inactive (POWER pas encore réappuyé) : dans les deux cas, refaire Initialiser et le
  zéro machine ; une commande qui revient telle quelle signale un câble rebouclé.
- **Vue de la machine** : la CPM 2018 et une flèche sur la pièce qui bouge (la broche pour X
  et Z, la table pour Y), avec le trièdre direct de la pièce (Y vers le fond). Sur la CPM,
  l'axe Y est inversé par défaut : Y+ éloigne l'outil de l'opérateur.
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

1. Vérifier le câble : brochage Isel (masse broche 1 côté machine), adaptateur RS-232 et non
   TTL, débit conforme au cavalier H1 (voir plus haut).
2. Machine sous tension, capot fermé, broche arrêtée, main sur l'arrêt d'urgence.
3. Choisir le port COM, « Connecter », puis « Initialiser » : la réponse doit être `0`.
4. « Zéro machine ».
5. Avancer de 50 mm en X+, puis mesurer. Le réglage de départ est 100 imp./mm (vis de 4 mm,
   CPM 2018-TS) ; une vis de 10 mm demande 40 imp./mm. Corriger avec « Impulsions par mm ».
6. Si un pas est refusé dans le bon sens, inverser les butées de l'axe.

Le plan complet des essais (26 essais, à imprimer) est dans `docs/essais/`.

## Compiler

```
cargo build --release
cargo clippy --all-targets -- -D warnings
cargo test
```

Pour les captures d'écran automatiques : `ISEL_JOG_TAILLE=1180x760` (taille de départ) et
`ISEL_JOG_ECRAN=options|apropos|test-es|pas|impulsions` (fenêtre ouverte au démarrage).
Pour essayer sans machine : `ISEL_JOG_EMULATEUR=1` (« Connecter » ouvre l'émulateur au lieu du
port), `ISEL_JOG_EMULATEUR=9` (remise sous tension simulée 5 s après) ou
`ISEL_JOG_EMULATEUR=echo` (câble rebouclé).

## Organisation

| Fichier | Rôle |
| --- | --- |
| `src/isel.rs` | protocole IMC4 pur : trames, réponses, codes d'erreur, position 24 bits |
| `src/profile.rs` | réglages de la machine, conversions mm / impulsions, butées, pas |
| `src/journal.rs` | enregistrement horodaté des trames |
| `src/port.rs` | port série |
| `src/link.rs` | fil de liaison : une commande à la fois, enregistrement, séquence d'arrêt |
| `src/emulator.rs` | émulateur IMC4, pour les tests automatiques et les essais sans machine |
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
