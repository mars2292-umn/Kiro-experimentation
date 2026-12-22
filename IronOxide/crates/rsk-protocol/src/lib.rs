//! The Protocol_Checker (Component F, task 21.1; R38.2, R38.3, R38.5,
//! R38.6, R41.1): a global Protocol in a Scribble-like text, its
//! well-formedness, its projection onto every role (the local types the
//! typestate APIs of task 21.3 are generated from), and the bound `k` on
//! the messages in transit on every directed channel, found by exploring
//! every interleaving of the roles' local types over asynchronous
//! channels.
//!
//! # Syntax
//!
//! ```text
//! rec Loop {
//!     choice at ctl {
//!         Fix(u32): ctl -> sink;
//!         Ack(u32): sink -> ctl;
//!         continue Loop;
//!     } or {
//!         Stop(u32): ctl -> sink;
//!         end;
//!     }
//! }
//! ```
//!
//! A statement is a message `Label(Type): from -> to;` (the type may be
//! absent: `Label(): a -> b;`), a `choice at Role { .. } or { .. }` with two
//! or more branches each starting with a message from the choosing role to
//! one same receiver under distinct labels, a `rec Name { .. }` with
//! `continue Name;` inside it (guarded by at least one message on every
//! path), or `end;`. A block ends with `end`, `continue`, a `choice`, or a
//! `rec`.
//! The words `end`, `continue`, `rec`, `choice`, `at` and `or` are
//! reserved: none is a role, a label or a `rec` name.
//!
//! # What the theory gives and where this checker deviates (R38.6, R61)
//!
//! Projection and merge are the standard ones of multiparty session types
//! (the full merge of external choices, as Scribble implements it). The
//! bound differs on purpose from the theory's:
//! k-multiparty compatibility (Lange and Yoshida) asks for a `k` under which
//! *some* k-bounded execution fires every send, an existential bound that
//! proves safety for unbounded channels. The Kernel's channels are finite
//! and a full one is a reported fault (R40.5), so this checker computes the
//! *universal* bound: the largest occupancy any interleaving of the local
//! types reaches, with every send enabled whenever its role's local type
//! allows it. A Protocol whose fastest sender can outrun its receiver
//! without a message back (`rec X { M: a -> b; continue X }`) has no such
//! bound and is rejected against the declared capacity (R41.1); a
//! request-response loop has `k = 1` each way. The exploration also checks
//! what k-MC checks: no deadlock, no orphan message, no unspecified
//! reception, over every interleaving within the declared capacity.
//!
//! No comparison with another checker is made (the one the design first
//! named is purely a research prototype; dropped 2026-12-11): the
//! evidence for Property 20 is the agreement, over generated
//! Protocols, between the synchronous traces of the global type and those
//! of the product of its projections (`tests/property20.rs`).
//!
//! # Deadlock freedom (R41.3, task 21.6)
//!
//! The exploration is untrusted; its visited set is checked by
//! `progress::certify`, verified in Verus: the set contains the initial
//! configuration, is closed under every operation the local types enable,
//! holds no channel over the capacity, and has no configuration in which a
//! non-empty set of roles each awaits a message only another role of the
//! set can send. `progress::theorem_r41_3` derives from that certificate
//! the property for every run of the product. The assumptions connecting
//! the product to an Application are in the Verification_Plan (5.15).

#![forbid(unsafe_code)]
#![cfg_attr(not(verus_keep_ghost), allow(unused_imports))]

pub mod ast;
pub mod check;
pub mod explore;
pub mod parse;
pub mod compose;
pub mod progress;
pub mod api;
pub mod theory;
pub mod multiparty;
pub mod parse_v;
pub mod lex_v;

pub use ast::{Branch, Global, Local, Message};
pub use check::{project, well_formed};
pub use explore::{explore, Channel, Exploration};
pub use theory::{accept_two_role, flatten_two};
pub use multiparty::{accept_multiparty, flatten_n};
pub use progress::explore_system;

