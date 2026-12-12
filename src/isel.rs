//! Protocole Isel IMC4 (famille ASCII « @0 »), tel que décrit dans
//! `docs/reference/galaad-protocole.md` de MakerCraft (sections 3 à 8).
//!
//! Module pur : aucune entrée-sortie, aucun fil d'exécution, aucune horloge.
//! Il encode les commandes en octets et décode les octets reçus. Il pourra être
//! repris tel quel dans MakerCraft (`crates/ext/machine`, module `protocol_galaad`).

use std::fmt;

/// Fin de trame.
pub const CR: u8 = 0x0D;
/// Valeur maxi d'une position ou d'un déplacement (entier signé sur 24 bits).
pub const MAX_PULSES: i32 = 0x7F_FFFF;
/// Vitesse maxi acceptée par l'encodeur (impulsions par seconde).
pub const MAX_SPEED: u32 = 100_000;

/// Axe linéaire de la CPM.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Axis {
    X,
    Y,
    Z,
}

impl Axis {
    pub const ALL: [Axis; 3] = [Axis::X, Axis::Y, Axis::Z];

    pub fn index(self) -> usize {
        match self {
            Axis::X => 0,
            Axis::Y => 1,
            Axis::Z => 2,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Axis::X => "X",
            Axis::Y => "Y",
            Axis::Z => "Z",
        }
    }

    /// Bit de l'axe dans un masque (`@07`, `@0R4`...).
    pub fn bit(self) -> u8 {
        match self {
            Axis::X => 1,
            Axis::Y => 2,
            Axis::Z => 4,
        }
    }
}

/// Masque d'axes : 1 = X, 2 = Y, 4 = Z, combinables (1 à 7).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AxisMask(u8);

impl AxisMask {
    pub const XYZ: AxisMask = AxisMask(7);

    pub fn new(bits: u8) -> Result<Self, FrameError> {
        if (1..=7).contains(&bits) { Ok(Self(bits)) } else { Err(FrameError::BadMask(bits)) }
    }

    pub fn single(axis: Axis) -> Self {
        Self(axis.bit())
    }

    pub fn bits(self) -> u8 {
        self.0
    }
}

/// Octets de contrôle, envoyés seuls et traités même pendant un mouvement (section 7).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ControlByte {
    /// 253 : arrêt avec rampe, sans perte de pas ; réponse `F`.
    Stop,
    /// 255 : abandon du positionnement, sans rampe.
    Break,
    /// 254 : remise à zéro du contrôleur (jamais envoyé automatiquement).
    Reset,
}

impl ControlByte {
    pub fn byte(self) -> u8 {
        match self {
            ControlByte::Stop => 253,
            ControlByte::Break => 255,
            ControlByte::Reset => 254,
        }
    }

    pub fn from_byte(b: u8) -> Option<Self> {
        match b {
            253 => Some(ControlByte::Stop),
            255 => Some(ControlByte::Break),
            254 => Some(ControlByte::Reset),
            _ => None,
        }
    }
}

/// Commande métier vers l'IMC4.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Command {
    /// `@0<m>` : initialisation des axes.
    Init(AxisMask),
    /// `@0V` : lecture de version.
    Version,
    /// `@0d v1,v2,v3` : vitesses de référence (imp/s).
    RefSpeed([u32; 3]),
    /// `@0R<m>` : course de référence.
    Reference(AxisMask),
    /// `@0A Sx,Gx,Sy,Gy,Sz1,Gz1,Sz2,Gz2` : déplacement relatif (Sz2 = 0).
    MoveRel { pulses: [i32; 3], speed: u32 },
    /// `@0P` : lecture de position (valide à l'arrêt).
    ReadPosition,
    /// `@0n<m>` : origine virtuelle.
    SetOrigin(AxisMask),
    /// `@0B<port>,<valeur>` : écriture d'une sortie.
    WriteOutput { port: u32, value: u32 },
    /// `@0b<port>` : lecture d'une entrée.
    ReadInput { port: u32 },
    /// `@0T1` / `@0T0` : mode test (dégagement d'un contact).
    TestMode(bool),
    /// Trame libre saisie par l'opérateur, sans le CR final.
    Raw(String),
}

