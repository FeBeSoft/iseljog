//! Journal des trames : chaque octet émis et reçu, horodaté à la milliseconde
//! (format inspiré de `Galaad.xon` : `HH:MM:SS,mmm S> trame` / `R< réponse`).
//!
//! Tout est écrit au fil de l'eau dans un fichier de `%APPDATA%\FeBe\IselJog\trames`,
//! pour qu'aucune capture ne soit perdue, même si l'application est fermée brutalement.

use std::collections::VecDeque;
use std::fs::File;
use std::io::{BufWriter, Write};
use std::path::{Path, PathBuf};

use chrono::{DateTime, Local};

use crate::isel::{hex, printable};

/// Nature d'une ligne du journal.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Dir {
    /// octets émis vers la machine
    Tx,
    /// octets reçus de la machine
    Rx,
    /// état des lignes de contrôle du port
    Lines,
    /// message de l'application
    Info,
    /// avertissement ou erreur
    Warn,
}

impl Dir {
    pub fn tag(self) -> &'static str {
        match self {
            Dir::Tx => "S>",
            Dir::Rx => "R<",
            Dir::Lines => "L:",
            Dir::Info => "--",
            Dir::Warn => "!!",
        }
    }
}

/// Une ligne du journal.
#[derive(Clone, Debug)]
pub struct Entry {
    pub time: DateTime<Local>,
    pub dir: Dir,
    /// octets bruts (vide pour les messages)
    pub bytes: Vec<u8>,
    /// texte des messages
    pub text: String,
}

impl Entry {
    pub fn bytes(dir: Dir, bytes: Vec<u8>) -> Self {
        Self { time: Local::now(), dir, bytes, text: String::new() }
    }

    pub fn bytes_at(time: DateTime<Local>, dir: Dir, bytes: Vec<u8>) -> Self {
        Self { time, dir, bytes, text: String::new() }
    }

    pub fn message(dir: Dir, text: impl Into<String>) -> Self {
        Self { time: Local::now(), dir, bytes: Vec::new(), text: text.into() }
    }

    pub fn stamp(&self) -> String {
        self.time.format("%H:%M:%S,%3f").to_string()
    }

    /// Contenu sans l'horodatage : texte lisible ou hexadécimal.
    pub fn content(&self, as_hex: bool) -> String {
        if self.bytes.is_empty() {
            self.text.clone()
        } else if as_hex {
            hex(&self.bytes)
        } else {
            printable(&self.bytes)
        }
    }

    /// Ligne du fichier : les deux formes, pour pouvoir relire les octets exacts.
    pub fn file_line(&self) -> String {
        if self.bytes.is_empty() {
            format!("{} {} {}", self.stamp(), self.dir.tag(), self.text)
        } else {
            format!("{} {} {:<40} | {}", self.stamp(), self.dir.tag(), printable(&self.bytes), hex(&self.bytes))
        }
    }
}

/// Journal en mémoire (borné) doublé d'un fichier.
pub struct Journal {
    entries: VecDeque<Entry>,
    max: usize,
    file: Option<(PathBuf, BufWriter<File>)>,
    /// nombre total de lignes depuis le démarrage
    pub total: u64,
    pub file_error: Option<String>,
}

impl Journal {
    pub fn new(max: usize) -> Self {
        Self { entries: VecDeque::new(), max: max.max(1), file: None, total: 0, file_error: None }
    }

    /// Ouvre un nouveau fichier `AAAA-MM-JJ_HHhMMmSS.txt` dans `dir`.
    pub fn start_file(&mut self, dir: &Path, header: &str) {
        self.flush();
        let name = Local::now().format("%Y-%m-%d_%Hh%Mm%S.txt").to_string();
        let path = dir.join(name);
        let result = std::fs::create_dir_all(dir).and_then(|()| File::create(&path));
        match result {
            Ok(f) => {
                let mut w = BufWriter::new(f);
                let _ = writeln!(w, "# Isel Jog - enregistrement des trames");
                let _ = writeln!(w, "# {header}");
                let _ = writeln!(w, "# S> émis vers la machine, R< reçu, L: lignes de contrôle, -- message, !! avertissement");
                self.file = Some((path, w));
                self.file_error = None;
            }
            Err(e) => {
                self.file = None;
                self.file_error = Some(format!("journal non enregistré ({}) : {e}", path.display()));
            }
        }
    }

    pub fn file_path(&self) -> Option<&Path> {
        self.file.as_ref().map(|(p, _)| p.as_path())
    }

    pub fn push(&mut self, e: Entry) {
        if let Some((_, w)) = &mut self.file
            && let Err(err) = writeln!(w, "{}", e.file_line())
        {
            self.file_error = Some(format!("écriture du journal impossible : {err}"));
        }
        self.total += 1;
        self.entries.push_back(e);
        while self.entries.len() > self.max {
            self.entries.pop_front();
        }
    }

    pub fn flush(&mut self) {
        if let Some((_, w)) = &mut self.file {
            let _ = w.flush();
        }
    }

    pub fn close_file(&mut self) {
        self.flush();
        self.file = None;
    }

    pub fn entries(&self) -> &VecDeque<Entry> {
        &self.entries
    }

    pub fn clear_view(&mut self) {
        self.entries.clear();
    }

    /// Enregistre les lignes affichées dans un fichier choisi par l'opérateur.
    pub fn save_as(&self, path: &Path) -> std::io::Result<()> {
        let mut w = BufWriter::new(File::create(path)?);
        writeln!(w, "# Isel Jog - enregistrement des trames (extrait)")?;
        for e in &self.entries {
            writeln!(w, "{}", e.file_line())?;
        }
        w.flush()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lignes_du_journal() {
        let e = Entry::bytes(Dir::Tx, b"@07\r".to_vec());
        assert_eq!(e.content(false), "@07<0D>");
        assert_eq!(e.content(true), "40 30 37 0D");
        assert!(e.file_line().contains(" S> @07<0D>"));
        assert!(e.file_line().ends_with("| 40 30 37 0D"));
        let m = Entry::message(Dir::Info, "ouverture");
        assert!(m.file_line().ends_with("-- ouverture"));
        assert_eq!(e.stamp().len(), 12);
    }

    #[test]
    fn journal_borne_et_fichier() {
        let dir = std::env::temp_dir().join(format!("isel-jog-test-{}", std::process::id()));
        let mut j = Journal::new(3);
        j.start_file(&dir, "test");
        for i in 0..5u8 {
            j.push(Entry::bytes(Dir::Rx, vec![b'0' + i]));
        }
        assert_eq!(j.entries().len(), 3);
        assert_eq!(j.total, 5);
        let path = match j.file_path() {
            Some(p) => p.to_path_buf(),
            None => panic!("pas de fichier : {:?}", j.file_error),
        };
        j.close_file();
        let text = match std::fs::read_to_string(&path) {
            Ok(t) => t,
            Err(e) => panic!("{e}"),
        };
        assert_eq!(text.lines().filter(|l| !l.starts_with('#') && l.contains(" R< ")).count(), 5);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
