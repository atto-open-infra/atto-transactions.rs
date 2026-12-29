//! Local coordinator journal. The caller authenticates all participants and
//! records a vote only after the participant has durably prepared this request.
//! All I/O errors are ambiguous. Resolve with the identical request.
#![forbid(unsafe_code)]
use io::ErrorKind::{InvalidData, InvalidInput, NotFound};
use std::{
    fs::{self, File},
    io::{self, Read, Write},
    path::Path,
};
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outcome {
    Unknown,
    Prepared,
    Committed,
    Aborted,
}
#[derive(Clone, Copy, Debug)]
pub enum Action {
    Begin,
    PreparedBy(u64),
    Commit,
    Abort,
    Resolve,
}

pub mod participant;
pub struct Request {
    id: u128,
    members: Vec<u64>,
    binding: Vec<u8>,
}

impl Request {
    pub fn new(id: u128, members: &[u64], payload: &[u8]) -> io::Result<Self> {
        if id == 0
            || members.is_empty()
            || members.len() > 64
            || members.contains(&0)
            || payload.len() > 65536
        {
            return Err(InvalidInput.into());
        }
        let mut members = members.to_vec();
        members.sort_unstable();
        if members.windows(2).any(|pair| pair[0] == pair[1]) {
            return Err(InvalidInput.into());
        }
        let mut binding = b"ATX1".to_vec();
        binding.extend(id.to_le_bytes());
        binding.push(members.len() as u8);
        for m in &members {
            binding.extend(m.to_le_bytes())
        }
        binding.extend(payload);
        Ok(Self {
            id,
            members,
            binding,
        })
    }

    /// Serialize transitions on a stable pre-provisioned local directory.
    /// Terminal outcomes take precedence over subsequent conflicting actions.
    pub fn apply(&self, dir: &Path, action: Action) -> io::Result<Outcome> {
        if !dir.is_absolute() {
            return Err(InvalidInput.into());
        }
        let lock = File::open(dir)?;
        lock.lock()?;
        let path = dir.join(format!("{:032x}.txn", self.id));
        let all = u64::MAX >> (64 - self.members.len());
        let (mut mask, mut tag) = match File::open(&path) {
            Ok(mut file) => {
                if file.metadata()?.len() != self.binding.len() as u64 + 9 {
                    return Err(InvalidData.into());
                }
                let mut binding = vec![0; self.binding.len()];
                file.read_exact(&mut binding)?;
                if binding != self.binding {
                    return Err(InvalidData.into());
                }
                let mut votes = [0; 8];
                file.read_exact(&mut votes)?;
                let mut decision = [0];
                file.read_exact(&mut decision)?;
                let mask = u64::from_le_bytes(votes);
                if mask & !all != 0 || decision[0] > 2 || (decision[0] == 1 && mask != all) {
                    return Err(InvalidData.into());
                }
                // Complete any prior rename whose directory sync was interrupted.
                lock.sync_all()?;
                (mask, decision[0])
            }
            Err(e) if e.kind() == NotFound => match action {
                Action::Begin => (0, 0),
                Action::Resolve => return Ok(Outcome::Unknown),
                _ => return Err(e),
            },
            Err(e) => return Err(e),
        };
        if tag == 0 {
            match action {
                Action::PreparedBy(id) => {
                    let index = self.members.binary_search(&id).map_err(|_| InvalidInput)?;
                    mask |= 1u64 << index;
                }
                Action::Commit if mask == all => tag = 1,
                Action::Commit => return Err(InvalidInput.into()),
                Action::Abort => tag = 2,
                Action::Begin | Action::Resolve => {}
            }
            if !matches!(action, Action::Resolve) {
                let pending = dir.join("pending");
                let mut out = File::create(&pending)?;
                out.write_all(&self.binding)?;
                out.write_all(&mask.to_le_bytes())?;
                out.write_all(&[tag])?;
                out.sync_all()?;
                fs::rename(pending, path)?;
                lock.sync_all()?;
            }
        }
        Ok(match tag {
            1 => Outcome::Committed,
            2 => Outcome::Aborted,
            _ if mask == all => Outcome::Prepared,
            _ => Outcome::Unknown,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use Action::*;
    use Outcome::*;
    fn fixture(id: u128) -> (std::path::PathBuf, Request) {
        let dir = std::env::temp_dir().join(format!("atto-tx-{}-{id}", std::process::id()));
        fs::create_dir(&dir).unwrap();
        let req = Request::new(id, &[3, 1, 2], b"pay").unwrap();
        (dir, req)
    }
    #[test]
    fn recovery() {
        let (dir, r) = fixture(1);
        assert_eq!(r.apply(&dir, Resolve).unwrap(), Unknown);
        assert!(r.apply(&dir, Commit).is_err());
        r.apply(&dir, Begin).unwrap();
        for id in [1, 1, 2] {
            assert_eq!(r.apply(&dir, PreparedBy(id)).unwrap(), Unknown)
        }
        assert!(r.apply(&dir, PreparedBy(4)).is_err());
        assert!(r.apply(&dir, Commit).is_err());
        assert_eq!(r.apply(&dir, PreparedBy(3)).unwrap(), Prepared);
        let _lost_reply = r.apply(&dir, Commit).unwrap();
        drop(r);
        let r = Request::new(1, &[2, 3, 1], b"pay").unwrap();
        for action in [Resolve, Abort, Begin, Commit] {
            assert_eq!(r.apply(&dir, action).unwrap(), Committed)
        }
        assert!(
            Request::new(1, &[1, 2, 3], b"bad")
                .unwrap()
                .apply(&dir, Resolve)
                .is_err()
        );
        assert!(
            Request::new(1, &[1, 2, 4], b"pay")
                .unwrap()
                .apply(&dir, Begin)
                .is_err()
        );
        fs::remove_dir_all(dir).unwrap();
    }
    #[test]
    fn conflicting_decisions() {
        let (dir, r) = fixture(2);
        for action in [Begin, PreparedBy(1), PreparedBy(2), PreparedBy(3)] {
            r.apply(&dir, action).unwrap();
        }
        std::thread::scope(|s| {
            let a = s.spawn(|| r.apply(&dir, Commit).unwrap());
            let b = s.spawn(|| r.apply(&dir, Abort).unwrap());
            let observed = a.join().unwrap();
            assert!(matches!(observed, Committed | Aborted));
            assert_eq!(observed, b.join().unwrap());
            assert_eq!(observed, r.apply(&dir, Resolve).unwrap());
        });
        fs::remove_dir_all(dir).unwrap();
    }
    #[test]
    fn boundaries() {
        assert!(Request::new(1, &[], b"").is_err());
        assert!(Request::new(1, &[1, 1], b"").is_err());
        let (dir, r) = fixture(3);
        r.apply(&dir, Begin).unwrap();
        assert_eq!(r.apply(&dir, Abort).unwrap(), Aborted);
        assert_eq!(r.apply(&dir, Commit).unwrap(), Aborted);
        let full = Request::new(4, &(1..=64).collect::<Vec<_>>(), b"x").unwrap();
        full.apply(&dir, Begin).unwrap();
        for i in 1..=64 {
            full.apply(&dir, PreparedBy(i)).unwrap();
        }
        assert_eq!(full.apply(&dir, Commit).unwrap(), Committed);
        fs::write(dir.join(format!("{:032x}.txn", 4)), b"bad").unwrap();
        assert!(full.apply(&dir, Resolve).is_err());
        fs::remove_dir_all(dir).unwrap();
    }
}