/// Forme de la réponse attendue.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ReplyKind {
    /// un seul caractère d'acquittement
    Ack,
    /// acquittement puis 18 chiffres hexadécimaux
    Position,
    /// acquittement puis texte jusqu'à CR (ou silence)
    Text,
    /// texte de version sur plusieurs lignes (séparées par LF), clos par une ligne « 0 »
    /// (acquittement final) ; l'ancienne forme « 0texte CR » est aussi acceptée
    Version,
}

impl Command {
    /// Trame complète, CR compris. Refuse les valeurs hors plage avant tout envoi.
    pub fn encode(&self) -> Result<Vec<u8>, FrameError> {
        let body = match self {
            Command::Init(m) => format!("@0{}", m.bits()),
            Command::Version => "@0V".to_owned(),
            Command::RefSpeed(v) => {
                for s in v {
                    check_speed(*s)?;
                }
                format!("@0d {},{},{}", v[0], v[1], v[2])
            }
            Command::Reference(m) => format!("@0R{}", m.bits()),
            Command::MoveRel { pulses, speed } => {
                check_speed(*speed)?;
                for p in pulses {
                    if p.abs() > MAX_PULSES {
                        return Err(FrameError::OutOfRange(i64::from(*p)));
                    }
                }
                let g = speed;
                format!("@0A {},{g},{},{g},{},{g},0,{g}", pulses[0], pulses[1], pulses[2])
            }
            Command::ReadPosition => "@0P".to_owned(),
            Command::SetOrigin(m) => format!("@0n{}", m.bits()),
            Command::WriteOutput { port, value } => format!("@0B{port},{value}"),
            Command::ReadInput { port } => format!("@0b{port}"),
            Command::TestMode(on) => format!("@0T{}", u8::from(*on)),
            Command::Raw(s) => {
                let s = s.trim_end_matches(['\r', '\n']);
                if s.is_empty() || !s.is_ascii() || s.bytes().any(|b| b < 0x20) {
                    return Err(FrameError::BadRaw);
                }
                s.to_owned()
            }
        };
        let mut v = body.into_bytes();
        v.push(CR);
        Ok(v)
    }

    pub fn reply_kind(&self) -> ReplyKind {
        match self {
            Command::ReadPosition => ReplyKind::Position,
            Command::Version => ReplyKind::Version,
            Command::ReadInput { .. } | Command::Raw(_) => ReplyKind::Text,
            _ => ReplyKind::Ack,
        }
    }

    /// Commande de mouvement (réponse seulement en fin de mouvement).
    pub fn is_motion(&self) -> bool {
        matches!(self, Command::Reference(_) | Command::MoveRel { .. })
    }

    /// Libellé court pour l'interface.
    pub fn label(&self) -> String {
        match self {
            Command::Init(_) => "initialisation".to_owned(),
            Command::Version => "version".to_owned(),
            Command::RefSpeed(_) => "vitesses de référence".to_owned(),
            Command::Reference(m) => format!("référence ({})", mask_names(*m)),
            Command::MoveRel { .. } => "déplacement".to_owned(),
            Command::ReadPosition => "lecture de position".to_owned(),
            Command::SetOrigin(_) => "origine virtuelle".to_owned(),
            Command::WriteOutput { port, value } => format!("sortie {port} = {value}"),
            Command::ReadInput { port } => format!("entrée {port}"),
            Command::TestMode(on) => format!("mode test {}", if *on { "activé" } else { "désactivé" }),
            Command::Raw(s) => format!("trame libre {s}"),
        }
    }
}

fn mask_names(m: AxisMask) -> String {
    Axis::ALL.iter().filter(|a| m.bits() & a.bit() != 0).map(|a| a.name()).collect::<Vec<_>>().join("")
}

