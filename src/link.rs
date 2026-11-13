//! Liaison avec la machine, dans son propre fil d'exécution.
//!
//! - une seule commande à la fois : la suivante n'est lue qu'après la réponse de la précédente ;
//! - chaque octet émis ou reçu, y compris les octets inattendus, part dans le journal ;
//! - les lignes d'entrée du port (CTS, DSR, DCD, RI) sont surveillées et chaque changement journalisé ;
//! - l'arrêt est traité même pendant un mouvement (section 7 de la spécification).

use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, TryRecvError, channel};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use chrono::{DateTime, Local};

use crate::isel::{CR, Command, ControlByte, FrameError, Reply, ReplyParser};
use crate::journal::{Dir, Entry};
use crate::port::{InputLines, Port};
use crate::profile::StopMode;

/// Demande de l'interface vers la liaison.
pub enum Request {
    /// commande et délai d'attente de sa réponse
    Send(Command, Duration),
    /// arrêt du mouvement (octet 253 ou 255 selon le réglage)
    Stop,
    /// octet de contrôle envoyé tel quel (Reset 254 sur demande explicite)
    Control(ControlByte),
    Config(LinkConfig),
    Close,
}

#[derive(Clone, Copy, Debug)]
pub struct LinkConfig {
    pub stop: StopMode,
    /// silence qui clôt une réponse texte
    pub silence: Duration,
}

/// Échec d'une commande.
#[derive(Clone, Debug, PartialEq)]
pub enum LinkError {
    Timeout,
    /// commande interrompue par l'arrêt
    Stopped,
    Frame(FrameError),
    Io(String),
}

impl std::fmt::Display for LinkError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            LinkError::Timeout => write!(f, "pas de réponse dans le délai"),
            LinkError::Stopped => write!(f, "interrompue par l'arrêt"),
            LinkError::Frame(e) => write!(f, "trame refusée : {e}"),
            LinkError::Io(e) => write!(f, "erreur du port : {e}"),
        }
    }
}

/// Événement de la liaison vers l'interface.
pub enum Event {
    Log(Entry),
    Done {
        cmd: Command,
        result: Result<Reply, LinkError>,
    },
    /// arrêt terminé ; `confirmed` : le contrôleur a répondu `F`
    Stopped {
        confirmed: bool,
        used_break: bool,
    },
    Closed(Option<String>),
}

pub struct Link {
    tx: Sender<Request>,
    pub events: Receiver<Event>,
    thread: Option<JoinHandle<()>>,
}

impl Link {
    /// Lance le fil de la liaison ; `wake` réveille l'interface à chaque événement.
    pub fn start(port: Box<dyn Port>, config: LinkConfig, wake: impl Fn() + Send + 'static) -> Self {
        let (tx, rx) = channel();
        let (etx, events) = channel();
        let thread = std::thread::Builder::new()
            .name("liaison-imc4".to_owned())
            .spawn(move || {
                let mut w = Worker {
                    port,
                    rx,
                    tx: etx,
                    wake: Box::new(wake),
                    config,
                    rx_buf: Vec::new(),
                    rx_time: None,
                    last_rx: Instant::now(),
                    lines: None,
                    lines_check: Instant::now(),
                };
                w.run();
            })
            .ok();
        Self { tx, events, thread }
    }

    pub fn send(&self, cmd: Command, timeout: Duration) {
        let _ = self.tx.send(Request::Send(cmd, timeout));
    }

    pub fn request(&self, r: Request) {
        let _ = self.tx.send(r);
    }

