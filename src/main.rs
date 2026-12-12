//! Isel Jog : pilotage manuel des fraiseuses Isel à contrôleur IMC4 (Isel CPM 2018-TS) par le port
//! série. Toutes les trames émises et reçues sont enregistrées, de l'ouverture à la fermeture de
//! l'application, pour étudier ensuite les réactions de la machine.
//!
//! L'arrêt d'urgence physique de la machine reste la seule vraie sécurité :
//! le bouton d'arrêt du logiciel ne s'y substitue jamais.

// pas de console noire derrière la fenêtre (sauf en debug, pour voir les messages)
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod a_propos;
mod about;
mod options;
mod texte_lie;
mod view;
mod widgets;

use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use eframe::egui::{
    self, Align, Align2, Color32, CornerRadius, FontData, FontDefinitions, FontFamily, Frame, Id, Key, Layout, Margin, Pos2, Rect, RichText, Sense, Stroke,
    StrokeKind, TextureHandle, TextureOptions, Ui, UiBuilder, pos2, vec2,
};

use isel_jog::isel::{Axis, AxisMask, Command, ErrorCode, Reply, printable};
use isel_jog::journal::{Dir, Entry, Journal};
use isel_jog::link::{Event, Link, LinkConfig, LinkError, Request, StopHow};
use isel_jog::emulator::Emulator;
use isel_jog::port::{Port, PortInfo, SerialPortIo, SerialSettings, list_ports};
use isel_jog::profile::{INPUT_CANDIDATES, Profile, SPINDLE_CANDIDATES, SpindleOutput, calibrated, data_dir, nearest_screw};

use options::{AboutImages, Options, Page};
use widgets::*;

const ICON_PNG: &[u8] = include_bytes!("../assets/isel_jog-256.png");
const CPM_JPG: &[u8] = include_bytes!("../assets/cpm2018.jpg");

/// Taille mini de la fenêtre : tout tient sans barre de défilement.
const MIN_SIZE: [f32; 2] = [1180.0, 760.0];
/// Pas maxi en mode déblocage.
const UNLOCK_MAX_STEP: f64 = 1.0;
/// Course totale maxi par axe pendant un déblocage, en mm (somme des pas, dans les deux sens).
const UNLOCK_MAX_TRAVEL: f64 = 10.0;
/// Durée d'affichage de la flèche après un mouvement.
const MOTION_FADE: f32 = 0.9;
/// Durée maxi de la séquence d'arrêt ; au-delà, une nouvelle demande est toujours envoyée.
const STOP_MAX: Duration = Duration::from_millis(1500);
/// Bouton relâché pendant la répétition : un pas plus long que ceci est arrêté, les autres se terminent.
const RELEASE_STOP: f64 = 1.0;

/// Pourquoi une commande a été envoyée (pour exploiter sa réponse).
#[derive(Clone, Copy, Debug, PartialEq)]
enum Purpose {
    Plain,
    Init,
    Reference(Axis),
    Jog { axis: Axis, target: f64 },
    Position,
    Spindle(bool),
    Origin(u8),
    /// relecture après `@0n` : masque, compteur du contrôleur avant la commande
    OriginCheck(u8, [i32; 3]),
    OutputTest,
    InputPoll,
    TestMode(bool),
}

/// État connu de la machine.
#[derive(Default)]
struct Machine {
    initialised: bool,
    referenced: [bool; 3],
    /// position en impulsions machine (connue après le zéro machine ou une lecture)
    pos: Option<[i32; 3]>,
    /// position machine du zéro du compteur `@0P` : `@0n` remet ce compteur à zéro sur la CPM 2018
    base: [i32; 3],
    /// cible de jog en mm machine (évite toute dérive d'arrondi)
    target: [f64; 3],
    spindle: bool,
    version: Option<String>,
}

impl Machine {
    fn referenced(&self) -> bool {
        self.referenced.iter().all(|r| *r)
    }
}

/// Bouton de jog tenu enfoncé.
#[derive(Clone, Copy)]
struct Held {
    axis: Axis,
    dir: f64,
    since: Instant,
    repeating: bool,
}