fn check_speed(s: u32) -> Result<(), FrameError> {
    if s == 0 || s > MAX_SPEED { Err(FrameError::BadSpeed(s)) } else { Ok(()) }
}

/// Erreur d'encodage : la trame n'est pas envoyée.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FrameError {
    BadMask(u8),
    BadSpeed(u32),
    OutOfRange(i64),
    BadRaw,
}

impl fmt::Display for FrameError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            FrameError::BadMask(m) => write!(f, "masque d'axes invalide ({m})"),
            FrameError::BadSpeed(s) => write!(f, "vitesse invalide ({s} imp/s, attendu 1 à {MAX_SPEED})"),
            FrameError::OutOfRange(p) => write!(f, "déplacement hors plage ({p} impulsions)"),
            FrameError::BadRaw => write!(f, "trame libre vide ou non ASCII"),
        }
    }
}

/// Code d'erreur renvoyé par le contrôleur (tout acquittement autre que `0`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ErrorCode(pub u8);

impl ErrorCode {
    /// Libellé de la documentation Isel (prioritaire).
    pub fn isel_label(self) -> &'static str {
        match self.0 {
            b'1' => "erreur dans un nombre",
            b'2' => "mouvement refusé : fin de course, arrêt d'urgence, STOP ou capot",
            b'3' => "indication d'axe interdite",
            b'4' => "aucun axe défini (initialisation manquante)",
            b'5' => "erreur de syntaxe",
            b'6' => "fin de mémoire",
            b'7' => "nombre de paramètres incorrect",
            b'8' => "commande à stocker incorrecte",
            b'A' => "erreur d'impulsion",
            b'B' => "erreur « tell »",
            b'C' => "CR attendu",
            b'D' => "vitesse interdite",
            b'E' => "erreur de boucle",
            b'F' => "arrêt par l'utilisateur",
            _ => "code non documenté par Isel",
        }
    }

    /// Lecture qu'en fait Galaad (indication complémentaire).
    pub fn galaad_label(self) -> Option<&'static str> {
        match self.0 {
            b'2' => Some("machine bloquée dans un contact de fin de course"),
            b'5' | b'7' | b'C' => Some("échanges parasités"),
            b'6' => Some("débordement de mémoire"),
            b'8' => Some("commande numérique inactive"),
            b'9' => Some("commande numérique hors tension"),
            b'A' => Some("erreur d'adressage d'une sortie"),
            b'D' => Some("vitesse trop élevée"),
            b'F' => Some("bloquée par un Stop manuel"),
            b'G' => Some("mémoire locale non réinitialisée"),
            b'H' => Some("capot de sécurité ouvert"),
            _ => None,
        }
    }

    pub fn is_user_stop(self) -> bool {
        self.0 == b'F'
    }

    pub fn is_limit(self) -> bool {
        self.0 == b'2'
    }

    /// `9` : sans commande en cours, la CPM 2018 l'envoie quand la commande numérique
    /// redevient prête (mise sous tension, réarmement) ; en réponse, Galaad le lit « hors tension ».
    ///
    /// `8` : commande numérique inactive, arrêt d'urgence désengagé mais POWER pas réappuyé
    /// (essais du 08/12/2026 ; le sens Isel « commande à stocker » ne concerne aucune de nos trames).
    pub fn is_power(self) -> bool {
        matches!(self.0, b'8' | b'9')
    }

    pub fn is_cover_open(self) -> bool {
        self.0 == b'H'
    }

    pub fn char(self) -> String {
        if self.0.is_ascii_graphic() { (self.0 as char).to_string() } else { format!("<{:02X}>", self.0) }
    }
}

impl fmt::Display for ErrorCode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "code {} : {}", self.char(), self.isel_label())?;
        if let Some(g) = self.galaad_label() {
            write!(f, " (Galaad : {g})")?;
        }
        Ok(())
    }
}

