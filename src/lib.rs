//! Isel Jog : pilotage manuel des fraiseuses Isel à contrôleur IMC4 (Isel CPM 2018-TS)
//! par le port série, avec l'enregistrement de toutes les trames émises et reçues.
//!
//! Référence : `docs/reference/galaad-protocole.md` du dépôt MakerCraft.

/// émulateur du contrôleur : tests, et essais sans machine (ISEL_JOG_EMULATEUR)
pub mod emulator;
pub mod isel;
pub mod journal;
pub mod link;
pub mod port;
pub mod profile;
