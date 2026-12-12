//! Profil machine éditable (section 10.3 de la spécification) : aucune valeur machine
//! n'est codée en dur ailleurs. Enregistré en TOML dans `%APPDATA%\FeBe\IselJog\profil.toml`.

use std::fmt;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::isel::{Axis, Command, ControlByte, FrameError, MAX_SPEED};

/// Réglages d'un axe.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct AxisProfile {
    /// impulsions par mm : 100 (vis de 4 mm, mesuré sur la CPM 2018-TS le 08/12/2026) ou 40 (vis de 10 mm)
    pub pulses_per_mm: f64,
    /// butée logicielle basse, en mm affichés
    pub min_mm: f64,
    /// butée logicielle haute, en mm affichés
    pub max_mm: f64,
    /// inverse le sens affiché (et le sens des boutons)
    pub inverted: bool,
    /// vitesse de la course de référence, en impulsions par seconde
    pub ref_speed: u32,
}

impl Default for AxisProfile {
    fn default() -> Self {
        Self { pulses_per_mm: 100.0, min_mm: 0.0, max_mm: 100.0, inverted: false, ref_speed: 1000 }
    }
}

/// Couple « port, valeur » d'une écriture de sortie `@0B`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PortValue {
    pub port: u32,
    pub value: u32,
}

/// Définition de la sortie broche (section 9.3).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SpindleOutput {
    pub port: u32,
    pub on: u32,
    pub off: u32,
}

impl SpindleOutput {
    pub fn command(self, on: bool) -> Command {
        Command::WriteOutput { port: self.port, value: if on { self.on } else { self.off } }
    }
}

/// Candidats à essayer pour la broche (nom, sortie, origine de l'hypothèse).
/// La sortie 2 commande la broche de la CPM 2018-TS (essais du 08/12/2026) ; l'adresse 65528
/// de Galaad 2026 y répond `1` (inexistante) et n'est plus proposée.
pub const SPINDLE_CANDIDATES: [(&str, SpindleOutput, &str); 3] = [
    ("A", SpindleOutput { port: 2, on: 1, off: 0 }, "confirmée sur la CPM 2018-TS"),
    ("B", SpindleOutput { port: 1, on: 1, off: 0 }, "journal de Galaad"),
    ("C", SpindleOutput { port: 0, on: 3, off: 0 }, "hypothèse : masque 0x03 sur le port 0"),
];

/// Version du profil : les profils plus anciens reçoivent les corrections de la CPM 2018-TS.
pub const PROFILE_VERSION: u32 = 2;

/// Impulsions par tour de vis des machines Isel (40 imp./mm avec une vis de 10 mm).
const PULSES_PER_TURN: f64 = 400.0;
/// Pas de vis courants, en mm.
const SCREW_PITCHES: [f64; 5] = [2.0, 2.5, 4.0, 5.0, 10.0];

/// Impulsions par mm corrigées d'après une mesure : `asked` mm demandés, `measured` mm parcourus.
pub fn calibrated(current: f64, asked: f64, measured: f64) -> Result<f64, String> {
    if !(asked > 0.0 && asked.is_finite() && measured > 0.0 && measured.is_finite()) {
        return Err("distances à renseigner, en mm".to_owned());
    }
    let v = (current * asked / measured * 1000.0).round() / 1000.0;
    if (1.0..=2000.0).contains(&v) { Ok(v) } else { Err(format!("résultat improbable ({v} imp./mm) : vérifier les deux distances")) }
}

/// Vis courante la plus proche d'une valeur mesurée, à 5 % près : (impulsions par mm, pas de la vis).
pub fn nearest_screw(ppm: f64) -> Option<(f64, f64)> {
    SCREW_PITCHES
        .iter()
        .map(|p| (PULSES_PER_TURN / p, *p))
        .filter(|(v, _)| ((ppm - v) / v).abs() <= 0.05)
        .min_by(|a, b| (ppm - a.0).abs().total_cmp(&(ppm - b.0).abs()))
}

/// Ports d'entrée candidats (section 9.4).
pub const INPUT_CANDIDATES: [u32; 6] = [0, 2, 6, 65529, 65530, 65531];

/// Octet d'arrêt choisi (section 7).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum StopMode {
    /// 253 puis repli sur 255 si `F` n'arrive pas
    Stop253,
    /// 255 directement, comme Galaad
    Break255,
}

