//! The Z3 session (task 21.1; design, Solver_Driver; Spikes 2 and 3).
//!
//! One [`Z3Session`] drives one Z3 process (`z3 -smt2 -in`) over SMT-LIB2
//! for one query. Every Check runs in a fresh context: `(reset)`, the
//! options of [`smt::header`] with the Solver_Seed, and the whole query sent
//! again at base level, never inside `push` (Spike 3). Around the check
//! command:
//!
//! ```text
//! (get-info :all-statistics)          ; rlimit-count before
//! (set-option :rlimit N)              ; only with a Resource_Limit
//! (check-sat-assuming (L1 L2 …))      ; the enabled Labels
//! (set-option :rlimit 0)              ; only with a Resource_Limit
//! (get-info :all-statistics)          ; rlimit-count after
//! (get-unsat-core)                    ; unsat, Initial_Check only
//! (get-info :reason-unknown)          ; unknown
//! ```
//!
//! Resources consumed are the `rlimit-count` difference across the check
//! command (Spike 2); a Check that hit its limit has consumed exactly the
//! limit. An `unknown` verdict is classified by [`smt::classify_reason`].
//! An `(error …)` answer, unexpected output, or a process that exits or
//! cannot be written to gives `solver_error`, and the process is restarted
//! for the next Check.
//!
//! Each [`SolverSession::interrupt_handle`] call returns a fresh
//! [`InterruptHandle`] that stops the Check in flight, or the next Check
//! when none runs (task 21.2, [`crate::interrupt`]). A stopped Check returns
//! `Stopped`; its `resources_consumed` is the measured `rlimit-count`
//! difference when Z3 answered the interrupt, and 0 when the process had to
//! be killed, which leaves the count unmeasured. The session stays usable:
//! the next Check runs on the same process, or on a new one after a kill.
//!
//! **Fork mode** ([`Z3Provider::forking`]). The process is `z3fork`
//! (`fork-helper/` in this crate) instead of `z3`. The options and the query
//! are sent once per process; each Check is `(verus-cov-fork)`, the commands
//! above from the first statistics on, and `(verus-cov-exit)`, and runs in a
//! fork of the process as it was after reading the query. A Check's result
//! still depends only on its query, Labels, limit and seed, and the query is
//! parsed once instead of once per Check. A Check with another seed starts a
//! new process.
//!
//! **Plain Checks** (Requirement 7.11). Z3 proves some queries only when it
//! is not asked for unsat cores and reads the Hypotheses without their
//! guards: with cores on, or with the Labels as assumptions, it runs without
//! the simplifications of its non-incremental solver, and gives up
//! (`incomplete`) on a goal the unlabelled Verus run proves. When the
//! Initial_Check of a query returns sat, unknown or incomplete, the session runs it again
//! as a plain Check: the options of [`smt::plain_header`], the query with
//! every enabled Label *defined* as `true` ([`smt::plain_script`]), and
//! `(check-sat)`. If that is unsat, the Initial_Check is unsat with every
//! Label as its core (Z3 was not asked for one), and every later Check of
//! that query, in this session and in any other of the provider and its
//! forks, is a plain Check. A plain Check sends the query again each time;
//! in fork mode it runs in a fork of a process that has read the options
//! only. Its result depends only on its query, Labels, limit and seed.

use crate::interrupt::StopControl;
use crate::smt::{self, ProtocolError, Verdict};
use std::collections::BTreeSet;
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{ChildStdin, ChildStdout, Command, Stdio};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use verus_cov_core::driver_api::QueryAccess;
use verus_cov_core::solver_api::{
    CheckOutcome, InterruptHandle, LabelSet, QueryError, QueryRef, SmtQuery, SolverProvider,
    SolverSession,
};
use verus_cov_model::check::CheckResult;
use verus_cov_model::defaults::MAXIMUM_RESOURCE_LIMIT;

