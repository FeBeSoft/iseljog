//! Galaad Jog : pilotage manuel de la fraiseuse Isel CPM 2018-TS (contrôleur IMC4)
//! par le port série, avec le journal de toutes les trames émises et reçues.
//!
//! Référence : `docs/reference/galaad-protocole.md` du dépôt MakerCraft.

pub mod emulator;
pub mod isel;
pub mod journal;
pub mod link;
pub mod port;
pub mod profile;