/// Touche du pavé : colonne, ligne, libellé, flèche, flèche en bas, axe, sens.
type PadKey = (usize, usize, &'static str, (f32, f32), bool, Axis, f64);

/// Réglage des impulsions par mm, avec l'aide d'une mesure au réglet.
struct Calib {
    /// valeurs saisies, appliquées par « Appliquer »
    ppm: [f64; 3],
    /// axe mesuré (`None` : les trois à la fois)
    axis: Option<Axis>,
    asked: f64,
    measured: f64,
}

/// Saisie d'un pas (clic droit sur un pas).
struct StepEdit {
    index: usize,
    text: String,
    error: Option<String>,
    at: Pos2,
    focus: bool,
}

struct Textures {
    grad: TextureHandle,
    icon: Option<TextureHandle>,
    photo: Option<TextureHandle>,
    cpm: Option<TextureHandle>,
}

/// Action demandée par l'interface, exécutée après le dessin.
enum Act {
    Connect,
    Disconnect,
    RefreshPorts,
    Init,
    Reference,
    ReadPos,
    ToggleUnlock,
    OpenIo,
    OpenOptions,
    ZeroAll,
    Zero(Axis),
    Stop,
    Spindle(bool),
    Step(usize),
    EditStep(usize, Pos2),
    OpenCalib,
    SoftLimits(bool),
    PauseRec,
}

struct App {
    profile: Profile,
    ports: Vec<PortInfo>,
    port_choice: String,
    link: Option<Link>,
    /// fermeture demandée après la file (broche coupée d'abord)
    closing: bool,
    m: Machine,
    /// origine pièce, en impulsions machine
    org: Option<[i32; 3]>,
    queue: VecDeque<(Command, Purpose)>,
    in_flight: Option<(Command, Purpose, Instant)>,
    journal: Journal,
    rec_paused: bool,
    rec_bytes: u64,
    held: Option<Held>,
    /// bouton maintenu bloqué après une réponse autre que `0`, jusqu'au relâchement
    held_block: bool,
    unlock: bool,
    /// course faite par axe depuis le début du déblocage, en mm
    unlock_travel: [f64; 3],
    /// sens refusés pendant le déblocage (axe, [négatif, positif]) après une réponse `2`
    unlock_blocked: [[bool; 2]; 3],
    /// réponses `2` consécutives (état « tout répond 2 »)
    twos: u32,
    spindle_allowed: bool,
    status: String,
    error: Option<String>,
    last_cmd: String,
    last_ans: String,
    last_warn: bool,
    step: usize,
    step_edit: Option<StepEdit>,
    calib: Option<Calib>,
    /// arrêt demandé, compte rendu attendu
    stopping: Option<Instant>,
    /// l'arrêt en cours vient de l'opérateur : la broche est coupée ensuite
    stop_cuts_spindle: bool,
    motion: Option<(Axis, f32, Instant)>,
    options: Option<Options>,
    show_io: bool,
    io_candidate: usize,
    io_custom: SpindleOutput,
    io_confirm: bool,
    input_port: u32,
    input_poll: bool,
    last_poll: Instant,
    input_value: Option<String>,
    input_history: VecDeque<(String, String)>,
    tex: Option<Textures>,
    first_frame: bool,
}

impl App {
    fn new() -> Self {
        let (profile, msg) = Profile::load();
        let mut app = Self::with_profile(profile, msg);
        app.journal.start_file(&data_dir().join("trames"), &format!("Isel Jog {} - machine « {} »", about::version_label(), app.profile.name));
        app
    }

    /// Sans fichier de trames (aussi utilisé par les tests).
    fn with_profile(profile: Profile, msg: Option<String>) -> Self {
        let ports = list_ports();
        let port_choice = if !profile.port.is_empty() && ports.iter().any(|p| p.name == profile.port) {
            profile.port.clone()
        } else {
            ports.first().map(|p| p.name.clone()).unwrap_or_default()
        };
        let input_port = profile.input_port;
        let step = profile.steps.iter().position(|s| (*s - 1.0).abs() < 1e-9).unwrap_or(0);
        Self {
            profile,
            ports,
            port_choice,
            link: None,
            closing: false,
            m: Machine::default(),
            org: None,
            queue: VecDeque::new(),
            in_flight: None,
            journal: Journal::new(1),
            rec_paused: false,
            rec_bytes: 0,
            held: None,
            held_block: false,
            unlock: false,
            unlock_travel: [0.0; 3],
            unlock_blocked: [[false; 2]; 3],
            twos: 0,
            spindle_allowed: false,
            status: "Choisir le port puis « Connecter ».".to_owned(),
            error: msg,
            last_cmd: String::new(),
            last_ans: String::new(),
            last_warn: false,
            step,
            step_edit: None,
            calib: None,
            stopping: None,
            stop_cuts_spindle: false,
            motion: None,
            options: None,
            show_io: false,
            io_candidate: 0,
            io_custom: SpindleOutput { port: 0, on: 1, off: 0 },
            io_confirm: false,
            input_port,
            input_poll: false,
            last_poll: Instant::now(),
            input_value: None,
            input_history: VecDeque::new(),
            tex: None,
            first_frame: true,
        }
    }

    fn connected(&self) -> bool {
        self.link.is_some()
    }

    /// Séquence d'arrêt en cours dans la liaison.
    fn stopping(&self) -> bool {
        self.stopping.is_some_and(|t| t.elapsed() < STOP_MAX)
    }

    fn idle(&self) -> bool {
        self.connected() && !self.stopping() && self.in_flight.is_none() && self.queue.is_empty() && !self.closing
    }

    fn record(&mut self, e: Entry) {
        if self.rec_paused || (e.dir == Dir::Lines && !self.profile.log_lines) {
            return;
        }
        self.rec_bytes += e.bytes.len() as u64;
        self.journal.push(e);
    }

    fn info(&mut self, text: impl Into<String>) {
        let t = text.into();
        self.record(Entry::message(Dir::Info, t.clone()));
        self.status = t;
    }

    fn fail(&mut self, text: impl Into<String>) {
        let t = text.into();
        self.record(Entry::message(Dir::Warn, t.clone()));
        self.error = Some(t);
    }

    fn link_config(&self) -> LinkConfig {
        LinkConfig { stop: self.profile.stop, silence: Duration::from_millis(self.profile.silence_ms) }
    }

    fn steps(&self) -> Vec<f64> {
        self.profile.steps.clone()
    }

    // ---------------------------------------------------------------- connexion

    fn connect(&mut self, ctx: &egui::Context) {
        if self.connected() {
            return;
        }
        let problems = self.profile.problems();
        if !problems.is_empty() {
            self.fail(format!("réglages à corriger : {}", problems.join(" ; ")));
            self.options = Some(Options::new(&self.profile, Page::Machine));
            return;
        }
        // essais sans machine : ISEL_JOG_EMULATEUR=1 (ou « echo » : câble rebouclé, « 9 » : remise
        // sous tension simulée 5 s après la connexion)
        let port: Box<dyn Port> = if let Ok(mode) = std::env::var("ISEL_JOG_EMULATEUR") {
            let mut emu = Emulator::new();
            emu.echo = mode == "echo";
            if mode == "9" {
                emu.power_on_in = Some(Duration::from_secs(5));
            }
            Box::new(emu)
        } else {
            if self.port_choice.is_empty() {
                self.fail("aucun port série : brancher le cordon USB-série puis « Actualiser ».");
                return;
            }
            let s = SerialSettings { name: self.port_choice.clone(), baud: self.profile.baud, rts: self.profile.rts, dtr: self.profile.dtr };
            match SerialPortIo::open(&s) {
                Ok(p) => Box::new(p),
                Err(e) => {
                    self.fail(format!("ouverture impossible : {e}"));
                    return;
                }
            }
        };
        let ctx = ctx.clone();
        self.link = Some(Link::start(port, self.link_config(), move || ctx.request_repaint()));
        self.m = Machine::default();
        self.org = None;
        self.queue.clear();
        self.in_flight = None;
        self.stopping = None;
        self.closing = false;
        self.unlock = false;
        self.error = None;
        self.profile.port = self.port_choice.clone();
        let _ = self.profile.save();
        self.status = "Connecté. Étape suivante : « Initialiser ».".to_owned();
    }

    /// Coupe la broche si besoin, puis ferme le port.
    fn disconnect(&mut self) {
        if !self.connected() {
            return;
        }
        self.queue.clear();
        self.input_poll = false;
        if self.m.spindle {
            self.queue.push_back((self.profile.spindle.command(false), Purpose::Spindle(false)));
        }
        self.closing = true;
    }

    fn close_now(&mut self) {
        if let Some(mut l) = self.link.take() {
            l.close();
            let mut rest = Vec::new();
            while let Ok(e) = l.events.try_recv() {
                rest.push(e);
            }
            for e in rest {
                if let Event::Log(entry) = e {
                    self.record(entry);
                }
            }
        }
        self.closing = false;
        self.in_flight = None;
        self.queue.clear();
        self.held = None;
        self.status = "Port fermé.".to_owned();
    }

    // ---------------------------------------------------------------- file des commandes

    fn enqueue(&mut self, cmd: Command, purpose: Purpose) {
        self.queue.push_back((cmd, purpose));
    }

    fn timeout_for(&self, cmd: &Command) -> Duration {
        let ms = match cmd {
            Command::MoveRel { pulses, speed } => self.profile.motion_timeout_ms(*pulses, *speed),
            Command::Reference(_) => self.profile.reference_timeout_ms(),
            Command::ReadPosition => self.profile.position_timeout_ms,
            _ => self.profile.ack_timeout_ms,
        };
        Duration::from_millis(ms)
    }

    fn pump_queue(&mut self) {
        if self.in_flight.is_some() {
            return;
        }
        if let Some((cmd, purpose)) = self.queue.pop_front() {
            let timeout = self.timeout_for(&cmd);
            if let Some(l) = &self.link {
                l.send(cmd.clone(), timeout);
                self.last_cmd = cmd.encode().map(|f| printable(&f).trim_end_matches("<0D>").to_owned()).unwrap_or_else(|_| cmd.label());
                self.last_ans = "…".to_owned();
                self.last_warn = false;
                if let Purpose::Jog { axis, target } = purpose {
                    let current = self.m.pos.map_or(0.0, |p| self.profile.to_mm(axis, p[axis.index()]));
                    let dir = if target >= current { 1.0 } else { -1.0 };
                    self.motion = Some((axis, dir, Instant::now()));
                }
                self.in_flight = Some((cmd, purpose, Instant::now()));
            }
        } else if self.closing {
            self.close_now();
        }
    }

    fn drain_events(&mut self) {
        let mut events = Vec::new();
        if let Some(l) = &self.link {
            while let Ok(e) = l.events.try_recv() {
                events.push(e);
            }
        }
        for e in events {
            match e {
                Event::Log(entry) => self.record(entry),
                Event::Done { cmd, result } => {
                    let purpose = match self.in_flight.take() {
                        Some((c, p, _)) if c == cmd => p,
                        other => {
                            self.in_flight = other;
                            Purpose::Plain
                        }
                    };
                    self.done(cmd, purpose, result);
                }
                Event::Stopped { how, moving } => {
                    self.stopping = None;
                    if moving && how == StopHow::Break {
                        self.fail(stop_text(how, moving));
                    } else {
                        self.info(stop_text(how, moving));
                    }
                    self.last_cmd = "<FD>".to_owned();
                    self.last_ans = match how {
                        StopHow::UserStop => "F",
                        StopHow::Ack => "0",
                        StopHow::Break => "aucune, 255 envoyé",
                    }
                    .to_owned();
                    self.last_warn = moving && how == StopHow::Break;
                    self.queue.clear();
                    if self.m.spindle && self.stop_cuts_spindle {
                        self.enqueue(self.profile.spindle.command(false), Purpose::Spindle(false));
                    }
                    if self.m.initialised {
                        self.enqueue(Command::ReadPosition, Purpose::Plain);
                    }
                }
                Event::Unsolicited(bytes) => self.unsolicited(&bytes),
                Event::Closed(reason) => {
                    if let Some(r) = reason {
                        self.fail(format!("liaison interrompue : {r}"));
                    }
                    self.link = None;
                    self.in_flight = None;
                    self.stopping = None;
                    self.queue.clear();
                    self.closing = false;
                }
            }
        }
        self.journal.flush();
    }

    fn done(&mut self, cmd: Command, purpose: Purpose, result: Result<Reply, LinkError>) {
        if let Some((axis, dir, _)) = self.motion
            && matches!(purpose, Purpose::Jog { .. })
        {
            self.motion = Some((axis, dir, Instant::now()));
        }
        let reply = match result {
            Ok(r) => r,
            Err(LinkError::Stopped) => return,
            Err(e) => {
                self.last_ans = match e {
                    LinkError::Echo => "écho".to_owned(),
                    LinkError::Write(_) => "écriture inachevée".to_owned(),
                    _ => e.to_string(),
                };
                self.last_warn = true;
                self.queue.clear();
                self.block_held();
                self.fail(format!("{} : {e}", cmd.label()));
                // après une trame peut-être tronquée, la position est relue avant toute autre chose
                let reread = cmd.is_motion() || matches!(e, LinkError::Write(_));
                if reread && self.m.initialised {
                    self.enqueue(Command::ReadPosition, Purpose::Position);
                }
                return;
            }
        };
        if !matches!(reply, Reply::Error(c) if c.is_limit()) {
            self.twos = 0;
        }
        self.last_ans = match &reply {
            Reply::Ok => "0".to_owned(),
            Reply::Position(_) => "0 + position".to_owned(),
            Reply::Text(t) => format!("0 {t}"),
            Reply::Error(c) => c.char(),
            Reply::Malformed(_) => "illisible".to_owned(),
        };
        self.last_warn = matches!(reply, Reply::Error(_) | Reply::Malformed(_));
        match reply {
            Reply::Error(code) => self.reply_error(&cmd, purpose, code),
            Reply::Malformed(s) => {
                self.queue.clear();
                self.fail(format!("{} : réponse illisible ({s})", cmd.label()));
            }
            Reply::Ok => self.reply_ok(&cmd, purpose),
            Reply::Position(p) => {
                if let Purpose::OriginCheck(mask, before) = purpose {
                    // un contrôleur qui garde son compteur après @0n ne décale rien
                    for a in Axis::ALL {
                        let i = a.index();
                        if mask & a.bit() != 0 && p[i] == before[i] && p[i] != 0 {
                            self.m.base[i] -= before[i];
                        }
                    }
                } else if purpose == Purpose::Position {
                    self.status = "Position lue.".to_owned();
                }
                self.m.pos = Some([0, 1, 2].map(|i: usize| self.m.base[i].saturating_add(p[i])));
                self.sync_target();
            }
            Reply::Text(t) => match purpose {
                Purpose::InputPoll => {
                    let t = t.trim().to_owned();
                    if self.input_value.as_deref() != Some(t.as_str()) {
                        self.input_history.push_front((chrono::Local::now().format("%H:%M:%S").to_string(), t.clone()));
                        self.input_history.truncate(30);
                    }
                    self.input_value = Some(t);
                }
                _ => {
                    if matches!(cmd, Command::Version) {
                        self.m.version = Some(t.clone());
                    }
                    self.status = format!("{} : {t}", cmd.label());
                }
            },
        }
    }

    fn reply_ok(&mut self, cmd: &Command, purpose: Purpose) {
        match purpose {
            Purpose::Init => {
                if matches!(cmd, Command::Init(_)) {
                    self.m.initialised = true;
                }
                if self.queue.is_empty() {
                    self.status = "Contrôleur initialisé. Étape suivante : « Zéro machine ».".to_owned();
                }
            }
            Purpose::Reference(a) => {
                self.m.referenced[a.index()] = true;
                let mut p = self.m.pos.unwrap_or_default();
                p[a.index()] = 0;
                self.m.base[a.index()] = 0;
                self.m.pos = Some(p);
                self.m.target[a.index()] = 0.0;
                if self.m.referenced() {
                    self.org = None;
                    self.status = "Zéro machine fait.".to_owned();
                }
            }
            Purpose::Jog { axis, target } => {
                if let Command::MoveRel { pulses, .. } = cmd {
                    let mut p = self.m.pos.unwrap_or_default();
                    p[axis.index()] += pulses[axis.index()];
                    self.m.pos = Some(p);
                    // cible gardée en mm ; recalculée si les imp./mm ont changé pendant le mouvement
                    let seen = self.profile.to_mm(axis, p[axis.index()]);
                    let one = 1.0 / self.profile.axis(axis).pulses_per_mm.max(1e-6);
                    self.m.target[axis.index()] = if (seen - target).abs() <= one { target } else { seen };
                    if self.unlock {
                        self.unlock_travel[axis.index()] += self.profile.to_mm(axis, pulses[axis.index()]).abs();
                    }
                }
            }
            Purpose::Origin(mask) => {
                if let Some(pos) = self.m.pos {
                    let mut o = self.org.unwrap_or_default();
                    let before = [0, 1, 2].map(|i: usize| pos[i].saturating_sub(self.m.base[i]));
                    for a in Axis::ALL {
                        if mask & a.bit() != 0 {
                            o[a.index()] = pos[a.index()];
                            self.m.base[a.index()] = pos[a.index()];
                        }
                    }
                    self.org = Some(o);
                    self.enqueue(Command::ReadPosition, Purpose::OriginCheck(mask, before));
                    self.status = "Origine pièce fixée.".to_owned();
                }
            }
            Purpose::Spindle(on) => {
                self.m.spindle = on;
                self.status = format!("Broche {}.", if on { "en marche" } else { "arrêtée" });
            }
            Purpose::TestMode(_) | Purpose::OutputTest | Purpose::Plain | Purpose::Position | Purpose::OriginCheck(..) | Purpose::InputPoll => {}
        }
    }

    fn reply_error(&mut self, cmd: &Command, purpose: Purpose, code: ErrorCode) {
        self.queue.clear();
        self.input_poll = false;
        self.block_held();
        let mut text = format!("{} : {code}", cmd.label());
        if code.is_limit() {
            self.twos += 1;
            self.m.referenced = [false; 3];
            if !cmd.is_motion() || self.twos >= 3 {
                text.push_str(
                    ". Le contrôleur refuse tout, même sans mouvement : il reste en défaut. Vérifier l'arrêt d'urgence (le relâcher), \
                     la touche STOP, le capot (le fermer) et les contacts de fin de course. Il redevient prêt quand il envoie de lui-même \
                     le message 9, ou après extinction et rallumage (POWER). Refaire ensuite « Initialiser » puis le zéro machine.",
                );
            } else if let (true, Purpose::Jog { axis, target }) = (self.unlock, purpose) {
                let side = usize::from(target >= self.m.target[axis.index()]);
                self.unlock_blocked[axis.index()][side] = true;
                text.push_str(&format!(
                    ". Ce sens ({}{}) est refusé jusqu'à la fin du déblocage : essayer le sens opposé. \
                     Si rien ne passe, vérifier l'arrêt d'urgence, la touche STOP et le capot.",
                    axis.name(),
                    if side == 1 { "+" } else { "-" }
                ));
            } else {
                text.push_str(
                    ". Causes possibles : contact de fin de course atteint, arrêt d'urgence enfoncé, touche STOP ou capot ouvert. \
                     Pour dégager un contact : « Déblocage », reculer par petits pas, puis refaire le zéro machine.",
                );
            }
        }
        if code.is_power() {
            self.power_lost();
            text = if code.0 == b'8' {
                format!(
                    "{} : code 8, commande numérique inactive. Désengager l'arrêt d'urgence, appuyer sur POWER, puis refaire « Initialiser » et le zéro machine.",
                    cmd.label()
                )
            } else {
                format!(
                    "{} : code 9, arrêt d'urgence ou commande numérique hors tension. Désengager l'arrêt d'urgence, appuyer sur POWER, puis refaire « Initialiser » et le zéro machine.",
                    cmd.label()
                )
            };
        }
        if code.is_cover_open() {
            text.push_str(". Fermer le capot avant tout mouvement.");
        }
        self.fail(text);
        if cmd.is_motion() && self.m.initialised && !code.is_user_stop() {
            self.enqueue(Command::ReadPosition, Purpose::Position);
        }
    }

    /// Arrêt d'urgence ou mise hors tension (codes 8 et 9) : initialisation, zéro et position sont perdus.
    fn power_lost(&mut self) {
        self.queue.clear();
        self.block_held();
        self.input_poll = false;
        self.unlock = false;
        self.twos = 0;
        self.m.initialised = false;
        self.m.referenced = [false; 3];
        self.m.pos = None;
        self.m.base = [0; 3];
    }

    /// Cibles de jog recalculées depuis la position connue.
    fn sync_target(&mut self) {
        if let Some(p) = self.m.pos {
            for a in Axis::ALL {
                self.m.target[a.index()] = self.profile.to_mm(a, p[a.index()]);
            }
        }
    }

    /// Le bouton maintenu ne répète plus tant qu'il n'a pas été relâché.
    fn block_held(&mut self) {
        if self.held.is_some() {
            self.held_block = true;
        }
        self.held = None;
    }

    /// Octets reçus sans commande en cours.
    fn unsolicited(&mut self, bytes: &[u8]) {
        let text = printable(bytes);
        let trimmed: Vec<u8> = bytes.iter().copied().filter(|b| !matches!(b, b'\r' | b'\n' | b' ' | 0)).collect();
        if let Some(last) = power_message(&trimmed) {
            // essais des 03 et 08/12/2026 : 9 (parfois répété) à l'arrêt d'urgence et au réarmement,
            // 8 tant que POWER n'a pas été réappuyé
            self.power_lost();
            self.last_cmd = "aucune (message spontané)".to_owned();
            self.last_ans = text;
            self.last_warn = true;
            self.error = None;
            self.info(if last == b'8' {
                "Message 8 du contrôleur : commande numérique inactive. Désengager l'arrêt d'urgence, appuyer sur POWER, puis « Initialiser » et zéro machine."
            } else {
                "Message 9 du contrôleur : arrêt d'urgence ou mise sous tension. Arrêt d'urgence désengagé et POWER appuyé, refaire « Initialiser » puis le zéro machine."
            });
        } else {
            self.record(Entry::message(Dir::Warn, format!("octets reçus sans commande : {text}")));
            self.status = format!("Octets reçus sans commande : {text}");
        }
    }

    // ---------------------------------------------------------------- actions machine

    fn initialise(&mut self) {
        self.error = None;
        self.enqueue(Command::Init(AxisMask::XYZ), Purpose::Init);
        if self.m.spindle {
            // broche en marche avant l'arrêt d'urgence : elle ne doit pas repartir au réarmement
            self.enqueue(self.profile.spindle.command(false), Purpose::Spindle(false));
        }
        self.enqueue(Command::Version, Purpose::Init);
        self.enqueue(Command::RefSpeed(self.profile.ref_speeds()), Purpose::Init);
        for o in self.profile.init_outputs.clone() {
            self.enqueue(Command::WriteOutput { port: o.port, value: o.value }, Purpose::Init);
        }
    }

    fn reference(&mut self) {
        self.error = None;
        self.m.referenced = [false; 3];
        // un axe à la fois, Z d'abord (outil dégagé), comme Galaad
        for a in [Axis::Z, Axis::Y, Axis::X] {
            self.enqueue(Command::Reference(AxisMask::single(a)), Purpose::Reference(a));
        }
        self.enqueue(Command::ReadPosition, Purpose::Position);
    }

    fn can_jog(&self) -> bool {
        self.idle() && self.m.initialised && (self.m.referenced() || self.unlock)
    }

    fn step_mm(&self) -> f64 {
        let s = self.profile.steps.get(self.step).copied().unwrap_or(1.0);
        if self.unlock { s.min(UNLOCK_MAX_STEP) } else { s }
    }

    fn jog(&mut self, axis: Axis, dir: f64) -> bool {
        if !self.can_jog() {
            return false;
        }
        let mut p = self.profile.clone();
        if self.unlock {
            p.soft_limits = false;
        }
        let current = self.m.pos.unwrap_or_default();
        let target = self.m.target[axis.index()] + dir * self.step_mm();
        if self.unlock {
            let refused = if self.unlock_blocked[axis.index()][usize::from(dir > 0.0)] {
                Some(format!("{}{} refusé pendant ce déblocage (réponse 2) : essayer le sens opposé", axis.name(), if dir > 0.0 { "+" } else { "-" }))
            } else if self.unlock_travel[axis.index()] + self.step_mm() > UNLOCK_MAX_TRAVEL + 1e-9 {
                Some(format!(
                    "déblocage limité à {} mm de course sur {} : terminer le déblocage, refaire le zéro machine",
                    fmt_step(UNLOCK_MAX_TRAVEL),
                    axis.name()
                ))
            } else {
                None
            };
            if let Some(why) = refused {
                self.last_cmd = format!("pas refusé : {why}");
                self.last_ans.clear();
                self.last_warn = true;
                self.block_held();
                return false;
            }
        }
        match p.jog(axis, current, target) {
            Ok(cmd) => {
                self.error = None;
                self.enqueue(cmd, Purpose::Jog { axis, target });
                self.pump_queue();
                true
            }
            Err(e) => {
                self.last_cmd = format!("pas refusé : {e}");
                self.last_ans.clear();
                self.last_warn = true;
                false
            }
        }
    }

    /// Retour à l'origine pièce : Z d'abord, puis X et Y.
    fn go_home(&mut self) {
        if !self.can_jog() || !self.m.referenced() {
            return;
        }
        let org = self.org.unwrap_or_default();
        let mut pos = self.m.pos.unwrap_or_default();
        for a in [Axis::Z, Axis::X, Axis::Y] {
            let target = self.profile.to_mm(a, org[a.index()]);
            if let Ok(cmd) = self.profile.jog(a, pos, target) {
                if let Command::MoveRel { pulses, .. } = &cmd {
                    pos[a.index()] += pulses[a.index()];
                }
                self.enqueue(cmd, Purpose::Jog { axis: a, target });
            }
        }
    }

    fn set_origin(&mut self, mask: u8) {
        if let Ok(m) = AxisMask::new(mask) {
            self.enqueue(Command::SetOrigin(m), Purpose::Origin(mask));
        }
    }

    /// Arrêt d'urgence logiciel (bouton ou Échap) : mouvement arrêté, broche coupée.
    fn stop(&mut self) {
        self.input_poll = false;
        self.stop_cuts_spindle = true;
        self.halt("arrêt d'urgence logiciel demandé par l'opérateur");
    }

    /// Envoie la séquence d'arrêt, une seule à la fois : appuyer plusieurs fois n'en empile pas.
    fn halt(&mut self, why: &str) {
        self.queue.clear();
        self.block_held();
        if self.stopping() {
            return;
        }
        if let Some(l) = &self.link {
            l.request(Request::Stop);
            self.stopping = Some(Instant::now());
            self.record(Entry::message(Dir::Warn, why));
        }
    }

    /// Remplace les réglages : la position en impulsions reste, les mm sont recalculés.
    fn apply_profile(&mut self, p: Profile) {
        self.profile = p;
        self.sync_target();
        if self.step >= self.profile.steps.len() {
            self.step = 0;
        }
        match self.profile.save() {
            Ok(path) => self.status = format!("Réglages enregistrés : {}", path.display()),
            Err(e) => self.error = Some(format!("réglages non enregistrés : {e}")),
        }
        if let Some(l) = &self.link {
            l.request(Request::Config(self.link_config()));
        }
    }

    fn toggle_unlock(&mut self) {
        if !self.idle() || !self.m.initialised {
            return;
        }
        let on = !self.unlock;
        self.unlock = on;
        self.unlock_travel = [0.0; 3];
        self.unlock_blocked = [[false; 2]; 3];
        self.enqueue(Command::TestMode(on), Purpose::TestMode(on));
        if on {
            if self.m.pos.is_none() {
                self.enqueue(Command::ReadPosition, Purpose::Position);
            }
            self.info(format!(
                "Déblocage actif : pas de 1 mm maxi, {} mm de course maxi par axe, sans zéro machine ni butées logicielles.",
                fmt_step(UNLOCK_MAX_TRAVEL)
            ));
        } else {
            self.m.referenced = [false; 3];
            self.info("Déblocage terminé : refaire le zéro machine.");
        }
    }

    fn toggle_pause(&mut self) {
        if self.rec_paused {
            self.rec_paused = false;
            self.record(Entry::message(Dir::Info, "reprise de l'enregistrement"));
        } else {
            self.record(Entry::message(Dir::Info, "enregistrement mis en pause par l'opérateur"));
            self.journal.flush();
            self.rec_paused = true;
        }
    }

    /// Clic = un pas ; bouton maintenu = pas répétés, un seul en vol à la fois.
    fn handle_held(&mut self, down: Option<(Axis, f64)>) {
        if self.held_block {
            // après une réponse autre que 0 : plus rien tant que le bouton n'est pas relâché
            if down.is_none() {
                self.held_block = false;
            }
            return;
        }
        match (down, self.held) {
            (Some((axis, dir)), None) => {
                self.held = Some(Held { axis, dir, since: Instant::now(), repeating: false });
                self.jog(axis, dir);
            }
            (Some((axis, dir)), Some(h)) if h.axis == axis && h.dir == dir => {
                if h.since.elapsed() >= Duration::from_millis(self.profile.repeat_ms) && self.can_jog() && self.jog(axis, dir) {
                    self.held = Some(Held { repeating: true, ..h });
                }
            }
            (Some(_), Some(_)) => {}
            (None, Some(h)) => {
                self.held = None;
                // au relâchement d'une répétition, un pas long est arrêté ; un pas court se termine
                let secs = self.step_mm() / self.profile.jog_speed.max(0.01);
                if h.repeating && secs > RELEASE_STOP && matches!(self.in_flight, Some((_, Purpose::Jog { .. }, _))) && !self.stopping() {
                    self.stop_cuts_spindle = false;
                    self.halt("bouton relâché : arrêt du pas en cours");
                }
            }
            (None, None) => {}
        }
    }

    fn run(&mut self, act: Act, ctx: &egui::Context) {
        match act {
            Act::Connect => self.connect(ctx),
            Act::Disconnect => self.disconnect(),
            Act::RefreshPorts => {
                self.ports = list_ports();
                if !self.ports.iter().any(|p| p.name == self.port_choice) {
                    self.port_choice = self.ports.first().map(|p| p.name.clone()).unwrap_or_default();
                }
            }
            Act::Init => self.initialise(),
            Act::Reference => self.reference(),
            Act::ReadPos => self.enqueue(Command::ReadPosition, Purpose::Position),
            Act::ToggleUnlock => self.toggle_unlock(),
            Act::OpenIo => self.show_io = true,
            Act::OpenOptions => self.options = Some(Options::new(&self.profile, Page::Machine)),
            Act::ZeroAll => self.set_origin(7),
            Act::Zero(a) => self.set_origin(a.bit()),
            Act::Stop => self.stop(),
            Act::Spindle(on) => {
                let c = self.profile.spindle.command(on);
                if on {
                    self.enqueue(c, Purpose::Spindle(true));
                } else {
                    self.queue.push_front((c, Purpose::Spindle(false)));
                }
            }
            Act::Step(i) => self.step = i,
            Act::EditStep(i, at) => {
                let v = self.profile.steps.get(i).copied().unwrap_or(1.0);
                self.step_edit = Some(StepEdit { index: i, text: fmt_step(v), error: None, at, focus: true });
            }
            Act::OpenCalib => self.calib = Some(Calib { ppm: [0, 1, 2].map(|i: usize| self.profile.axes[i].pulses_per_mm), axis: None, asked: 50.0, measured: 50.0 }),
            Act::SoftLimits(on) => {
                self.profile.soft_limits = on;
                self.info(if on { "Butées logicielles actives." } else { "Butées logicielles désactivées : seuls les fins de course de la machine arrêtent les axes." });
                if let Err(e) = self.profile.save() {
                    self.error = Some(format!("réglages non enregistrés : {e}"));
                }
            }
            Act::PauseRec => self.toggle_pause(),
        }
    }

    // ---------------------------------------------------------------- interface

    fn state_text(&self) -> &'static str {
        if !self.connected() {
            "Port fermé"
        } else if self.in_flight.is_some() {
            "En cours"
        } else if self.unlock {
            "Déblocage"
        } else if self.m.referenced() {
            "Prêt"
        } else if self.m.initialised {
            "Initialisé"
        } else {
            "Connecté"
        }
    }

    fn top_bar(&mut self, ui: &mut Ui, acts: &mut Vec<Act>) {
        let Some(grad) = self.tex.as_ref().map(|t| t.grad.id()) else { return };
        let icon = self.tex.as_ref().and_then(|t| t.icon.clone());
        let wide = ui.available_width() > 1560.0;
        let narrow = ui.available_width() < 1300.0;
        ui.horizontal_centered(|ui| {
            ui.spacing_mut().item_spacing.x = 14.0;
            if let Some(ic) = &icon {
                ui.add(egui::Image::new(ic).fit_to_exact_size(vec2(38.0, 38.0)).corner_radius(9));
            }
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                ui.label(RichText::new("Isel").font(bold(25.0)).color(TEXT));
                ui.label(RichText::new("Jog").font(bold(25.0)).color(BLUE));
            });
            if wide {
                ui.label(RichText::new(format!("MakerCraft · {}", about::version_label())).size(12.5).color(MUTED));
            }
            Frame::new().fill(PANEL2).stroke(Stroke::new(1.0, LINE)).corner_radius(CornerRadius::same(12)).inner_margin(Margin::symmetric(12, 4)).show(
                ui,
                |ui| {
                    ui.label(RichText::new(&self.profile.name).font(bold(13.5)).color(TEXT));
                },
            );
            ui.separator();
            ui.label(RichText::new("Port").color(MUTED));
            let connected = self.connected();
            ui.add_enabled_ui(!connected, |ui| {
                let label = if self.port_choice.is_empty() {
                    "aucun port".to_owned()
                } else {
                    let d = self.ports.iter().find(|p| p.name == self.port_choice).map(|p| p.description.clone()).unwrap_or_default();
                    if d.is_empty() { self.port_choice.clone() } else { format!("{} · {}", self.port_choice, short(&d, 22)) }
                };
                egui::ComboBox::from_id_salt("port").width(if narrow { 170.0 } else { 240.0 }).selected_text(label).show_ui(ui, |ui| {
                    for p in &self.ports {
                        let text = if p.description.is_empty() { p.name.clone() } else { format!("{} ({})", p.name, p.description) };
                        ui.selectable_value(&mut self.port_choice, p.name.clone(), text);
                    }
                    if self.ports.is_empty() {
                        ui.label(RichText::new("aucun port série détecté").color(MUTED));
                    }
                });
                let (r, _) = ui.allocate_exact_size(vec2(36.0, 34.0), Sense::hover());
                if (OutlineButton { icon: Some(Icon::Refresh), name: "Actualiser les ports", enabled: !connected, ..OutlineButton::new("") })
                    .show(ui, r, grad)
                    .on_hover_text("Relire la liste des ports")
                    .clicked()
                {
                    acts.push(Act::RefreshPorts);
                }
            });
            let (r, _) = ui.allocate_exact_size(vec2(128.0, 36.0), Sense::hover());
            if connected {
                if OutlineButton::new("Déconnecter").show(ui, r, grad).clicked() {
                    acts.push(Act::Disconnect);
                }
            } else if (OutlineButton { selected: true, ..OutlineButton::new("Connecter") }).show(ui, r, grad).clicked() {
                acts.push(Act::Connect);
            }
            led(ui, connected);
            ui.label(RichText::new(if connected { "Connecté" } else { "Déconnecté" }).font(bold(14.0)).color(TEXT));

            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let (r, _) = ui.allocate_exact_size(vec2(42.0, 40.0), Sense::hover());
                if (OutlineButton { icon: Some(Icon::Gear), name: "Options", ..OutlineButton::new("") })
                    .show(ui, r, grad)
                    .on_hover_text("Options : machine, liaison, trames, à propos")
                    .clicked()
                {
                    acts.push(Act::OpenOptions);
                }
                self.rec_pill(ui, acts, narrow);
            });
        });
    }

    fn rec_pill(&mut self, ui: &mut Ui, acts: &mut Vec<Act>, narrow: bool) {
        let paused = self.rec_paused;
        let (c, bg) = if paused { (WARN, alpha(WARN, 0.10)) } else { (BAD, alpha(BAD, 0.10)) };
        let file =
            self.journal.file_path().and_then(|p| p.file_name()).map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| "non enregistré".to_owned());
        let state = if paused { "En pause" } else { "Trames" };
        let bytes = format!("{} octets", group(self.rec_bytes));
        // mesure des textes : la pastille prend sa taille exacte
        let p0 = ui.painter().clone();
        let g_state = p0.layout_no_wrap(state.to_owned(), regular(12.5), TEXT);
        let g_file = (!narrow).then(|| p0.layout_no_wrap(file.clone(), mono(12.0), TEXT));
        let g_bytes = p0.layout_no_wrap(bytes, regular(12.0), MUTED);
        let w = 4.0 + 28.0 + 10.0 + 8.0 + 8.0 + g_state.size().x + g_file.as_ref().map_or(0.0, |g| 10.0 + g.size().x) + 10.0 + g_bytes.size().x + 14.0;
        // toute la pastille ouvre le dossier des trames ; le bouton pause (posé par-dessus) garde son rôle
        let (r, hover) = ui.allocate_exact_size(vec2(w, 36.0), Sense::click());
        let p = ui.painter();
        p.rect_filled(r, CornerRadius::same(18), bg);
        p.rect_stroke(r, CornerRadius::same(18), Stroke::new(1.0, alpha(c, 0.5)), StrokeKind::Inside);
        let bc = pos2(r.left() + 4.0 + 14.0, r.center().y);
        let br = Rect::from_center_size(bc, vec2(28.0, 28.0));
        let resp = ui.interact(br, Id::new("pause-trames"), Sense::click());
        p.circle_filled(bc, 14.0, alpha(c, if resp.hovered() { 0.32 } else { 0.16 }));
        p.circle_stroke(bc, 13.5, Stroke::new(1.0, BLUE));
        let icon = if paused { Icon::Play } else { Icon::Pause };
        icon.paint(p, Rect::from_center_size(bc, vec2(12.0, 12.0)), if paused { WARN } else { Color32::from_rgb(0xff, 0xb3, 0xb5) });
        let mut x = br.right() + 10.0;
        p.circle_filled(pos2(x + 4.0, r.center().y), 4.0, c);
        x += 16.0;
        let y = r.center().y;
        let place = |x: f32, g: &std::sync::Arc<egui::Galley>| pos2(x, y - g.size().y / 2.0);
        p.galley(place(x, &g_state), g_state.clone(), TEXT);
        x += g_state.size().x + 10.0;
        if let Some(g) = g_file {
            p.galley(place(x, &g), g.clone(), TEXT);
            x += g.size().x + 10.0;
        }
        p.galley(place(x, &g_bytes), g_bytes, MUTED);
        if resp.on_hover_text(if paused { "Reprendre l'enregistrement" } else { "Mettre l'enregistrement en pause" }).clicked() {
            acts.push(Act::PauseRec);
        }
        let open = hover
            .on_hover_cursor(egui::CursorIcon::PointingHand)
            .on_hover_text(match (&self.journal.file_error, self.journal.file_path()) {
                (Some(e), _) => format!("{e}\nClic : ouvrir le dossier des trames"),
                (None, Some(p)) => format!("Toutes les trames émises et reçues : {}\nClic : ouvrir le dossier des trames", p.display()),
                (None, None) => "Clic : ouvrir le dossier des trames".to_owned(),
            })
            .clicked();
        if open {
            let dir = self.journal.file_path().and_then(Path::parent).map_or_else(|| data_dir().join("trames"), Path::to_path_buf);
            open_folder(&dir);
        }
    }

    fn status_bar(&mut self, ui: &mut Ui) {
        ui.horizontal_centered(|ui| {
            ui.spacing_mut().item_spacing.x = 10.0;
            led(ui, self.connected());
            ui.label(RichText::new(self.state_text()).font(bold(14.0)).color(TEXT));
            ui.add_space(30.0);
            ui.label(RichText::new("Dernière commande").font(mono(13.0)).color(MUTED));
            let cmd = if self.last_cmd.is_empty() { "aucune".to_owned() } else { short(&self.last_cmd, 70) };
            Frame::new().fill(PANEL2).stroke(Stroke::new(1.0, LINE)).corner_radius(CornerRadius::same(6)).inner_margin(Margin::symmetric(8, 2)).show(
                ui,
                |ui| {
                    ui.label(RichText::new(cmd).font(mono(13.0)).color(TEXT));
                },
            );
            if !self.last_ans.is_empty() && !self.last_cmd.starts_with("pas refusé") {
                ui.label(RichText::new(format!("réponse {}", self.last_ans)).font(mono(13.0)).color(if self.last_warn { WARN } else { OK }));
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if let Some(e) = self.error.clone() {
                    if ui.small_button("ok").clicked() {
                        self.error = None;
                    }
                    ui.add(egui::Label::new(RichText::new(e).size(12.5).color(BAD)).truncate());
                } else {
                    ui.add(egui::Label::new(RichText::new(&self.status).size(12.5).color(MUTED)).truncate());
                }
            });
        });
    }

    fn body(&mut self, ui: &mut Ui, acts: &mut Vec<Act>) {
        let full = ui.max_rect();
        let gap = (full.height() * 0.018).clamp(12.0, 20.0);
        let right_w = (full.width() * 0.27).clamp(340.0, 460.0);
        let left = Rect::from_min_max(full.min, pos2(full.right() - right_w - gap, full.bottom()));
        let right = Rect::from_min_max(pos2(left.right() + gap, full.top()), full.max);
        let compact = full.height() < 700.0;
        let pos_h = if compact { 112.0 } else { (full.height() * 0.17).clamp(118.0, 150.0) };
        let tools_h = if compact { 64.0 } else { (full.height() * 0.11).clamp(70.0, 98.0) };
        let pos_r = Rect::from_min_size(left.min, vec2(left.width(), pos_h));
        let tools_r = Rect::from_min_max(pos2(left.left(), left.bottom() - tools_h), left.max);
        let jog_r = Rect::from_min_max(pos2(left.left(), pos_r.bottom() + gap), pos2(left.right(), tools_r.top() - gap));
        self.positions(ui, pos_r, gap, acts);
        self.jog_card(ui, jog_r, acts);
        self.tools(ui, tools_r, compact, acts);
        let view_r = Rect::from_min_max(right.min, pos2(right.right(), right.top() + (right.height() - gap) / 2.0));
        let stop_r = Rect::from_min_max(pos2(right.left(), view_r.bottom() + gap), right.max);
        self.machine_view(ui, view_r);
        self.estop(ui, stop_r, acts);
    }

    fn positions(&mut self, ui: &mut Ui, r: Rect, gap: f32, acts: &mut Vec<Act>) {
        let Some(grad) = self.tex.as_ref().map(|t| t.grad.id()) else { return };
        let p = ui.painter().clone();
        let zw = 108.0;
        let zr = Rect::from_min_size(r.min, vec2(zw, r.height()));
        let has_pos = self.m.pos.is_some() && self.idle();
        // XYZ 0 : origine pièce sur les trois axes
        let resp = ui.interact(zr, Id::new("xyz0"), if has_pos { Sense::click() } else { Sense::hover() });
        let hov = has_pos && resp.hovered();
        p.rect_filled(zr, CornerRadius::same(14), if hov { BLUE } else { alpha(VIOLET, 0.20) });
        p.rect_stroke(zr, CornerRadius::same(14), Stroke::new(1.0, if has_pos { BLUE } else { alpha(BLUE, 0.35) }), StrokeKind::Inside);
        let fg = if hov {
            ON_LIGHT
        } else if has_pos {
            TEXT
        } else {
            alpha(TEXT, 0.35)
        };
        let fs = (r.height() * 0.2).clamp(20.0, 28.0);
        p.text(pos2(zr.center().x, zr.center().y - fs * 0.85), Align2::CENTER_CENTER, "XYZ", bold(fs), fg);
        p.text(pos2(zr.center().x, zr.center().y + fs * 0.1), Align2::CENTER_CENTER, "0", bold(fs), fg);
        p.text(pos2(zr.center().x, zr.center().y + fs * 1.1), Align2::CENTER_CENTER, "origine pièce", regular(12.0), if hov { ON_LIGHT } else { MUTED });
        if resp.on_hover_text("La position actuelle devient l'origine pièce sur les trois axes (@0n7)").clicked() {
            acts.push(Act::ZeroAll);
        }
        let tw = (r.width() - zw - 3.0 * gap) / 3.0;
        let org = self.org.unwrap_or_default();
        for (i, a) in Axis::ALL.into_iter().enumerate() {
            let tr = Rect::from_min_size(pos2(zr.right() + gap + i as f32 * (tw + gap), r.top()), vec2(tw, r.height()));
            let col = match a {
                Axis::X => AX_X,
                Axis::Y => AX_Y,
                Axis::Z => AX_Z,
            };
            p.rect_filled(tr, CornerRadius::same(14), PANEL);
            p.rect_stroke(tr, CornerRadius::same(14), Stroke::new(1.0, LINE), StrokeKind::Inside);
            let hh = (r.height() * 0.24).clamp(28.0, 36.0);
            let head = Rect::from_min_size(tr.min, vec2(tw, hh));
            p.rect_filled(head, CornerRadius { nw: 14, ne: 14, sw: 0, se: 0 }, col);
            p.text(pos2(head.left() + 14.0, head.center().y), Align2::LEFT_CENTER, a.name(), bold(hh * 0.68), ON_LIGHT);
            let refd = self.m.referenced[a.index()];
            chip(
                &p,
                pos2(head.right() - 10.0, head.center().y),
                if refd { "référencé" } else { "non référencé" },
                if refd { OK } else { ON_LIGHT },
                if refd { ON_LIGHT } else { alpha(ON_LIGHT, 0.25) },
            );
            let body = Rect::from_min_max(pos2(tr.left() + 14.0, head.bottom() + 6.0), pos2(tr.right() - 12.0, tr.bottom() - 8.0));
            let bs = (body.height() * 0.62).clamp(40.0, 58.0);
            let br = Rect::from_center_size(pos2(body.right() - bs / 2.0, body.center().y), vec2(bs, bs));
            let label = format!("{}0", a.name());
            if (OutlineButton { enabled: has_pos, radius: 12, font: bold((bs * 0.36).clamp(15.0, 20.0)), ..OutlineButton::new(&label) })
                .show(ui, br, grad)
                .on_hover_text(format!("La position actuelle devient le zéro pièce de {} (@0n{})", a.name(), a.bit()))
                .clicked()
            {
                acts.push(Act::Zero(a));
            }
            let vx = br.left() - 12.0;
            p.text(pos2(body.left(), body.top() + 6.0), Align2::LEFT_CENTER, "PIÈCE", bold(10.5), MUTED);
            let vfs = (body.height() * 0.36).clamp(20.0, 36.0);
            let (val, mach) = match self.m.pos {
                Some(pos) => {
                    let mm = self.profile.to_mm(a, pos[a.index()]);
                    let piece = mm - self.profile.to_mm(a, org[a.index()]);
                    (fmt_mm(piece), format!("{} mm · {} imp.", fmt_mm(mm), pos[a.index()]))
                }
                None => ("---".to_owned(), "position inconnue".to_owned()),
            };
            let unit = p.text(pos2(vx, body.top() + body.height() * 0.38), Align2::RIGHT_CENTER, "mm", regular(13.0), MUTED);
            p.text(pos2(unit.left() - 5.0, body.top() + body.height() * 0.38), Align2::RIGHT_CENTER, val, mono(vfs), TEXT);
            let lbl = p.text(pos2(body.left(), body.bottom() - body.height() * 0.24), Align2::LEFT_CENTER, "MACHINE", bold(10.5), MUTED);
            let room = vx - lbl.right() - 10.0;
            // place réduite : on garde les mm, puis le strict minimum
            let short_mach = mach.split(" · ").next().unwrap_or("").replace("position ", "");
            let mach = [mach.clone(), short_mach].into_iter().find(|m| p.layout_no_wrap(m.clone(), mono(12.5), MUTED).size().x <= room).unwrap_or_default();
            p.text(pos2(vx, lbl.center().y), Align2::RIGHT_CENTER, mach, mono(12.5), MUTED);
        }
    }

    fn jog_card(&mut self, ui: &mut Ui, r: Rect, acts: &mut Vec<Act>) {
        let Some(grad) = self.tex.as_ref().map(|t| t.grad.id()) else { return };
        let p = ui.painter().clone();
        card(&p, r);
        let pad_x = 20.0;
        let inner = Rect::from_min_max(pos2(r.left() + pad_x, r.top() + 14.0), pos2(r.right() - pad_x, r.bottom() - 12.0));
        card_title(&p, pos2(inner.left(), inner.top() + 8.0), "Déplacement manuel");
        let hint = if !self.connected() {
            "Connecter, initialiser puis faire le zéro machine."
        } else if !self.m.initialised {
            "Initialiser le contrôleur."
        } else if self.unlock {
            "Déblocage actif : refaire le zéro machine ensuite."
        } else if !self.m.referenced() {
            "Faire le zéro machine avant de déplacer."
        } else if !self.profile.soft_limits {
            "Butées logicielles désactivées : surveiller les fins de course."
        } else {
            "Clic : un pas. Bouton maintenu : pas répétés."
        };
        p.text(
            pos2(inner.right(), inner.top() + 8.0),
            Align2::RIGHT_CENTER,
            hint,
            regular(13.0),
            if self.m.initialised && !self.unlock && (!self.m.referenced() || !self.profile.soft_limits) { WARN } else { MUTED },
        );
        // pas
        let y_pas = inner.top() + 34.0;
        let pas_g = p.text(pos2(inner.left(), y_pas), Align2::LEFT_CENTER, "PAS", bold(12.5), MUTED);
        p.text(pos2(pas_g.right() + 10.0, y_pas), Align2::LEFT_CENTER, "clic droit sur un pas pour le modifier", regular(12.5), MUTED);
        // à droite de la même ligne : butées logicielles et impulsions par mm
        let row = Rect::from_min_max(pos2(pas_g.right() + 260.0, y_pas - 13.0), pos2(inner.right(), y_pas + 13.0));
        let mut c = ui.new_child(UiBuilder::new().max_rect(row).layout(Layout::right_to_left(Align::Center)));
        c.spacing_mut().interact_size.y = 24.0;
        c.spacing_mut().button_padding = vec2(10.0, 2.0);
        c.spacing_mut().item_spacing.x = 8.0;
        let mut on = self.profile.soft_limits;
        let t = toggle(&mut c, &mut on, true);
        t.widget_info(|| egui::WidgetInfo::selected(egui::WidgetType::Checkbox, true, on, "Butées logicielles"));
        if t.on_hover_text("Refuse les pas qui sortiraient de la course réglée (Options, machine, Axes). Désactivées : seuls les contacts de la machine arrêtent l'axe.").changed() {
            acts.push(Act::SoftLimits(on));
        }
        c.label(RichText::new("Butées logicielles").size(13.0).color(if on { TEXT } else { WARN }));
        c.add_space(8.0);
        if c.button(RichText::new("Impulsions par mm").size(13.0)).on_hover_text("Régler les impulsions par mm d'après une mesure au réglet").clicked() {
            acts.push(Act::OpenCalib);
        }
        let sh = (r.height() * 0.11).clamp(38.0, 56.0);
        let steps_r = Rect::from_min_size(pos2(inner.left(), y_pas + 18.0), vec2(inner.width(), sh));
        let steps = self.steps();
        let sw = (steps_r.width() - 3.0 * 12.0) / 4.0;
        let sfs = (sh * 0.42).clamp(15.0, 22.0);
        for (i, v) in steps.iter().enumerate() {
            let br = Rect::from_min_size(pos2(steps_r.left() + i as f32 * (sw + 12.0), steps_r.top()), vec2(sw, sh));
            let text = format!("{} mm", fmt_step(*v));
            let enabled = !self.unlock || *v <= UNLOCK_MAX_STEP;
            let resp = OutlineButton { selected: self.step == i, enabled, radius: 12, font: mono(sfs), ..OutlineButton::new(&text) }.show(ui, br, grad);
            if resp.clicked() {
                acts.push(Act::Step(i));
            }
            if resp.secondary_clicked() {
                acts.push(Act::EditStep(i, br.left_bottom() + vec2(0.0, 6.0)));
            }
        }
        // vitesse (bas de la carte)
        let speed_r = Rect::from_min_max(pos2(inner.left(), inner.bottom() - 40.0), inner.max);
        // zone du pavé
        let ctrl = Rect::from_min_max(pos2(inner.left(), steps_r.bottom() + 14.0), pos2(inner.right(), speed_r.top() - 10.0));
        self.control(ui, ctrl);
        // vitesse
        let lg = p.text(pos2(speed_r.left(), speed_r.center().y), Align2::LEFT_CENTER, "VITESSE", bold(12.5), MUTED);
        let val_w = 170.0;
        let vr = Rect::from_min_max(pos2(speed_r.right() - val_w, speed_r.top()), speed_r.max);
        let max_speed = self.profile.max_jog_speed.max(0.5);
        let speed = self.profile.jog_speed.min(max_speed);
        let ppm = self.profile.axes.each_ref().map(|a| a.pulses_per_mm);
        let detail = if ppm.iter().all(|v| *v == ppm[0]) {
            format!("{} imp/s à {} imp/mm", (speed * ppm[0]).round(), fmt_step(ppm[0]))
        } else {
            format!("{} imp/mm", ppm.map(fmt_step).join(" / "))
        };
        let vg = p.text(pos2(vr.right(), vr.top() + 12.0), Align2::RIGHT_CENTER, "mm/s", regular(13.0), MUTED);
        p.text(pos2(vg.left() - 4.0, vr.top() + 12.0), Align2::RIGHT_CENTER, fmt_dec(speed, 1), mono(22.0), TEXT);
        p.text(
            pos2(vr.right(), vr.bottom() - 4.0),
            Align2::RIGHT_BOTTOM,
            detail,
            mono(11.5),
            MUTED,
        );
        let slider_r = Rect::from_min_max(pos2(lg.right() + 18.0, speed_r.top()), pos2(vr.left() - 18.0, speed_r.bottom()));
        let mut child = ui.new_child(UiBuilder::new().max_rect(slider_r).layout(Layout::left_to_right(Align::Center)));
        child.spacing_mut().slider_width = slider_r.width();
        let resp = child.add(egui::Slider::new(&mut self.profile.jog_speed, 0.5..=max_speed).step_by(0.5).show_value(false).trailing_fill(true));
        if resp.drag_stopped() || (resp.changed() && !resp.dragged()) {
            let _ = self.profile.save();
        }
        let _ = acts;
    }

    /// Pavé X/Y, colonne Z et broche, à la taille de la place disponible.
    fn control(&mut self, ui: &mut Ui, r: Rect) {
        let Some(grad) = self.tex.as_ref().map(|t| t.grad.id()) else { return };
        let gap = 12.0;
        let sp_w = (r.width() * 0.22).clamp(190.0, 250.0);
        let col_gap = (r.width() * 0.04).clamp(18.0, 52.0);
        let k = ((r.height() - 2.0 * gap - 8.0) / 3.0).min((r.width() - sp_w - 2.0 * col_gap - 2.0 * gap) / 4.15).clamp(52.0, 132.0);
        let pad_w = 3.0 * k + 2.0 * gap;
        let z_w = k * 1.15;
        let total = pad_w + col_gap + z_w + col_gap + sp_w;
        let x0 = r.center().x - total / 2.0;
        let pad_h = 3.0 * k + 2.0 * gap;
        let y0 = r.center().y - pad_h / 2.0;
        let enabled = self.can_jog();
        let cell = |cx: usize, cy: usize| Rect::from_min_size(pos2(x0 + cx as f32 * (k + gap), y0 + cy as f32 * (k + gap)), vec2(k, k));
        let mut down: Option<(Axis, f64)> = None;
        let keys: [PadKey; 4] = [
            (1, 0, "Y+", (0.0, -1.0), false, Axis::Y, 1.0),
            (0, 1, "X-", (-1.0, 0.0), false, Axis::X, -1.0),
            (2, 1, "X+", (1.0, 0.0), false, Axis::X, 1.0),
            (1, 2, "Y-", (0.0, 1.0), true, Axis::Y, -1.0),
        ];
        for (cx, cy, label, arrow, below, axis, dir) in keys {
            let resp = JogKey { label, arrow: Some(arrow), arrow_below: below, sub: None, enabled }.show(ui, cell(cx, cy), grad);
            if enabled && (resp.is_pointer_button_down_on() || resp.clicked()) {
                down = Some((axis, dir));
            }
        }
        // centre : retour à l'origine pièce
        let hc = cell(1, 1);
        let home_on = enabled && self.m.referenced() && !self.unlock;
        let hr = ui.interact(hc, Id::new("origine-piece"), if home_on { Sense::click() } else { Sense::hover() });
        {
            let p = ui.painter();
            let rad = k * 0.48;
            p.circle_filled(hc.center(), rad, if home_on && hr.hovered() { PANEL2 } else { Color32::from_rgb(0x1f, 0x23, 0x48) });
            p.circle_stroke(hc.center(), rad, Stroke::new(2.0, if home_on { CYAN } else { alpha(CYAN, 0.3) }));
            let ic = (k * 0.24).clamp(16.0, 30.0);
            Icon::Target.paint(p, Rect::from_center_size(hc.center() - vec2(0.0, k * 0.12), vec2(ic, ic)), if home_on { CYAN } else { alpha(CYAN, 0.35) });
            let f = bold((k * 0.11).clamp(9.5, 13.0));
            let c = if home_on { TEXT } else { alpha(TEXT, 0.35) };
            p.text(hc.center() + vec2(0.0, k * 0.12), Align2::CENTER_CENTER, "ORIGINE", f.clone(), c);
            p.text(hc.center() + vec2(0.0, k * 0.24), Align2::CENTER_CENTER, "PIÈCE", f, c);
        }
        if hr.on_hover_text("Retour à l'origine pièce : Z d'abord, puis X et Y").clicked() {
            self.go_home();
        }
        // colonne Z
        let zx = x0 + pad_w + col_gap;
        let zh = (pad_h - gap) / 2.0;
        let zup = Rect::from_min_size(pos2(zx, y0), vec2(z_w, zh));
        let zdn = Rect::from_min_size(pos2(zx, y0 + zh + gap), vec2(z_w, zh));
        let ru = JogKey { label: "Z+", arrow: Some((0.0, -1.0)), arrow_below: false, sub: Some("MONTER"), enabled }.show(ui, zup, grad);
        if enabled && (ru.is_pointer_button_down_on() || ru.clicked()) {
            down = Some((Axis::Z, 1.0));
        }
        let rd = JogKey { label: "Z-", arrow: Some((0.0, 1.0)), arrow_below: true, sub: Some("DESCENDRE"), enabled }.show(ui, zdn, grad);
        if enabled && (rd.is_pointer_button_down_on() || rd.clicked()) {
            down = Some((Axis::Z, -1.0));
        }
        self.handle_held(down);
        // broche
        let sr = Rect::from_min_size(pos2(zx + z_w + col_gap, y0), vec2(sp_w, pad_h.max(230.0)));
        let sr = sr.translate(vec2(0.0, (pad_h - sr.height()) / 2.0));
        self.spindle_panel(ui, sr);
    }

    fn spindle_panel(&mut self, ui: &mut Ui, r: Rect) {
        let p = ui.painter().clone();
        p.rect_filled(r, CornerRadius::same(14), PANEL2);
        p.rect_stroke(r, CornerRadius::same(14), Stroke::new(1.0, LINE), StrokeKind::Inside);
        let i = r.shrink(16.0);
        card_title(&p, pos2(i.left(), i.top() + 6.0), "Broche");
        let on = self.m.spindle;
        let cc = pos2(i.left() + 28.0, i.top() + 52.0);
        p.circle_stroke(cc, 26.0, Stroke::new(3.0, if on { CYAN } else { Color32::from_rgb(0x34, 0x3a, 0x66) }));
        if on {
            p.circle_filled(cc, 30.0, alpha(CYAN, 0.10));
        }
        Icon::Spindle.paint(&p, Rect::from_center_size(cc, vec2(32.0, 32.0)), if on { CYAN } else { MUTED });
        p.text(pos2(cc.x + 40.0, cc.y - 9.0), Align2::LEFT_CENTER, if on { "EN MARCHE" } else { "ARRÊTÉE" }, bold(19.0), TEXT);
        let s = self.profile.spindle;
        p.text(pos2(cc.x + 40.0, cc.y + 13.0), Align2::LEFT_CENTER, format!("@0B{},{} / @0B{},{}", s.port, s.on, s.port, s.off), mono(11.5), MUTED);
        // boutons marche / arrêt
        let bt = cc.y + 40.0;
        let bh = (i.bottom() - 46.0 - bt).clamp(44.0, 110.0);
        let bw = (i.width() - 10.0) / 2.0;
        let can_on = self.idle() && self.m.initialised && self.spindle_allowed && !on;
        let can_off = self.connected() && !self.closing;
        for (k, (rect, enabled, color, icon)) in [
            (Rect::from_min_size(pos2(i.left(), bt), vec2(bw, bh)), can_on, Color32::from_rgb(0x2f, 0xbf, 0x72), Icon::Play),
            (Rect::from_min_size(pos2(i.left() + bw + 10.0, bt), vec2(bw, bh)), can_off, Color32::from_rgb(0xd9, 0x3f, 0x44), Icon::Stop),
        ]
        .into_iter()
        .enumerate()
        {
            let resp = ui.interact(rect, Id::new(("broche", k)), if enabled { Sense::click() } else { Sense::hover() });
            let fill =
                if enabled { if resp.hovered() { widgets::mix(color, Color32::WHITE, 0.12) } else { color } } else { Color32::from_rgb(0x3a, 0x3d, 0x55) };
            p.rect_filled(rect.translate(vec2(0.0, 4.0)), CornerRadius::same(14), alpha(Color32::BLACK, 0.35));
            p.rect_filled(rect, CornerRadius::same(14), fill);
            icon.paint(&p, Rect::from_center_size(rect.center(), vec2(30.0, 30.0)), if enabled { Color32::WHITE } else { Color32::from_rgb(0x70, 0x73, 0x90) });
            if resp.on_hover_text(if k == 0 { "Broche marche" } else { "Broche arrêt" }).clicked() {
                self.run(Act::Spindle(k == 0), ui.ctx());
            }
        }
        // autorisation
        let ar = Rect::from_min_max(pos2(i.left(), i.bottom() - 34.0), i.max);
        let mut c = ui.new_child(UiBuilder::new().max_rect(ar).layout(Layout::left_to_right(Align::Center)));
        toggle(&mut c, &mut self.spindle_allowed, true);
        c.vertical(|ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            ui.label(RichText::new("Autoriser").size(13.5).color(TEXT));
            ui.label(RichText::new("capot fermé, outil dégagé").size(11.5).color(MUTED));
        });
    }

    fn tools(&mut self, ui: &mut Ui, r: Rect, compact: bool, acts: &mut Vec<Act>) {
        let Some(grad) = self.tex.as_ref().map(|t| t.grad.id()) else { return };
        let gap = 12.0;
        let sep = 17.0;
        let w = (r.width() - sep - 4.0 * gap) / 5.0;
        let c = self.connected() && self.idle();
        let items: [(Icon, &str, &str, bool, Act); 4] = [
            (Icon::Power, "Initialiser", "@07 @0V @0d", c, Act::Init),
            (Icon::Home, "Zéro machine", "@0R4 @0R2 @0R1", c && self.m.initialised && !self.unlock, Act::Reference),
            (Icon::Refresh, "Lire position", "@0P", c && self.m.initialised, Act::ReadPos),
            (Icon::Unlock, "Déblocage", "@0T1, pas 1 mm, 10 mm maxi", c && self.m.initialised, Act::ToggleUnlock),
        ];
        let tips = [
            "Déclare les axes au contrôleur, lit sa version, envoie les vitesses de référence. Aucun mouvement.",
            "Course de référence sur les contacts : Z, puis Y, puis X. La machine bouge.",
            "Relit la position du contrôleur.",
            "Pour sortir d'un contact de fin de course : pas de 1 mm maxi, 10 mm de course maxi par axe, sans butées. Un sens qui répond 2 est refusé ensuite. Refaire le zéro machine après.",
        ];
        let p = ui.painter().clone();
        let mut x = r.left();
        for (n, (icon, label, tag, enabled, act)) in items.into_iter().enumerate() {
            let br = Rect::from_min_size(pos2(x, r.top()), vec2(w, r.height()));
            let done = (n == 0 && self.m.initialised) || (n == 1 && self.m.referenced());
            let warn = n == 3 && self.unlock;
            let resp = OutlineButton {
                icon: Some(icon),
                sub: if compact { None } else { Some(tag) },
                enabled,
                radius: 14,
                font: bold(14.5),
                ..OutlineButton::new(label)
            }
            .show(ui, br, grad);
            if warn {
                p.rect_stroke(br, CornerRadius::same(14), Stroke::new(2.0, WARN), StrokeKind::Inside);
            }
            if done {
                p.circle_filled(pos2(br.right() - 12.0, br.top() + 12.0), 4.5, OK);
            }
            if resp.on_hover_text(tips[n]).clicked() {
                acts.push(act);
            }
            x += w + gap;
        }
        p.line_segment([pos2(x + sep / 2.0 - gap / 2.0, r.top() + 6.0), pos2(x + sep / 2.0 - gap / 2.0, r.bottom() - 6.0)], Stroke::new(1.0, LINE));
        let br = Rect::from_min_max(pos2(r.right() - w, r.top()), r.max);
        if (OutlineButton {
            icon: Some(Icon::Plug),
            sub: if compact { None } else { Some("sorties, entrées") },
            radius: 14,
            font: bold(14.5),
            ..OutlineButton::new("Test E/S")
        })
        .show(ui, br, grad)
        .clicked()
        {
            acts.push(Act::OpenIo);
        }
    }

    fn machine_view(&mut self, ui: &mut Ui, r: Rect) {
        let p = ui.painter().clone();
        card(&p, r);
        Icon::Machine.paint(&p, Rect::from_min_size(pos2(r.left() + 18.0, r.top() + 14.0), vec2(18.0, 18.0)), VIOLET);
        card_title(&p, pos2(r.left() + 44.0, r.top() + 23.0), "Machine");
        let area = Rect::from_min_max(pos2(r.left() + 12.0, r.top() + 42.0), pos2(r.right() - 12.0, r.bottom() - 12.0));
        let motion = self.motion.and_then(|(axis, dir, t)| {
            let busy = matches!(self.in_flight, Some((_, Purpose::Jog { .. }, _)));
            let s = if busy { 1.0 } else { 1.0 - t.elapsed().as_secs_f32() / MOTION_FADE };
            (s > 0.0).then_some(view::Motion { axis, dir, strength: s.min(1.0) })
        });
        view::paint(&p, area, self.tex.as_ref().and_then(|t| t.cpm.as_ref()), motion, self.m.spindle);
    }

    fn estop(&mut self, ui: &mut Ui, r: Rect, acts: &mut Vec<Act>) {
        let resp = ui.interact(r, Id::new("arret-urgence"), Sense::click());
        let p = ui.painter().clone();
        let cr = CornerRadius::same(22);
        p.add(egui::epaint::RectShape::filled(r.translate(vec2(0.0, 8.0)), cr, alpha(BAD, 0.25)).with_blur_width(30.0));
        p.rect_filled(r, cr, Color32::from_rgb(0xf2, 0xc2, 0x30));
        let clip = p.with_clip_rect(r.shrink(3.0));
        let step = 44.0;
        let mut x = r.left() - r.height();
        while x < r.right() + step {
            clip.line_segment([pos2(x, r.bottom()), pos2(x + r.height(), r.top())], Stroke::new(step / 2.0, Color32::from_rgb(0x1a, 0x1a, 0x1a)));
            x += step;
        }
        let inner = r.shrink(14.0);
        let pressed = resp.is_pointer_button_down_on();
        let face = if pressed { inner.shrink(3.0) } else { inner };
        let red = if resp.hovered() { Color32::from_rgb(0xf0, 0x55, 0x5a) } else { BAD };
        p.rect_filled(face, CornerRadius::same(14), red);
        p.add(
            egui::epaint::RectShape::filled(
                Rect::from_center_size(face.center() - vec2(0.0, face.height() * 0.18), face.size() * vec2(0.8, 0.5)),
                CornerRadius::same(60),
                alpha(Color32::WHITE, 0.10),
            )
            .with_blur_width(40.0),
        );
        p.rect_stroke(face, CornerRadius::same(14), Stroke::new(3.0, Color32::from_rgb(0x7e, 0x14, 0x18)), StrokeKind::Inside);
        let h = face.height();
        let fs = (h * 0.14).clamp(26.0, 48.0);
        let ic = (h * 0.16).clamp(30.0, 56.0);
        let oc = pos2(face.center().x, face.top() + h * 0.24);
        let oct: Vec<Pos2> = (0..8)
            .map(|n| {
                let a = (22.5 + 45.0 * n as f32).to_radians();
                oc + vec2(a.cos(), a.sin()) * ic / 2.0
            })
            .collect();
        p.add(egui::Shape::convex_polygon(oct, Color32::WHITE, Stroke::NONE));
        p.rect_filled(Rect::from_center_size(oc - vec2(0.0, ic * 0.08), vec2(ic * 0.11, ic * 0.42)), CornerRadius::same(2), red);
        p.circle_filled(oc + vec2(0.0, ic * 0.24), ic * 0.065, red);
        let ty = face.top() + h * 0.48;
        p.text(pos2(face.center().x, ty + 3.0), Align2::CENTER_CENTER, "ARRÊT", bold(fs), alpha(Color32::from_rgb(0x5a, 0, 0), 0.5));
        p.text(pos2(face.center().x, ty), Align2::CENTER_CENTER, "ARRÊT", bold(fs), Color32::WHITE);
        p.text(pos2(face.center().x, ty + fs * 1.05 + 3.0), Align2::CENTER_CENTER, "D'URGENCE", bold(fs), alpha(Color32::from_rgb(0x5a, 0, 0), 0.5));
        p.text(pos2(face.center().x, ty + fs * 1.05), Align2::CENTER_CENTER, "D'URGENCE", bold(fs), Color32::WHITE);
        let note = "Logiciel (Échap) : 253, repli 255, broche coupée. Le champignon de la machine reste prioritaire.";
        let mut job = egui::text::LayoutJob::simple(note.to_owned(), bold(12.5), Color32::WHITE, (face.width() - 40.0).min(280.0));
        job.halign = Align::Center;
        let g = p.layout_job(job);
        p.galley(pos2(face.center().x, ty + fs * 1.75), g, Color32::WHITE);
        if resp.clicked() {
            acts.push(Act::Stop);
        }
    }

    fn step_popup(&mut self, ctx: &egui::Context) {
        let Some(ed) = &mut self.step_edit else { return };
        let mut close = false;
        let mut apply = None;
        egui::Area::new(Id::new("saisie-pas")).fixed_pos(ed.at).order(egui::Order::Foreground).show(ctx, |ui| {
            Frame::new()
                .fill(Color32::from_rgb(0x19, 0x1d, 0x3a))
                .stroke(Stroke::new(1.0, VIOLET))
                .corner_radius(CornerRadius::same(12))
                .inner_margin(Margin::same(12))
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.label(RichText::new("Nouveau pas").color(TEXT));
                        let te = ui.add(egui::TextEdit::singleline(&mut ed.text).font(mono(16.0)).desired_width(90.0));
                        if ed.focus {
                            te.request_focus();
                            ed.focus = false;
                        }
                        ui.label(RichText::new("mm").color(MUTED));
                        let enter = te.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
                        if ui.button("Valider").clicked() || enter {
                            apply = Some(ed.text.replace(',', ".").trim().parse::<f64>());
                        }
                        if ui.button("Annuler").clicked() || ui.input(|i| i.key_pressed(Key::Escape)) {
                            close = true;
                        }
                    });
                    if let Some(e) = &ed.error {
                        ui.label(RichText::new(e).color(WARN));
                    }
                });
        });
        if let Some(v) = apply {
            let index = ed.index;
            let current = self.profile.steps.get(self.step).copied();
            let res = v.map_err(|_| "nombre attendu".to_owned()).and_then(|v| self.profile.set_step(index, v).map(|()| (v * 1000.0).round() / 1000.0));
            match res {
                Ok(new) => {
                    // le pas choisi reste choisi ; s'il vient d'être modifié, c'est sa nouvelle valeur
                    let keep = if index == self.step { Some(new) } else { current };
                    if let Some(k) = keep {
                        self.step = self.profile.steps.iter().position(|s| (s - k).abs() < 1e-9).unwrap_or(0);
                    }
                    let _ = self.profile.save();
                    close = true;
                }
                Err(e) => {
                    if let Some(ed) = &mut self.step_edit {
                        ed.error = Some(e);
                    }
                }
            }
        }
        if close {
            self.step_edit = None;
        }
    }

    /// Fenêtre « Impulsions par mm » : saisie directe, ou calcul d'après une mesure au réglet.
    fn calib_window(&mut self, ctx: &egui::Context) {
        let Some(grad) = self.tex.as_ref().map(|t| t.grad.id()) else { return };
        let free = !self.connected() || self.idle();
        let current = self.profile.axes.each_ref().map(|a| a.pulses_per_mm);
        let Some(cal) = &mut self.calib else { return };
        let mut close = false;
        let mut apply = false;
        let modal = egui::Modal::new(Id::new("calibrage"))
            .frame(
                Frame::new()
                    .fill(PANEL)
                    .stroke(Stroke::new(1.0, Color32::from_rgb(0x34, 0x3a, 0x66)))
                    .corner_radius(CornerRadius::same(12))
                    .inner_margin(Margin::same(20)),
            )
            .show(ctx, |ui| {
                ui.set_width(560.0);
                ui.horizontal(|ui| {
                    ui.label(RichText::new("Impulsions par mm").font(bold(20.0)).color(TEXT));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let (r, _) = ui.allocate_exact_size(vec2(34.0, 30.0), Sense::hover());
                        if (OutlineButton { icon: Some(Icon::Close), name: "Fermer", ..OutlineButton::new("") }).show(ui, r, grad).clicked() {
                            close = true;
                        }
                    });
                });
                ui.label(RichText::new("100 sur la CPM 2018-TS (vis de 4 mm), 40 avec une vis de 10 mm.").size(12.5).color(MUTED));
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    for (a, c) in Axis::ALL.into_iter().zip([AX_X, AX_Y, AX_Z]) {
                        ui.label(RichText::new(a.name()).font(bold(17.0)).color(c));
                        ui.add(egui::DragValue::new(&mut cal.ppm[a.index()]).speed(0.1).range(1.0..=2000.0).max_decimals(3));
                        ui.add_space(14.0);
                    }
                });
                ui.add_space(8.0);
                ui.separator();
                ui.label(RichText::new("D'après une mesure").font(bold(15.0)).color(TEXT));
                ui.label(
                    RichText::new("Repérer la position, déplacer l'axe du plus long trajet possible (50 mm ou plus, toujours dans le même sens), mesurer au réglet.")
                        .size(12.5)
                        .color(MUTED),
                );
                ui.horizontal(|ui| {
                    ui.label("Axe mesuré");
                    for a in Axis::ALL {
                        ui.selectable_value(&mut cal.axis, Some(a), a.name());
                    }
                    ui.selectable_value(&mut cal.axis, None, "les trois");
                });
                ui.horizontal(|ui| {
                    ui.label("Demandé");
                    ui.add(egui::DragValue::new(&mut cal.asked).speed(0.5).range(0.0..=1000.0).max_decimals(2).suffix(" mm"));
                    ui.add_space(14.0);
                    ui.label("Mesuré");
                    ui.add(egui::DragValue::new(&mut cal.measured).speed(0.1).range(0.0..=1000.0).max_decimals(2).suffix(" mm"));
                });
                // le trajet mesuré a été fait avec les réglages en service, pas avec la saisie ci-dessus
                let from = current[cal.axis.map_or(0, Axis::index)];
                let mut chosen = None;
                if cal.axis.is_none() && current.iter().any(|v| *v != current[0]) {
                    ui.label(RichText::new("Les axes ont des réglages différents : mesurer et régler un axe à la fois.").color(WARN));
                } else {
                    match calibrated(from, cal.asked, cal.measured) {
                        Ok(v) => {
                            ui.horizontal(|ui| {
                                ui.label(RichText::new(format!("Résultat : {} imp./mm", fmt_step(v))).font(bold(14.5)).color(TEXT));
                                let screw = nearest_screw(v);
                                if let Some((std, pitch)) = screw
                                    && ui.button(format!("Prendre {} (vis de {} mm)", fmt_step(std), fmt_step(pitch))).clicked()
                                {
                                    chosen = Some(std);
                                }
                                if screw.is_none_or(|s| s.0 != v) && ui.button(format!("Prendre {}", fmt_step(v))).clicked() {
                                    chosen = Some(v);
                                }
                            });
                        }
                        Err(e) => {
                            ui.label(RichText::new(e).color(WARN));
                        }
                    }
                }
                if let Some(v) = chosen {
                    match cal.axis {
                        Some(a) => cal.ppm[a.index()] = v,
                        None => cal.ppm = [v; 3],
                    }
                }
                ui.add_space(10.0);
                ui.separator();
                ui.horizontal(|ui| {
                    if ui.add_enabled(free && cal.ppm != current, egui::Button::new("Appliquer")).clicked() {
                        apply = true;
                    }
                    if ui.button("Annuler").clicked() {
                        close = true;
                    }
                    if !free {
                        ui.label(RichText::new("Attendre la fin du mouvement.").color(WARN));
                    }
                });
            });
        if apply {
            let mut p = self.profile.clone();
            for (a, v) in p.axes.iter_mut().zip(cal.ppm) {
                a.pulses_per_mm = v;
            }
            let text = format!("Impulsions par mm : X {}, Y {}, Z {}.", fmt_step(cal.ppm[0]), fmt_step(cal.ppm[1]), fmt_step(cal.ppm[2]));
            self.apply_profile(p);
            self.info(text);
        }
        if apply || close || modal.should_close() {
            self.calib = None;
        }
    }

    fn io_window(&mut self, ctx: &egui::Context) {
        let Some(grad) = self.tex.as_ref().map(|t| t.grad.id()) else { return };
        let idle = self.idle() && self.m.initialised;
        let mut close = false;
        let modal = egui::Modal::new(Id::new("test-es"))
            .frame(
                Frame::new()
                    .fill(PANEL)
                    .stroke(Stroke::new(1.0, Color32::from_rgb(0x34, 0x3a, 0x66)))
                    .corner_radius(CornerRadius::same(12))
                    .inner_margin(Margin::same(20)),
            )
            .show(ctx, |ui| {
                ui.set_width(640.0);
                ui.horizontal(|ui| {
                    ui.label(RichText::new("Test des entrées et sorties").font(bold(20.0)).color(TEXT));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let (r, _) = ui.allocate_exact_size(vec2(34.0, 30.0), Sense::hover());
                        if (OutlineButton { icon: Some(Icon::Close), name: "Fermer", ..OutlineButton::new("") }).show(ui, r, grad).clicked() {
                            close = true;
                        }
                    });
                });
                if !idle {
                    ui.label(RichText::new("Connecter et initialiser le contrôleur pour faire les essais.").color(WARN));
                }
                ui.add_space(8.0);
                ui.label(RichText::new("Sortie broche").font(bold(15.0)).color(TEXT));
                ui.label(RichText::new("CPM 2018-TS : candidat A (port 2). Autre machine : essayer les candidats un par un.").size(12.5).color(MUTED));
                let names: Vec<String> = SPINDLE_CANDIDATES
                    .iter()
                    .map(|(n, s, why)| format!("{n} : @0B{},{} / @0B{},{} ({why})", s.port, s.on, s.port, s.off))
                    .chain(std::iter::once("Libre".to_owned()))
                    .collect();
                egui::ComboBox::from_id_salt("es-candidat").width(600.0).selected_text(names.get(self.io_candidate).cloned().unwrap_or_default()).show_ui(
                    ui,
                    |ui| {
                        for (i, n) in names.iter().enumerate() {
                            ui.selectable_value(&mut self.io_candidate, i, n);
                        }
                    },
                );
                if self.io_candidate >= SPINDLE_CANDIDATES.len() {
                    ui.horizontal(|ui| {
                        ui.add(egui::DragValue::new(&mut self.io_custom.port).prefix("port "));
                        ui.add(egui::DragValue::new(&mut self.io_custom.on).prefix("marche "));
                        ui.add(egui::DragValue::new(&mut self.io_custom.off).prefix("arrêt "));
                    });
                }
                let cand = SPINDLE_CANDIDATES.get(self.io_candidate).map_or(self.io_custom, |c| c.1);
                ui.checkbox(&mut self.io_confirm, "Capot fermé, outil dégagé, main sur l'arrêt d'urgence");
                ui.horizontal(|ui| {
                    if ui.add_enabled(idle && self.io_confirm, egui::Button::new("Essai marche")).clicked() {
                        self.enqueue(cand.command(true), Purpose::OutputTest);
                    }
                    if ui.add_enabled(self.idle(), egui::Button::new("Arrêt")).clicked() {
                        self.enqueue(cand.command(false), Purpose::OutputTest);
                    }
                    if ui.add_enabled(self.idle(), egui::Button::new("Tout couper")).on_hover_text("Envoie la valeur « arrêt » de chaque candidat").clicked()
                    {
                        for (_, s, _) in SPINDLE_CANDIDATES {
                            self.enqueue(s.command(false), Purpose::OutputTest);
                        }
                    }
                    if ui.button("Utiliser pour la broche").on_hover_text("Enregistre ce candidat dans les réglages de la machine").clicked() {
                        self.profile.spindle = cand;
                        match self.profile.save() {
                            Ok(_) => self.status = format!("Broche : @0B{},{} / @0B{},{}", cand.port, cand.on, cand.port, cand.off),
                            Err(e) => self.error = Some(e),
                        }
                    }
                });
                ui.add_space(12.0);
                ui.separator();
                ui.label(RichText::new("Entrées").font(bold(15.0)).color(TEXT));
                ui.label(
                    RichText::new("Lecture cyclique (2 fois par seconde) : actionner le capot, la clé, un contact, et voir quel bit change.")
                        .size(12.5)
                        .color(MUTED),
                );
                ui.horizontal(|ui| {
                    egui::ComboBox::from_id_salt("es-entree").selected_text(format!("port {}", self.input_port)).show_ui(ui, |ui| {
                        for p in INPUT_CANDIDATES {
                            ui.selectable_value(&mut self.input_port, p, format!("port {p}"));
                        }
                    });
                    ui.add(egui::DragValue::new(&mut self.input_port).prefix("autre : "));
                    if ui.add_enabled(idle, egui::Button::new("Lire")).clicked() {
                        self.enqueue(Command::ReadInput { port: self.input_port }, Purpose::InputPoll);
                    }
                    let can = idle || self.input_poll;
                    toggle(ui, &mut self.input_poll, can);
                    ui.label("cyclique");
                });
                if let Some(v) = &self.input_value {
                    let bits = v.parse::<u32>().map(|n| format!("   bits {n:016b}")).unwrap_or_default();
                    ui.label(RichText::new(format!("valeur : {v}{bits}")).font(mono(14.0)).color(TEXT));
                }
                for (t, v) in self.input_history.iter().take(8) {
                    ui.label(RichText::new(format!("{t}  {v}")).font(mono(12.5)).color(MUTED));
                }
            });
        if close || modal.should_close() {
            self.show_io = false;
            self.input_poll = false;
        }
    }
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        if self.tex.is_none() {
            self.tex = Some(Textures {
                grad: gradient_texture(&ctx),
                icon: load_image(&ctx, "icone", ICON_PNG),
                photo: load_image(&ctx, "auteur", a_propos::AUTEUR_JPG),
                cpm: load_image(&ctx, "cpm2018", CPM_JPG),
            });
        }
        if self.first_frame {
            self.first_frame = false;
            if self.profile.auto_connect && !self.port_choice.is_empty() && self.port_choice == self.profile.port {
                self.connect(&ctx);
            }
            // captures d'écran automatiques : fenêtre à ouvrir au démarrage
            match std::env::var("ISEL_JOG_ECRAN").as_deref() {
                Ok("options") => self.options = Some(Options::new(&self.profile, Page::Machine)),
                Ok("apropos") => self.options = Some(Options::new(&self.profile, Page::About)),
                Ok("test-es") => self.show_io = true,
                Ok("impulsions") => self.run(Act::OpenCalib, &ctx),
                Ok("pas") => self.run(Act::EditStep(1, pos2(300.0, 330.0)), &ctx),
                _ => {}
            }
        }
        self.drain_events();
        // Échap : arrêt d'urgence logiciel, sauf si une saisie ou une fenêtre l'utilise
        if self.step_edit.is_none() && self.calib.is_none() && self.options.is_none() && !self.show_io && ctx.input(|i| i.key_pressed(Key::Escape)) && self.connected() {
            self.stop();
        }
        if self.input_poll && self.idle() && self.m.initialised && self.last_poll.elapsed() >= Duration::from_millis(500) {
            self.last_poll = Instant::now();
            self.enqueue(Command::ReadInput { port: self.input_port }, Purpose::InputPoll);
        }
        self.pump_queue();

        let mut acts = Vec::new();
        egui::Panel::top("haut")
            .frame(Frame::new().fill(BAR).inner_margin(Margin::symmetric(20, 10)).stroke(Stroke::new(1.0, LINE)))
            .show(ui, |ui| self.top_bar(ui, &mut acts));
        egui::Panel::bottom("bas")
            .frame(Frame::new().fill(BAR).inner_margin(Margin::symmetric(20, 8)).stroke(Stroke::new(1.0, LINE)))
            .show(ui, |ui| self.status_bar(ui));
        egui::CentralPanel::default().frame(Frame::new().fill(BG).inner_margin(Margin::symmetric(20, 16))).show(ui, |ui| self.body(ui, &mut acts));
        for a in acts {
            self.run(a, &ctx);
        }
        self.step_popup(&ctx);
        if self.calib.is_some() {
            self.calib_window(&ctx);
        }
        if let Some(mut opt) = self.options.take() {
            let imgs = self.tex.as_ref().map(|t| AboutImages { icon: t.icon.as_ref(), photo: t.photo.as_ref() });
            let grad = self.tex.as_ref().map(|t| t.grad.id()).unwrap_or_default();
            let action = match imgs {
                Some(imgs) => opt.show(&ctx, grad, &imgs),
                None => options::Action::Close,
            };
            match action {
                options::Action::None => self.options = Some(opt),
                options::Action::Close => {}
                options::Action::Apply(p) => {
                    self.apply_profile(*p);
                }
            }
        }
        if self.show_io {
            self.io_window(&ctx);
        }
        self.pump_queue();
        let anim = self.motion.is_some_and(|(_, _, t)| t.elapsed().as_secs_f32() < MOTION_FADE + 0.1);
        if self.in_flight.is_some() || self.stopping() || self.held.is_some() || self.input_poll || !self.queue.is_empty() || anim {
            ctx.request_repaint_after(Duration::from_millis(40));
        }
    }

    fn on_exit(&mut self) {
        if let Some(mut l) = self.link.take() {
            l.close();
            while let Ok(e) = l.events.try_recv() {
                if let Event::Log(entry) = e {
                    self.record(entry);
                }
            }
        }
        self.record(Entry::message(Dir::Info, "fermeture de l'application"));
        self.journal.close_file();
    }
}