/// Réponse complète du contrôleur.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Reply {
    Ok,
    Position([i32; 3]),
    Text(String),
    Error(ErrorCode),
    Malformed(String),
}

/// Décodeur d'une réponse : on lui passe les octets reçus un par un.
#[derive(Clone, Debug)]
pub struct ReplyParser {
    kind: ReplyKind,
    acked: bool,
    data: String,
    done: bool,
    /// version : un « 0 » vient d'arriver en début de ligne (acquittement final probable)
    pending_zero: bool,
}

impl ReplyParser {
    pub fn new(kind: ReplyKind) -> Self {
        Self { kind, acked: false, data: String::new(), done: false, pending_zero: false }
    }

    /// Acquittement `0` déjà reçu (ou, pour la version, texte commencé) ?
    pub fn acked(&self) -> bool {
        self.acked || (self.kind == ReplyKind::Version && !self.data.trim().is_empty())
    }

    pub fn is_done(&self) -> bool {
        self.done
    }

    /// Consomme un octet ; renvoie la réponse quand elle est complète.
    pub fn feed(&mut self, b: u8) -> Option<Reply> {
        if self.done {
            return None;
        }
        if self.kind == ReplyKind::Version && !self.acked {
            return self.feed_version(b);
        }
        if !self.acked {
            // blancs éventuels avant l'acquittement
            if matches!(b, b'\r' | b'\n' | b' ' | 0) {
                return None;
            }
            if b != b'0' {
                self.done = true;
                return Some(Reply::Error(ErrorCode(b)));
            }
            self.acked = true;
            if self.kind == ReplyKind::Ack {
                self.done = true;
                return Some(Reply::Ok);
            }
            return None;
        }
        match self.kind {
            ReplyKind::Ack => None,
            ReplyKind::Position => {
                if matches!(b, b' ' | b'\r' | b'\n') {
                    // séparateur toléré ; un CR qui arrive trop tôt signale une réponse tronquée
                    if b == b'\r' && !self.data.is_empty() {
                        self.done = true;
                        return Some(Reply::Malformed(format!("position tronquée : {}", self.data)));
                    }
                    return None;
                }
                if !b.is_ascii_hexdigit() {
                    self.done = true;
                    return Some(Reply::Malformed(format!("caractère inattendu <{b:02X}> dans la position")));
                }
                self.data.push(b as char);
                if self.data.len() == 18 {
                    self.done = true;
                    return Some(match decode_position(&self.data) {
                        Ok(p) => Reply::Position(p),
                        Err(e) => Reply::Malformed(e),
                    });
                }
                None
            }
            ReplyKind::Text | ReplyKind::Version => {
                if b == b'\r' || b == b'\n' {
                    self.done = true;
                    return Some(Reply::Text(std::mem::take(&mut self.data)));
                }
                if b.is_ascii_graphic() || b == b' ' {
                    self.data.push(b as char);
                } else {
                    self.data.push_str(&format!("<{b:02X}>"));
                }
                None
            }
        }
    }

    /// Version, forme de la CPM 2018 : LF, lignes de texte séparées par LF, puis « 0 ».
    /// Le premier caractère visible « 0 » signale l'ancienne forme (acquittement puis texte).
    fn feed_version(&mut self, b: u8) -> Option<Reply> {
        let started = !self.data.trim().is_empty();
        if self.pending_zero {
            self.pending_zero = false;
            if matches!(b, b'\r' | b'\n') {
                self.done = true;
                return Some(Reply::Text(version_lines(&self.data)));
            }
            self.data.push('0');
        }
        if matches!(b, b'\r' | b'\n') {
            if started && !self.data.ends_with('\n') {
                self.data.push('\n');
            }
            return None;
        }
        if !started && matches!(b, b' ' | 0) {
            return None;
        }
        if b == b'0' {
            if !started {
                // ancienne forme : acquittement puis texte jusqu'au CR
                self.acked = true;
                return None;
            }
            if self.data.ends_with('\n') {
                self.pending_zero = true;
                return None;
            }
        }
        if b.is_ascii_graphic() || b == b' ' {
            self.data.push(b as char);
        } else {
            self.data.push_str(&format!("<{b:02X}>"));
        }
        None
    }

