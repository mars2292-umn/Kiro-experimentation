// Feature: verus-cov, Property 5: Report write is atomic
//
// For all interruption points of the write procedure, the file at the report
// output path is either exactly its pre-run bytes (or absent if none
// existed) or the complete new Coverage_Report, never a partial document.
// Validates: Requirements 1.13, 2.8
//
// Interruption points are reached three ways:
//
// - a child process running the write is killed (SIGKILL) a random time
//   after it signals that the write starts, or left to finish;
// - a reader thread watches the output path while the write runs, which
//   sees every state the path passes through;
// - the write fails at a step (the temporary file cannot be created, the
//   rename is refused), which must leave the path unchanged.
//
// Contents are large so that writing and flushing take long enough for the
// kills and the reader to land inside the procedure.

#![cfg(unix)]

use proptest::prelude::*;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::time::Duration;
use verus_cov_report::atomic::{report_bytes, write_atomic, write_report};

const CHILD_TARGET: &str = "VERUS_COV_P5_TARGET";
const CHILD_BYTES: &str = "VERUS_COV_P5_BYTES";
/// The line the child prints just before it starts the write.
const READY: &str = "verus-cov-p5-ready";

/// A fresh directory in the temporary directory, removed on drop.
struct Dir(PathBuf);

impl Dir {
    fn new() -> Self {
        static N: AtomicU32 = AtomicU32::new(0);
        let d = std::env::temp_dir().join(format!(
            "verus-cov-p5-{}-{}",
            std::process::id(),
            N.fetch_add(1, Ordering::SeqCst)
        ));
        fs::create_dir_all(&d).unwrap();
        Self(d)
    }
}

impl Drop for Dir {
    fn drop(&mut self) {
        let _ = make_writable(&self.0);
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn make_writable(d: &Path) -> std::io::Result<()> {
    use std::os::unix::fs::PermissionsExt;
    fs::set_permissions(d, fs::Permissions::from_mode(0o755))
}

/// `len` bytes expanded from `seed`: distinct seeds give distinct contents.
fn bytes(seed: u64, len: usize) -> Vec<u8> {
    let mut s = seed | 1;
    let mut out = Vec::with_capacity(len + 8);
    while out.len() < len {
        s ^= s << 13;
        s ^= s >> 7;
        s ^= s << 17;
        out.extend_from_slice(&s.to_le_bytes());
    }
    out.truncate(len);
    out
}

/// (seed, length) of a content; lengths up to 4 MiB.
fn content() -> impl Strategy<Value = (u64, usize)> {
    (
        any::<u64>(),
        prop_oneof![1 => 0usize..64, 3 => 1usize << 16..4usize << 20],
    )
}

#[derive(Debug, PartialEq)]
enum State {
    Old,
    New,
    Other(String),
}

/// What the output path holds, compared with the old content (`None`:
/// absent before the write) and the new one.
fn state(path: &Path, old: Option<&[u8]>, new: &[u8]) -> State {
    match fs::read(path) {
        Ok(b) if b == new => State::New,
        Ok(b) if Some(b.as_slice()) == old => State::Old,
        Ok(b) => State::Other(format!("{} bytes, neither old nor new", b.len())),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound && old.is_none() => State::Old,
        Err(e) => State::Other(format!("read error {e}")),
    }
}

/// Files in `dir` other than `name` must be temporary files of the write,
/// which a killed write may leave behind.
fn only_temp_files_besides(dir: &Path, name: &str) -> Result<(), String> {
    for e in fs::read_dir(dir).unwrap() {
        let n = e.unwrap().file_name().into_string().unwrap();
        let temp = n.starts_with(&format!(".{name}.verus-cov-")) && n.ends_with(".tmp");
        if n != name && n != "new.bin" && !temp {
            return Err(format!("unexpected file {n:?}"));
        }
    }
    Ok(())
}

/// The child process of the kill test: writes the bytes of `CHILD_BYTES`
/// to `CHILD_TARGET`. Without the variables it is an ordinary passing test.
#[test]
fn child_writer() {
    let (Some(target), Some(src)) = (
        std::env::var_os(CHILD_TARGET),
        std::env::var_os(CHILD_BYTES),
    ) else {
        return;
    };
    let b = fs::read(src).unwrap();
    {
        use std::io::Write as _;
        let mut out = std::io::stdout().lock();
        writeln!(out, "{READY}").unwrap();
        out.flush().unwrap();
    }
    write_atomic(Path::new(&target), &b).unwrap();
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(256))]

