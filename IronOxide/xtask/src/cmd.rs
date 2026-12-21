//! Commands run by the verification job, with a controlled environment.
//!
//! Every Cargo and rustc invocation goes through [`Cmd::cargo`] or
//! [`Cmd::rustc`], which remove variables that would change what is compiled
//! or how (`RUSTC_BOOTSTRAP`, `RUSTFLAGS`, `RUSTC`, `CARGO_BUILD_TARGET`, and
//! similar) and set `CARGO_ENCODED_RUSTFLAGS` and `CARGO_ENCODED_RUSTDOCFLAGS`
//! to the empty string. Cargo gives those two variables precedence over
//! `RUSTFLAGS` and over `rustflags` in any Cargo configuration file, so no
//! extra `--cfg` or `-Z` flag reaches rustc. The Target build alone adds
//! `--remap-path-prefix` (see `verify::target_build`) so that checkout paths
//! never reach a Flight_Build binary (R59.1), and the HIL build of a rig
//! helper Application the policy declares `no-jump-tables` adds
//! `-C jump-tables=no` (`hil::NO_JUMP_TABLES_FLAG`; never a Flight_Build).
//! `RUSTC_WRAPPER` and
//! `RUSTC_WORKSPACE_WRAPPER` are set empty, which disables any wrapper
//! configured elsewhere. `cargo_frozen` adds `--frozen` (`--locked` plus
//! `--offline`) to every Cargo command that resolves dependencies (R58.1).

use std::ffi::{OsStr, OsString};
use std::io;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

use crate::sandbox::Sandbox;

/// Variables removed from the environment of every Cargo and rustc command.
pub const REMOVED_ENV: &[&str] = &[
    "RUSTC_BOOTSTRAP",
    "RUSTFLAGS",
    "RUSTDOCFLAGS",
    "RUSTC",
    "RUSTDOC",
    "CARGO_BUILD_RUSTFLAGS",
    "CARGO_BUILD_RUSTDOCFLAGS",
    "CARGO_BUILD_TARGET",
    "CARGO_BUILD_TARGET_DIR",
    "CARGO_TARGET_DIR",
    "CARGO_NET_OFFLINE",
];

/// Variables set for every Cargo and rustc command.
pub const PINNED_ENV: &[(&str, &str)] = &[
    ("CARGO_ENCODED_RUSTFLAGS", ""),
    ("CARGO_ENCODED_RUSTDOCFLAGS", ""),
    ("RUSTC_WRAPPER", ""),
    ("RUSTC_WORKSPACE_WRAPPER", ""),
];

/// Incoming variables that the job overrides, reported as warnings so that a
/// developer sees that the environment was ignored.
pub fn overridden_incoming_env() -> Vec<String> {
    REMOVED_ENV
        .iter()
        .copied()
        .chain(PINNED_ENV.iter().map(|(k, _)| *k))
        .filter(|k| *k != "RUSTC_BOOTSTRAP" && std::env::var_os(k).is_some_and(|v| !v.is_empty()))
        .map(str::to_string)
        .collect()
}

/// A command line with its working directory and environment changes.
#[derive(Clone, Debug)]
pub struct Cmd {
    program: OsString,
    args: Vec<OsString>,
    cwd: Option<PathBuf>,
    env: Vec<(OsString, Option<OsString>)>,
}

impl Cmd {
    pub fn new(program: impl AsRef<OsStr>) -> Cmd {
        Cmd {
            program: program.as_ref().to_os_string(),
            args: Vec::new(),
            cwd: None,
            env: Vec::new(),
        }
    }

    /// The Cargo of the running toolchain (`$CARGO` when run through Cargo).
    pub fn cargo() -> Cmd {
        let program = std::env::var_os("CARGO").unwrap_or_else(|| OsString::from("cargo"));
        Cmd::new(program).controlled_env()
    }

    /// A Cargo command that resolves dependencies: always `--frozen`.
    pub fn cargo_frozen(subcommand: &str) -> Cmd {
        Cmd::cargo().arg(subcommand).arg("--frozen")
    }

    /// rustc as Cargo would find it: the rustup proxy on `PATH`, which
    /// selects the toolchain from `rust-toolchain.toml` in the working
    /// directory or from `RUSTUP_TOOLCHAIN`.
    pub fn rustc() -> Cmd {
        Cmd::new("rustc").controlled_env()
    }

