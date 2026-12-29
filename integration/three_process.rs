use atto_locks::{create, try_acquire};
use atto_transactions::{Action::*, Outcome, Request};
use std::{io::ErrorKind::WouldBlock, path::PathBuf, process::Command, thread, time::Duration};
fn main() {
    let mut args = std::env::args().skip(1);
    let root = PathBuf::from(args.next().unwrap());
    let counter = root.join("counter");
    let tx = root.join("tx");
    let req = Request::new(101, &[1, 2, 3], b"three participant test").unwrap();
    if let Some(id) = args.next() {
        let id = id.parse::<u64>().unwrap();
        for _ in 0..20 {
            loop {
                match try_acquire(&counter) {
                    Ok(mut g) => {
                        let s = g.snapshot().unwrap();
                        g.publish(s, s.value() + 1).unwrap();
                        break;
                    }
                    Err(e) if e.kind() == WouldBlock => thread::sleep(Duration::from_micros(50)),
                    Err(e) => panic!("{e}"),
                }
            }
        }
        req.prepare_outbox(&tx, id).unwrap();
        loop {
            match req.apply(&tx, Resolve).unwrap() {
                Outcome::Unknown => thread::sleep(Duration::from_millis(1)),
                Outcome::Prepared => {
                    assert_eq!(req.apply(&tx, Commit).unwrap(), Outcome::Committed);
                }
                Outcome::Committed => break,
                Outcome::Aborted => panic!(),
            }
        }
        assert_eq!(req.recover_outbox(&tx, id).unwrap(), Outcome::Committed);
        println!("worker {id}: committed");
    } else {
        std::fs::create_dir_all(&tx).unwrap();
        create(&counter, 0).unwrap();
        req.apply(&tx, Begin).unwrap();
        let children: Vec<_> = (1..=3)
            .map(|id| {
                Command::new(std::env::current_exe().unwrap())
                    .arg(&root)
                    .arg(id.to_string())
                    .spawn()
                    .unwrap()
            })
            .collect();
        for mut c in children {
            assert!(c.wait().unwrap().success());
        }
        assert_eq!(
            std::fs::read_dir(&tx)
                .unwrap()
                .filter_map(Result::ok)
                .filter(|e| e.path().extension().is_some_and(|x| x == "outbox"))
                .count(),
            3
        );
        let s = try_acquire(&counter).unwrap().snapshot().unwrap();
        assert_eq!((s.epoch(), s.revision(), s.value()), (61, 60, 60));
        assert_eq!(req.apply(&tx, Abort).unwrap(), Outcome::Committed);
        println!("60 updates, revision 60, epoch 61, late abort returned committed");
    }
}
