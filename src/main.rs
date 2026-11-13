//! Galaad Jog : pilotage manuel de la fraiseuse Isel CPM 2018-TS (contrôleur IMC4)
//! par un cordon USB-série, avec le journal de toutes les trames émises et reçues.
//!
//! L'arrêt d'urgence physique de la machine reste la seule vraie sécurité :
//! le bouton STOP du logiciel ne s'y substitue jamais.

// pas de console noire derrière la fenêtre (sauf en debug, pour voir les messages)
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::collections::VecDeque;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

use eframe::egui::{
    self, Align, Color32, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, Key, Layout, RichText, ScrollArea, Sense, Stroke, StrokeKind, Ui, pos2,
    vec2,
};

use galaad_jog::emulator::Emulator;
use galaad_jog::isel::{Axis, AxisMask, Command, ControlByte, ErrorCode, Reply};
use galaad_jog::journal::{Dir, Entry, Journal};
use galaad_jog::link::{Event, Link, LinkConfig, LinkError, Request};
use galaad_jog::port::{Port, PortInfo, SerialPortIo, SerialSettings, list_ports};
use galaad_jog::profile::{INPUT_CANDIDATES, PortValue, Profile, SPINDLE_CANDIDATES, SpindleOutput, StopMode, data_dir};

/// Pas de jog proposés, en mm.
const STEPS: [f64; 4] = [0.1, 1.0, 5.0, 10.0];
/// Pas maxi en mode déblocage.
const UNLOCK_MAX_STEP: f64 = 1.0;
/// Délai avant la répétition quand un bouton de jog reste enfoncé.
const REPEAT_AFTER: Duration = Duration::from_millis(450);
const EMULATOR: &str = "Émulateur";

// couleurs (thème sombre, accent orange comme c2d_to_nc)
const ACCENT: Color32 = Color32::from_rgb(0xf9, 0x73, 0x16);
const OK: Color32 = Color32::from_rgb(0x22, 0xc5, 0x5e);
const WARN: Color32 = Color32::from_rgb(0xf5, 0x9e, 0x0b);
const BAD: Color32 = Color32::from_rgb(0xef, 0x44, 0x44);
const VIOLET: Color32 = Color32::from_rgb(0xa7, 0x8b, 0xfa);
const WEAK: Color32 = Color32::from_rgb(0x8b, 0x95, 0xa8);
const CARD: Color32 = Color32::from_rgb(0x1b, 0x21, 0x30);
const CARD_LINE: Color32 = Color32::from_rgb(0x26, 0x2d, 0x3d);
const WINDOW: Color32 = Color32::from_rgb(0x15, 0x1a, 0x25);
const TEXT: Color32 = Color32::from_rgb(0xf1, 0xf5, 0xf9);

/// Pourquoi une commande a été envoyée (pour exploiter sa réponse).
#[derive(Clone, Copy, Debug, PartialEq)]
enum Purpose {
    Plain,
    Init,
    Reference(Axis),
    Jog { axis: Axis, target: f64 },
    Position,
    Spindle(bool),
    OutputTest,
    InputPoll,
    Raw,
    TestMode(bool),
}

/// État connu de la machine.
#[derive(Default)]
struct Machine {
    initialised: bool,
    referenced: [bool; 3],
    /// position en impulsions machine (connue après référence ou lecture)
    pos: Option<[i32; 3]>,
    /// cible de jog en mm affichés (évite toute dérive d'arrondi)
    target: [f64; 3],
    spindle: bool,
    test_mode: bool,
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

struct App {
    profile: Profile,
    ports: Vec<PortInfo>,
    port_choice: String,
    link: Option<Link>,
    port_desc: String,
    /// fermeture demandée après la file (broche coupée d'abord)
    closing: bool,
    m: Machine,
    queue: VecDeque<(Command, Purpose)>,
    in_flight: Option<(Command, Purpose, Instant)>,
    journal: Journal,
    hex: bool,
    autoscroll: bool,
    show_tx: bool,
    show_rx: bool,
    show_other: bool,
    step: usize,
    held: Option<Held>,
    keyboard: bool,
    unlock: bool,
    spindle_allowed: bool,
    raw: String,
    status: String,
    error: Option<String>,
    show_profile: bool,
    show_io: bool,
    reset_confirm: bool,
    // test des entrées / sorties
    io_candidate: usize,
    io_custom: SpindleOutput,
    io_confirm: bool,
    input_port: u32,
    input_poll: bool,
    last_poll: Instant,
    input_value: Option<String>,
    input_history: VecDeque<(String, String)>,
    init_outputs_text: String,
    fonts_done: bool,
}

impl App {
    fn new() -> Self {
        let (profile, msg) = Profile::load();
        let ports = list_ports();
        let port_choice = if std::env::args().any(|a| a == "--emulateur") {
            EMULATOR.to_owned()
        } else if profile.port.is_empty() {
            ports.first().map_or_else(|| EMULATOR.to_owned(), |p| p.name.clone())
        } else {
            profile.port.clone()
        };
        let init_outputs_text = outputs_to_text(&profile.init_outputs);
        let input_port = profile.input_port;
        Self {
            profile,
            ports,
            port_choice,
            link: None,
            port_desc: String::new(),
            closing: false,
            m: Machine::default(),
            queue: VecDeque::new(),
            in_flight: None,
            journal: Journal::new(20_000),
            hex: false,
            autoscroll: true,
            show_tx: true,
            show_rx: true,
            show_other: true,
            step: 1,
            held: None,
            keyboard: false,
            unlock: false,
            spindle_allowed: false,
            raw: "@0V".to_owned(),
            status: "Choisir le port puis « Connecter ».".to_owned(),
            error: msg,
            show_profile: false,
            show_io: false,
            reset_confirm: false,
            io_candidate: 0,
            io_custom: SpindleOutput { port: 0, on: 1, off: 0 },
            io_confirm: false,
            input_port,
            input_poll: false,
            last_poll: Instant::now(),
            input_value: None,
            input_history: VecDeque::new(),
            init_outputs_text,
            fonts_done: false,
        }
    }

    fn connected(&self) -> bool {
        self.link.is_some()
    }