/// The result of checking a Protocol for one Endpoint.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Checked {
    pub global: Global,
    /// (role, its local type), in the declared roles' order.
    pub locals: Vec<(String, Local)>,
    /// The bound of every directed channel the Protocol uses.
    pub channels: Vec<Channel>,
    /// The largest bound over the channels (0 for a Protocol with no message).
    pub k: u32,
    /// The configurations of the product of the projections, each certified
    /// by the verified check of `progress` (task 21.6, R41.3): the length
    /// of the list that check was given (`progress::certify`), for a
    /// Protocol of two roles or more.
    pub configurations: usize,
    /// The roles' states from the verified flattening (A-P1, 2026-11-09;
    /// R38.4, 2026-11-21): per role in the declared order, what each state
    /// of its table offers (`api::flatten_two_api`, `api::flatten_n_api`,
    /// which prove `api::role_api`: the kind, the peer, the labels in the
    /// projection's order and the state each leads to are the local
    /// type's), state 0 the head of its projection.
    pub tables: Vec<Vec<api::StateOps>>,
    /// The automaton's transitions over those tables (`flattens`,
    /// `flattens_n`): the Generator's role modules are rendered from them.
    pub trans: Vec<progress::Trans>,
    /// The labels in the numbering of the verified conversion (`to_theory`:
    /// by first appearance), the label word of a message.
    pub labels: Vec<String>,
}

/// Why a Protocol is rejected (R38.5): the rule and the offending
/// interaction, in words.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProtocolError {
    /// `R38.2`, `R38.3`, `R38.5`, or `R41.1`.
    pub rule: &'static str,
    pub message: String,
}

impl std::fmt::Display for ProtocolError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "[{}] {}", self.rule, self.message)
    }
}

/// The bound of each directed channel from the verified exploration's
/// list (`progress::channel_bounds`: every listed, hence every reachable,
/// configuration holds at most that many messages on the channel, and a
/// bound above zero is attained), compared one by one with the explorer's
/// (the audit of 2026-12-05, finding 82: until then only the largest of
/// the explorer's values was compared with the verified bound, and the
/// explorer's own values were returned). A channel is listed when its
/// bound is above zero: a message travels on it in some reachable
/// configuration, and on no other channel in any.
fn verified_channel_bounds(roles: &[&str], list: &Vec<progress::Config>, explored: &[Channel]) -> Result<Vec<Channel>, ProtocolError> {
    let n = roles.len();
    let ks = progress::channel_bounds(list, n * n);
    let mut channels = Vec::new();
    for from in 0..n {
        for to in 0..n {
            let k = ks[from * n + to] as u32;
            let theirs = explored.iter().find(|c| c.from == roles[from] && c.to == roles[to]).map(|c| c.k).unwrap_or(0);
            if k != theirs {
                return Err(ProtocolError { rule: "R41.1", message: format!("the verified exploration bounds the channel from `{}` to `{}` at {k} message(s) in transit, the explorer at {theirs}; the two disagree", roles[from], roles[to]) });
            }
            if k > 0 {
                channels.push(Channel { from: roles[from].to_string(), to: roles[to].to_string(), k });
            }
        }
    }
    channels.sort_by(|a, b| (a.from.as_str(), a.to.as_str()).cmp(&(b.from.as_str(), b.to.as_str())));
    Ok(channels)
}