/// Compte rendu d'un arrêt.
fn stop_text(how: StopHow, moving: bool) -> &'static str {
    match (how, moving) {
        (StopHow::UserStop, _) => "Arrêt confirmé par le contrôleur (F).",
        (StopHow::Ack, true) => "Le mouvement était déjà terminé à l'arrêt (réponse 0).",
        (StopHow::Ack, false) => "Arrêt envoyé (réponse 0) : aucun mouvement en cours.",
        (StopHow::Break, true) => "Arrêt par 255 (Break), sans rampe : des pas ont pu être perdus, refaire le zéro machine.",
        (StopHow::Break, false) => "Arrêt envoyé : aucun mouvement en cours.",
    }
}

/// Octets spontanés faits seulement de `8` et de `9` : le dernier donne l'état de la commande numérique.
fn power_message(bytes: &[u8]) -> Option<u8> {
    if bytes.iter().all(|b| matches!(b, b'8' | b'9')) { bytes.last().copied() } else { None }
}

fn led(ui: &mut Ui, on: bool) {
    let (r, _) = ui.allocate_exact_size(vec2(10.0, 10.0), Sense::hover());
    let p = ui.painter();
    if on {
        p.circle_filled(r.center(), 8.0, alpha(OK, 0.25));
    }
    p.circle_filled(r.center(), 5.0, if on { OK } else { Color32::from_rgb(0x3a, 0x3f, 0x6a) });
}

