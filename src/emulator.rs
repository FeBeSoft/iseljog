//! Émulateur du contrôleur IMC4 (section 12 de la spécification) : il répond comme la
//! machine pour tester le jog sans la fraiseuse. Les comportements marqués [CAP] dans la
//! spécification sont des choix de l'émulateur, à réviser après capture sur la vraie machine.

use std::collections::{BTreeMap, VecDeque};
use std::io;
use std::time::{Duration, Instant};

use crate::isel::{CR, encode_position};
use crate::port::{InputLines, Port};

struct Motion {
    start: Instant,
    from: [i32; 3],
    to: [i32; 3],
    duration: Duration,
    /// réponse en fin de mouvement : `0`, ou `2` si une butée a été atteinte
    reply: u8,
}

impl Motion {
    fn position(&self, now: Instant) -> [i32; 3] {
        let t = if self.duration.is_zero() { 1.0 } else { (now - self.start).as_secs_f64() / self.duration.as_secs_f64() };
        let t = t.clamp(0.0, 1.0);
        let mut p = [0i32; 3];
        for (i, v) in p.iter_mut().enumerate() {
            *v = self.from[i] + (f64::from(self.to[i] - self.from[i]) * t).round() as i32;
        }
        p
    }
}

pub struct Emulator {
    pos: [i32; 3],
    /// origine virtuelle (`@0n`) : `@0P` compte à partir d'elle, comme la CPM 2018
    virt: [i32; 3],
    initialised: bool,
    /// course de chaque axe en impulsions (min, max)
    travel: [(i32, i32); 3],
    ref_speed: [u32; 3],
    outputs: BTreeMap<u32, u32>,
    inbuf: Vec<u8>,
    out: VecDeque<u8>,
    motion: Option<Motion>,
    /// défauts injectables (tests)
    pub cover_open: bool,
    pub mute: bool,
    /// renvoie chaque octet reçu (câble rebouclé, sans contrôleur)
    pub echo: bool,
    /// l'écriture s'arrête à la moitié de la trame et échoue (délai d'écriture trop court)
    pub short_write: bool,
    /// envoie un `9` spontané après ce délai (remise sous tension simulée)
    pub power_on_in: Option<Duration>,
    created: Instant,
}

impl Default for Emulator {
    fn default() -> Self {
        Self::new()
    }
}

impl Emulator {
    /// Courses de la CPM 2018 à 100 imp/mm : X 200 mm, Y 175 mm, Z 90 mm vers le bas.
    pub fn new() -> Self {
        Self {
            pos: [1234, 2345, -321],
            virt: [0; 3],
            initialised: false,
            travel: [(0, 20_000), (0, 17_500), (-9000, 0)],
            ref_speed: [1000; 3],
            outputs: BTreeMap::new(),
            inbuf: Vec::new(),
            out: VecDeque::new(),
            motion: None,
            cover_open: false,
            mute: false,
            echo: false,
            short_write: false,
            power_on_in: None,
            created: Instant::now(),
        }
    }

    pub fn position(&self) -> [i32; 3] {
        self.pos
    }

    pub fn output(&self, port: u32) -> Option<u32> {
        self.outputs.get(&port).copied()
    }

    fn tick(&mut self) {
        if let Some(d) = self.power_on_in
            && self.created.elapsed() >= d
        {
            self.power_on_in = None;
            self.motion = None;
            self.initialised = false;
            self.reply(b"9");
        }
        if let Some(m) = &self.motion
            && m.start.elapsed() >= m.duration
        {
            self.pos = m.to;
            let reply = m.reply;
            self.motion = None;
            self.reply(&[reply]);
        }
    }

    fn reply(&mut self, bytes: &[u8]) {
        if !self.mute {
            self.out.extend(bytes);
        }
    }

    fn halt(&mut self) -> bool {
        match self.motion.take() {
            Some(m) => {
                self.pos = m.position(Instant::now());
                true
            }
            None => false,
        }
    }

    fn control(&mut self, b: u8) {
        match b {
            253 => {
                if self.halt() {
                    self.reply(b"F");
                }
            }
            255 => {
                self.halt();
            }
            254 => {
                self.motion = None;
                self.initialised = false;
                self.out.clear();
                self.inbuf.clear();
            }
            _ => {}
        }
    }