impl StopMode {
    pub fn first_byte(self) -> ControlByte {
        match self {
            StopMode::Stop253 => ControlByte::Stop,
            StopMode::Break255 => ControlByte::Break,
        }
    }
}

/// Profil complet.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Profile {
    /// version du format (0 : profil d'avant les essais du 03/12/2026) ; absente du fichier = 0
    #[serde(default)]
    pub version: u32,
    pub name: String,
    /// dernier port COM utilisé
    pub port: String,
    /// 19 200 par défaut, 9 600 avec le cavalier H1 1-2
    pub baud: u32,
    /// état des lignes RTS et DTR (au repos chez Galaad)
    pub rts: bool,
    pub dtr: bool,
    pub axes: [AxisProfile; 3],
    /// vitesse des pas de jog, en mm/s
    pub jog_speed: f64,
    /// vitesse de jog maxi proposée, en mm/s
    pub max_jog_speed: f64,
    /// refuser tout pas qui sortirait de [min, max]
    pub soft_limits: bool,
    pub stop: StopMode,
    pub spindle: SpindleOutput,
    /// écritures de sorties envoyées après l'initialisation (Galaad envoie B1,1)
    pub init_outputs: Vec<PortValue>,
    /// port lu par l'écran de test des entrées
    pub input_port: u32,
    /// attente de l'acquittement d'une commande simple, en ms
    pub ack_timeout_ms: u64,
    /// attente de la réponse à `@0P`, en ms
    pub position_timeout_ms: u64,
    /// silence qui clôt une réponse texte sans CR, en ms
    pub silence_ms: u64,
    /// les 4 pas de jog proposés, en mm, triés
    pub steps: Vec<f64>,
    /// délai avant les pas répétés (bouton maintenu), en ms
    pub repeat_ms: u64,
    /// se connecter au démarrage si le dernier port est présent
    pub auto_connect: bool,
    /// noter les changements de CTS, DSR, DCD et RI dans les trames
    pub log_lines: bool,
}

impl Default for Profile {
    fn default() -> Self {
        Self {
            version: PROFILE_VERSION,
            name: "Isel CPM 2018-TS".to_owned(),
            port: String::new(),
            baud: 19_200,
            rts: false,
            dtr: false,
            axes: [
                AxisProfile { min_mm: 0.0, max_mm: 200.0, ..AxisProfile::default() },
                // Y inversé : Y+ éloigne l'outil de l'opérateur (la table vient vers l'avant) ;
                // l'origine machine est au bout Y- de la course machine, d'où des Y affichés négatifs
                AxisProfile { min_mm: -175.0, max_mm: 0.0, inverted: true, ..AxisProfile::default() },
                AxisProfile { min_mm: -90.0, max_mm: 0.0, ..AxisProfile::default() },
            ],
            jog_speed: 5.0,
            // 2000 imp/s à 100 imp/mm ; essayé sur la machine jusqu'à 1840 imp/s
            max_jog_speed: 20.0,
            soft_limits: true,
            stop: StopMode::Stop253,
            spindle: SPINDLE_CANDIDATES[0].1,
            init_outputs: Vec::new(),
            input_port: 0,
            ack_timeout_ms: 1500,
            position_timeout_ms: 3000,
            silence_ms: 150,
            steps: DEFAULT_STEPS.to_vec(),
            repeat_ms: 450,
            auto_connect: false,
            log_lines: true,
        }
    }
}

/// Pas de jog proposés par défaut, en mm.
pub const DEFAULT_STEPS: [f64; 4] = [0.1, 1.0, 5.0, 10.0];

/// Pas de jog refusé avant envoi.
#[derive(Clone, Debug, PartialEq)]
pub enum JogError {
    OutOfLimits { axis: Axis, target: f64, min: f64, max: f64 },
    TooSmall,
    Frame(FrameError),
}

impl fmt::Display for JogError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            JogError::OutOfLimits { axis, target, min, max } => {
                write!(f, "{} {target:.2} mm sortirait des butées logicielles ({min:.2} à {max:.2} mm)", axis.name())
            }
            JogError::TooSmall => write!(f, "pas plus petit qu'une impulsion"),
            JogError::Frame(e) => write!(f, "{e}"),
        }
    }
}

impl Profile {
    pub fn axis(&self, a: Axis) -> &AxisProfile {
        &self.axes[a.index()]
    }