/// Nombre en français : virgule décimale.
fn fmt_dec(v: f64, decimals: usize) -> String {
    format!("{v:.decimals$}").replace('.', ",")
}

fn fmt_mm(v: f64) -> String {
    let s = fmt_dec(v.abs(), 2);
    if v < -0.0049 { format!("-{s}") } else { format!("+{s}") }
}

fn fmt_step(v: f64) -> String {
    let s = format!("{:.3}", v);
    let s = s.trim_end_matches('0').trim_end_matches('.');
    s.replace('.', ",")
}

fn group(n: u64) -> String {
    let s = n.to_string();
    let mut out = String::new();
    for (i, c) in s.chars().enumerate() {
        if i > 0 && (s.len() - i).is_multiple_of(3) {
            out.push('\u{202f}');
        }
        out.push(c);
    }
    out
}

fn short(s: &str, n: usize) -> String {
    if s.chars().count() <= n { s.to_owned() } else { format!("{}…", s.chars().take(n - 1).collect::<String>()) }
}

pub(crate) fn open_folder(dir: &Path) {
    let _ = std::fs::create_dir_all(dir);
    #[cfg(target_os = "windows")]
    let _ = std::process::Command::new("explorer").arg(dir).spawn();
    #[cfg(not(target_os = "windows"))]
    let _ = std::process::Command::new("xdg-open").arg(dir).spawn();
}