    fn controlled_env(mut self) -> Cmd {
        for key in REMOVED_ENV {
            self.env.push((OsString::from(key), None));
        }
        for (key, value) in PINNED_ENV {
            self.env
                .push((OsString::from(key), Some(OsString::from(value))));
        }
        self
    }

    pub fn arg(mut self, arg: impl AsRef<OsStr>) -> Cmd {
        self.args.push(arg.as_ref().to_os_string());
        self
    }

    pub fn args<I, S>(mut self, args: I) -> Cmd
    where
        I: IntoIterator<Item = S>,
        S: AsRef<OsStr>,
    {
        self.args
            .extend(args.into_iter().map(|a| a.as_ref().to_os_string()));
        self
    }

    pub fn cwd(mut self, dir: &Path) -> Cmd {
        self.cwd = Some(dir.to_path_buf());
        self
    }

    pub fn env(mut self, key: &str, value: impl AsRef<OsStr>) -> Cmd {
        self.env
            .push((OsString::from(key), Some(value.as_ref().to_os_string())));
        self
    }

    /// The command line for logs.
    pub fn display(&self) -> String {
        let program = Path::new(&self.program)
            .file_name()
            .map_or_else(|| self.program.to_string_lossy(), OsStr::to_string_lossy)
            .into_owned();
        std::iter::once(program)
            .chain(self.args.iter().map(|a| a.to_string_lossy().into_owned()))
            .collect::<Vec<_>>()
            .join(" ")
    }

    /// Builds the process, inside the sandbox when one is given.
    pub fn command(&self, sandbox: Option<&Sandbox>) -> Command {
        let mut command = match sandbox.and_then(Sandbox::prefix) {
            Some(prefix) => {
                let mut c = Command::new(&prefix[0]);
                c.args(&prefix[1..]).arg(&self.program);
                c
            }
            None => Command::new(&self.program),
        };
        command.args(&self.args);
        if let Some(dir) = &self.cwd {
            command.current_dir(dir);
        }
        for (key, value) in &self.env {
            match value {
                Some(v) => command.env(key, v),
                None => command.env_remove(key),
            };
        }
        command
    }

    /// Runs to completion, capturing stdout and stderr.
    pub fn output(&self, sandbox: Option<&Sandbox>) -> io::Result<Output> {
        self.command(sandbox)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .output()
    }

    /// Runs to completion, capturing stdout and stderr, but at most
    /// `timeout_secs`: a command that has not completed by then is killed
    /// (with the processes of the names in `also_kill` that work under
    /// this command's directory, for children that outlive their parent) and the result is an error naming the
    /// timeout. For tools that can hang without failing (why3find's
    /// session lock, 2026-11-02).
    pub fn output_timeout(&self, sandbox: Option<&Sandbox>, timeout_secs: u64, also_kill: &[&str]) -> io::Result<Output> {
        use std::io::Read;
        let mut child = self
            .command(sandbox)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()?;
        let mut stdout = child.stdout.take();
        let mut stderr = child.stderr.take();
        // Drain the pipes on threads so that a chatty child cannot block.
        let out_thread = std::thread::spawn(move || {
            let mut buf = Vec::new();
            if let Some(mut s) = stdout.take() {
                let _ = s.read_to_end(&mut buf);
            }
            buf
        });
        let err_thread = std::thread::spawn(move || {
            let mut buf = Vec::new();
            if let Some(mut s) = stderr.take() {
                let _ = s.read_to_end(&mut buf);
            }
            buf
        });
        let start = std::time::Instant::now();
        let status = loop {
            if let Some(status) = child.try_wait()? {
                break Some(status);
            }
            if start.elapsed().as_secs() >= timeout_secs {
                let _ = child.kill();
                let _ = child.wait();
                let under = self.cwd.clone().or_else(|| std::env::current_dir().ok());
                if let Some(under) = under {
                    for name in also_kill {
                        end_named_under(name, &under);
                    }
                }
                break None;
            }
            std::thread::sleep(std::time::Duration::from_millis(250));
        };
        let stdout = out_thread.join().unwrap_or_default();
        let stderr = err_thread.join().unwrap_or_default();
        match status {
            Some(status) => Ok(Output { status, stdout, stderr }),
            None => Err(io::Error::new(
                io::ErrorKind::TimedOut,
                format!("`{}` did not complete within {timeout_secs} s and was killed", self.display()),
            )),
        }
    }