    fn sign(&self, a: Axis) -> f64 {
        if self.axis(a).inverted { -1.0 } else { 1.0 }
    }

    /// Impulsions machine vers mm affichés.
    pub fn to_mm(&self, a: Axis, pulses: i32) -> f64 {
        let ppm = self.axis(a).pulses_per_mm;
        if ppm <= 0.0 { 0.0 } else { f64::from(pulses) * self.sign(a) / ppm }
    }

    /// mm affichés vers impulsions machine (arrondi au plus proche).
    pub fn to_pulses(&self, a: Axis, mm: f64) -> i32 {
        let v = (mm * self.sign(a) * self.axis(a).pulses_per_mm).round();
        v.clamp(f64::from(i32::MIN), f64::from(i32::MAX)) as i32
    }

    /// Vitesse de jog en impulsions par seconde pour l'axe qui bouge.
    pub fn jog_speed_pulses(&self, a: Axis) -> u32 {
        let v = (self.jog_speed.min(self.max_jog_speed) * self.axis(a).pulses_per_mm).round();
        v.clamp(1.0, f64::from(MAX_SPEED)) as u32
    }

    /// Commande d'un pas de jog vers la cible `target_mm` (en mm affichés).
    ///
    /// La cible est tenue par l'appelant en mm : le nombre d'impulsions est recalculé à
    /// chaque pas depuis la position réelle, donc aucune dérive d'arrondi ne s'accumule.
    pub fn jog(&self, a: Axis, current: [i32; 3], target_mm: f64) -> Result<Command, JogError> {
        let ap = self.axis(a);
        // déjà au-delà d'une butée (butées réactivées après coup) : revenir vers la course reste permis
        let here = self.to_mm(a, current[a.index()]);
        let beyond = (target_mm < ap.min_mm - 1e-9 && target_mm < here) || (target_mm > ap.max_mm + 1e-9 && target_mm > here);
        if self.soft_limits && beyond {
            return Err(JogError::OutOfLimits { axis: a, target: target_mm, min: ap.min_mm, max: ap.max_mm });
        }
        let delta = i64::from(self.to_pulses(a, target_mm)) - i64::from(current[a.index()]);
        if delta == 0 {
            return Err(JogError::TooSmall);
        }
        let delta = i32::try_from(delta).map_err(|_| JogError::Frame(FrameError::OutOfRange(delta)))?;
        let mut pulses = [0i32; 3];
        pulses[a.index()] = delta;
        let cmd = Command::MoveRel { pulses, speed: self.jog_speed_pulses(a) };
        cmd.encode().map_err(JogError::Frame)?;
        Ok(cmd)
    }

    /// Durée maxi attendue d'un mouvement relatif, pour le délai d'attente.
    pub fn motion_timeout_ms(&self, pulses: [i32; 3], speed: u32) -> u64 {
        let longest = pulses.iter().map(|p| u64::from(p.unsigned_abs())).max().unwrap_or(0);
        let ms = longest * 1000 / u64::from(speed.max(1));
        ms + ms / 2 + 3000
    }

    /// Durée maxi d'une course de référence : course la plus longue / vitesse, plus 50 %.
    pub fn reference_timeout_ms(&self) -> u64 {
        let worst = self
            .axes
            .iter()
            .map(|a| {
                let travel = (a.max_mm - a.min_mm).abs().max(1.0) * a.pulses_per_mm.max(1.0);
                (travel * 1000.0 / f64::from(a.ref_speed.max(1))) as u64
            })
            .sum::<u64>();
        worst + worst / 2 + 5000
    }

    /// Problèmes bloquants du profil.
    pub fn problems(&self) -> Vec<String> {
        let mut v = Vec::new();
        for a in Axis::ALL {
            let ap = self.axis(a);
            if !(ap.pulses_per_mm > 0.0 && ap.pulses_per_mm.is_finite()) {
                v.push(format!("{} : impulsions par mm invalides", a.name()));
            }
            if ap.min_mm >= ap.max_mm {
                v.push(format!("{} : butée basse supérieure ou égale à la butée haute", a.name()));
            }
            if ap.ref_speed == 0 || ap.ref_speed > MAX_SPEED {
                v.push(format!("{} : vitesse de référence invalide", a.name()));
            }
        }
        if !(self.jog_speed > 0.0 && self.jog_speed.is_finite()) {
            v.push("vitesse de jog invalide".to_owned());
        }
        if !(self.max_jog_speed >= 0.5 && self.max_jog_speed.is_finite()) {
            v.push("vitesse de jog maxi invalide".to_owned());
        }
        if self.steps.len() != 4 || self.steps.iter().any(|s| !(*s > 0.0 && s.is_finite())) {
            v.push("il faut 4 pas de jog positifs".to_owned());
        }
        if self.baud == 0 {
            v.push("vitesse du port invalide".to_owned());
        }
        v
    }