    fn idle(&self) -> bool {
        self.connected() && self.in_flight.is_none() && self.queue.is_empty() && !self.closing
    }

    fn info(&mut self, text: impl Into<String>) {
        let t = text.into();
        self.journal.push(Entry::message(Dir::Info, t.clone()));
        self.status = t;
    }

    fn fail(&mut self, text: impl Into<String>) {
        let t = text.into();
        self.journal.push(Entry::message(Dir::Warn, t.clone()));
        self.error = Some(t);
    }

    fn link_config(&self) -> LinkConfig {
        LinkConfig { stop: self.profile.stop, silence: Duration::from_millis(self.profile.silence_ms) }
    }

    // ---------------------------------------------------------------- connexion

    fn connect(&mut self, ctx: &egui::Context) {
        if self.connected() {
            return;
        }
        let problems = self.profile.problems();
        if !problems.is_empty() {
            self.fail(format!("profil à corriger : {}", problems.join(" ; ")));
            self.show_profile = true;
            return;
        }
        let port: Box<dyn Port> = if self.port_choice == EMULATOR {
            Box::new(Emulator::new())
        } else {
            let s = SerialSettings { name: self.port_choice.clone(), baud: self.profile.baud, rts: self.profile.rts, dtr: self.profile.dtr };
            match SerialPortIo::open(&s) {
                Ok(p) => Box::new(p),
                Err(e) => {
                    self.fail(format!("ouverture impossible : {e}"));
                    return;
                }
            }
        };
        self.port_desc = port.describe();
        self.journal.start_file(&data_dir().join("journaux"), &format!("{} - profil « {} »", self.port_desc, self.profile.name));
        let ctx = ctx.clone();
        self.link = Some(Link::start(port, self.link_config(), move || ctx.request_repaint()));
        self.m = Machine::default();
        self.queue.clear();
        self.in_flight = None;
        self.closing = false;
        self.unlock = false;
        self.error = None;
        if self.port_choice != EMULATOR {
            self.profile.port = self.port_choice.clone();
            let _ = self.profile.save();
        }
        self.status = format!("Connecté : {}. Étape suivante : « Initialiser ».", self.port_desc);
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
            while let Ok(e) = l.events.try_recv() {
                if let Event::Log(entry) = e {
                    self.journal.push(entry);
                }
            }
        }
        self.closing = false;
        self.in_flight = None;
        self.queue.clear();
        self.held = None;
        self.journal.close_file();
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
                Event::Log(entry) => self.journal.push(entry),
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
                Event::Stopped { confirmed, used_break } => {
                    let how = match (confirmed, used_break) {
                        (true, _) => "arrêt confirmé par le contrôleur (F)",
                        (false, true) => "arrêt par 255 (Break) : position à vérifier",
                        (false, false) => "arrêt sans confirmation",
                    };
                    self.info(format!("{how}."));
                    self.queue.clear();
                    if self.m.spindle {
                        self.enqueue(self.profile.spindle.command(false), Purpose::Spindle(false));
                    }
                    if self.m.initialised {
                        self.enqueue(Command::ReadPosition, Purpose::Position);
                    }
                }
                Event::Closed(reason) => {
                    if let Some(r) = reason {
                        self.fail(format!("liaison interrompue : {r}"));
                    }
                    self.link = None;
                    self.in_flight = None;
                    self.queue.clear();
                    self.closing = false;
                    self.journal.close_file();
                }
            }
        }
        self.journal.flush();
    }

    fn done(&mut self, cmd: Command, purpose: Purpose, result: Result<Reply, LinkError>) {
        let reply = match result {
            Ok(r) => r,
            Err(LinkError::Stopped) => return,
            Err(e) => {
                self.queue.clear();
                self.fail(format!("{} : {e}", cmd.label()));
                if cmd.is_motion() && self.m.initialised {
                    // le mouvement a peut-être eu lieu : on relit la position
                    self.enqueue(Command::ReadPosition, Purpose::Position);
                }
                return;
            }
        };
        match reply {
            Reply::Error(code) => self.reply_error(&cmd, code),
            Reply::Malformed(s) => {
                self.queue.clear();
                self.fail(format!("{} : réponse illisible ({s})", cmd.label()));
            }
            Reply::Ok => self.reply_ok(&cmd, purpose),
            Reply::Position(p) => {
                self.m.pos = Some(p);
                for a in Axis::ALL {
                    self.m.target[a.index()] = self.profile.to_mm(a, p[a.index()]);
                }
                self.status = format!("Position lue : {}", self.position_text(p));
            }
            Reply::Text(t) => match purpose {
                Purpose::InputPoll => {
                    let t = t.trim().to_owned();
                    let changed = self.input_value.as_deref() != Some(t.as_str());
                    if changed {
                        self.input_history.push_front((chrono::Local::now().format("%H:%M:%S").to_string(), t.clone()));
                        self.input_history.truncate(30);
                    }
                    self.input_value = Some(t);
                }
                Purpose::Raw => self.status = format!("Réponse : 0 {t}"),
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
                    self.status = "Contrôleur initialisé. Étape suivante : « Référence ».".to_owned();
                }
            }
            Purpose::Reference(a) => {
                self.m.referenced[a.index()] = true;
                let mut p = self.m.pos.unwrap_or_default();
                p[a.index()] = 0;
                self.m.pos = Some(p);
                self.m.target[a.index()] = 0.0;
                if self.m.referenced() {
                    self.status = "Référence faite : position 0, 0, 0.".to_owned();
                }
            }
            Purpose::Jog { axis, target } => {
                if let Command::MoveRel { pulses, .. } = cmd {
                    let mut p = self.m.pos.unwrap_or_default();
                    p[axis.index()] += pulses[axis.index()];
                    self.m.pos = Some(p);
                    self.m.target[axis.index()] = target;
                }
            }
            Purpose::Spindle(on) => {
                self.m.spindle = on;
                self.status = format!("Broche {}.", if on { "en marche" } else { "arrêtée" });
            }
            Purpose::TestMode(on) => self.m.test_mode = on,
            Purpose::Raw => self.status = "Réponse : 0 (commande acceptée)".to_owned(),
            Purpose::OutputTest => self.status = format!("{} : acceptée (0)", cmd.label()),
            Purpose::Plain | Purpose::Position | Purpose::InputPoll => {}
        }
    }

    fn reply_error(&mut self, cmd: &Command, code: ErrorCode) {
        self.queue.clear();
        self.input_poll = false;
        let mut text = format!("{} : {code}", cmd.label());
        if code.is_limit() {
            text.push_str(". Pour dégager le contact : cocher « Déblocage », reculer par petits pas, décocher, puis refaire la référence.");
            self.m.referenced = [false; 3];
        }
        if code.is_cover_open() {
            text.push_str(". Fermer le capot avant tout mouvement.");
        }
        self.fail(text);
        if cmd.is_motion() && self.m.initialised && !code.is_user_stop() {
            self.enqueue(Command::ReadPosition, Purpose::Position);
        }
    }

    // ---------------------------------------------------------------- actions machine

    fn initialise(&mut self) {
        self.error = None;
        self.enqueue(Command::Init(AxisMask::XYZ), Purpose::Init);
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
        let s = STEPS.get(self.step).copied().unwrap_or(1.0);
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
        match p.jog(axis, current, target) {
            Ok(cmd) => {
                self.error = None;
                self.enqueue(cmd, Purpose::Jog { axis, target });
                self.pump_queue();
                true
            }
            Err(e) => {
                self.status = format!("Pas refusé : {e}");
                false
            }
        }
    }

    /// Retour au zéro : Z d'abord, puis X et Y.
    fn go_home(&mut self) {
        if !self.can_jog() || !self.m.referenced() {
            return;
        }
        let mut pos = self.m.pos.unwrap_or_default();
        for a in [Axis::Z, Axis::X, Axis::Y] {
            if let Ok(cmd) = self.profile.jog(a, pos, 0.0) {
                if let Command::MoveRel { pulses, .. } = &cmd {
                    pos[a.index()] += pulses[a.index()];
                }
                self.enqueue(cmd, Purpose::Jog { axis: a, target: 0.0 });
            }
        }
    }

    fn stop(&mut self) {
        self.queue.clear();
        self.held = None;
        self.input_poll = false;
        if let Some(l) = &self.link {
            l.request(Request::Stop);
            self.journal.push(Entry::message(Dir::Warn, "STOP demandé par l'opérateur"));
        }
    }

    fn set_unlock(&mut self, on: bool) {
        if on == self.unlock || !self.idle() || !self.m.initialised {
            return;
        }
        self.unlock = on;
        self.enqueue(Command::TestMode(on), Purpose::TestMode(on));
        if on {
            if self.m.pos.is_none() {
                self.enqueue(Command::ReadPosition, Purpose::Position);
            }
            self.info("Déblocage actif : pas de 1 mm maxi, sans référence ni butées logicielles.");
        } else {
            self.m.referenced = [false; 3];
            self.info("Déblocage terminé : refaire la référence.");
        }
    }

    // ---------------------------------------------------------------- interface

    fn position_text(&self, p: [i32; 3]) -> String {
        Axis::ALL.iter().map(|a| format!("{} {:.2}", a.name(), self.profile.to_mm(*a, p[a.index()]))).collect::<Vec<_>>().join("  ")
    }

    fn top_bar(&mut self, ui: &mut Ui, ctx: &egui::Context) {
        ui.horizontal(|ui| {
            ui.label(RichText::new("Galaad Jog").size(20.0).strong().color(ACCENT));
            ui.label(RichText::new("Isel CPM 2018 - IMC4").color(WEAK));
            ui.separator();
            let connected = self.connected();
            ui.add_enabled_ui(!connected, |ui| {
                let label = if self.port_choice == EMULATOR { EMULATOR.to_owned() } else { self.port_choice.clone() };
                egui::ComboBox::from_id_salt("port").width(260.0).selected_text(label).show_ui(ui, |ui| {
                    for p in &self.ports {
                        let text = if p.description.is_empty() { p.name.clone() } else { format!("{} ({})", p.name, p.description) };
                        ui.selectable_value(&mut self.port_choice, p.name.clone(), text);
                    }
                    ui.selectable_value(&mut self.port_choice, EMULATOR.to_owned(), "Émulateur (sans machine)");
                });
                if ui.button("Actualiser").on_hover_text("Relire la liste des ports").clicked() {
                    self.ports = list_ports();
                }
            });
            if connected {
                if ui.push_id("deconnecter", |ui| ui.add(egui::Button::new("Déconnecter"))).inner.clicked() {
                    self.disconnect();
                }
            } else if ui
                .push_id("connecter", |ui| ui.add(egui::Button::new(RichText::new("Connecter").strong()).fill(ACCENT.gamma_multiply(0.35))))
                .inner
                .clicked()
            {
                self.connect(ctx);
            }
            ui.label(RichText::new(format!("{} bauds", self.profile.baud)).color(WEAK));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if ui.selectable_label(self.show_io, "Test E/S").clicked() {
                    self.show_io = !self.show_io;
                }
                if ui.selectable_label(self.show_profile, "Profil machine").clicked() {
                    self.show_profile = !self.show_profile;
                }
            });
        });
        ui.horizontal(|ui| {
            let busy = self.in_flight.is_some();
            chip(ui, "Port", self.connected(), if self.connected() { OK } else { WEAK });
            chip(ui, "Initialisé", self.m.initialised, OK);
            chip(ui, "Référencé", self.m.referenced(), OK);
            chip(ui, "Déblocage", self.unlock, WARN);
            chip(ui, "Broche", self.m.spindle, BAD);
            chip(ui, "En cours", busy, ACCENT);
            if let Some((cmd, _, t)) = &self.in_flight {
                ui.label(RichText::new(format!("{} ({:.1} s)", cmd.label(), t.elapsed().as_secs_f32())).color(ACCENT));
            }
            if let Some(v) = &self.m.version {
                ui.label(RichText::new(format!("version : {v}")).color(WEAK));
            }
        });
    }

    fn status_bar(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            if let Some(e) = &self.error {
                ui.label(RichText::new(e).color(BAD));
                if ui.small_button("ok").clicked() {
                    self.error = None;
                }
            } else {
                ui.label(RichText::new(&self.status).color(TEXT));
            }
        });
        ui.horizontal(|ui| {
            let journal = match (self.journal.file_path(), &self.journal.file_error) {
                (_, Some(e)) => RichText::new(e).color(BAD),
                (Some(p), None) => RichText::new(format!("Journal : {}", p.display())).color(WEAK),
                (None, None) => RichText::new("Journal : ouvert à la connexion").color(WEAK),
            };
            ui.label(journal.size(11.5));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.label(RichText::new("L'arrêt d'urgence de la machine reste la vraie sécurité.").size(11.5).color(WARN));
            });
        });
    }

    fn controls(&mut self, ui: &mut Ui) {
        ScrollArea::vertical().id_salt("commandes").auto_shrink([false, false]).show(ui, |ui| {
            card(ui, |ui| self.dro(ui));
            ui.add_space(8.0);
            card(ui, |ui| self.machine_buttons(ui));
            ui.add_space(8.0);
            card(ui, |ui| self.jog_panel(ui));
            ui.add_space(8.0);
            card(ui, |ui| self.console(ui));
        });
    }

    fn dro(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            for a in Axis::ALL {
                let i = a.index();
                ui.vertical(|ui| {
                    ui.set_width(150.0);
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(a.name()).size(18.0).strong().color(ACCENT));
                        let (txt, col) = if self.m.referenced[i] { ("référencé", OK) } else { ("non référencé", WEAK) };
                        ui.label(RichText::new(txt).size(11.0).color(col));
                    });
                    match self.m.pos {
                        Some(p) => {
                            ui.label(RichText::new(format!("{:+9.2}", self.profile.to_mm(a, p[i]))).font(FontId::monospace(28.0)).color(TEXT));
                            ui.label(RichText::new(format!("{} imp.", p[i])).size(11.0).color(WEAK));
                        }
                        None => {
                            ui.label(RichText::new("    ---  ").font(FontId::monospace(28.0)).color(WEAK));
                            ui.label(RichText::new("position inconnue").size(11.0).color(WEAK));
                        }
                    }
                });
            }
        });
    }

    fn machine_buttons(&mut self, ui: &mut Ui) {
        let c = self.connected();
        let idle = self.idle();
        ui.horizontal_wrapped(|ui| {
            if ui.add_enabled(idle, egui::Button::new("Initialiser")).on_hover_text("@07, @0V, @0d (vitesses de référence)").clicked() {
                self.initialise();
            }
            if ui
                .add_enabled(idle && self.m.initialised && !self.unlock, egui::Button::new("Référence (Z, Y, X)"))
                .on_hover_text("@0R4, @0R2, @0R1 : la machine part sur ses contacts d'origine")
                .clicked()
            {
                self.reference();
            }
            if ui.add_enabled(idle && self.m.initialised, egui::Button::new("Lire la position")).on_hover_text("@0P").clicked() {
                self.enqueue(Command::ReadPosition, Purpose::Position);
            }
            if ui
                .add_enabled(self.can_jog() && self.m.referenced() && !self.unlock, egui::Button::new("Retour au zéro"))
                .on_hover_text("Z d'abord, puis X et Y")
                .clicked()
            {
                self.go_home();
            }
        });
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            let stop = egui::Button::new(RichText::new("STOP  (Échap)").size(20.0).strong().color(Color32::WHITE))
                .fill(if c { BAD } else { BAD.gamma_multiply(0.3) })
                .min_size(vec2(200.0, 48.0))
                .corner_radius(CornerRadius::same(10));
            if ui.add_enabled(c, stop).on_hover_text("Octet 253 (ou 255 selon le profil), puis broche coupée et position relue").clicked() {
                self.stop();
            }
            ui.add_space(12.0);
            ui.vertical(|ui| {
                ui.checkbox(&mut self.spindle_allowed, "Autoriser la broche (capot fermé, outil dégagé)");
                ui.horizontal(|ui| {
                    let s = self.profile.spindle;
                    if ui
                        .add_enabled(idle && self.m.initialised && self.spindle_allowed, egui::Button::new("Broche marche"))
                        .on_hover_text(format!("@0B{},{}", s.port, s.on))
                        .clicked()
                    {
                        self.enqueue(s.command(true), Purpose::Spindle(true));
                    }
                    if ui.add_enabled(c && !self.closing, egui::Button::new("Broche arrêt")).on_hover_text(format!("@0B{},{}", s.port, s.off)).clicked() {
                        self.queue.push_front((s.command(false), Purpose::Spindle(false)));
                    }
                });
            });
        });
    }

    fn jog_panel(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            ui.label(RichText::new("Pas").strong());
            for (i, s) in STEPS.iter().enumerate() {
                let enabled = !self.unlock || *s <= UNLOCK_MAX_STEP;
                let text = if *s < 1.0 { format!("{s:.1} mm") } else { format!("{s:.0} mm") };
                if ui.add_enabled(enabled, egui::Button::selectable(self.step == i, text)).clicked() {
                    self.step = i;
                }
            }
            ui.separator();
            ui.label("Vitesse");
            ui.add(egui::DragValue::new(&mut self.profile.jog_speed).speed(0.5).range(0.5..=50.0).suffix(" mm/s"));
        });
        ui.add_space(6.0);
        let enabled = self.can_jog();
        let mut pressed: Vec<(Axis, f64, bool)> = Vec::new();
        ui.horizontal(|ui| {
            egui::Grid::new("pave").spacing([6.0, 6.0]).show(ui, |ui| {
                ui.label("");
                pressed.push((Axis::Y, 1.0, jog_button(ui, "Y+", (0.0, -1.0), enabled)));
                ui.label("");
                ui.end_row();
                pressed.push((Axis::X, -1.0, jog_button(ui, "X-", (-1.0, 0.0), enabled)));
                ui.allocate_exact_size(vec2(76.0, 76.0), Sense::hover());
                pressed.push((Axis::X, 1.0, jog_button(ui, "X+", (1.0, 0.0), enabled)));
                ui.end_row();
                ui.label("");
                pressed.push((Axis::Y, -1.0, jog_button(ui, "Y-", (0.0, 1.0), enabled)));
                ui.label("");
                ui.end_row();
            });
            ui.add_space(24.0);
            ui.vertical(|ui| {
                pressed.push((Axis::Z, 1.0, jog_button(ui, "Z+", (0.0, -1.0), enabled)));
                ui.add_space(6.0);
                pressed.push((Axis::Z, -1.0, jog_button(ui, "Z-", (0.0, 1.0), enabled)));
            });
            ui.add_space(24.0);
            ui.vertical(|ui| {
                ui.checkbox(&mut self.keyboard, "Clavier : flèches X/Y, Page préc./suiv. Z");
                let mut unlock = self.unlock;
                let can = self.idle() && self.m.initialised;
                if ui
                    .add_enabled(can || self.unlock, egui::Checkbox::new(&mut unlock, "Déblocage (mode test @0T1)"))
                    .on_hover_text("Pour sortir d'un contact de fin de course : pas de 1 mm maxi, sans référence ni butées. Refaire la référence ensuite.")
                    .changed()
                {
                    self.set_unlock(unlock);
                }
                if !self.m.initialised && self.connected() {
                    ui.label(RichText::new("Initialiser d'abord.").color(WEAK));
                } else if self.m.initialised && !self.m.referenced() && !self.unlock {
                    ui.label(RichText::new("Faire la référence avant de déplacer.").color(WARN));
                }
                ui.label(RichText::new("Maintenir un bouton : pas répétés.").size(11.5).color(WEAK));
            });
        });
        self.handle_held(&pressed);
    }

    /// Clic = un pas ; bouton maintenu = pas répétés, un seul en vol à la fois.
    fn handle_held(&mut self, pressed: &[(Axis, f64, bool)]) {
        let down = pressed.iter().find(|(_, _, d)| *d).map(|(a, d, _)| (*a, *d));
        match (down, self.held) {
            (Some((axis, dir)), None) => {
                self.held = Some(Held { axis, dir, since: Instant::now(), repeating: false });
                self.jog(axis, dir);
            }
            (Some((axis, dir)), Some(h)) if h.axis == axis && h.dir == dir => {
                if h.since.elapsed() >= REPEAT_AFTER && self.can_jog() && self.jog(axis, dir) {
                    self.held = Some(Held { repeating: true, ..h });
                }
            }
            (Some(_), Some(_)) => {}
            (None, Some(h)) => {
                self.held = None;
                // au relâchement d'une répétition à grand pas, le pas en cours est arrêté
                if h.repeating && self.step_mm() >= 5.0 && matches!(self.in_flight, Some((_, Purpose::Jog { .. }, _))) {
                    self.stop();
                }
            }
            (None, None) => {}
        }
    }

    fn console(&mut self, ui: &mut Ui) {
        egui::CollapsingHeader::new(RichText::new("Console (trame libre)").strong()).default_open(false).show(ui, |ui| {
            ui.label(RichText::new("Pour les essais du plan de capture. La trame est envoyée telle quelle, suivie de CR.").size(11.5).color(WEAK));
            ui.horizontal(|ui| {
                let edit = ui.add(egui::TextEdit::singleline(&mut self.raw).font(egui::TextStyle::Monospace).desired_width(260.0));
                let enter = edit.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
                if (ui.add_enabled(self.idle(), egui::Button::new("Envoyer")).clicked() || (enter && self.idle())) && !self.raw.trim().is_empty() {
                    self.enqueue(Command::Raw(self.raw.trim().to_owned()), Purpose::Raw);
                }
                for f in ["@0V", "@0P", "@07"] {
                    if ui.add_enabled(self.idle(), egui::Button::new(RichText::new(f).monospace())).clicked() {
                        self.raw = f.to_owned();
                        let p = if f == "@0P" { Purpose::Position } else { Purpose::Raw };
                        let cmd = if f == "@0P" { Command::ReadPosition } else { Command::Raw(f.to_owned()) };
                        self.enqueue(cmd, p);
                    }
                }
            });
            ui.horizontal(|ui| {
                ui.checkbox(&mut self.reset_confirm, "");
                if ui
                    .add_enabled(self.connected() && self.reset_confirm, egui::Button::new("Envoyer Reset (254)"))
                    .on_hover_text("Remet le contrôleur à zéro : initialisation et référence à refaire")
                    .clicked()
                {
                    if let Some(l) = &self.link {
                        l.request(Request::Control(ControlByte::Reset));
                    }
                    self.queue.clear();
                    self.m = Machine::default();
                    self.unlock = false;
                    self.reset_confirm = false;
                    self.info("Reset envoyé : initialisation et référence à refaire.");
                }
            });
        });
    }

    fn journal_panel(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            ui.label(RichText::new("Journal des trames").strong().size(15.0));
            ui.label(RichText::new(format!("{} lignes", self.journal.total)).color(WEAK));
        });
        ui.horizontal_wrapped(|ui| {
            ui.toggle_value(&mut self.show_tx, RichText::new("S> émis").color(ACCENT));
            ui.toggle_value(&mut self.show_rx, RichText::new("R< reçus").color(OK));
            ui.toggle_value(&mut self.show_other, RichText::new("messages").color(WEAK));
            ui.separator();
            ui.toggle_value(&mut self.hex, "hexa");
            ui.toggle_value(&mut self.autoscroll, "suivre");
            if ui.button("Effacer").on_hover_text("Efface l'affichage ; le fichier du journal est conservé").clicked() {
                self.journal.clear_view();
            }
            if ui.button("Enregistrer sous").clicked()
                && let Some(p) = rfd::FileDialog::new().add_filter("Texte", &["txt"]).set_file_name("trames.txt").save_file()
            {
                match self.journal.save_as(&p) {
                    Ok(()) => self.status = format!("Journal enregistré : {}", p.display()),
                    Err(e) => self.error = Some(format!("enregistrement impossible : {e}")),
                }
            }
            if ui.button("Dossier").on_hover_text("Ouvrir le dossier des journaux").clicked() {
                open_folder(&data_dir().join("journaux"));
            }
        });
        ui.separator();
        let rows: Vec<&Entry> = self
            .journal
            .entries()
            .iter()
            .filter(|e| match e.dir {
                Dir::Tx => self.show_tx,
                Dir::Rx => self.show_rx,
                _ => self.show_other,
            })
            .collect();
        let row_h = ui.text_style_height(&egui::TextStyle::Monospace) + 2.0;
        ScrollArea::both().id_salt("journal").auto_shrink([false, false]).stick_to_bottom(self.autoscroll).show_rows(ui, row_h, rows.len(), |ui, range| {
            for e in rows.get(range).unwrap_or(&[]) {
                let col = match e.dir {
                    Dir::Tx => ACCENT,
                    Dir::Rx => OK,
                    Dir::Lines => VIOLET,
                    Dir::Info => WEAK,
                    Dir::Warn => BAD,
                };
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 6.0;
                    ui.label(RichText::new(e.stamp()).monospace().color(WEAK));
                    ui.label(RichText::new(e.dir.tag()).monospace().color(col));
                    ui.add(egui::Label::new(RichText::new(e.content(self.hex)).monospace().color(col)).extend());
                });
            }
        });
    }

    fn profile_window(&mut self, ctx: &egui::Context) {
        let mut open = self.show_profile;
        egui::Window::new("Profil machine").open(&mut open).resizable(false).default_width(560.0).show(ctx, |ui| {
            let connected = self.connected();
            ui.horizontal(|ui| {
                ui.label("Nom");
                ui.text_edit_singleline(&mut self.profile.name);
            });
            ui.add_space(4.0);
            egui::Grid::new("axes").num_columns(6).spacing([12.0, 6.0]).striped(true).show(ui, |ui| {
                for h in ["Axe", "imp./mm", "butée basse", "butée haute", "inversé", "vitesse réf."] {
                    ui.label(RichText::new(h).strong());
                }
                ui.end_row();
                for a in Axis::ALL {
                    let ap = &mut self.profile.axes[a.index()];
                    ui.label(RichText::new(a.name()).strong().color(ACCENT));
                    ui.add(egui::DragValue::new(&mut ap.pulses_per_mm).speed(0.1).range(1.0..=2000.0));
                    ui.add(egui::DragValue::new(&mut ap.min_mm).speed(0.5).range(-1000.0..=1000.0).suffix(" mm"));
                    ui.add(egui::DragValue::new(&mut ap.max_mm).speed(0.5).range(-1000.0..=1000.0).suffix(" mm"));
                    ui.checkbox(&mut ap.inverted, "");
                    ui.add(egui::DragValue::new(&mut ap.ref_speed).speed(10.0).range(1..=20_000).suffix(" imp/s"));
                    ui.end_row();
                }
            });
            ui.label(
                RichText::new(
                    "imp./mm : 40 pour une vis de 10 mm, 100 pour une vis de 4 mm. À mesurer : après la référence, un pas \
                     de 10 mm en X doit déplacer le chariot de 10 mm exactement.",
                )
                .size(11.5)
                .color(WEAK),
            );
            ui.separator();
            egui::Grid::new("divers").num_columns(2).spacing([12.0, 6.0]).show(ui, |ui| {
                ui.label("Vitesse de jog");
                ui.add(egui::DragValue::new(&mut self.profile.jog_speed).speed(0.5).range(0.5..=50.0).suffix(" mm/s"));
                ui.end_row();
                ui.label("Butées logicielles");
                ui.checkbox(&mut self.profile.soft_limits, "refuser tout pas hors de [butée basse, butée haute]");
                ui.end_row();
                ui.label("Arrêt");
                ui.horizontal(|ui| {
                    ui.radio_value(&mut self.profile.stop, StopMode::Stop253, "253 (Stop), repli sur 255");
                    ui.radio_value(&mut self.profile.stop, StopMode::Break255, "255 (Break) comme Galaad");
                });
                ui.end_row();
                ui.label("Port");
                ui.add_enabled_ui(!connected, |ui| {
                    ui.horizontal(|ui| {
                        ui.radio_value(&mut self.profile.baud, 19_200, "19 200 bauds");
                        ui.radio_value(&mut self.profile.baud, 9_600, "9 600 bauds");
                        ui.checkbox(&mut self.profile.rts, "RTS");
                        ui.checkbox(&mut self.profile.dtr, "DTR");
                    });
                });
                ui.end_row();
                ui.label("Sorties à l'initialisation");
                ui.horizontal(|ui| {
                    ui.add(egui::TextEdit::singleline(&mut self.init_outputs_text).hint_text("ex. 1,1 (Galaad)").desired_width(160.0));
                    ui.label(RichText::new("port,valeur ; port,valeur").size(11.5).color(WEAK));
                });
                ui.end_row();
                ui.label("Délais (ms)");
                ui.horizontal(|ui| {
                    ui.add(egui::DragValue::new(&mut self.profile.ack_timeout_ms).range(100..=10_000).prefix("réponse "));
                    ui.add(egui::DragValue::new(&mut self.profile.position_timeout_ms).range(100..=10_000).prefix("position "));
                    ui.add(egui::DragValue::new(&mut self.profile.silence_ms).range(20..=2000).prefix("silence "));
                });
                ui.end_row();
            });
            for p in self.profile.problems() {
                ui.label(RichText::new(p).color(BAD));
            }
            ui.horizontal(|ui| {
                if ui.button("Enregistrer").clicked() {
                    match outputs_from_text(&self.init_outputs_text) {
                        Ok(o) => {
                            self.profile.init_outputs = o;
                            match self.profile.save() {
                                Ok(p) => self.status = format!("Profil enregistré : {}", p.display()),
                                Err(e) => self.error = Some(format!("profil non enregistré : {e}")),
                            }
                            if let Some(l) = &self.link {
                                l.request(Request::Config(self.link_config()));
                            }
                        }
                        Err(e) => self.error = Some(e),
                    }
                }
                if ui.button("Valeurs par défaut").clicked() {
                    let port = self.profile.port.clone();
                    self.profile = Profile { port, ..Profile::default() };
                    self.init_outputs_text = outputs_to_text(&self.profile.init_outputs);
                }
            });
        });
        self.show_profile = open;
    }

    fn io_window(&mut self, ctx: &egui::Context) {
        let mut open = self.show_io;
        egui::Window::new("Test des entrées et sorties").open(&mut open).resizable(false).default_width(520.0).show(ctx, |ui| {
            let idle = self.idle() && self.m.initialised;
            ui.label(RichText::new("Sortie broche").strong());
            ui.label(RichText::new("On ignore encore quel port commande la broche de la CPM : essayer les candidats un par un.").size(11.5).color(WEAK));
            let names: Vec<String> = SPINDLE_CANDIDATES
                .iter()
                .map(|(n, s, why)| format!("{n} : @0B{},{} / @0B{},{} ({why})", s.port, s.on, s.port, s.off))
                .chain(std::iter::once("Libre".to_owned()))
                .collect();
            egui::ComboBox::from_id_salt("candidat").width(480.0).selected_text(names.get(self.io_candidate).cloned().unwrap_or_default()).show_ui(ui, |ui| {
                for (i, n) in names.iter().enumerate() {
                    ui.selectable_value(&mut self.io_candidate, i, n);
                }
            });
            let custom = self.io_candidate >= SPINDLE_CANDIDATES.len();
            if custom {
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
                if ui.add_enabled(self.idle(), egui::Button::new("Tout couper")).on_hover_text("Envoie la valeur « arrêt » de chaque candidat").clicked() {
                    for (_, s, _) in SPINDLE_CANDIDATES {
                        self.enqueue(s.command(false), Purpose::OutputTest);
                    }
                }
                if ui.button("Utiliser pour la broche").on_hover_text("Enregistre ce candidat dans le profil").clicked() {
                    self.profile.spindle = cand;
                    match self.profile.save() {
                        Ok(_) => self.status = format!("Broche : @0B{},{} / @0B{},{}", cand.port, cand.on, cand.port, cand.off),
                        Err(e) => self.error = Some(e),
                    }
                }
            });
            ui.label(
                RichText::new(format!(
                    "Broche actuelle du profil : @0B{},{} / @0B{},{}",
                    self.profile.spindle.port, self.profile.spindle.on, self.profile.spindle.port, self.profile.spindle.off
                ))
                .size(11.5)
                .color(WEAK),
            );
            ui.separator();
            ui.label(RichText::new("Entrées").strong());
            ui.label(
                RichText::new("Lecture cyclique (2 fois par seconde) : actionner le capot, la clé, un contact, et voir quel bit change.")
                    .size(11.5)
                    .color(WEAK),
            );
            ui.horizontal(|ui| {
                egui::ComboBox::from_id_salt("entree").selected_text(format!("port {}", self.input_port)).show_ui(ui, |ui| {
                    for p in INPUT_CANDIDATES {
                        ui.selectable_value(&mut self.input_port, p, format!("port {p}"));
                    }
                });
                ui.add(egui::DragValue::new(&mut self.input_port).prefix("autre : "));
                if ui.add_enabled(idle, egui::Button::new("Lire")).clicked() {
                    self.enqueue(Command::ReadInput { port: self.input_port }, Purpose::InputPoll);
                }
                ui.add_enabled(idle || self.input_poll, egui::Checkbox::new(&mut self.input_poll, "cyclique"));
            });
            if let Some(v) = &self.input_value {
                let bits = v.parse::<u32>().map(|n| format!("  bits {n:016b}")).unwrap_or_default();
                ui.label(RichText::new(format!("valeur : {v}{bits}")).monospace().color(TEXT));
            }
            for (t, v) in self.input_history.iter().take(8) {
                ui.label(RichText::new(format!("{t}  {v}")).monospace().size(11.5).color(WEAK));
            }
        });
        if !open {
            self.input_poll = false;
        }
        self.show_io = open;
    }

    fn keyboard_input(&mut self, ctx: &egui::Context) {
        // Échap : arrêt, toujours actif
        if ctx.input(|i| i.key_pressed(Key::Escape)) && self.connected() {
            self.stop();
        }
        if !self.keyboard || ctx.egui_wants_keyboard_input() {
            return;
        }
        let keys = [
            (Key::ArrowRight, Axis::X, 1.0),
            (Key::ArrowLeft, Axis::X, -1.0),
            (Key::ArrowUp, Axis::Y, 1.0),
            (Key::ArrowDown, Axis::Y, -1.0),
            (Key::PageUp, Axis::Z, 1.0),
            (Key::PageDown, Axis::Z, -1.0),
        ];
        for (k, a, d) in keys {
            if ctx.input(|i| i.key_pressed(k)) {
                self.jog(a, d);
            }
        }
    }
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        if !self.fonts_done {
            self.fonts_done = true;
            setup_style(&ctx);
        }
        self.drain_events();
        self.keyboard_input(&ctx);
        // lecture cyclique des entrées
        if self.input_poll && self.idle() && self.m.initialised && self.last_poll.elapsed() >= Duration::from_millis(500) {
            self.last_poll = Instant::now();
            self.enqueue(Command::ReadInput { port: self.input_port }, Purpose::InputPoll);
        }
        self.pump_queue();

        egui::Panel::top("haut").frame(egui::Frame::new().fill(WINDOW).inner_margin(10)).show(ui, |ui| self.top_bar(ui, &ctx));
        egui::Panel::bottom("bas").frame(egui::Frame::new().fill(WINDOW).inner_margin(8)).show(ui, |ui| self.status_bar(ui));
        egui::Panel::right("journal")
            .resizable(true)
            .default_size(560.0)
            .min_size(320.0)
            .frame(egui::Frame::new().fill(CARD).inner_margin(10))
            .show(ui, |ui| self.journal_panel(ui));
        egui::CentralPanel::default().frame(egui::Frame::new().fill(WINDOW).inner_margin(10)).show(ui, |ui| self.controls(ui));

        if self.show_profile {
            self.profile_window(&ctx);
        }
        if self.show_io {
            self.io_window(&ctx);
        }
        self.pump_queue();
        if self.in_flight.is_some() || self.held.is_some() || self.input_poll || !self.queue.is_empty() {
            ctx.request_repaint_after(Duration::from_millis(50));
        }
    }
}