    fn line(&mut self, line: &str) {
        if line.is_empty() {
            return;
        }
        if self.motion.is_some() {
            // le contrôleur est occupé : la trame est ignorée
            return;
        }
        let Some(rest) = line.strip_prefix("@0") else {
            self.reply(b"5");
            return;
        };
        let mut chars = rest.chars();
        let Some(cmd) = chars.next() else {
            self.reply(b"5");
            return;
        };
        let args = chars.as_str().trim();
        match cmd {
            '1'..='7' if args.is_empty() => {
                self.initialised = true;
                self.reply(b"0");
            }
            '8' | '9' if args.is_empty() => self.reply(b"3"),
            // forme de la CPM 2018 : LF, lignes séparées par LF, puis l'acquittement « 0 »
            'V' => self.reply(b"\nEMULATEUR IMC4 (Isel Jog)\nVersion: 2.1/230497\n0"),
            'd' => match numbers(args) {
                Some(v) if v.len() == 3 || v.len() == 4 => {
                    for (i, s) in v.iter().take(3).enumerate() {
                        self.ref_speed[i] = u32::try_from(*s).unwrap_or(1).max(1);
                    }
                    self.reply(b"0");
                }
                _ => self.reply(b"7"),
            },
            'R' => self.reference(args),
            'A' => self.move_rel(args),
            'P' => {
                let counter = [0, 1, 2].map(|i: usize| self.pos[i] - self.virt[i]);
                let s = format!("0{}", encode_position(counter));
                self.reply(s.as_bytes());
            }
            'n' => match args.parse::<u8>() {
                Ok(mask) if (1..=7).contains(&mask) => {
                    for i in 0..3 {
                        if mask & (1 << i) != 0 {
                            self.virt[i] = self.pos[i];
                        }
                    }
                    self.reply(b"0");
                }
                _ => self.reply(b"3"),
            },
            'T' => self.reply(b"0"),
            'B' => match numbers(args) {
                Some(v) if v.len() == 2 => {
                    self.outputs.insert(u32::try_from(v[0]).unwrap_or(0), u32::try_from(v[1]).unwrap_or(0));
                    self.reply(b"0");
                }
                _ => self.reply(b"7"),
            },
            'b' => match numbers(args) {
                Some(v) if v.len() == 1 => {
                    let value = self.outputs.get(&u32::try_from(v[0]).unwrap_or(0)).copied().unwrap_or(0);
                    let s = format!("0{value}\r");
                    self.reply(s.as_bytes());
                }
                _ => self.reply(b"7"),
            },
            _ => self.reply(b"5"),
        }
    }

    fn reference(&mut self, args: &str) {
        let Ok(mask) = args.parse::<u8>() else {
            self.reply(b"3");
            return;
        };
        if !(1..=7).contains(&mask) {
            self.reply(b"3");
            return;
        }
        if !self.initialised {
            self.reply(b"4");
            return;
        }
        let mut to = self.pos;
        let mut secs = 0.0;
        for (i, slot) in to.iter_mut().enumerate() {
            if mask & (1 << i) != 0 {
                secs += f64::from(self.pos[i].unsigned_abs()) / f64::from(self.ref_speed[i]);
                *slot = 0;
                self.virt[i] = 0;
            }
        }
        self.start_motion(to, secs.max(0.3), b'0');
    }

    fn move_rel(&mut self, args: &str) {
        let Some(v) = numbers(args) else {
            self.reply(b"1");
            return;
        };
        if v.len() != 8 {
            self.reply(b"7");
            return;
        }
        if !self.initialised {
            self.reply(b"4");
            return;
        }
        if self.cover_open {
            self.reply(b"H");
            return;
        }
        let deltas = [v[0], v[2], v[4] + v[6]];
        let speeds = [v[1], v[3], v[5]];
        if speeds.iter().any(|s| *s <= 0) {
            self.reply(b"D");
            return;
        }
        let mut to = self.pos;
        let mut reply = b'0';
        let mut secs: f64 = 0.0;
        for (i, slot) in to.iter_mut().enumerate() {
            let target = i64::from(self.pos[i]) + deltas[i];
            let (lo, hi) = self.travel[i];
            let clamped = target.clamp(i64::from(lo), i64::from(hi));
            if clamped != target {
                reply = b'2';
            }
            *slot = i32::try_from(clamped).unwrap_or(self.pos[i]);
            secs = secs.max((clamped - i64::from(self.pos[i])).unsigned_abs() as f64 / speeds[i] as f64);
        }
        self.start_motion(to, secs, reply);
    }

    fn start_motion(&mut self, to: [i32; 3], secs: f64, reply: u8) {
        self.motion = Some(Motion { start: Instant::now(), from: self.pos, to, duration: Duration::from_secs_f64(secs), reply });
    }
}

fn numbers(s: &str) -> Option<Vec<i64>> {
    if s.is_empty() {
        return Some(Vec::new());
    }
    s.split(',').map(|p| p.trim().parse::<i64>().ok()).collect()
}