    /// Runs to completion, capturing stdout and passing stderr through.
    pub fn output_stdout(&self, sandbox: Option<&Sandbox>) -> io::Result<Output> {
        self.command(sandbox)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::inherit())
            .output()
    }

    /// Runs to completion with output passed through; returns success.
    pub fn status(&self, sandbox: Option<&Sandbox>) -> io::Result<bool> {
        Ok(self
            .command(sandbox)
            .stdin(Stdio::null())
            .status()?
            .success())
    }
}

/// Runs a command and returns its stdout as text, or an error message that
/// includes stderr.
pub fn stdout_of(cmd: &Cmd) -> Result<String, String> {
    let out = cmd
        .output(None)
        .map_err(|e| format!("cannot run `{}`: {e}", cmd.display()))?;
    if out.status.success() {
        Ok(String::from_utf8_lossy(&out.stdout).into_owned())
    } else {
        Err(format!(
            "`{}` failed ({}): {}",
            cmd.display(),
            out.status,
            String::from_utf8_lossy(&out.stderr).trim()
        ))
    }
}

/// The working directory of process `pid`, where the system tells it.
fn cwd_of(pid: u32) -> Option<std::path::PathBuf> {
    if let Ok(p) = std::fs::read_link(format!("/proc/{pid}/cwd")) {
        return Some(p);
    }
    let out = Command::new("lsof").args(["-a", "-p", &pid.to_string(), "-d", "cwd", "-Fn"]).output().ok()?;
    String::from_utf8_lossy(&out.stdout).lines().find_map(|l| l.strip_prefix('n').map(std::path::PathBuf::from))
}

/// The processes whose command line contains `name` and whose working
/// directory is `under` or below it, this process excluded.
pub fn named_under(name: &str, under: &std::path::Path) -> Vec<u32> {
    let under = under.canonicalize().unwrap_or_else(|_| under.to_path_buf());
    let Ok(out) = Command::new("ps").args(["-axo", "pid=,command="]).output() else { return vec![] };
    let me = std::process::id();
    String::from_utf8_lossy(&out.stdout)
        .lines()
        .filter_map(|l| {
            let l = l.trim_start();
            let (pid, command) = l.split_once(' ')?;
            let pid: u32 = pid.parse().ok()?;
            (pid != me && command.contains(name)).then_some(pid)
        })
        .filter(|pid| cwd_of(*pid).is_some_and(|d| d.canonicalize().unwrap_or(d).starts_with(&under)))
        .collect()
}

/// Ends the processes of `named_under(name, under)`: what an earlier run
/// of this tree's own left behind. Until 2026-12-21 this was `pkill -f
/// <name>`, which also ended the runs of other trees and other sessions
/// (audit of 2026-12-20, M9).
pub fn end_named_under(name: &str, under: &std::path::Path) {
    for pid in named_under(name, under) {
        let _ = Command::new("kill").arg(pid.to_string()).status();
    }
}

#[cfg(test)]
mod end_named_tests {
    use super::*;

    #[test]
    fn only_the_processes_under_the_directory_are_ended() {
        let base = std::env::temp_dir().join(format!("xtask-end-named-{}", std::process::id()));
        let (mine, other) = (base.join("mine"), base.join("other"));
        std::fs::create_dir_all(&mine).unwrap();
        std::fs::create_dir_all(&other).unwrap();
        let mark = format!("xtask-end-named-mark-{}", std::process::id());
        let spawn = |dir: &std::path::Path| Command::new("sh").args(["-c", &format!("sleep 30; : {mark}")]).current_dir(dir).spawn().unwrap();
        let (mut a, mut b) = (spawn(&mine), spawn(&other));
        std::thread::sleep(std::time::Duration::from_millis(300));
        assert_eq!(named_under(&mark, &mine), vec![a.id()]);
        end_named_under(&mark, &mine);
        let _ = a.wait();
        assert!(named_under(&mark, &mine).is_empty());
        assert_eq!(named_under(&mark, &other), vec![b.id()], "a process of another directory is left running");
        let _ = b.kill();
        let _ = b.wait();
        let _ = std::fs::remove_dir_all(&base);
    }
}