/// Pastille d'état.
fn chip(ui: &mut Ui, text: &str, on: bool, color: Color32) {
    let (fg, bg, line) = if on { (color, color.gamma_multiply(0.18), color.gamma_multiply(0.7)) } else { (WEAK, Color32::TRANSPARENT, CARD_LINE) };
    egui::Frame::new().fill(bg).stroke(Stroke::new(1.0, line)).corner_radius(CornerRadius::same(10)).inner_margin(egui::Margin::symmetric(8, 2)).show(
        ui,
        |ui| {
            ui.label(RichText::new(text).size(12.0).color(fg));
        },
    );
}

/// Carte arrondie.
fn card<R>(ui: &mut Ui, add: impl FnOnce(&mut Ui) -> R) -> R {
    egui::Frame::new()
        .fill(CARD)
        .stroke(Stroke::new(1.0, CARD_LINE))
        .corner_radius(CornerRadius::same(12))
        .inner_margin(12)
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            add(ui)
        })
        .inner
}

/// Bouton de jog dessiné (flèche vectorielle) ; renvoie vrai tant qu'il est enfoncé.
fn jog_button(ui: &mut Ui, label: &str, dir: (f32, f32), enabled: bool) -> bool {
    let size = vec2(76.0, 76.0);
    let sense = if enabled { Sense::click_and_drag() } else { Sense::hover() };
    let (rect, resp) = ui.allocate_exact_size(size, sense);
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, enabled, label));
    // clic par l'accessibilité (UI Automation) : un seul pas
    let down = enabled && (resp.is_pointer_button_down_on() || resp.clicked());
    let p = ui.painter();
    let (bg, fg) = if !enabled {
        (CARD, WEAK.gamma_multiply(0.5))
    } else if down {
        (ACCENT, Color32::BLACK)
    } else if resp.hovered() {
        (ACCENT.gamma_multiply(0.30), TEXT)
    } else {
        (Color32::from_rgb(0x23, 0x2a, 0x3a), TEXT)
    };
    p.rect_filled(rect, CornerRadius::same(12), bg);
    p.rect_stroke(rect, CornerRadius::same(12), Stroke::new(1.0, if enabled { ACCENT.gamma_multiply(0.6) } else { CARD_LINE }), StrokeKind::Inside);
    let c = rect.center() + vec2(dir.0, dir.1) * 10.0;
    let d = vec2(dir.0, dir.1);
    let n = vec2(-d.y, d.x);
    let tip = c + d * 12.0;
    let pts = vec![tip, c - d * 4.0 + n * 11.0, c - d * 4.0 - n * 11.0];
    p.add(egui::Shape::convex_polygon(pts, fg, Stroke::NONE));
    let text_pos = rect.center() - vec2(dir.0, dir.1) * 18.0;
    p.text(pos2(text_pos.x, text_pos.y), egui::Align2::CENTER_CENTER, label, FontId::proportional(16.0), fg);
    down
}