fn load_image(ctx: &egui::Context, name: &str, bytes: &[u8]) -> Option<TextureHandle> {
    let img = image::load_from_memory(bytes).ok()?.to_rgba8();
    let size = [img.width() as usize, img.height() as usize];
    Some(ctx.load_texture(name, egui::ColorImage::from_rgba_unmultiplied(size, img.as_raw()), TextureOptions::LINEAR))
}

/// Thème sombre MakerCraft, boutons à contour bleu, polices Segoe UI / Consolas si présentes.
fn setup_style(ctx: &egui::Context) {
    let mut defs = FontDefinitions::default();
    let fonts_dir = std::env::var_os("WINDIR").map_or_else(|| PathBuf::from(r"C:\Windows"), PathBuf::from).join("Fonts");
    let mut add = |key: &str, file: &str| -> bool {
        match std::fs::read(fonts_dir.join(file)) {
            Ok(bytes) => {
                defs.font_data.insert(key.to_owned(), Arc::new(FontData::from_owned(bytes)));
                true
            }
            Err(_) => false,
        }
    };
    let has_ui = add("ui", "segoeui.ttf");
    let has_bold = add("ui-bold", "segoeuib.ttf");
    let has_mono = add("mono", "consola.ttf");
    let prop = FontFamily::Proportional;
    if has_ui {
        defs.families.entry(prop.clone()).or_default().insert(0, "ui".into());
    }
    let mut bold_list = defs.families.get(&prop).cloned().unwrap_or_default();
    if has_bold {
        bold_list.insert(0, "ui-bold".into());
    }
    defs.families.insert(FontFamily::Name("bold".into()), bold_list);
    if has_mono {
        defs.families.entry(FontFamily::Monospace).or_default().insert(0, "mono".into());
    }
    ctx.set_fonts(defs);
    // une seule passe par image : un clic ne doit jamais être vu deux fois
    ctx.options_mut(|o| o.max_passes = std::num::NonZeroUsize::MIN);
    let mut v = egui::Visuals::dark();
    v.panel_fill = BG;
    v.window_fill = PANEL;
    v.extreme_bg_color = BG;
    v.override_text_color = Some(TEXT);
    v.hyperlink_color = CYAN;
    v.selection.bg_fill = alpha(VIOLET, 0.55);
    v.selection.stroke = Stroke::new(1.0, TEXT);
    // boutons standard : contour bleu ; au survol, fond bleu et texte foncé
    let r = CornerRadius::same(8);
    v.widgets.inactive.bg_stroke = Stroke::new(1.0, BLUE);
    v.widgets.inactive.weak_bg_fill = PANEL2;
    v.widgets.inactive.bg_fill = PANEL2;
    v.widgets.inactive.corner_radius = r;
    v.widgets.hovered.bg_stroke = Stroke::new(1.0, BLUE);
    v.widgets.hovered.weak_bg_fill = BLUE;
    v.widgets.hovered.bg_fill = BLUE;
    v.widgets.hovered.fg_stroke = Stroke::new(1.5, ON_LIGHT);
    v.widgets.hovered.corner_radius = r;
    v.widgets.active.bg_stroke = Stroke::new(1.0, BLUE);
    v.widgets.active.weak_bg_fill = mix(BLUE, ON_LIGHT, 0.2);
    v.widgets.active.bg_fill = mix(BLUE, ON_LIGHT, 0.2);
    v.widgets.active.fg_stroke = Stroke::new(1.5, ON_LIGHT);
    v.widgets.active.corner_radius = r;
    v.widgets.open.corner_radius = r;
    v.widgets.noninteractive.bg_stroke = Stroke::new(1.0, LINE);
    ctx.set_theme(egui::Theme::Dark);
    ctx.set_visuals_of(egui::Theme::Dark, v);
    ctx.style_mut_of(egui::Theme::Dark, |s| {
        s.spacing.button_padding = vec2(12.0, 6.0);
        s.spacing.interact_size.y = 30.0;
    });
}