/// Opens one [`Z3Session`] per query, with the query text from the
/// Verus_Driver's [`QueryAccess`]. It forks, so the Core_Analyzer can check
/// several obligations at once.
pub struct Z3Provider<'q> {
    z3_path: PathBuf,
    queries: &'q (dyn QueryAccess + Sync),
    fork_mode: bool,
    plain: PlainQueries,
}

/// The obligations whose queries take plain Checks (module documentation),
/// shared by a provider, its forks and their sessions.
type PlainQueries = Arc<Mutex<BTreeSet<String>>>;

impl<'q> Z3Provider<'q> {
    /// A provider that runs the Z3 executable at `z3_path`: the one the
    /// preflight found and passed to Verus (Spike 7).
    pub fn new(z3_path: impl Into<PathBuf>, queries: &'q (dyn QueryAccess + Sync)) -> Self {
        Self {
            z3_path: z3_path.into(),
            queries,
            fork_mode: false,
            plain: PlainQueries::default(),
        }
    }

    /// A provider that runs the `z3fork` helper at `z3fork_path` in fork
    /// mode (module documentation).
    pub fn forking(z3fork_path: impl Into<PathBuf>, queries: &'q (dyn QueryAccess + Sync)) -> Self {
        Self {
            z3_path: z3fork_path.into(),
            queries,
            fork_mode: true,
            plain: PlainQueries::default(),
        }
    }
}

impl SolverProvider for Z3Provider<'_> {
    fn open(&mut self, query: QueryRef<'_>) -> Result<Box<dyn SolverSession>, QueryError> {
        let text = self.queries.query(query)?;
        let mut session = if self.fork_mode {
            Z3Session::start_forking(&self.z3_path, text)?
        } else {
            Z3Session::start(&self.z3_path, text)?
        };
        // The queries of one obligation share the choice.
        session.plain = match query {
            QueryRef::Obligation(ob) | QueryRef::ExternalUse(ob) => {
                Some((ob.to_string(), Arc::clone(&self.plain)))
            }
            QueryRef::Precondition(_) => None,
        };
        Ok(Box::new(session))
    }

    /// Another provider over the same Z3 and queries: each of its sessions
    /// runs its own Z3 process, and a Check's result depends only on its
    /// query, Labels, limit and seed (Spike 3).
    fn fork(&self) -> Option<Box<dyn SolverProvider + Send + '_>> {
        Some(Box::new(Z3Provider {
            z3_path: self.z3_path.clone(),
            queries: self.queries,
            fork_mode: self.fork_mode,
            plain: Arc::clone(&self.plain),
        }))
    }
}

/// The pipes of a running Z3 process.
struct Pipes {
    stdin: ChildStdin,
    stdout: BufReader<ChildStdout>,
}

/// Why a Check could not finish.
enum Failure {
    Protocol(ProtocolError),
    /// The process exited, was killed, or could not be written to.
    Io(String),
    /// A stop was requested before the check command was sent.
    Stopped,
}

impl From<ProtocolError> for Failure {
    fn from(e: ProtocolError) -> Self {
        Failure::Protocol(e)
    }
}

/// A session over one query with one Z3 process.
pub struct Z3Session {
    z3_path: PathBuf,
    query: SmtQuery,
    /// Owns the process; shared with the interrupt handles.
    control: StopControl,
    pipes: Option<Pipes>,
    /// The last failure, for diagnosis; the Check result is `solver_error`.
    last_failure: Option<String>,
    /// The process is `z3fork` and each Check runs in a fork of it.
    fork_mode: bool,
    /// Fork mode: the seed the process has read the query with.
    loaded: Option<u32>,
    /// Fork mode: the seed the process has read the options of a plain
    /// Check with, and nothing else.
    plain_loaded: Option<u32>,
    /// The obligation of the query and the provider's plain queries; `None`
    /// for a session that takes no plain Checks.
    plain: Option<(String, PlainQueries)>,
}