    pub fn close(&mut self) {
        let _ = self.tx.send(Request::Close);
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

impl Drop for Link {
    fn drop(&mut self) {
        self.close();
    }
}

struct Worker {
    port: Box<dyn Port>,
    rx: Receiver<Request>,
    tx: Sender<Event>,
    wake: Box<dyn Fn() + Send>,
    config: LinkConfig,
    /// octets reçus pas encore journalisés (regroupés jusqu'au CR ou à un silence)
    rx_buf: Vec<u8>,
    rx_time: Option<DateTime<Local>>,
    last_rx: Instant,
    lines: Option<InputLines>,
    lines_check: Instant,
}

/// Fin du fil demandée.
struct Quit;

enum Outcome {
    Reply(Reply),
    Error(LinkError),
}

impl Worker {
    fn emit(&self, e: Event) {
        let _ = self.tx.send(e);
        (self.wake)();
    }

    fn log(&self, dir: Dir, text: impl Into<String>) {
        self.emit(Event::Log(Entry::message(dir, text)));
    }

    fn run(&mut self) {
        let desc = self.port.describe();
        self.log(Dir::Info, format!("port ouvert : {desc}"));
        let reason = self.main_loop().err();
        self.flush_rx();
        self.log(Dir::Info, "port fermé");
        self.emit(Event::Closed(reason));
    }

    fn main_loop(&mut self) -> Result<(), String> {
        loop {
            match self.rx.recv_timeout(Duration::from_millis(10)) {
                Ok(Request::Send(cmd, timeout)) => {
                    if self.execute(cmd, timeout).is_err() {
                        return Ok(());
                    }
                }
                Ok(Request::Stop) => self.stop(None).map_err(|e| e.to_string())?,
                Ok(Request::Control(c)) => self.write(&[c.byte()]).map_err(|e| e.to_string())?,
                Ok(Request::Config(c)) => self.config = c,
                Ok(Request::Close) | Err(RecvTimeoutError::Disconnected) => return Ok(()),
                Err(RecvTimeoutError::Timeout) => {}
            }
            // octets spontanés et lignes de contrôle, même au repos
            self.pump(None).map_err(|e| e.to_string())?;
        }
    }

    fn write(&mut self, data: &[u8]) -> Result<(), LinkError> {
        self.flush_rx();
        self.emit(Event::Log(Entry::bytes(Dir::Tx, data.to_vec())));
        self.port.write_all(data).map_err(|e| LinkError::Io(e.to_string()))
    }

    fn flush_rx(&mut self) {
        if !self.rx_buf.is_empty() {
            let bytes = std::mem::take(&mut self.rx_buf);
            let time = self.rx_time.take().unwrap_or_else(Local::now);
            self.emit(Event::Log(Entry::bytes_at(time, Dir::Rx, bytes)));
        }
    }

    /// Lit ce qui arrive, le journalise, et le passe au décodeur s'il y en a un.
    fn pump(&mut self, mut parser: Option<&mut ReplyParser>) -> Result<Option<Reply>, LinkError> {
        let mut buf = [0u8; 256];
        let n = self.port.read_some(&mut buf).map_err(|e| LinkError::Io(e.to_string()))?;
        let mut reply = None;
        for &b in buf.get(..n).unwrap_or(&[]) {
            if self.rx_buf.is_empty() {
                self.rx_time = Some(Local::now());
            }
            self.rx_buf.push(b);
            self.last_rx = Instant::now();
            if let Some(p) = parser.as_deref_mut()
                && reply.is_none()
                && let Some(r) = p.feed(b)
            {
                reply = Some(r);
            }
            if b == CR {
                self.flush_rx();
            }
        }
        if n == 0 && !self.rx_buf.is_empty() && self.last_rx.elapsed() >= Duration::from_millis(30) {
            self.flush_rx();
        }
        if self.lines_check.elapsed() >= Duration::from_millis(100) {
            self.lines_check = Instant::now();
            let now = self.port.input_lines();
            if now != self.lines
                && let Some(l) = now
            {
                self.emit(Event::Log(Entry::message(Dir::Lines, l.describe())));
            }
            self.lines = now;
        }
        Ok(reply)
    }

    /// Envoie une commande et attend sa réponse. `Err(Quit)` : fermeture demandée en cours d'attente.
    fn execute(&mut self, cmd: Command, timeout: Duration) -> Result<(), Quit> {
        let frame = match cmd.encode() {
            Ok(f) => f,
            Err(e) => {
                self.emit(Event::Done { cmd, result: Err(LinkError::Frame(e)) });
                return Ok(());
            }
        };
        // ce qui traîne encore est journalisé, puis ignoré
        for _ in 0..3 {
            if let Err(e) = self.pump(None) {
                self.emit(Event::Done { cmd, result: Err(e) });
                return Ok(());
            }
        }
        self.flush_rx();
        if let Err(e) = self.write(&frame) {
            self.emit(Event::Done { cmd, result: Err(e) });
            return Ok(());
        }
        let mut parser = ReplyParser::new(cmd.reply_kind());
        let deadline = Instant::now() + timeout;
        let mut quit = false;
        let outcome = loop {
            match self.pump(Some(&mut parser)) {
                Ok(Some(r)) => break Outcome::Reply(r),
                Ok(None) => {}
                Err(e) => break Outcome::Error(e),
            }
            if parser.acked()
                && self.last_rx.elapsed() >= self.config.silence
                && let Some(r) = parser.finish_on_silence()
            {
                break Outcome::Reply(r);
            }
            match self.rx.try_recv() {
                Ok(Request::Stop) => match self.stop(Some(&mut parser)) {
                    Ok(()) => break Outcome::Error(LinkError::Stopped),
                    Err(e) => break Outcome::Error(e),
                },
                Ok(Request::Control(c)) => {
                    if let Err(e) = self.write(&[c.byte()]) {
                        break Outcome::Error(e);
                    }
                }
                Ok(Request::Config(c)) => self.config = c,
                Ok(Request::Send(other, _)) => {
                    // l'interface n'envoie qu'une commande à la fois ; par sécurité, on refuse
                    self.emit(Event::Done { cmd: other, result: Err(LinkError::Io("commande précédente en cours".to_owned())) });
                }
                Ok(Request::Close) | Err(TryRecvError::Disconnected) => {
                    quit = true;
                    break Outcome::Error(LinkError::Stopped);
                }
                Err(TryRecvError::Empty) => {}
            }
            if Instant::now() >= deadline {
                break Outcome::Error(LinkError::Timeout);
            }
        };
        self.flush_rx();
        let result = match outcome {
            Outcome::Reply(r) => Ok(r),
            Outcome::Error(e) => Err(e),
        };
        self.emit(Event::Done { cmd, result });
        if quit { Err(Quit) } else { Ok(()) }
    }

    /// Attend un peu en journalisant ; renvoie la réponse si le décodeur en complète une.
    fn wait(&mut self, ms: u64, mut parser: Option<&mut ReplyParser>) -> Result<Option<Reply>, LinkError> {
        let end = Instant::now() + Duration::from_millis(ms);
        while Instant::now() < end {
            if let Some(r) = self.pump(parser.as_deref_mut())? {
                return Ok(Some(r));
            }
        }
        Ok(None)
    }

    /// Séquence d'arrêt : 253 et attente de `F` (500 ms), sinon repli sur 255 comme Galaad
    /// (FF CR, deux fois à 50 ms, puis 100 ms d'attente et vidage).
    fn stop(&mut self, parser: Option<&mut ReplyParser>) -> Result<(), LinkError> {
        let mut confirmed = false;
        let mut used_break = false;
        if self.config.stop == StopMode::Stop253 {
            self.log(Dir::Info, "arrêt : octet 253 (Stop)");
            self.write(&[ControlByte::Stop.byte()])?;
            let mut local = ReplyParser::new(crate::isel::ReplyKind::Ack);
            let p = match parser {
                Some(p) if !p.is_done() => p,
                _ => &mut local,
            };
            match self.wait(500, Some(p))? {
                Some(Reply::Error(code)) if code.is_user_stop() => confirmed = true,
                Some(Reply::Ok) => {
                    self.log(Dir::Info, "le mouvement s'est terminé avant l'arrêt");
                    confirmed = true;
                }
                Some(other) => self.log(Dir::Warn, format!("réponse inattendue à l'arrêt : {other:?}")),
                None => self.log(Dir::Warn, "pas de « F » après 253 : repli sur 255"),
            }
        }
        if !confirmed {
            used_break = true;
            self.log(Dir::Info, "arrêt : octet 255 (Break), séquence de Galaad");
            self.write(&[ControlByte::Break.byte(), CR])?;
            self.wait(50, None)?;
            self.write(&[ControlByte::Break.byte(), CR])?;
            self.wait(100, None)?;
            self.flush_rx();
        }
        // le « F » reçu passe dans le journal avant le compte rendu de l'arrêt
        self.flush_rx();
        self.emit(Event::Stopped { confirmed, used_break });
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::emulator::Emulator;

    fn wait_done(link: &Link, ms: u64) -> (Command, Result<Reply, LinkError>, Vec<Event>) {
        let deadline = Instant::now() + Duration::from_millis(ms);
        let mut others = Vec::new();
        while Instant::now() < deadline {
            match link.events.recv_timeout(Duration::from_millis(20)) {
                Ok(Event::Done { cmd, result }) => return (cmd, result, others),
                Ok(e) => others.push(e),
                Err(_) => {}
            }
        }
        panic!("pas de réponse");
    }

    fn cfg() -> LinkConfig {
        LinkConfig { stop: StopMode::Stop253, silence: Duration::from_millis(100) }
    }

    #[test]
    fn sequence_sur_emulateur() {
        let mut link = Link::start(Box::new(Emulator::new()), cfg(), || {});
        link.send(Command::Init(crate::isel::AxisMask::XYZ), Duration::from_millis(500));
        let (_, r, logs) = wait_done(&link, 2000);
        assert_eq!(r, Ok(Reply::Ok));
        assert!(logs.iter().any(|e| matches!(e, Event::Log(en) if en.dir == Dir::Tx && en.bytes == b"@07\r")));
        link.send(Command::Version, Duration::from_millis(500));
        let (_, r, _) = wait_done(&link, 2000);
        assert_eq!(r, Ok(Reply::Text("EMULATEUR IMC4 (Galaad Jog)".to_owned())));
        link.send(Command::RefSpeed([20000; 3]), Duration::from_millis(500));
        let _ = wait_done(&link, 2000);
        link.send(Command::Reference(crate::isel::AxisMask::XYZ), Duration::from_secs(5));
        let (_, r, _) = wait_done(&link, 6000);
        assert_eq!(r, Ok(Reply::Ok));
        link.send(Command::MoveRel { pulses: [40, 0, 0], speed: 4000 }, Duration::from_secs(2));
        let (_, r, _) = wait_done(&link, 3000);
        assert_eq!(r, Ok(Reply::Ok));
        link.send(Command::ReadPosition, Duration::from_secs(1));
        let (_, r, _) = wait_done(&link, 2000);
        assert_eq!(r, Ok(Reply::Position([40, 0, 0])));
        link.close();
    }

    #[test]
    fn arret_pendant_un_mouvement() {
        let link = Link::start(Box::new(Emulator::new()), cfg(), || {});
        link.send(Command::Init(crate::isel::AxisMask::XYZ), Duration::from_millis(500));
        let _ = wait_done(&link, 2000);
        link.send(Command::MoveRel { pulses: [4000, 0, 0], speed: 400 }, Duration::from_secs(20));
        std::thread::sleep(Duration::from_millis(200));
        link.request(Request::Stop);
        let (_, r, others) = wait_done(&link, 2000);
        assert_eq!(r, Err(LinkError::Stopped));
        let stopped = others.iter().find_map(|e| match e {
            Event::Stopped { confirmed, used_break } => Some((*confirmed, *used_break)),
            _ => None,
        });
        assert_eq!(stopped, Some((true, false)));
        assert!(others.iter().any(|e| matches!(e, Event::Log(en) if en.dir == Dir::Rx && en.bytes == b"F")));
    }

    #[test]
    fn delai_depasse() {
        let mut emu = Emulator::new();
        emu.mute = true;
        let link = Link::start(Box::new(emu), cfg(), || {});
        link.send(Command::Init(crate::isel::AxisMask::XYZ), Duration::from_millis(150));
        let (_, r, _) = wait_done(&link, 2000);
        assert_eq!(r, Err(LinkError::Timeout));
    }
}