/// Parses, checks, projects, and bounds a Protocol for an Endpoint whose
/// roles are `roles` and whose channels hold `capacity` messages each
/// (R22.7: the Generator rejects the Endpoint on `Err`).
pub fn check_protocol(text: &str, roles: &[&str], capacity: u32) -> Result<Checked, ProtocolError> {
    let global = parse::parse(text).map_err(|m| ProtocolError { rule: "R38.2", message: m })?;
    well_formed(&global, roles)?;
    let mut locals = Vec::new();
    for r in roles {
        locals.push(((*r).to_string(), project(&global, r)?));
    }
    let exploration = explore(&locals, capacity)?;
    // The verified conversion reads a choice's sender from `at` and its
    // receiver from the first branch (`theory::gconv`); that every branch
    // is such a message is decided here by verified code (the audit of
    // 2026-12-05, finding 83), not left to the structural checks above,
    // which refuse the same Protocols: a refusal here is a discrepancy.
    if !theory::choice_shaped_x(&global) {
        return Err(ProtocolError { rule: "R38.5", message: "a choice has a branch that is not a message from the choosing role to the receiver of its first branch (theory::choice_shaped), which the structural checks accepted; the two disagree".into() });
    }
    let mut verified_tables: Vec<Vec<api::StateOps>> = Vec::new();
    let mut verified_trans: Vec<progress::Trans> = Vec::new();
    let mut verified_labels: Vec<String> = Vec::new();
    let mut verified_channels: Option<Vec<Channel>> = None;
    let mut verified_configurations: Option<usize> = None;
    if roles.len() == 2 {
        // The general theorem's hypothesis for two roles (theory.rs,
        // `theorem_two_role_progress`): the structural acceptance decided
        // by the verified `accept_two_role` over the verified conversion
        // `theory::to_theory` of the parsed type (roles by position, labels
        // by first appearance, recursion in de Bruijn form). The
        // structural checks above accept exactly these Protocols, so a
        // refusal here is a discrepancy, reported as such.
        let (ge, _labels) = theory::to_theory(&global, roles);
        if !theory::accept_two_role(&ge) {
            return Err(ProtocolError { rule: "R41.3", message: "the Protocol passes the structural checks but not the verified two-role acceptance (theory::wf2_exec); the two disagree".into() });
        }
        // The verified chain from the syntax to the automaton (2026-11-09):
        // the flattening of the projections (`theory::flatten_two`, which
        // establishes `flattens`) and the exploration of the automaton
        // (`progress::explore_system`, which establishes the certificate
        // and the bound k). The untrusted explorer above remains the
        // diagnosis and the cross-check: its bound must agree.
        let Some((sys, apis)) = api::flatten_two_api(&ge, capacity as usize) else {
            return Err(ProtocolError { rule: "R41.3", message: "the verified flattening of the projections refused the Protocol (a state table beyond its bound, an inadmissible entry, or an index overflow)".into() });
        };
        verified_tables = apis;
        verified_trans = sys.trans.iter().map(|t| progress::Trans { role: t.role, from: t.from, send: t.send, peer: t.peer, label: t.label, to: t.to }).collect();
        verified_labels = _labels;
        let Some((list, verified_k)) = progress::explore_system(&sys) else {
            return Err(ProtocolError { rule: "R41.3", message: "the verified exploration of the automaton refused the Protocol (a waiting set, a channel over the capacity, or more configurations than its bound) where the explorer accepted it; the two disagree".into() });
        };
        if verified_k as u32 != exploration.channels.iter().map(|c| c.k).max().unwrap_or(0) {
            return Err(ProtocolError { rule: "R41.1", message: format!("the verified exploration bounds the channels at {verified_k} message(s) in transit, the explorer at {}; the two disagree", exploration.channels.iter().map(|c| c.k).max().unwrap_or(0)) });
        }
        if !progress::certify(&sys, &list) {
            return Err(ProtocolError { rule: "R41.3", message: "the certificate check refused the verified exploration's own list; the two disagree".into() });
        }
        verified_channels = Some(verified_channel_bounds(roles, &list, &exploration.channels)?);
        verified_configurations = Some(list.len());
        // The certificate's two further clauses (2026-12-04,
        // `progress::theorem_clean`): no reachable configuration has a
        // message for a role that has finished, and none an oldest message
        // no receive of the awaiting role's state takes.
        if !progress::certify_clean(&sys, &list) {
            return Err(ProtocolError { rule: "R38.5", message: "a reachable configuration of the automaton has an orphan message (a message for a role that has finished) or an unexpected reception (an oldest message no receive of the role's state takes)".into() });
        }
    }
    if roles.len() >= 3 {
        // The multiparty theorem's hypothesis (multiparty.rs,
        // `theorem_multiparty_progress`, 2026-11-09): the acceptance
        // conditions over the syntax (`acceptn`: well formed and projectable
        // onto every role with the full merge) decided by the verified
        // `accept_multiparty` over the verified conversion. The structural
        // checks above accept exactly these Protocols (the one difference,
        // a recursion a role takes no part in, is `end` for the checker and
        // the vacuous loop for the theory, both without an action), so a
        // refusal here is a discrepancy, reported as such.
        let (ge, _labels) = theory::to_theory(&global, roles);
        if !multiparty::accept_multiparty(&ge, roles.len()) {
            return Err(ProtocolError { rule: "R41.3", message: format!("the Protocol passes the structural checks but not the verified {}-role acceptance (multiparty::acceptn_exec); the two disagree", roles.len()) });
        }
        // The verified chain to the automaton for `n` roles (2026-11-09):
        // `multiparty::flatten_n` (establishing `flattens_n`, the hypothesis
        // of `theorem_multiparty_automaton`) and `progress::explore_system`
        // (the certificate and the bound k), the untrusted explorer above
        // the diagnosis and the cross-check.
        let Some((sys, apis)) = api::flatten_n_api(&ge, roles.len(), capacity as usize) else {
            return Err(ProtocolError { rule: "R41.3", message: "the verified flattening of the projections refused the Protocol (a state table beyond its bound, an inadmissible entry, or an index overflow)".into() });
        };
        verified_tables = apis;
        verified_trans = sys.trans.iter().map(|t| progress::Trans { role: t.role, from: t.from, send: t.send, peer: t.peer, label: t.label, to: t.to }).collect();
        verified_labels = _labels;
        let Some((list, verified_k)) = progress::explore_system(&sys) else {
            return Err(ProtocolError { rule: "R41.3", message: "the verified exploration of the automaton refused the Protocol (a waiting set, a channel over the capacity, or more configurations than its bound) where the explorer accepted it; the two disagree".into() });
        };
        if verified_k as u32 != exploration.channels.iter().map(|c| c.k).max().unwrap_or(0) {
            return Err(ProtocolError { rule: "R41.1", message: format!("the verified exploration bounds the channels at {verified_k} message(s) in transit, the explorer at {}; the two disagree", exploration.channels.iter().map(|c| c.k).max().unwrap_or(0)) });
        }
        if !progress::certify(&sys, &list) {
            return Err(ProtocolError { rule: "R41.3", message: "the certificate check refused the verified exploration's own list; the two disagree".into() });
        }
        verified_channels = Some(verified_channel_bounds(roles, &list, &exploration.channels)?);
        verified_configurations = Some(list.len());
        // The certificate's two further clauses (2026-12-04,
        // `progress::theorem_clean`): no reachable configuration has a
        // message for a role that has finished, and none an oldest message
        // no receive of the awaiting role's state takes.
        if !progress::certify_clean(&sys, &list) {
            return Err(ProtocolError { rule: "R38.5", message: "a reachable configuration of the automaton has an orphan message (a message for a role that has finished) or an unexpected reception (an oldest message no receive of the role's state takes)".into() });
        }
    }
    // The channels returned are the verified ones (two roles or more); the
    // explorer's were compared with them one by one.
    let channels = verified_channels.unwrap_or(exploration.channels);
    let k = channels.iter().map(|c| c.k).max().unwrap_or(0);
    // The count returned is the length of the list the verified check
    // certified (audit of 2026-12-20, low: until then it was the
    // explorer's own count, which nothing compared with that list). The
    // explorer's count remains for a Protocol of fewer than two roles,
    // for which there is no verified exploration.
    // The two counts are compared, as the bounds are: a difference is a
    // discrepancy between the explorer and the verified exploration.
    if let Some(n) = verified_configurations {
        if n != exploration.configurations {
            return Err(ProtocolError { rule: "R41.3", message: format!("the verified exploration lists {n} configuration(s), the explorer {}; the two disagree", exploration.configurations) });
        }
    }
    let configurations = verified_configurations.unwrap_or(exploration.configurations);
    Ok(Checked { global, locals, channels, k, configurations, tables: verified_tables, trans: verified_trans, labels: verified_labels })
}