fn outputs_to_text(v: &[PortValue]) -> String {
    v.iter().map(|o| format!("{},{}", o.port, o.value)).collect::<Vec<_>>().join(" ; ")
}

fn outputs_from_text(s: &str) -> Result<Vec<PortValue>, String> {
    s.split(';')
        .map(str::trim)
        .filter(|p| !p.is_empty())
        .map(|p| {
            let mut it = p.split(',').map(|x| x.trim().parse::<u32>());
            match (it.next(), it.next(), it.next()) {
                (Some(Ok(port)), Some(Ok(value)), None) => Ok(PortValue { port, value }),
                _ => Err(format!("sortie illisible : « {p} » (attendu port,valeur)")),
            }
        })
        .collect()
}

fn open_folder(dir: &std::path::Path) {
    let _ = std::fs::create_dir_all(dir);
    #[cfg(target_os = "windows")]
    let _ = std::process::Command::new("explorer").arg(dir).spawn();
    #[cfg(not(target_os = "windows"))]
    let _ = std::process::Command::new("xdg-open").arg(dir).spawn();
}

/// Thème sombre et polices Segoe UI / Consolas de Windows si présentes.
fn setup_style(ctx: &egui::Context) {
    let mut defs = FontDefinitions::default();
    let fonts_dir = std::env::var_os("WINDIR").map_or_else(|| PathBuf::from(r"C:\Windows"), PathBuf::from).join("Fonts");
    let mut add = |key: &str, file: &str, family: FontFamily| {
        if let Ok(bytes) = std::fs::read(fonts_dir.join(file)) {
            defs.font_data.insert(key.to_owned(), Arc::new(FontData::from_owned(bytes)));
            defs.families.entry(family).or_default().insert(0, key.to_owned());
        }
    };
    add("ui", "segoeui.ttf", FontFamily::Proportional);
    add("mono", "consola.ttf", FontFamily::Monospace);
    ctx.set_fonts(defs);
    // une seule passe par image : un clic ne doit jamais être vu deux fois
    // (sinon « Connecter » serait suivi d'un « Déconnecter » à la même place)
    ctx.options_mut(|o| o.max_passes = std::num::NonZeroUsize::MIN);
    let mut v = egui::Visuals::dark();
    v.panel_fill = WINDOW;
    v.window_fill = CARD;
    v.override_text_color = Some(TEXT);
    v.selection.bg_fill = ACCENT.gamma_multiply(0.45);
    ctx.set_theme(egui::Theme::Dark);
    ctx.set_visuals_of(egui::Theme::Dark, v);
}

fn main() -> eframe::Result {
    let viewport =
        egui::ViewportBuilder::default().with_title("Galaad Jog - Isel CPM 2018").with_inner_size([1280.0, 820.0]).with_min_inner_size([980.0, 640.0]);
    let options = eframe::NativeOptions { viewport, ..Default::default() };
    eframe::run_native("galaad-jog", options, Box::new(|_cc| Ok(Box::new(App::new()))))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sorties_initiales() {
        assert_eq!(outputs_from_text("1,1 ; 2, 0"), Ok(vec![PortValue { port: 1, value: 1 }, PortValue { port: 2, value: 0 }]));
        assert_eq!(outputs_from_text(""), Ok(vec![]));
        assert!(outputs_from_text("1").is_err());
        assert_eq!(outputs_to_text(&[PortValue { port: 1, value: 1 }]), "1,1");
    }
}