impl Port for Emulator {
    fn describe(&self) -> String {
        "émulateur IMC4 (aucune machine)".to_owned()
    }

    fn write_all(&mut self, data: &[u8]) -> io::Result<()> {
        self.tick();
        if self.echo {
            self.out.extend(data);
            return Ok(());
        }
        let data = if self.short_write { data.get(..data.len() / 2).unwrap_or(&[]) } else { data };
        for &b in data {
            if b >= 252 {
                self.control(b);
            } else if b == CR {
                let line = String::from_utf8_lossy(&self.inbuf).into_owned();
                self.inbuf.clear();
                self.line(&line);
            } else {
                self.inbuf.push(b);
            }
        }
        if self.short_write {
            return Err(io::Error::new(io::ErrorKind::WriteZero, "failed to write whole buffer"));
        }
        Ok(())
    }

    fn read_some(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        self.tick();
        if self.out.is_empty() {
            std::thread::sleep(Duration::from_millis(3));
            self.tick();
        }
        let mut n = 0;
        while n < buf.len() {
            let Some(b) = self.out.pop_front() else { break };
            if let Some(slot) = buf.get_mut(n) {
                *slot = b;
            }
            n += 1;
        }
        Ok(n)
    }

    fn input_lines(&mut self) -> Option<InputLines> {
        Some(InputLines { cts: true, dsr: true, dcd: false, ri: false })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn exchange(e: &mut Emulator, frame: &[u8], wait_ms: u64) -> Vec<u8> {
        if let Err(err) = e.write_all(frame) {
            panic!("{err}");
        }
        let deadline = Instant::now() + Duration::from_millis(wait_ms);
        let mut got = Vec::new();
        let mut buf = [0u8; 64];
        while Instant::now() < deadline {
            match e.read_some(&mut buf) {
                Ok(n) => got.extend_from_slice(buf.get(..n).unwrap_or(&[])),
                Err(err) => panic!("{err}"),
            }
        }
        got
    }

    #[test]
    fn dialogue_complet() {
        let mut e = Emulator::new();
        assert_eq!(exchange(&mut e, b"@0A 40,400,0,400,0,400,0,400\r", 20), b"4");
        assert_eq!(exchange(&mut e, b"@07\r", 20), b"0");
        assert_eq!(exchange(&mut e, b"@0d 20000,20000,20000\r", 20), b"0");
        assert_eq!(exchange(&mut e, b"@0R7\r", 500), b"0");
        assert_eq!(e.position(), [0, 0, 0]);
        assert_eq!(exchange(&mut e, b"@0A 40,4000,0,4000,0,4000,0,4000\r", 60), b"0");
        assert_eq!(exchange(&mut e, b"@0P\r", 20), b"0000028000000000000");
        // origine virtuelle : le compteur repart de zéro, la machine ne bouge pas
        assert_eq!(exchange(&mut e, b"@0n1\r", 20), b"0");
        assert_eq!(exchange(&mut e, b"@0P\r", 20), b"0000000000000000000");
        assert_eq!(e.position(), [40, 0, 0]);
        assert_eq!(exchange(&mut e, b"@0Q\r", 20), b"5");
        assert_eq!(exchange(&mut e, b"@0A 1,2\r", 20), b"7");
        assert_eq!(exchange(&mut e, b"@0B2,1\r", 20), b"0");
        assert_eq!(e.output(2), Some(1));
        assert_eq!(exchange(&mut e, b"@0b2\r", 20), b"01\r");
    }

    #[test]
    fn butee_et_arret() {
        let mut e = Emulator::new();
        let _ = exchange(&mut e, b"@07\r", 10);
        let _ = exchange(&mut e, b"@0d 50000,50000,50000\r", 10);
        let _ = exchange(&mut e, b"@0R7\r", 400);
        // vers le haut en Z : butée immédiate
        assert_eq!(exchange(&mut e, b"@0A 0,400,0,400,10,400,0,400\r", 50), b"2");
        // mouvement long interrompu par 253
        let _ = exchange(&mut e, b"@0A 4000,400,0,400,0,400,0,400\r", 100);
        assert_eq!(exchange(&mut e, &[253], 20), b"F");
        let x = e.position()[0];
        assert!(x > 0 && x < 4000, "position après arrêt : {x}");
        // capot ouvert
        e.cover_open = true;
        assert_eq!(exchange(&mut e, b"@0A 4,400,0,400,0,400,0,400\r", 20), b"H");
        // remise à zéro
        let _ = exchange(&mut e, &[254], 10);
        assert_eq!(exchange(&mut e, b"@0A 4,400,0,400,0,400,0,400\r", 20), b"4");
    }
}