    /// Fin sur silence : la réponse est close avec ce qui a été reçu.
    pub fn finish_on_silence(&mut self) -> Option<Reply> {
        if self.kind == ReplyKind::Version && !self.acked && !self.done {
            let text = self.data.trim().to_owned();
            if text.is_empty() {
                return None;
            }
            self.done = true;
            // un seul caractère sans texte : code d'erreur
            let mut bytes = text.bytes();
            if let (Some(c), None) = (bytes.next(), bytes.next()) {
                return Some(Reply::Error(ErrorCode(c)));
            }
            if self.pending_zero {
                return Some(Reply::Text(version_lines(&self.data)));
            }
            return Some(Reply::Malformed(format!("version sans « 0 » final : {}", version_lines(&self.data))));
        }
        if self.done || !self.acked {
            return None;
        }
        self.done = true;
        match self.kind {
            ReplyKind::Ack => Some(Reply::Ok),
            ReplyKind::Text | ReplyKind::Version => Some(Reply::Text(std::mem::take(&mut self.data))),
            ReplyKind::Position => Some(Reply::Malformed(format!("position incomplète : {}", self.data))),
        }
    }
}

/// Lignes non vides de la version, jointes par « / ».
fn version_lines(data: &str) -> String {
    data.lines().map(str::trim).filter(|l| !l.is_empty()).collect::<Vec<_>>().join(" / ")
}

/// Entier signé 24 bits en complément à deux.
pub fn decode24(v: u32) -> i32 {
    let v = v & 0xFF_FFFF;
    let s = v as i32;
    if v >= 0x80_0000 { s - 0x100_0000 } else { s }
}

/// 18 chiffres hexadécimaux : X, Y, Z sur 6 chiffres chacun.
pub fn decode_position(hex: &str) -> Result<[i32; 3], String> {
    if hex.len() != 18 || !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err(format!("position illisible : « {hex} »"));
    }
    let mut out = [0i32; 3];
    for (i, slot) in out.iter_mut().enumerate() {
        let part = hex.get(i * 6..i * 6 + 6).ok_or_else(|| format!("position illisible : « {hex} »"))?;
        let v = u32::from_str_radix(part, 16).map_err(|e| format!("position illisible : {e}"))?;
        *slot = decode24(v);
    }
    Ok(out)
}

/// Encodage inverse (pour l'émulateur et les tests).
pub fn encode_position(p: [i32; 3]) -> String {
    p.iter().map(|v| format!("{:06X}", (*v as u32) & 0xFF_FFFF)).collect()
}

/// Octets lisibles pour le journal : imprimables tels quels, les autres en `<0D>`.
pub fn printable(bytes: &[u8]) -> String {
    let mut s = String::with_capacity(bytes.len());
    for &b in bytes {
        if b.is_ascii_graphic() || b == b' ' {
            s.push(b as char);
        } else {
            s.push_str(&format!("<{b:02X}>"));
        }
    }
    s
}