impl Z3Session {
    /// Start Z3 for `query`.
    ///
    /// # Errors
    /// [`QueryError::Unavailable`] when a Label of the query cannot be
    /// written as an SMT-LIB symbol, [`QueryError::SolverStart`] when the
    /// process cannot be started.
    pub fn start(z3_path: &Path, query: SmtQuery) -> Result<Self, QueryError> {
        if let Some(bad) = query.labels.iter().find(|l| smt::symbol(l).is_none()) {
            return Err(QueryError::Unavailable {
                reason: format!("Label {bad} cannot be written as an SMT-LIB symbol"),
            });
        }
        let mut session = Self {
            z3_path: z3_path.to_owned(),
            query,
            control: StopControl::new(),
            pipes: None,
            last_failure: None,
            fork_mode: false,
            loaded: None,
            plain_loaded: None,
            plain: None,
        };
        session
            .spawn()
            .map_err(|reason| QueryError::SolverStart { reason })?;
        Ok(session)
    }

    /// [`Z3Session::start`] in fork mode: `z3fork_path` is the `z3fork`
    /// helper (module documentation).
    ///
    /// # Errors
    /// As [`Z3Session::start`].
    pub fn start_forking(z3fork_path: &Path, query: SmtQuery) -> Result<Self, QueryError> {
        let mut session = Self::start(z3fork_path, query)?;
        session.fork_mode = true;
        Ok(session)
    }

    /// The reason of the last `solver_error`, if any.
    pub fn last_failure(&self) -> Option<&str> {
        self.last_failure.as_deref()
    }

