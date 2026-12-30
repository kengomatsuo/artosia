//! Printing the JSON lines. Everything goes through the redactor first, so a stream key can
//! never reach stdout or the status file, whichever code path wrote the line.

use crate::redact::Redactor;
use crate::status::{self, Snapshot};
use crate::trouble::{Topic, Trouble};
use serde_json::Value;
use std::collections::BTreeMap;
use std::io::Write;
use std::path::PathBuf;
use std::sync::Mutex;

pub struct Reporter {
    redactor: Redactor,
    lock: Mutex<()>,
    /// What is wrong now.
    troubles: Mutex<BTreeMap<Topic, Trouble>>,
    /// Holds the newest status line for as long as this program runs, so an operator that
    /// crashed and came back finds the stream it left (`crates/artosia/src/stream.rs`).
    file: Option<PathBuf>,
}

impl Reporter {
    pub fn new(redactor: Redactor, file: Option<PathBuf>) -> Self {
        Self { redactor, lock: Mutex::new(()), troubles: Mutex::new(BTreeMap::new()), file }
    }

    pub fn redactor(&self) -> &Redactor {
        &self.redactor
    }

    /// Prints one line. A closed stdout (the operator is gone) is ignored: the stream goes on.
    pub fn emit(&self, value: &Value) {
        let line = self.redactor.clean(&value.to_string());
        let _guard = self.lock.lock();
        let mut out = std::io::stdout().lock();
        let _ = writeln!(out, "{line}");
        let _ = out.flush();
    }

    /// Prints a status line with what is wrong now, and keeps it in the status file.
    pub fn status(&self, snapshot: &Snapshot) {
        let line = snapshot.to_json(&self.standing());
        self.emit(&line);
        if let Some(file) = &self.file {
            // Written beside and moved over, so a reader never sees half a line.
            let fresh = file.with_extension("new");
            if std::fs::write(&fresh, self.redactor.clean(&line.to_string())).is_ok() {
                let _ = std::fs::rename(&fresh, file);
            }
        }
    }

    /// `trouble` begins or goes on. `detail` is GStreamer's own text, for a log.
    pub fn trouble(&self, trouble: Trouble, detail: Option<&str>) {
        if let Ok(mut troubles) = self.troubles.lock() {
            troubles.insert(trouble.topic(), trouble);
        }
        self.emit(&status::problem(trouble.kind(), trouble.sentence(), detail));
    }

    /// Says `trouble` when it begins and not again while it goes on, for a loop that looks often.
    pub fn stands(&self, trouble: Trouble, detail: Option<&str>) {
        if !self.standing().contains(&trouble) {
            self.trouble(trouble, detail);
        }
    }

    /// `topic` works again.
    pub fn over(&self, topic: Topic) {
        if let Ok(mut troubles) = self.troubles.lock() {
            troubles.remove(&topic);
        }
    }

    pub fn standing(&self) -> Vec<Trouble> {
        self.troubles.lock().map(|troubles| troubles.values().copied().collect()).unwrap_or_default()
    }

    pub fn info(&self, message: &str) {
        self.emit(&status::info(message));
    }
}

impl Drop for Reporter {
    fn drop(&mut self) {
        if let Some(file) = &self.file {
            let _ = std::fs::remove_file(file);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_trouble_stands_until_what_it_is_about_works_again() {
        let reporter = Reporter::new(Redactor::default(), None);
        reporter.trouble(Trouble::NoSound, None);
        reporter.trouble(Trouble::Unreachable, Some("refused"));
        reporter.trouble(Trouble::Lost, None);
        assert_eq!(reporter.standing(), [Trouble::Lost, Trouble::NoSound], "one for each thing");
        reporter.over(Topic::Stream);
        assert_eq!(reporter.standing(), [Trouble::NoSound], "the stream is back and still silent");
    }

    #[test]
    fn the_status_file_holds_no_key_and_goes_with_the_program() {
        let file = std::env::temp_dir().join(format!("artosia-status-{}.json", std::process::id()));
        let url = "rtmp://h/live2/KEY12345";
        let reporter = Reporter::new(Redactor::new(&[crate::args::Destination::Rtmp(url.into())]), Some(file.clone()));
        reporter.status(&Snapshot { destinations: vec![status::DestStatus { name: url.into(), state: status::State::Live }], ..Snapshot::default() });
        let kept = std::fs::read_to_string(&file).unwrap();
        assert!(kept.contains("\"live\"") && !kept.contains("KEY12345"), "{kept}");
        drop(reporter);
        assert!(!file.exists());
    }
}