fn main() -> eframe::Result {
    // taille de départ réglable pour les captures d'écran (ISEL_JOG_TAILLE=1180x760)
    let start = std::env::var("ISEL_JOG_TAILLE")
        .ok()
        .and_then(|t| t.split_once('x').and_then(|(w, h)| Some([w.parse::<f32>().ok()?, h.parse::<f32>().ok()?])))
        .unwrap_or([1440.0, 900.0]);
    let mut viewport = egui::ViewportBuilder::default().with_title("Isel Jog").with_inner_size(start).with_min_inner_size(MIN_SIZE);
    if let Ok(icon) = eframe::icon_data::from_png_bytes(ICON_PNG) {
        viewport = viewport.with_icon(icon);
    }
    let options = eframe::NativeOptions { viewport, ..Default::default() };
    eframe::run_native(
        "isel-jog",
        options,
        Box::new(|cc| {
            setup_style(&cc.egui_ctx);
            Ok(Box::new(App::new()))
        }),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_francais() {
        assert_eq!(fmt_step(0.1), "0,1");
        assert_eq!(fmt_step(10.0), "10");
        assert_eq!(fmt_step(2.5), "2,5");
        assert_eq!(fmt_mm(-2.0), "-2,00");
        assert_eq!(fmt_mm(0.0), "+0,00");
        assert_eq!(group(1234567), "1\u{202f}234\u{202f}567");
        assert_eq!(short("abcdef", 4), "abc…");
    }

    #[test]
    fn messages_spontanes() {
        // trames du 08/12/2026
        assert_eq!(power_message(b"9"), Some(b'9'));
        assert_eq!(power_message(b"99999"), Some(b'9'));
        assert_eq!(power_message(b"98"), Some(b'8'));
        assert_eq!(power_message(b"0"), None);
        assert_eq!(power_message(b""), None);
    }

    /// Application reliée à l'émulateur, sans fenêtre ni fichier.
    fn app_on_emulator() -> App {
        let mut app = App::with_profile(Profile { jog_speed: 20.0, ..Profile::default() }, None);
        app.profile.axes.iter_mut().for_each(|a| a.ref_speed = 20_000);
        app.link = Some(Link::start(Box::new(Emulator::new()), app.link_config(), || {}));
        app
    }

    fn settle(app: &mut App) {
        let end = Instant::now() + Duration::from_secs(10);
        while Instant::now() < end {
            app.drain_events();
            app.pump_queue();
            if app.idle() {
                return;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        panic!("la file ne se vide pas");
    }

    #[test]
    fn position_machine_gardee_apres_origine_piece() {
        let mut app = app_on_emulator();
        app.initialise();
        settle(&mut app);
        app.reference();
        settle(&mut app);
        app.step = app.profile.steps.len() - 1; // 10 mm
        assert!(app.jog(Axis::X, 1.0));
        settle(&mut app);
        app.set_origin(7);
        settle(&mut app);
        assert!(app.jog(Axis::X, 1.0));
        settle(&mut app);
        // @0P compte maintenant depuis l'origine pièce : la position machine doit rester juste
        app.enqueue(Command::ReadPosition, Purpose::Position);
        settle(&mut app);
        assert_eq!(app.m.pos, Some([2000, 0, 0]));
        assert_eq!(app.org, Some([1000, 0, 0]));
        assert!((app.m.target[0] - 20.0).abs() < 1e-9);
        // un arrêt au repos ne fausse rien, même demandé plusieurs fois
        app.stop();
        app.stop();
        settle(&mut app);
        assert_eq!(app.m.pos, Some([2000, 0, 0]));
        assert!(app.m.referenced());
    }

    #[test]
    fn sorties_initiales() {
        use isel_jog::profile::PortValue;
        assert_eq!(options::outputs_from_text("1,1 ; 2, 0"), Ok(vec![PortValue { port: 1, value: 1 }, PortValue { port: 2, value: 0 }]));
        assert_eq!(options::outputs_from_text(""), Ok(vec![]));
        assert!(options::outputs_from_text("1").is_err());
        assert_eq!(options::outputs_to_text(&[PortValue { port: 1, value: 1 }]), "1,1");
    }
}