    fn spawn(&mut self) -> Result<(), String> {
        let mut child = Command::new(&self.z3_path)
            .args(["-smt2", "-in"])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|e| format!("{}: {e}", self.z3_path.display()))?;
        let stdin = child.stdin.take().expect("piped");
        let stdout = BufReader::new(child.stdout.take().expect("piped"));
        self.control.set_child(child);
        self.pipes = Some(Pipes { stdin, stdout });
        Ok(())
    }

    /// Kill and reap the process; the next Check starts a new one.
    fn stop_process(&mut self) {
        self.pipes = None;
        self.loaded = None;
        self.plain_loaded = None;
        self.control.stop_process();
    }

    /// Send `commands` and read the answer up to the sentinel.
    fn send(&mut self, commands: &str) -> Result<Vec<String>, Failure> {
        let pipes = self
            .pipes
            .as_mut()
            .ok_or_else(|| Failure::Io("no Z3 process".into()))?;
        let text = format!("{commands}\n{}\n", smt::echo_sentinel());
        pipes
            .stdin
            .write_all(text.as_bytes())
            .and_then(|()| pipes.stdin.flush())
            .map_err(|e| Failure::Io(format!("writing to Z3: {e}")))?;
        let mut out = Vec::new();
        loop {
            let mut line = String::new();
            let n = pipes
                .stdout
                .read_line(&mut line)
                .map_err(|e| Failure::Io(format!("reading from Z3: {e}")))?;
            if n == 0 {
                return Err(Failure::Io("Z3 exited".into()));
            }
            let line = line.trim_end_matches(['\n', '\r']);
            if line == smt::SENTINEL {
                return Ok(out);
            }
            out.push(line.to_owned());
        }
    }

    fn silent(&mut self, commands: &str) -> Result<(), Failure> {
        let out = self.send(commands)?;
        Ok(smt::expect_silent(&out)?)
    }

    fn rlimit_count(&mut self) -> Result<u64, Failure> {
        let out = self.send(smt::STATISTICS)?;
        Ok(smt::parse_rlimit_count(&out)?)
    }

    /// One Check on the running process; the duration is filled in by the
    /// caller.
    fn run(
        &mut self,
        core_requested: bool,
        plain: bool,
        enabled: &LabelSet,
        rlimit: Option<u64>,
        seed: u32,
    ) -> Result<CheckOutcome, Failure> {
        // Fork mode: a process serves the Checks of one kind and one seed.
        let other_kind = if plain {
            self.loaded.is_some() || self.plain_loaded.is_some_and(|s| s != seed)
        } else {
            self.plain_loaded.is_some() || self.loaded.is_some_and(|s| s != seed)
        };
        if self.fork_mode && other_kind {
            self.stop_process();
        }
        if self.pipes.is_none() {
            self.spawn().map_err(Failure::Io)?;
        }
        if plain {
            let script = smt::plain_script(&self.query.script, enabled).ok_or_else(|| {
                ProtocolError("the query does not declare a Label on a line of its own".into())
            })?;
            if self.fork_mode {
                if self.plain_loaded.is_none() {
                    // the helper sets these before it creates its context
                    self.silent(&format!(
                        "{}\n{}",
                        smt::plain_header(seed),
                        smt::leading_options(&self.query.script)
                    ))?;
                    self.plain_loaded = Some(seed);
                }
                self.silent(smt::FORK)?;
            } else {
                self.silent(smt::RESET)?;
                self.silent(&smt::plain_header(seed))?;
            }
            self.silent(&script)?;
        } else if self.fork_mode {
            if self.loaded.is_none() {
                self.silent(&smt::header(seed))?;
                let script = self.query.script.clone();
                self.silent(&script)?;
                self.loaded = Some(seed);
            }
            self.silent(smt::FORK)?;
        } else {
            self.silent(smt::RESET)?;
            self.silent(&smt::header(seed))?;
            let script = self.query.script.clone();
            self.silent(&script)?;
        }

        let before = self.rlimit_count()?;
        if let Some(n) = rlimit {
            self.silent(&smt::set_rlimit(n))?;
        }
        if self.control.enter_solving().is_err() {
            if self.fork_mode {
                // end the fork, so that the process is as before the Check
                self.silent(smt::FORK_EXIT)?;
            }
            return Err(Failure::Stopped);
        }
        let command = if plain {
            smt::check_command(&LabelSet::new())
        } else {
            smt::check_command(enabled)
        };
        let answer = self.send(&command);
        let stop_requested = self.control.leave_solving();
        let verdict = smt::parse_verdict(&answer?)?;
        if rlimit.is_some() {
            self.silent(smt::CLEAR_RLIMIT)?;
        }
        let after = self.rlimit_count()?;
        let consumed = after
            .checked_sub(before)
            .ok_or_else(|| ProtocolError(format!("rlimit-count went down: {before} to {after}")))?;

        let mut core = None;
        let result = match verdict {
            Verdict::Sat => CheckResult::Sat,
            Verdict::Unsat => {
                if core_requested && plain {
                    // Z3 was not asked: every enabled Label.
                    core = Some(enabled.clone());
                } else if core_requested {
                    // Z3's core also lists the query's named assertions, such
                    // as the Verus prelude's `prelude_axiom_array_index`.
                    // They are asserted in every Check, so the enabled Labels
                    // of the core are a core on their own.
                    let named = smt::parse_core(&self.send(smt::GET_CORE)?)?;
                    core = Some(named.into_iter().filter(|l| enabled.contains(l)).collect());
                }
                CheckResult::Unsat
            }
            // Z3's answer to the SIGINT; its reason may read like a hit
            // limit (`canceled`), so it is not asked for.
            Verdict::Unknown if stop_requested => CheckResult::Stopped,
            // A limit used up is exceeded whatever the reason says: Z3 4.16
            // reports `(incomplete quantifiers)` when the limit runs out in
            // its final check.
            Verdict::Unknown if rlimit.is_some_and(|limit| consumed >= limit) => {
                CheckResult::ResourceLimitExceeded
            }
            Verdict::Unknown => {
                smt::classify_reason(&smt::parse_reason(&self.send(smt::GET_REASON)?)?)
            }
        };
        if self.fork_mode {
            self.silent(smt::FORK_EXIT)?;
        }
        let resources_consumed = match (result, rlimit) {
            (CheckResult::ResourceLimitExceeded, Some(limit)) => limit,
            _ => consumed,
        };
        Ok(CheckOutcome {
            result,
            core,
            resources_consumed,
            duration: Duration::ZERO,
        })
    }

    fn check(
        &mut self,
        core_requested: bool,
        enabled: &LabelSet,
        rlimit: Option<u64>,
        seed: u32,
    ) -> CheckOutcome {
        let outcome = |result, duration| CheckOutcome {
            result,
            core: None,
            resources_consumed: 0,
            duration,
        };
        // Z3 reads a limit of 0 as no limit, and takes one past 2^32 modulo
        // 2^32; a computed limit is neither.
        let refused = match rlimit {
            Some(0) => Some("a Resource_Limit of 0"),
            Some(n) if n > MAXIMUM_RESOURCE_LIMIT => {
                Some("a Resource_Limit above Z3's largest, 4294967295")
            }
            _ if !enabled.is_subset(&self.query.labels) => {
                Some("an enabled Label the query does not declare")
            }
            _ => None,
        };
        if let Some(reason) = refused {
            self.last_failure = Some(reason.into());
            return outcome(CheckResult::SolverError, Duration::ZERO);
        }
        // A stop requested while no Check ran stops this one at once.
        if self.control.begin_check().is_err() {
            return outcome(CheckResult::Stopped, Duration::ZERO);
        }
        let start = Instant::now();
        let known_plain = self
            .plain
            .as_ref()
            .is_some_and(|(ob, set)| set.lock().expect("no panic holds it").contains(ob));
        let mut result = self.run(core_requested, known_plain, enabled, rlimit, seed);
        // An Initial_Check on which Z3 gave up inside its limit: once more,
        // plain. One that used its limit up is left: its plain Checks would
        // each cost as much, and take the Time_Budget from the other goals
        // (measured: one such goal, 48 Labels, used a 20-minute budget).
        let retry = core_requested
            && !known_plain
            && self.plain.is_some()
            && !enabled.is_empty()
            && matches!(
                &result,
                Ok(o) if matches!(
                    o.result,
                    CheckResult::Sat | CheckResult::Incomplete | CheckResult::Unknown
                )
            );
        if retry && let Ok(o) = self.run(true, true, enabled, rlimit, seed) {
            if o.result.is_unsat()
                && let Some((ob, set)) = &self.plain
            {
                set.lock().expect("no panic holds it").insert(ob.clone());
            }
            if o.result.is_unsat() || o.result == CheckResult::Stopped {
                result = Ok(o);
            }
        }
        let stop_requested = self.control.end_check();
        let duration = start.elapsed();
        match result {
            // Completed, an interrupt Z3 answered included: its verdict is
            // `Stopped` with the resources it measured.
            Ok(mut o) => {
                o.duration = duration;
                o
            }
            // Stopped before the check command; the process is untouched.
            Err(Failure::Stopped) => outcome(CheckResult::Stopped, duration),
            Err(failure) => {
                self.stop_process();
                if stop_requested {
                    // The process was killed, or died of a SIGINT that came
                    // before Z3 started solving.
                    return outcome(CheckResult::Stopped, duration);
                }
                self.last_failure = Some(match failure {
                    Failure::Protocol(e) => e.0,
                    Failure::Io(e) => e,
                    Failure::Stopped => unreachable!("handled above"),
                });
                outcome(CheckResult::SolverError, duration)
            }
        }
    }
}

impl SolverSession for Z3Session {
    fn initial_check(&mut self, rlimit: Option<u64>, seed: u32) -> CheckOutcome {
        let all = self.query.labels.clone();
        self.check(true, &all, rlimit, seed)
    }

    fn check_with_labels(
        &mut self,
        enabled: &LabelSet,
        rlimit: Option<u64>,
        seed: u32,
    ) -> CheckOutcome {
        self.check(false, enabled, rlimit, seed)
    }

    fn interrupt_handle(&self) -> InterruptHandle {
        self.control.handle()
    }

    fn core_is_every_label(&self) -> bool {
        self.plain
            .as_ref()
            .is_some_and(|(ob, set)| set.lock().expect("no panic holds it").contains(ob))
    }
}

impl Drop for Z3Session {
    fn drop(&mut self) {
        self.stop_process();
    }
}
