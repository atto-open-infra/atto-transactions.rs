//! Local participant protocol for immutable outbox entries. Each effect is
//! identified by (transaction, member). No external side effect is performed.
use super::{Action, Outcome, Request};
use std::{
    fs::{self, File},
    io::{
        self,
        ErrorKind::{InvalidData, InvalidInput, NotFound},
        Read, Write,
    },
    path::{Path, PathBuf},
};

impl Request {
    fn participant_file(&self, root: &Path, id: u64, kind: &str) -> io::Result<PathBuf> {
        if !root.is_absolute() || self.members.binary_search(&id).is_err() {
            return Err(InvalidInput.into());
        }
        Ok(root.join(format!("{:032x}-{id:016x}.{kind}", self.id)))
    }

    // The coordinator and participants share one trusted root. Never hold
    // this lock across apply(), which acquires its own directory lock.
    fn ensure_entry(&self, root: &Path, id: u64, kind: &str, create: bool) -> io::Result<()> {
        let path = self.participant_file(root, id, kind)?;
        let lock = File::open(root)?;
        lock.lock()?;
        let mut expected = self.binding.clone();
        expected.extend(id.to_le_bytes());
        expected.extend(kind.as_bytes());
        match File::open(&path) {
            Ok(mut f) => {
                if f.metadata()?.len() != expected.len() as u64 {
                    return Err(InvalidData.into());
                }
                let mut bytes = vec![0; expected.len()];
                f.read_exact(&mut bytes)?;
                if bytes != expected {
                    return Err(InvalidData.into());
                }
            }
            Err(e) if e.kind() == NotFound && create => {
                let temp = root.join("pending-participant");
                let mut f = File::create(&temp)?;
                f.write_all(&expected)?;
                f.sync_all()?;
                fs::rename(temp, path)?;
            }
            Err(e) => return Err(e),
        }
        lock.sync_all()
    }

    /// Safe to repeat after losing the response or crashing before voting.
    pub fn prepare_outbox(&self, root: &Path, id: u64) -> io::Result<Outcome> {
        self.participant_file(root, id, "intent")?;
        match self.apply(root, Action::Begin)? {
            Outcome::Committed => return self.recover_outbox(root, id),
            Outcome::Aborted => return Ok(Outcome::Aborted),
            _ => {}
        }
        self.ensure_entry(root, id, "intent", true)?;
        self.apply(root, Action::PreparedBy(id))
    }

    /// Publish at most one immutable outbox entry per participant. A client
    /// must retry incomplete notification after a committed decision.
    pub fn recover_outbox(&self, root: &Path, id: u64) -> io::Result<Outcome> {
        self.participant_file(root, id, "intent")?;
        let outcome = self.apply(root, Action::Resolve)?;
        if outcome == Outcome::Committed {
            self.ensure_entry(root, id, "intent", false)?;
            self.ensure_entry(root, id, "outbox", true)?;
        }
        Ok(outcome)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn interrupted_prepare_and_partial_notification() {
        let dir = std::env::temp_dir().join(format!("atto-intents-{}", std::process::id()));
        fs::create_dir(&dir).unwrap();
        let r = Request::new(10, &[1, 2], b"notice").unwrap();
        r.apply(&dir, Action::Begin).unwrap();
        r.ensure_entry(&dir, 1, "intent", true).unwrap();
        assert_eq!(r.prepare_outbox(&dir, 2).unwrap(), Outcome::Unknown);
        assert!(r.apply(&dir, Action::Commit).is_err());
        assert_eq!(r.prepare_outbox(&dir, 1).unwrap(), Outcome::Prepared);
        assert_eq!(r.recover_outbox(&dir, 1).unwrap(), Outcome::Prepared);
        let path = r.participant_file(&dir, 1, "outbox").unwrap();
        assert!(!path.exists());
        r.apply(&dir, Action::Commit).unwrap();
        r.recover_outbox(&dir, 1).unwrap();
        let original = fs::read(&path).unwrap();
        drop(r);
        let r = Request::new(10, &[2, 1], b"notice").unwrap();
        for id in [1, 2, 2, 1] {
            assert_eq!(r.recover_outbox(&dir, id).unwrap(), Outcome::Committed);
        }
        assert_eq!(fs::read(&path).unwrap(), original);
        assert_eq!(
            fs::read_dir(&dir)
                .unwrap()
                .filter(|e| e.as_ref().unwrap().path().extension().unwrap() == "outbox")
                .count(),
            2
        );
        fs::write(path, b"invalid").unwrap();
        assert!(r.recover_outbox(&dir, 1).is_err());
        fs::remove_dir_all(dir).unwrap();
    }
    #[test]
    fn aborted_or_missing_intent_never_delivers() {
        let dir = std::env::temp_dir().join(format!("atto-abort-{}", std::process::id()));
        fs::create_dir(&dir).unwrap();
        let r = Request::new(11, &[1], b"reject").unwrap();
        assert!(r.prepare_outbox(&dir, 2).is_err());
        r.prepare_outbox(&dir, 1).unwrap();
        r.apply(&dir, Action::Abort).unwrap();
        assert_eq!(r.recover_outbox(&dir, 1).unwrap(), Outcome::Aborted);
        assert!(!r.participant_file(&dir, 1, "outbox").unwrap().exists());
        let r = Request::new(12, &[1], b"missing").unwrap();
        for a in [Action::Begin, Action::PreparedBy(1), Action::Commit] {
            r.apply(&dir, a).unwrap();
        }
        assert!(r.recover_outbox(&dir, 1).is_err());
        fs::remove_dir_all(dir).unwrap();
    }
}