    /// Remplace le pas `index` par `value` (mm), puis trie les pas.
    /// Refuse un pas nul, plus petit qu'une impulsion sur un axe, ou déjà présent.
    pub fn set_step(&mut self, index: usize, value: f64) -> Result<(), String> {
        let value = (value * 1000.0).round() / 1000.0;
        if !(value > 0.0 && value <= 100.0) {
            return Err("entre 0,001 et 100 mm".to_owned());
        }
        let ppm = self.axes.iter().map(|a| a.pulses_per_mm).fold(f64::INFINITY, f64::min);
        if (value * ppm).round() < 1.0 {
            return Err(format!("plus petit qu'une impulsion ({:.3} mm)", 1.0 / ppm));
        }
        if self.steps.iter().enumerate().any(|(i, s)| i != index && (s - value).abs() < 1e-9) {
            return Err("ce pas existe déjà".to_owned());
        }
        let slot = self.steps.get_mut(index).ok_or_else(|| "pas inconnu".to_owned())?;
        *slot = value;
        self.steps.sort_by(f64::total_cmp);
        Ok(())
    }

    pub fn ref_speeds(&self) -> [u32; 3] {
        [self.axes[0].ref_speed, self.axes[1].ref_speed, self.axes[2].ref_speed]
    }

    /// Mise à jour d'un profil ancien ; renvoie ce qui a changé.
    pub fn migrate(&mut self) -> Vec<String> {
        let mut changes = Vec::new();
        if self.version < 1 {
            if self.spindle.port == 65528 {
                self.spindle = SPINDLE_CANDIDATES[0].1;
                changes.push("broche sur la sortie 2 (65528 inexistante sur la CPM)".to_owned());
            }
            let y = &mut self.axes[1];
            if !y.inverted && y.min_mm == 0.0 && y.max_mm == 175.0 {
                y.inverted = true;
                y.min_mm = -175.0;
                y.max_mm = 0.0;
                changes.push("axe Y inversé (butées -175 à 0 mm)".to_owned());
            }
        }
        if self.version < 2 {
            // essais du 08/12/2026 : 10 mm demandés, 4 mm parcourus sur les trois axes
            let mut scaled = false;
            for a in &mut self.axes {
                if a.pulses_per_mm == 40.0 {
                    a.pulses_per_mm = 100.0;
                    scaled = true;
                }
            }
            if scaled {
                // même vitesse réelle qu'avant la correction
                self.jog_speed = (self.jog_speed * 0.4 * 2.0).round().max(1.0) / 2.0;
                changes.push("100 impulsions par mm au lieu de 40 (mesure du 08/12), vitesse de jog ajustée".to_owned());
            }
        }
        self.version = PROFILE_VERSION;
        changes
    }

    /// Lecture du profil enregistré (profil par défaut s'il n'existe pas ou est illisible).
    /// Un profil ancien est mis à jour ; le message dit ce qui a changé.
    pub fn load() -> (Self, Option<String>) {
        let path = profile_path();
        match std::fs::read_to_string(&path) {
            Ok(s) => match toml::from_str::<Profile>(&s) {
                Ok(mut p) => {
                    let changes = p.migrate();
                    if changes.is_empty() {
                        (p, None)
                    } else {
                        let saved = p.save().err().map(|e| format!(" (non enregistré : {e})")).unwrap_or_default();
                        (p, Some(format!("profil mis à jour pour la CPM 2018-TS : {}{saved}", changes.join(", "))))
                    }
                }
                Err(e) => (Self::default(), Some(format!("profil illisible ({}) : {e}", path.display()))),
            },
            Err(_) => (Self::default(), None),
        }
    }