/// Octets en hexadécimal séparés par des espaces.
pub fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02X}")).collect::<Vec<_>>().join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn enc(c: Command) -> String {
        match c.encode() {
            Ok(v) => printable(&v),
            Err(e) => panic!("encodage refusé : {e}"),
        }
    }

    #[test]
    fn trames_de_base() {
        assert_eq!(enc(Command::Init(AxisMask::XYZ)), "@07<0D>");
        assert_eq!(enc(Command::Version), "@0V<0D>");
        assert_eq!(enc(Command::RefSpeed([2000, 2000, 2000])), "@0d 2000,2000,2000<0D>");
        assert_eq!(enc(Command::Reference(AxisMask::single(Axis::Z))), "@0R4<0D>");
        assert_eq!(enc(Command::ReadPosition), "@0P<0D>");
        assert_eq!(enc(Command::SetOrigin(AxisMask::XYZ)), "@0n7<0D>");
        assert_eq!(enc(Command::WriteOutput { port: 2, value: 1 }), "@0B2,1<0D>");
        assert_eq!(enc(Command::ReadInput { port: 65530 }), "@0b65530<0D>");
        assert_eq!(enc(Command::TestMode(true)), "@0T1<0D>");
        assert_eq!(enc(Command::Raw("@0V\r\n".to_owned())), "@0V<0D>");
    }

    #[test]
    fn exemple_de_jog_de_la_spec() {
        // +1 mm en X à 40 imp/mm et 10 mm/s
        assert_eq!(enc(Command::MoveRel { pulses: [40, 0, 0], speed: 400 }), "@0A 40,400,0,400,0,400,0,400<0D>");
        assert_eq!(enc(Command::MoveRel { pulses: [0, 0, -4], speed: 200 }), "@0A 0,200,0,200,-4,200,0,200<0D>");
    }

    #[test]
    fn refus_avant_envoi() {
        assert_eq!(AxisMask::new(0), Err(FrameError::BadMask(0)));
        assert_eq!(AxisMask::new(8), Err(FrameError::BadMask(8)));
        assert_eq!(Command::MoveRel { pulses: [1, 0, 0], speed: 0 }.encode(), Err(FrameError::BadSpeed(0)));
        assert!(Command::MoveRel { pulses: [MAX_PULSES + 1, 0, 0], speed: 10 }.encode().is_err());
        assert!(Command::Raw(String::new()).encode().is_err());
        assert!(Command::Raw("@0é".to_owned()).encode().is_err());
    }

    #[test]
    fn position_exemple_isel() {
        assert_eq!(decode_position("00010002000FFFFFFE"), Ok([256, 131_087, -2]));
    }

    #[test]
    fn position_bornes_24_bits() {
        assert_eq!(decode24(0x7F_FFFF), 8_388_607);
        assert_eq!(decode24(0x80_0000), -8_388_608);
        assert_eq!(decode24(0xFF_FFFF), -1);
        for v in [0, 1, -1, 256, -2, MAX_PULSES, -MAX_PULSES - 1] {
            assert_eq!(decode_position(&encode_position([v, 0, -1])), Ok([v, 0, -1]));
        }
    }

    #[test]
    fn position_trop_courte_ou_illisible() {
        assert!(decode_position("0001").is_err());
        assert!(decode_position("00010002000FFFFFZE").is_err());
        let mut p = ReplyParser::new(ReplyKind::Position);
        let mut r = None;
        for b in b"00001\r" {
            r = r.or(p.feed(*b));
        }
        assert!(matches!(r, Some(Reply::Malformed(_))));
        let mut p = ReplyParser::new(ReplyKind::Position);
        for b in b"0000" {
            let _ = p.feed(*b);
        }
        assert!(matches!(p.finish_on_silence(), Some(Reply::Malformed(_))));
    }

    #[test]
    fn decodeur_position_complet() {
        let mut p = ReplyParser::new(ReplyKind::Position);
        let mut r = None;
        for b in b"0 00010002000FFFFFFE\r" {
            if let Some(x) = p.feed(*b) {
                r = Some(x);
            }
        }
        assert_eq!(r, Some(Reply::Position([256, 131_087, -2])));
    }

    #[test]
    fn acquittement_et_erreurs() {
        let mut p = ReplyParser::new(ReplyKind::Ack);
        assert_eq!(p.feed(b'0'), Some(Reply::Ok));
        for c in b"123456789ABCDEFGHZ" {
            let mut p = ReplyParser::new(ReplyKind::Ack);
            assert_eq!(p.feed(*c), Some(Reply::Error(ErrorCode(*c))));
        }
        assert!(ErrorCode(b'F').is_user_stop());
        assert!(ErrorCode(b'2').is_limit());
        assert!(ErrorCode(b'8').is_power() && ErrorCode(b'9').is_power() && !ErrorCode(b'2').is_power());
        assert!(ErrorCode(b'H').is_cover_open());
        assert_eq!(ErrorCode(b'H').galaad_label(), Some("capot de sécurité ouvert"));
        assert_eq!(ErrorCode(b'Z').isel_label(), "code non documenté par Isel");
        assert_eq!(ErrorCode(0x07).char(), "<07>");
    }

    #[test]
    fn texte_jusqu_au_cr_ou_au_silence() {
        let mut p = ReplyParser::new(ReplyKind::Text);
        let mut r = None;
        for b in b"0IMC4 V1.0\r" {
            if let Some(x) = p.feed(*b) {
                r = Some(x);
            }
        }
        assert_eq!(r, Some(Reply::Text("IMC4 V1.0".to_owned())));
        let mut p = ReplyParser::new(ReplyKind::Text);
        for b in b"012" {
            let _ = p.feed(*b);
        }
        assert_eq!(p.finish_on_silence(), Some(Reply::Text("12".to_owned())));
        // pas d'acquittement : rien à clore
        let mut p = ReplyParser::new(ReplyKind::Text);
        assert_eq!(p.finish_on_silence(), None);
    }

    fn version(bytes: &[u8]) -> Option<Reply> {
        let mut p = ReplyParser::new(ReplyKind::Version);
        let mut r = None;
        for b in bytes {
            if let Some(x) = p.feed(*b) {
                r = Some(x);
            }
        }
        r.or_else(|| p.finish_on_silence())
    }

    #[test]
    fn version_de_la_cpm_2018() {
        let rx = b"\nISEL-Interface x196 V2.1 isel@Format-DNC-CNC\n4-Achsen Microstep (c) isel automation 1997\nserielle Schnittstelle: 19200 Baud, 8 Databit, 1 Stopbit, no Parity\nVersion: 2.1/230497\n0";
        let expected = "ISEL-Interface x196 V2.1 isel@Format-DNC-CNC / 4-Achsen Microstep (c) isel automation 1997 / serielle Schnittstelle: 19200 Baud, 8 Databit, 1 Stopbit, no Parity / Version: 2.1/230497";
        // « 0 » final clos par le silence
        assert_eq!(version(rx), Some(Reply::Text(expected.to_owned())));
        // « 0 » final suivi d'un CR : réponse complète sans attendre
        let mut with_cr = rx.to_vec();
        with_cr.extend_from_slice(b"\r");
        let mut p = ReplyParser::new(ReplyKind::Version);
        let mut r = None;
        for b in &with_cr {
            r = r.or(p.feed(*b));
        }
        assert_eq!(r, Some(Reply::Text(expected.to_owned())));
        // CR LF comme séparateur, et un « 0 » en début de ligne qui n'est pas l'acquittement
        assert_eq!(version(b"\r\nA\r\n0815 B\r\n0\r"), Some(Reply::Text("A / 0815 B".to_owned())));
        // ancienne forme et code d'erreur
        assert_eq!(version(b"0IMC4 V1.0\r"), Some(Reply::Text("IMC4 V1.0".to_owned())));
        assert_eq!(version(b"5"), Some(Reply::Error(ErrorCode(b'5'))));
        assert!(matches!(version(b"\nABC\nDEF"), Some(Reply::Malformed(_))));
    }

    #[test]
    fn octets_de_controle() {
        assert_eq!(ControlByte::Stop.byte(), 0xFD);
        assert_eq!(ControlByte::Break.byte(), 0xFF);
        assert_eq!(ControlByte::from_byte(254), Some(ControlByte::Reset));
        assert_eq!(printable(&[0xFD, b'@', 0x0D]), "<FD>@<0D>");
        assert_eq!(hex(&[0xFD, 0x0D]), "FD 0D");
    }
}