    #[test]
    fn a_killed_write_leaves_the_old_or_the_new_bytes(
        old in prop::option::weighted(0.7, content()),
        new in content(),
        // Microseconds after the child's signal; None: left to finish.
        kill_after_us in prop::option::weighted(0.85, prop_oneof![3 => 0u64..8_000, 1 => 8_000u64..60_000]),
    ) {
        let dir = Dir::new();
        let target = dir.0.join("report.json");
        let old = old.map(|(s, l)| bytes(s, l));
        let new = bytes(new.0 ^ 0x5555, new.1);
        prop_assume!(old.as_deref() != Some(new.as_slice()));
        if let Some(o) = &old {
            fs::write(&target, o).unwrap();
        }
        let src = dir.0.join("new.bin");
        fs::write(&src, &new).unwrap();

        let mut child = Command::new(std::env::current_exe().unwrap())
            .args(["--exact", "child_writer", "--test-threads=1", "-q", "--nocapture"])
            .env(CHILD_TARGET, &target)
            .env(CHILD_BYTES, &src)
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .unwrap();
        {
            use std::io::BufRead as _;
            let mut lines = std::io::BufReader::new(child.stdout.take().unwrap()).lines();
            let ready = lines.by_ref().any(|l| l.is_ok_and(|l| l.contains(READY)));
            // Keep the pipe open and drained, so that the child's later
            // output cannot fail it.
            std::thread::spawn(move || lines.for_each(drop));
            if !ready {
                let _ = child.kill();
                child.wait().unwrap();
                return Err(TestCaseError::fail("the child never started the write"));
            }
        }
        match kill_after_us {
            Some(us) => {
                std::thread::sleep(Duration::from_micros(us));
                let _ = child.kill();
                child.wait().unwrap();
            }
            None => {
                let status = child.wait().unwrap();
                prop_assert!(status.success());
            }
        }

        let s = state(&target, old.as_deref(), &new);
        match kill_after_us {
            Some(_) => prop_assert!(s == State::Old || s == State::New, "{:?}", s),
            None => prop_assert_eq!(s, State::New),
        }
        if kill_after_us.is_none() {
            // A finished write leaves no temporary file.
            prop_assert_eq!(fs::read_dir(&dir.0).unwrap().count(), 2);
        }
        only_temp_files_besides(&dir.0, "report.json").map_err(TestCaseError::fail)?;
    }

    #[test]
    fn a_reader_sees_only_the_old_or_the_new_bytes(
        old in prop::option::weighted(0.7, content()),
        new in content(),
    ) {
        let dir = Dir::new();
        let target = dir.0.join("report.json");
        let old = old.map(|(s, l)| bytes(s, l));
        let new = bytes(new.0 ^ 0xaaaa, new.1);
        prop_assume!(old.as_deref() != Some(new.as_slice()));
        if let Some(o) = &old {
            fs::write(&target, o).unwrap();
        }
        let done = Arc::new(AtomicBool::new(false));
        let reader = {
            let (done, target, old, new) =
                (Arc::clone(&done), target.clone(), old.clone(), new.clone());
            std::thread::spawn(move || {
                let mut seen = Vec::new();
                let mut after_new = false;
                loop {
                    let finished = done.load(Ordering::SeqCst);
                    let s = state(&target, old.as_deref(), &new);
                    // Once the new bytes are there, the old never return.
                    if after_new && s != State::New {
                        seen.push(State::Other(format!("{s:?} after New")));
                    }
                    after_new |= s == State::New;
                    if !seen.contains(&s) {
                        seen.push(s);
                    }
                    if finished {
                        return seen;
                    }
                }
            })
        };
        write_atomic(&target, &new).unwrap();
        done.store(true, Ordering::SeqCst);
        let seen = reader.join().unwrap();
        for s in &seen {
            prop_assert!(*s == State::Old || *s == State::New, "{:?}", seen);
        }
        prop_assert_eq!(seen.last(), Some(&State::New));
        prop_assert_eq!(fs::read_dir(&dir.0).unwrap().count(), 1);
    }

    #[test]
    fn a_failed_write_leaves_the_path_unchanged(
        old in prop::option::weighted(0.7, content()),
        new in content(),
    ) {
        let old = old.map(|(s, l)| bytes(s, l));
        let new = bytes(new.0 ^ 0x3333, new.1);

        // The temporary file cannot be created: the directory is read-only.
        let dir = Dir::new();
        let target = dir.0.join("report.json");
        if let Some(o) = &old {
            fs::write(&target, o).unwrap();
        }
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(&dir.0, fs::Permissions::from_mode(0o555)).unwrap();
        }
        let r = write_atomic(&target, &new);
        make_writable(&dir.0).unwrap();
        let err = r.expect_err("a read-only directory refuses the temporary file");
        prop_assert_eq!(err.path(), target.as_path());
        if old.as_deref() != Some(new.as_slice()) {
            prop_assert_eq!(state(&target, old.as_deref(), &new), State::Old);
        }
        let want = usize::from(old.is_some());
        prop_assert_eq!(fs::read_dir(&dir.0).unwrap().count(), want);

        // The rename is refused: the output path is a non-empty directory.
        let dir = Dir::new();
        let target = dir.0.join("report.json");
        fs::create_dir(&target).unwrap();
        fs::write(target.join("keep"), b"k").unwrap();
        let r = write_atomic(&target, &new);
        prop_assert!(r.is_err());
        prop_assert_eq!(fs::read(target.join("keep")).unwrap(), b"k".to_vec());
        prop_assert_eq!(fs::read_dir(&dir.0).unwrap().count(), 1, "the temporary file is removed");
    }
}

/// The report path of `write_report` holds exactly `report_bytes` after a
/// write, replacing what was there.
#[test]
fn write_report_replaces_the_file_with_the_report_bytes() {
    use proptest::strategy::ValueTree;
    use proptest::test_runner::TestRunner;
    use verus_cov_testkit::gen_report::any_coverage_report;
    let mut runner = TestRunner::deterministic();
    for _ in 0..8 {
        let report = any_coverage_report()
            .new_tree(&mut runner)
            .unwrap()
            .current();
        let dir = Dir::new();
        let target = dir.0.join("out.json");
        fs::write(&target, b"old").unwrap();
        write_report(&report, &target, ["src/lib.rs"], &dir.0).unwrap();
        assert_eq!(fs::read(&target).unwrap(), report_bytes(&report).unwrap());
        assert_eq!(fs::read_dir(&dir.0).unwrap().count(), 1);
    }
}