    pub fn save(&self) -> Result<PathBuf, String> {
        let path = profile_path();
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir).map_err(|e| format!("{} : {e}", dir.display()))?;
        }
        let text = toml::to_string_pretty(self).map_err(|e| e.to_string())?;
        std::fs::write(&path, text).map_err(|e| format!("{} : {e}", path.display()))?;
        Ok(path)
    }
}

/// Dossier des réglages et des journaux.
pub fn data_dir() -> PathBuf {
    std::env::var_os("APPDATA").map(PathBuf::from).or_else(|| std::env::var_os("HOME").map(PathBuf::from)).unwrap_or_default().join("FeBe").join("IselJog")
}

pub fn profile_path() -> PathBuf {
    data_dir().join("profil.toml")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn jog_sans_derive_sur_1000_pas() {
        let mut p = Profile { soft_limits: false, ..Profile::default() };
        for ppm in [40.0, 100.0, 33.3] {
            p.axes[0].pulses_per_mm = ppm;
            let mut pos = [0i32; 3];
            let mut target = 0.0;
            for _ in 0..1000 {
                target += 0.1;
                match p.jog(Axis::X, pos, target) {
                    Ok(Command::MoveRel { pulses, .. }) => pos[0] += pulses[0],
                    Ok(other) => panic!("commande inattendue {other:?}"),
                    Err(JogError::TooSmall) => {}
                    Err(e) => panic!("{e}"),
                }
            }
            assert!((p.to_mm(Axis::X, pos[0]) - 100.0).abs() <= 0.5 / ppm, "dérive à {ppm} imp/mm");
        }
    }

    #[test]
    fn butees_logicielles() {
        let p = Profile::default();
        assert!(matches!(p.jog(Axis::X, [0; 3], -0.1), Err(JogError::OutOfLimits { .. })));
        assert!(matches!(p.jog(Axis::X, [0; 3], 200.1), Err(JogError::OutOfLimits { .. })));
        assert!(p.jog(Axis::X, [0; 3], 10.0).is_ok());
        assert!(matches!(p.jog(Axis::Z, [0; 3], 1.0), Err(JogError::OutOfLimits { .. })));
        assert!(p.jog(Axis::Z, [0; 3], -1.0).is_ok());
        // Y inversé : depuis l'origine machine, Y+ affiché sortirait vers le contact
        assert!(matches!(p.jog(Axis::Y, [0; 3], 1.0), Err(JogError::OutOfLimits { .. })));
        assert_eq!(p.jog(Axis::Y, [0; 3], -1.0).map(|c| matches!(c, Command::MoveRel { pulses: [0, 100, 0], .. })), Ok(true));
        // butées désactivées : plus rien n'est refusé
        let free = Profile { soft_limits: false, ..Profile::default() };
        assert!(free.jog(Axis::X, [0; 3], -5.0).is_ok());
        // réactivées alors que l'axe est déjà au-delà : on peut revenir, pas s'éloigner
        assert!(p.jog(Axis::X, [21_000, 0, 0], 205.0).is_ok());
        assert!(p.jog(Axis::X, [21_000, 0, 0], 211.0).is_err());
    }

    #[test]
    fn calibrage_au_reglet() {
        // essais du 08/12/2026 : 40 imp./mm, 10 mm demandés, 4 mm parcourus
        assert_eq!(calibrated(40.0, 10.0, 4.0), Ok(100.0));
        assert_eq!(calibrated(100.0, 50.0, 50.0), Ok(100.0));
        assert!(calibrated(100.0, 50.0, 0.0).is_err());
        assert!(calibrated(100.0, f64::NAN, 5.0).is_err());
        assert!(calibrated(100.0, 100.0, 0.1).is_err());
        assert_eq!(nearest_screw(97.6), Some((100.0, 4.0)));
        assert_eq!(nearest_screw(41.0), Some((40.0, 10.0)));
        assert_eq!(nearest_screw(60.0), None);
    }

    #[test]
    fn vitesse_plafonnee() {
        let p = Profile { jog_speed: 50.0, ..Profile::default() };
        assert_eq!(p.jog_speed_pulses(Axis::X), 2000);
    }

    #[test]
    fn profil_cpm_et_migration() {
        let p = Profile::default();
        assert!(p.axes[1].inverted);
        assert_eq!(p.spindle.port, 2);
        assert!(SPINDLE_CANDIDATES.iter().all(|c| c.1.port != 65528));
        // profil enregistré avant les essais : sans version, broche 65528, Y non inversé
        let mut old: Profile = match toml::from_str("[spindle]\nport = 65528\non = 255\noff = 0\n\n[[axes]]\n\n[[axes]]\nmin_mm = 0.0\nmax_mm = 175.0\n\n[[axes]]\n") {
            Ok(p) => p,
            Err(e) => panic!("{e}"),
        };
        assert_eq!(old.version, 0);
        // les axes sans valeur reçoivent déjà 100 imp./mm : seules broche et axe Y changent
        assert_eq!(old.migrate().len(), 2);
        assert_eq!(old.version, PROFILE_VERSION);
        assert_eq!(old.spindle.port, 2);
        assert!(old.axes[1].inverted);
        assert_eq!((old.axes[1].min_mm, old.axes[1].max_mm), (-175.0, 0.0));
        assert!(old.migrate().is_empty());
        // un réglage choisi par l'opérateur n'est pas touché
        let mut mine = Profile { version: 0, ..Profile::default() };
        mine.axes[1] = AxisProfile { min_mm: 0.0, max_mm: 150.0, ..AxisProfile::default() };
        mine.migrate();
        assert!(!mine.axes[1].inverted);
    }

    #[test]
    fn migration_40_vers_100() {
        let mut p = Profile { version: 1, jog_speed: 29.5, ..Profile::default() };
        p.axes[0].pulses_per_mm = 40.0;
        p.axes[1].pulses_per_mm = 40.0;
        p.axes[2].pulses_per_mm = 80.0;
        assert_eq!(p.migrate().len(), 1);
        assert_eq!(p.axes.each_ref().map(|a| a.pulses_per_mm), [100.0, 100.0, 80.0]);
        assert_eq!(p.jog_speed, 12.0);
        assert!(p.migrate().is_empty());
        // 40 imp./mm choisi ensuite par l'opérateur : gardé
        p.axes[0].pulses_per_mm = 40.0;
        assert!(p.migrate().is_empty());
        assert_eq!(p.axes[0].pulses_per_mm, 40.0);
    }

    #[test]
    fn exemple_spec_et_inversion() {
        let mut p = Profile { jog_speed: 10.0, soft_limits: false, ..Profile::default() };
        assert_eq!(p.jog(Axis::X, [0; 3], 1.0), Ok(Command::MoveRel { pulses: [100, 0, 0], speed: 1000 }));
        p.axes[1].inverted = true;
        assert_eq!(p.jog(Axis::Y, [0; 3], 1.0), Ok(Command::MoveRel { pulses: [0, -100, 0], speed: 1000 }));
        assert!((p.to_mm(Axis::Y, -100) - 1.0).abs() < 1e-9);
    }

    #[test]
    fn pas_trop_petit() {
        let p = Profile::default();
        assert_eq!(p.jog(Axis::X, [0; 3], 0.001), Err(JogError::TooSmall));
    }

    #[test]
    fn profil_toml_aller_retour() {
        let p = Profile::default();
        let s = match toml::to_string_pretty(&p) {
            Ok(s) => s,
            Err(e) => panic!("{e}"),
        };
        let q: Profile = match toml::from_str(&s) {
            Ok(q) => q,
            Err(e) => panic!("{e}"),
        };
        assert_eq!(p, q);
        assert!(p.problems().is_empty());
        // un profil partiel garde les valeurs par défaut
        let r: Profile = match toml::from_str("baud = 9600") {
            Ok(r) => r,
            Err(e) => panic!("{e}"),
        };
        assert_eq!(r.baud, 9600);
        assert_eq!(r.axes[1].min_mm, -175.0);
    }

    #[test]
    fn pas_modifiables_et_tries() {
        let mut p = Profile::default();
        assert_eq!(p.set_step(3, 2.5), Ok(()));
        assert_eq!(p.steps, vec![0.1, 1.0, 2.5, 5.0]);
        assert!(p.set_step(0, 5.0).is_err());
        assert!(p.set_step(0, 0.004).is_err());
        assert!(p.set_step(0, -1.0).is_err());
        assert!(p.set_step(9, 3.0).is_err());
    }

    #[test]
    fn delais() {
        let p = Profile::default();
        assert_eq!(p.motion_timeout_ms([400, 0, 0], 200), 2000 + 1000 + 3000);
        assert!(p.reference_timeout_ms() > 10_000);
    }
}
