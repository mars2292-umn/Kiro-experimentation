//! rsk: the Application API (design.md "Application API"; task 5.6):
//! Resource access through `Shared::lock`, the monotonic time base
//! `now()`, and the debug console. Context types with one proxy per
//! declared Resource are generated per Task by the Generator (task 10.5);
//! until then the P1 demo constructs `Shared` values by hand.
//!
//! Every operation is a safe wrapper over the Kernel's SVC services. The
//! closure of `lock` receives `&mut T` and nothing that can wait (PR-08);
//! `lock` takes `&mut self`, so a Job cannot enter the same Resource twice
//! (R8.10); the reference cannot leave the closure (R8.6). A Task body sees
//! only its generated Context: one `Shared` proxy per declared Resource and
//! one `Signal` per Release_Signal it may raise (PR-06, R8.7), and the Job
//! wrapper requires it to return `()` (no `async` body, PR-09). The
//! compile-fail fixtures of `xtask/fixtures/api-misuse` check each rule.
#![no_std]
#![forbid(unsafe_code)]

/// The App_Declaration macro (design.md "App_Declaration and generation
/// pipeline"): validates the declaration and exports the `rsk_system!` and
/// `rsk_partition_<name>!` manifests (R21 to R24).
pub use rsk_macros::app;
/// The App_Prover's specification library (task 17.1), for Partition code
/// compiled under Creusot (`cfg(creusot)`): `#[cfg_attr(creusot,
/// rsk::creusot_std::macros::trusted)]` and the like. Absent from every
/// Flight_Build (the `creusot` feature is off).
#[cfg(feature = "creusot")]
pub use creusot_std;
#[cfg(feature = "creusot")]
#[allow(unused_imports)]
use creusot_std::{invariant::inv, std::ops::FnOnceExt};

/// The App_Prover's logical models (task 17.1): a `PerTask<T>` is viewed
/// as its current value, which `with`, `get`, and `set` relate exactly
/// (only this Task's Jobs touch it); a `Shared<T>` is viewed as the
/// Resource's invariant, a predicate on `T` (R46.4): what a Critical_Section
/// finds is any value satisfying it, and what it leaves must satisfy it.
/// Other Tasks change the value between Critical_Sections, so no stronger
/// model is sound for a Resource.
#[cfg(feature = "creusot")]
mod spec {
    use creusot_std::logic::Mapping;
    use creusot_std::prelude::*;

    impl<'a, T: 'static> View for super::PerTask<'a, T> {
        type ViewTy = T;
        #[logic(opaque)]
        fn view(self) -> T {
            dead
        }
    }

    // The gate's model is its field, known inside this crate only
    // (`open(crate)`: to a Partition crate the model is opaque and the field
    // private, so that no body can forge an open gate). The three
    // operations' contracts (closed at construction, open after `open`,
    // read by `is_open`) are proven of their bodies by the App_Prover
    // (2026-11-26, `proofs/creusot-rsk`), no longer trusted.
    impl<E> View for super::Gate<E> {
        type ViewTy = bool;
        #[logic(open(crate))]
        fn view(self) -> bool {
            self.open
        }
    }

    // A role's slot: the state it holds (2026-12-04).
    impl<'a, S: 'static> View for super::RoleSlot<'a, S> {
        type ViewTy = S;
        #[logic(opaque)]
        fn view(self) -> S {
            dead
        }
    }

    impl<'a, T: 'static> View for super::Shared<'a, T> {
        type ViewTy = Mapping<T, bool>;
        #[logic(opaque)]
        fn view(self) -> Mapping<T, bool> {
            dead
        }
    }

    // An Endpoint's model is its (Endpoint index, role) pair: the two
    // private fields, known inside this crate only (`open(crate)`). `new`
    // establishes it, proven of its body (2026-11-26, `proofs/creusot-rsk`);
    // the word-level operations' contracts name it (A-P2, `channel`).
    impl<T: super::Plain, const W: usize, V: super::Validate<T>> View for super::Endpoint<T, W, V> {
        type ViewTy = (u8, u8);
        #[logic(open(crate))]
        fn view(self) -> (u8, u8) {
            (self.id, self.role)
        }
    }
}
/// `#[rsk::bounds('label = N)]`: the Loop_Bound_Annotation of a function's
/// labelled loops (R35, PR-16).
pub use rsk_macros::bounds;
pub use rsk_kernel::arch::cm4::unsafe_module::ResourceCell;
pub use rsk_kernel::arch::cm4::unsafe_module::PeekCell;
#[cfg(not(feature = "quiet"))]
use rsk_kernel::arch::cm4::unsafe_module::hw;
use rsk_kernel::arch::cm4::unsafe_module::hw::{message_from_words, message_to_words, Words};
use rsk_kernel::arch::cm4::unsafe_module::stubs;
#[allow(unused_imports)]
use rsk_kernel::arch::cm4::entry::{ENDPOINT_FULL, ENDPOINT_OK, ENDPOINT_PEER, SVC_DMA, SVC_DMA_DISARM, SVC_LOCK, SVC_RAISE, SVC_RECV, SVC_SEND, SVC_UNLOCK, SVC_VIOLATION};
#[allow(unused_imports)]
use rsk_kernel::arch::cm4::svc_abi::*;
// Under the App_Prover this crate does not name `vstd` (2026-11-26). With
// `vstd` named here, Creusot's compiler (rustc nightly-2026-08-03) does not
// finish translating this crate: for a function of a trait implementation
// it prints the trait's path, rustc computes the map of visible paths over
// every crate this one names, and that computation does not end on `vstd`
// (observed: no end within 8 minutes, against 0.2 s with `vstd` not named;
// a scratch crate of one `Drop` implementation shows the same). The erased
// form of the `verus!` blocks needs the macro and the type of ghost
// arguments only, which `verus_builtin_macros` and `verus_builtin` have.
#[cfg(not(feature = "creusot"))]
use vstd::prelude::*;
#[cfg(feature = "creusot")]
#[allow(unused_imports)]
use verus_builtin::Tracked;
#[cfg(feature = "creusot")]
use verus_builtin_macros::verus;

verus! {

// The supervisor calls and the register read as this library's proofs see
// them (2026-11-26; `rsk_kernel::arch::cm4::svc_abi`). Each function below
// is one call of a stub of the Kernel_Unsafe_Module, whose body is inline
// assembly; its specification is trusted (`docs/proof_assumptions.toml`):
// the call issued the supervisor call of that number with those register
// values and returned what the stub makes of the reply word (`svc_ret`).
// What the Kernel's handler leaves in the reply word for such a request is
// proven on the Kernel's side (`svc_served`, of `svc_core`).

/// The evidence of one lock call's answer (2026-11-26), a ghost value with
/// no run-time form: `k_lock` hands one out with the Resource it was asked
/// for and whether the Kernel granted it, the access to a Resource's cell
/// (`cell_with_held`) requires one that says granted, and `k_unlock` takes
/// it. It cannot be copied and no verified code can make one, so the body
/// of `Shared::lock` verifies only if the cell is reached after a lock call
/// that was granted and before the unlock call of the same Resource.
#[verifier::external_body]
pub tracked struct LockHeld {
    _private: (),
}

impl LockHeld {
    /// The Resource the lock call named.
    pub uninterp spec fn resource(&self) -> u8;

    /// The Kernel granted it (the reply word was not 0).
    pub uninterp spec fn granted(&self) -> bool;
}

#[inline(always)]
#[verifier::external_body]
#[cfg_attr(feature = "creusot", creusot_std::macros::trusted)]
fn k_lock(r: u8) -> (ret: (bool, Tracked<LockHeld>))
    ensures
        exists|r1: u32, r2: u32, out: u32| #[trigger] svc_ret(SVC_LOCK, r as u32, r1, r2, out) && ret.0 == (out != 0),
        ret.1@.resource() == r,
        ret.1@.granted() == ret.0,
{
    (stubs::svc_lock(r), Tracked::assume_new())
}

#[inline(always)]
#[verifier::external_body]
#[cfg_attr(feature = "creusot", creusot_std::macros::trusted)]
fn k_unlock(r: u8, Tracked(held): Tracked<LockHeld>) -> (ok: bool)
    requires held.resource() == r, held.granted(),
    ensures exists|r1: u32, r2: u32, out: u32| #[trigger] svc_ret(SVC_UNLOCK, r as u32, r1, r2, out) && ok == (out != 0),
{
    stubs::svc_unlock(r)
}

/// A refused lock: the Job panics into its Partition's fault response
/// (PR-19) and this call does not return. Trusted: `panic!` has no model.
#[inline(always)]
#[verifier::external_body]
#[cfg_attr(feature = "creusot", creusot_std::macros::trusted)]
fn lock_refused()
    ensures false,
{
    panic!("rsk: lock refused");
}

// The three items of the Kernel_Unsafe_Module this library's generic shells
// are written over, as the proofs see them (2026-11-26). The types are
// opaque (their bodies are an `UnsafeCell` and a buffer the Kernel writes
// through a raw pointer); the trait is known by name only. Each function
// below is one call of an operation of theirs, with a trusted
// specification (`docs/proof_assumptions.toml`). None of the
// specifications makes a cell's content, a buffer's address, or what a
// buffer holds after the Kernel wrote it a function of a Rust value: they
// are relations (`words_of`, `words_read`, `words_at`) that say what one
// call returned and nothing of another.

#[verifier::external_type_specification]
#[verifier::external_body]
#[verifier::reject_recursive_types(T)]
pub struct ExResourceCell<T>(ResourceCell<T>);

#[verifier::external_type_specification]
#[verifier::external_body]
pub struct ExWords<const W: usize>(Words<W>);

#[verifier::external_trait_specification]
pub trait ExPlain: Copy {
    type ExternalTraitSpecificationFor: Plain;
}

/// The Resource whose value a cell holds (audit of 2026-12-20, low): an
/// uninterpreted function of the cell. Nothing verified gives it a value;
/// the one place that states it is the precondition of [`Shared::new`],
/// which the Generator's emission meets (`rsk-gen`, `emit.rs`: the cell
/// `R_<NAME>` of Resource `r` with the identifier `r`) and no prover checks
/// (`docs/proof_assumptions.toml`, `Shared::new`).
pub uninterp spec fn cell_resource<T>(cell: &ResourceCell<T>) -> u8;

/// `ResourceCell::with` (UJ-051: "called only by `rsk::Shared::lock` while
/// the Resource is held"): the closure is run once on the cell's value,
/// whatever that value is (other Tasks change it between Critical_Sections),
/// and its result returned. Requires the evidence of a granted lock of the
/// cell's own Resource (`cell_resource`; until the audit of 2026-12-20 the
/// evidence of any granted lock was enough).
#[inline(always)]
#[verifier::external_body]
#[cfg_attr(feature = "creusot", creusot_std::macros::trusted)]
fn cell_with_held<T, R, F: FnOnce(&mut T) -> R>(cell: &ResourceCell<T>, f: F, Tracked(held): Tracked<&LockHeld>) -> (r: R)
    requires
        held.granted(),
        held.resource() == cell_resource(cell),
        forall|v: &mut T| #[trigger] f.requires((v,)),
    ensures exists|v: &mut T| #[trigger] f.ensures((v,), r),
{
    cell.with(f)
}

/// `ResourceCell::with_unprivileged` (UJ-053, per-Task state): the closure
/// is run once on the cell's value and its result returned.
#[inline(always)]
#[verifier::external_body]
#[cfg_attr(feature = "creusot", creusot_std::macros::trusted)]
fn cell_with_own<T, R, F: FnOnce(&mut T) -> R>(cell: &ResourceCell<T>, f: F) -> (r: R)
    requires forall|v: &mut T| #[trigger] f.requires((v,)),
    ensures exists|v: &mut T| #[trigger] f.ensures((v,), r),
{
    cell.with_unprivileged(f)
}

/// `ResourceCell::peek_unprivileged` (UJ-054): a copy of the cell's value.
/// No specification: the value is the cell's content, which is not a
/// function of the reference.
#[inline(always)]
#[verifier::external_body]
#[cfg_attr(feature = "creusot", creusot_std::macros::trusted)]
fn cell_peek_own<T: Copy>(cell: &ResourceCell<T>) -> T {
    cell.peek_unprivileged()
}

/// `w` is a word buffer `message_to_words` returned for the message `m`
/// (UJ-058: the value's bytes at the start, the rest zero).
pub uninterp spec fn words_of<T, const W: usize>(m: T, w: Words<W>) -> bool;

/// `m` is a message `message_from_words` returned for a buffer the proofs
/// see as `w` (UJ-059: the buffer's first bytes as they are in memory when
/// read, which the Kernel may have written).
pub uninterp spec fn words_read<T, const W: usize>(w: Words<W>, m: T) -> bool;

/// A read of the address of a word buffer the proofs see as `w` returned
/// `a`. A relation: the address is a fact of where the buffer lies.
pub uninterp spec fn words_at<const W: usize>(w: Words<W>, a: u32) -> bool;

/// The length an Endpoint operation hands the Kernel: the buffer's bytes.
pub open spec fn payload_len<const W: usize>() -> u32 {
    (4 * W) as u32
}

/// `message_to_words`. That `4 * W` does not overflow is the layout's: a
/// value of `[u32; W]` exists.
#[inline(always)]
#[verifier::external_body]
#[cfg_attr(feature = "creusot", creusot_std::macros::trusted)]
fn to_words<T: Plain, const W: usize>(m: &T) -> (w: Words<W>)
    ensures words_of(*m, w), 4 * W <= usize::MAX,
{
    message_to_words::<T, W>(m)
}

/// `message_from_words`.
#[inline(always)]
#[verifier::external_body]
#[cfg_attr(feature = "creusot", creusot_std::macros::trusted)]
fn from_words<T: Plain, const W: usize>(w: &Words<W>) -> (m: T)
    ensures words_read(*w, m),
{
    message_from_words::<T, W>(w)
}

/// `Words::zero`; the layout's fact as for `to_words`.
#[inline(always)]
#[verifier::external_body]
#[cfg_attr(feature = "creusot", creusot_std::macros::trusted)]
fn zero_words<const W: usize>() -> (w: Words<W>)
    ensures 4 * W <= usize::MAX,
{
    Words::<W>::zero()
}

/// The address of a word buffer, for a send.
#[inline(always)]
#[verifier::external_body]
#[cfg_attr(feature = "creusot", creusot_std::macros::trusted)]
fn words_address<const W: usize>(w: &Words<W>) -> (a: u32)
    ensures words_at(*w, a),
{
    w.0.as_ptr() as usize as u32
}

/// The address of a word buffer the Kernel is about to write through, for
/// a receive. From this call on the proofs know nothing of what the buffer
/// holds (`final(w)` is unconstrained): the Kernel's write is no
/// assignment the proofs see, so the buffer's value is left open here.
#[inline(always)]
#[verifier::external_body]
#[cfg_attr(feature = "creusot", creusot_std::macros::trusted)]
fn words_address_mut<const W: usize>(w: &mut Words<W>) -> (a: u32)
    ensures words_at(*final(w), a),
{
    w.0.as_mut_ptr() as usize as u32
}

#[inline(always)]
#[verifier::external_body]
#[cfg_attr(feature = "creusot", creusot_std::macros::trusted)]
fn k_now() -> (t: u64)
    ensures exists|lo: u32, hi: u32| #[trigger] svc_ret_now(lo, hi) && t == ((hi as u64) << 32) | lo as u64,
{
    stubs::svc_now()
}

#[inline(always)]
#[verifier::external_body]
#[cfg_attr(feature = "creusot", creusot_std::macros::trusted)]
fn k_dma(i: u8, ptr: u32, len: u32) -> (ok: bool)
    ensures exists|out: u32| #[trigger] svc_ret(SVC_DMA, dma_request_word(i), ptr, len, out) && ok == (out == 0),
    no_unwind
{
    stubs::svc_dma(i, ptr, len)
}

/// The EasyDMA disarm supervisor call (R17.5; audit of 2026-12-03).
#[inline(always)]
#[verifier::external_body]
#[cfg_attr(feature = "creusot", creusot_std::macros::trusted)]
fn k_dma_disarm(i: u8, tr: Tracked<Trace>) -> (r: (bool, Tracked<Trace>))
    requires performed(tr@.calls()),
    ensures exists|r1: u32, r2: u32, out: u32| #[trigger] svc_ret(SVC_DMA_DISARM, i as u32, r1, r2, out) && r.0 == (out == 0),
        // 2026-12-21 (audit of 2026-12-20, M7): the call is the record's newest.
        r.1@.calls() == tr@.calls().push(Call::Disarm { channel: i }),
        performed(r.1@.calls()),
    opens_invariants none
    no_unwind
{
    (stubs::svc_dma_disarm(i), tr)
}

#[inline(always)]
#[verifier::external_body]
#[cfg_attr(feature = "creusot", creusot_std::macros::trusted)]
fn k_dma_write(i: u8, offset: u32, value: u32, tr: Tracked<Trace>) -> (r: (bool, Tracked<Trace>))
    requires performed(tr@.calls()),
    ensures exists|out: u32| #[trigger] svc_ret(SVC_DMA, dma_write_word(i), offset, value, out) && r.0 == (out == 0),
        // 2026-12-04: the call is the record's newest.
        r.1@.calls() == tr@.calls().push(Call::Write { channel: i, offset, value }),
        performed(r.1@.calls()),
    opens_invariants none
    no_unwind
{
    (stubs::svc_dma_write(i, offset, value), tr)
}

#[inline(always)]
#[verifier::external_body]
#[cfg_attr(feature = "creusot", creusot_std::macros::trusted)]
fn k_raise(signal: u8) -> (ok: bool)
    ensures exists|r1: u32, r2: u32, out: u32| #[trigger] svc_ret(SVC_RAISE, signal as u32, r1, r2, out) && ok == (out == 0),
{
    stubs::svc_raise(signal)
}

#[inline(always)]
#[verifier::external_body]
#[cfg_attr(feature = "creusot", creusot_std::macros::trusted)]
fn k_send(arg: u32, ptr: u32, len: u32) -> (code: u32)
    ensures svc_ret(SVC_SEND, arg, ptr, len, code),
{
    stubs::svc_send(arg, ptr, len)
}

#[inline(always)]
#[verifier::external_body]
#[cfg_attr(feature = "creusot", creusot_std::macros::trusted)]
fn k_recv(arg: u32, ptr: u32, len: u32) -> (code: u32)
    ensures svc_ret(SVC_RECV, arg, ptr, len, code),
{
    stubs::svc_recv(arg, ptr, len)
}

#[inline(always)]
#[verifier::external_body]
#[cfg_attr(feature = "creusot", creusot_std::macros::trusted)]
fn k_violation(arg: u32)
    ensures exists|r1: u32, r2: u32, out: u32| #[trigger] svc_ret(SVC_VIOLATION, arg, r1, r2, out),
{
    stubs::svc_violation(arg)
}

/// A read of the register at `addr` by this Job returned `value`.
/// Uninterpreted: the one fact the library has of a register it read.
pub uninterp spec fn reg_ret(addr: u32, value: u32) -> bool;

/// One call of the library, as a [`Trace`] records it (2026-12-04): a
/// register write through the Kernel (the EasyDMA supervisor call in its
/// register-write form), a register read, or (2026-12-21) the EasyDMA
/// disarm supervisor call.
pub ghost enum Call {
    Write { channel: u8, offset: u32, value: u32 },
    Read { addr: u32, value: u32 },
    Disarm { channel: u8 },
}

/// This Job made these calls, in this order. Uninterpreted: only the
/// trusted specifications of `trace_start`, `k_dma_write`, `k_dma_disarm` and `k_read`
/// establish it, of a trace that starts empty and gains each call as it
/// is made (R17.5: the audit's finding that `stop_issued` and
/// `stop_evidence` had no order).
pub uninterp spec fn performed(calls: Seq<Call>) -> bool;

/// The record of the calls made since a `trace_start`, a ghost value with
/// no run-time form. As `LockHeld`: no verified code can make one or
/// change one; the trusted call specifications below append to it.
#[verifier::external_body]
pub tracked struct Trace {
    _private: (),
}

impl Trace {
    /// The calls made, oldest first.
    pub uninterp spec fn calls(&self) -> Seq<Call>;
}

/// A new record: no call made yet. Trusted: the record is a ghost value
/// with no run-time form, and that no calls were made, in order, says
/// nothing of the program. The record is handed from call to call by
/// value (a value of no size), so that the App_Prover's build of this
/// crate sees plain moves.
#[inline(always)]
#[verifier::external_body]
#[cfg_attr(feature = "creusot", creusot_std::macros::trusted)]
fn trace_start() -> (t: Tracked<Trace>)
    ensures t@.calls() == Seq::<Call>::empty(), performed(t@.calls()),
    opens_invariants none
    no_unwind
{
    Tracked::assume_new()
}

#[inline(always)]
#[verifier::external_body]
#[cfg_attr(feature = "creusot", creusot_std::macros::trusted)]
fn k_read(addr: u32, tr: Tracked<Trace>) -> (r: (u32, Tracked<Trace>))
    requires performed(tr@.calls()),
    ensures reg_ret(addr, r.0),
        // 2026-12-04: the read is the record's newest.
        r.1@.calls() == tr@.calls().push(Call::Read { addr, value: r.0 }),
        performed(r.1@.calls()),
{
    (mmio::read(addr), tr)
}

} // verus!

/// The lock operation of a Resource proxy (design.md "Application API",
/// the shape RTIC uses): a lexically scoped Critical_Section whose
/// `&mut T` cannot outlive the closure (R8.6).
pub trait Mutex {
    type T;
    fn lock<R>(&mut self, f: impl FnOnce(&mut Self::T) -> R) -> R;
}

verus! {

/// The proxy of one declared Resource in a Task's Context (R8.7).
#[verifier::reject_recursive_types(T)]
pub struct Shared<'a, T: 'static> {
    cell: &'a ResourceCell<T>,
    id: u8,
}

impl<'a, T: 'static> Shared<'a, T> {
    /// The Resource's identifier in Generated_Config.
    pub closed spec fn resource(&self) -> u8 {
        self.id
    }

    /// The cell is the one of the Resource named (audit of 2026-12-20,
    /// low): every `Shared` is one of them, by the type's invariant, which
    /// `new` requires of its arguments.
    #[verifier::type_invariant]
    closed spec fn cell_named(&self) -> bool {
        cell_resource(self.cell) == self.id
    }

    /// Constructed by generated code only (PR-06): the Resource identifier
    /// is the one of Generated_Config, and the cell is that Resource's. The
    /// precondition is the Generator's to meet (its emission is not
    /// verified code): `docs/proof_assumptions.toml`.
    #[cfg_attr(feature = "creusot", creusot_std::macros::trusted)]
    pub fn new(cell: &'a ResourceCell<T>, id: u8) -> (s: Shared<'a, T>)
        requires cell_resource(cell) == id,
        ensures s.resource() == id,
    {
        Shared { cell, id }
    }

    /// Enters a Critical_Section on the Resource (R8.1), runs `f`, and
    /// exits it (R8.2). A refused lock means the type-system guarantees
    /// were bypassed; the Kernel has logged the misuse, and the Job panics
    /// into its Partition's fault response (PR-19).
    // App_Prover contract (task 17.1, trusted: the body is the Kernel's SVC
    // pair, R8.1 to R8.3): the closure runs once on the Resource's value and
    // its result is returned; the closure must be ready for any value.
    // Proven by Verus (2026-11-26): a return means that the lock call of
    // this Resource was issued and granted, that the closure was run once
    // on the cell and its result is the one returned, and that the unlock
    // call of this Resource was issued; the closure is run only with the
    // evidence of the granted lock, which the unlock call then takes
    // (`LockHeld`: the order lock, closure, unlock), and on a refusal the
    // function does not return and the closure is not run.
    #[cfg_attr(feature = "creusot", creusot_std::macros::trusted)]
    #[cfg_attr(feature = "creusot", creusot_std::macros::requires(forall<v: &mut T> inv(v) && (*self)@[*v] ==> f.precondition((v,))))]
    #[cfg_attr(feature = "creusot", creusot_std::macros::requires(forall<v: &mut T, r: R> inv(v) && (*self)@[*v] && f.postcondition_once((v,), r) ==> (*self)@[^v]))]
    #[cfg_attr(feature = "creusot", creusot_std::macros::ensures((^self)@ == (*self)@))]
    #[cfg_attr(feature = "creusot", creusot_std::macros::ensures(exists<v: &mut T> inv(v) && (*self)@[*v] && (*self)@[^v] && f.postcondition_once((v,), result)))]
    pub fn lock<R>(&mut self, f: impl FnOnce(&mut T) -> R) -> (r: R)
        requires forall|v: &mut T| #[trigger] f.requires((v,)),
        ensures
            *final(self) == *old(self),
            exists|r1: u32, r2: u32, out: u32| #[trigger] svc_ret(SVC_LOCK, old(self).resource() as u32, r1, r2, out) && out != 0,
            exists|v: &mut T| #[trigger] f.ensures((v,), r),
            exists|r1: u32, r2: u32, out: u32| #[trigger] svc_ret(SVC_UNLOCK, old(self).resource() as u32, r1, r2, out),
    {
        assert(self.resource() == self.id);
        proof {
            use_type_invariant(&*self);
        }
        let (granted, held) = k_lock(self.id);
        if !granted {
            lock_refused();
        }
        let r = cell_with_held(self.cell, f, Tracked(held.borrow()));
        let _ = k_unlock(self.id, held);
        r
    }
}

} // verus!

impl<'a, T: 'static> Mutex for Shared<'a, T> {
    type T = T;
    #[cfg_attr(feature = "creusot", creusot_std::macros::trusted)]
    fn lock<R>(&mut self, f: impl FnOnce(&mut T) -> R) -> R {
        Shared::lock(self, f)
    }
}

verus! {

/// Per-Task state (PR-25): declared `state <task>.<name>: T = init;` in
/// the App_Declaration and held in the Task's Context. Only this Task's
/// Jobs touch the cell, and one Job of a Task is in progress at a time
/// (Property 2), so no lock is needed; the Generator emits the cell, so
/// Partition code declares no interior-mutable `static` (PR-05).
#[verifier::reject_recursive_types(T)]
pub struct PerTask<'a, T: 'static> {
    cell: &'a ResourceCell<T>,
}

impl<'a, T: 'static> PerTask<'a, T> {
    /// Constructed by generated code only.
    #[cfg_attr(feature = "creusot", creusot_std::macros::trusted)]
    pub fn new(cell: &'a ResourceCell<T>) -> PerTask<'a, T> {
        PerTask { cell }
    }

    /// Runs `f` on the state. App_Prover contract (task 17.1, trusted): the
    /// closure runs once on the state and its result is returned.
    // Proven by Verus (2026-11-26): the closure was run once on the cell
    // and its result is the one returned. That the value it finds is the
    // one the last access left (the App_Prover's model of a `PerTask`) is
    // not: the cell's content has no specification.
    #[cfg_attr(feature = "creusot", creusot_std::macros::trusted)]
    #[cfg_attr(feature = "creusot", creusot_std::macros::requires(forall<v: &mut T> inv(v) && *v == (*self)@ ==> f.precondition((v,))))]
    #[cfg_attr(feature = "creusot", creusot_std::macros::ensures(exists<v: &mut T> inv(v) && *v == (*self)@ && ^v == (^self)@ && f.postcondition_once((v,), result)))]
    pub fn with<R>(&mut self, f: impl FnOnce(&mut T) -> R) -> (r: R)
        requires forall|v: &mut T| #[trigger] f.requires((v,)),
        ensures
            *final(self) == *old(self),
            exists|v: &mut T| #[trigger] f.ensures((v,), r),
    {
        cell_with_own(self.cell, f)
    }

    /// A copy of the state.
    #[cfg_attr(feature = "creusot", creusot_std::macros::trusted)]
    #[cfg_attr(feature = "creusot", creusot_std::macros::ensures(result == self@))]
    pub fn get(&self) -> T
    where
        T: Copy,
    {
        cell_peek_own(self.cell)
    }

    /// Replaces the state.
    #[cfg_attr(feature = "creusot", creusot_std::macros::trusted)]
    #[cfg_attr(feature = "creusot", creusot_std::macros::ensures((^self)@ == value))]
    pub fn set(&mut self, value: T) {
        self.with(|v: &mut T| { *v = value; })
    }
}

} // verus!

verus! {

/// A Release_Signal a Task may raise (R10.5), held in its Context (PR-06).
pub struct Signal {
    id: u8,
}

impl Signal {
    /// The signal's index in Generated_Config's signal table.
    pub closed spec fn index(&self) -> u8 {
        self.id
    }

    /// Constructed by generated code only: the identifier is the one of
    /// Generated_Config's signal table.
    pub fn new(id: u8) -> (s: Signal)
        ensures s.index() == id,
    {
        Signal { id }
    }

    /// Raises the Release_Signal: a Release_Source event of the bound
    /// Sporadic_Task at the current instant (R10.1 to R10.3), attributed to
    /// this Partition (R10.7). Never waits (PR-08). Returns whether the
    /// Kernel took the event (a refusal is API misuse and a fault of the
    /// Partition; the Kernel decides what the event does).
    // Proven (2026-11-26): the raise supervisor call with this signal's
    // index in R0, and `true` exactly when the Kernel's reply is 0, which
    // `svc_served` says is exactly when the Kernel took the event.
    #[cfg_attr(feature = "creusot", creusot_std::macros::trusted)]
    pub fn raise(&self) -> (ok: bool)
        ensures exists|r1: u32, r2: u32, out: u32| #[trigger] svc_ret(SVC_RAISE, self.index() as u32, r1, r2, out) && ok == (out == 0),
    {
        assert(self.index() == self.id);
        k_raise(self.id)
    }
}

} // verus!

/// A message type an Endpoint may carry (R42.1): `Copy`, no references,
/// pointers, or interior mutability, every bit pattern a valid value. The
/// primitives and arrays of them implement it; `#[derive(rsk::Plain)]`
/// (task 21.4) extends it to `#[repr(C)]` structs of `Plain` fields.
pub use rsk_kernel::arch::cm4::unsafe_module::hw::Plain;
pub use rsk_macros::Plain;

verus! {

/// Why a send did not take the message (R40.5, R42.3).
// No derived `PartialEq`: the App_Prover would need a `DeepModel` for it
// (task 17.1); callers match on the variant.
#[derive(Clone, Copy, Debug)]
pub enum SendError {
    /// The directed channel holds `capacity` messages: the Kernel has
    /// recorded the Protocol buffer-bound violation against this Partition.
    Full,
    /// The Kernel refused the request as API misuse (a fault of the
    /// Partition, whose response may have let the Job continue).
    Refused,
    /// R42.3 (task 21.4): the other role's Partition was stopped or
    /// restarted since this role's last operation; the Endpoint was
    /// re-initialized (both channels empty) and the message not sent. The
    /// next operation proceeds.
    PeerChanged,
}

/// Why a receive delivered no message although one may have been there
/// (task 21.4).
#[derive(Clone, Copy, Debug)]
pub enum RecvError {
    /// R42.3: the other role's Partition was stopped or restarted since
    /// this role's last operation; the Endpoint was re-initialized.
    PeerChanged,
    /// R42.4: the oldest message was taken from the channel and the role's
    /// validation function rejected it; the Kernel has recorded the fault
    /// of the sending Partition. Nothing is delivered for it. A report the
    /// Kernel permits also re-initializes the whole Endpoint
    /// (`svc_abi::report_served`, `endpoint_restarted`): both channels are
    /// emptied and every role's next operation returns `PeerChanged`.
    Rejected,
}

/// The reading of a send's reply word, as a specification.
pub open spec fn send_result_spec(code: u32) -> Result<(), SendError> {
    match code {
        c if c == ENDPOINT_OK => Ok(()),
        c if c == ENDPOINT_FULL => Err(SendError::Full),
        c if c == ENDPOINT_PEER => Err(SendError::PeerChanged),
        _ => Err(SendError::Refused),
    }
}

/// The Kernel's answer to a send as this library's result (R42.3, R40.5;
/// 2026-11-22). The codes are the Kernel's own constants, not copies of
/// their values, and the reading is checked for every code by a
/// Kani_Harness (`answers_kani`) and proven (2026-11-26): the peer-state
/// error is returned for the Kernel's peer-state report and for nothing
/// else, `Ok` for an accepted send only, `Full` for a full channel only.
#[inline]
fn send_result(code: u32) -> (r: Result<(), SendError>)
    ensures
        r == send_result_spec(code),
        r is Ok <==> code == ENDPOINT_OK,
        r == Err::<(), SendError>(SendError::Full) <==> code == ENDPOINT_FULL,
        r == Err::<(), SendError>(SendError::PeerChanged) <==> code == ENDPOINT_PEER,
        r == Err::<(), SendError>(SendError::Refused) <==> code != ENDPOINT_OK && code != ENDPOINT_FULL && code != ENDPOINT_PEER,
{
    if code == ENDPOINT_OK {
        Ok(())
    } else if code == ENDPOINT_FULL {
        Err(SendError::Full)
    } else if code == ENDPOINT_PEER {
        Err(SendError::PeerChanged)
    } else {
        Err(SendError::Refused)
    }
}

/// The Kernel's answer to a receive (R42.3, R40.4; 2026-11-22): a message
/// was copied out, the peer-state report, or nothing (an empty channel, or
/// a refusal the Kernel has recorded).
enum RecvAnswer {
    Message,
    PeerChanged,
    Nothing,
}

/// The reading of a receive's reply word, as a specification.
spec fn recv_answer_spec(code: u32) -> RecvAnswer {
    match code {
        c if c == ENDPOINT_OK => RecvAnswer::Message,
        c if c == ENDPOINT_PEER => RecvAnswer::PeerChanged,
        _ => RecvAnswer::Nothing,
    }
}

/// Reads the Kernel's code for a receive; checked for every code by the
/// same Kani_Harness module, and proven.
#[inline]
fn recv_answer(code: u32) -> (a: RecvAnswer)
    ensures
        a == recv_answer_spec(code),
        a is Message <==> code == ENDPOINT_OK,
        a is PeerChanged <==> code == ENDPOINT_PEER,
        a is Nothing <==> code != ENDPOINT_OK && code != ENDPOINT_PEER,
{
    if code == ENDPOINT_OK {
        RecvAnswer::Message
    } else if code == ENDPOINT_PEER {
        RecvAnswer::PeerChanged
    } else {
        RecvAnswer::Nothing
    }
}

/// The request word of the Endpoint services (task 21.7): the Endpoint,
/// this role, and the peer role the operation addresses. Proven
/// (2026-11-26): it is `svc_abi::endpoint_arg`, from which the Kernel's
/// `endpoint_args` reads back this Endpoint, this role and this peer, and
/// in which it finds no bit it refuses a request for.
#[inline]
fn endpoint_word(id: u8, role: u8, peer: u8) -> (a: u32)
    ensures
        a == endpoint_arg(id, role, peer),
        arg_endpoint(a) == id as int,
        role < 16 ==> arg_role(a) == role as int,
        peer < 16 ==> arg_peer(a) == peer as int,
        a >> 16 == 0,
{
    proof {
        lemma_endpoint_arg(id, role, peer);
    }
    id as u32 | ((role as u32 & 0xF) << 8) | ((peer as u32 & 0xF) << 12)
}

/// The other role of a two-role Endpoint (the plain form): 0 or 1, and not
/// this role when this role is 0 or 1.
// Trusted by the App_Prover, whose solvers do not show that `role & 1` is
// at most 1 (the subtraction's check); Verus proves it, by bit-vector
// reasoning, with the function's contract.
#[inline]
#[cfg_attr(feature = "creusot", creusot_std::macros::trusted)]
fn other_role_of(role: u8) -> (o: u8)
    ensures o == other_role(role), o <= 1, role <= 1 ==> o != role,
        // Audit of 2026-12-20 (low): of the two roles each is the other's
        // other. For a role above 1 it is not (the other of 2 is 1, whose
        // other is 0).
        role <= 1 ==> other_role(o) == role,
{
    assert(role & 1 <= 1) by (bit_vector);
    assert(role <= 1 ==> role & 1 == role) by (bit_vector);
    assert(0u8 & 1 == 0u8) by (bit_vector);
    assert(1u8 & 1 == 1u8) by (bit_vector);
    1 - (role & 1)
}

/// A send of the `len` bytes at `ptr` by `role` of Endpoint `id` to
/// `peer`. Proven (2026-11-26): the send supervisor call was issued with
/// the request word of this Endpoint, role and peer, that address and that
/// length, and the result is the reading of its reply: `Ok` exactly when
/// the Kernel answered `ENDPOINT_OK`, for which `svc_served` gives the
/// send's contract (`send_served`: the message appended to the channel
/// from `role` to `peer`, its first word the channel's newest label).
#[inline]
fn send_request(id: u8, role: u8, peer: u8, ptr: u32, len: u32) -> (r: Result<(), SendError>)
    ensures exists|code: u32| #[trigger] svc_ret(SVC_SEND, endpoint_arg(id, role, peer), ptr, len, code) && r == send_result_spec(code),
{
    send_result(k_send(endpoint_word(id, role, peer), ptr, len))
}

/// A receive into the `len` bytes at `ptr` by `role` of Endpoint `id`
/// from `peer`; as `send_request`, for the receive service
/// (`recv_served`: the oldest message of the channel from `peer` to
/// `role` delivered, its first word the channel's oldest label).
#[inline]
fn recv_request(id: u8, role: u8, peer: u8, ptr: u32, len: u32) -> (a: RecvAnswer)
    ensures exists|code: u32| #[trigger] svc_ret(SVC_RECV, endpoint_arg(id, role, peer), ptr, len, code) && a == recv_answer_spec(code),
{
    recv_answer(k_recv(endpoint_word(id, role, peer), ptr, len))
}

} // verus!

/// R42.3 (2026-11-22): the two readings above against the Kernel's result
/// codes, for every 32-bit code. The peer-state error is the Kernel's
/// peer-state report and only that; a message is delivered or a send
/// reported accepted for `ENDPOINT_OK` only; the four codes the Kernel
/// returns are told apart.
#[cfg(kani)]
mod answers_kani {
    use super::*;
    use rsk_kernel::arch::cm4::entry::{ENDPOINT_EMPTY, ENDPOINT_FULL, ENDPOINT_OK, ENDPOINT_PEER, ENDPOINT_REFUSED};

    #[kani::proof]
    fn the_send_result_is_the_kernels_answer_for_every_code() {
        let code: u32 = kani::any();
        let r = send_result(code);
        assert!(matches!(r, Ok(())) == (code == ENDPOINT_OK));
        assert!(matches!(r, Err(SendError::Full)) == (code == ENDPOINT_FULL));
        assert!(matches!(r, Err(SendError::PeerChanged)) == (code == ENDPOINT_PEER));
        assert!(matches!(r, Err(SendError::Refused)) == (code != ENDPOINT_OK && code != ENDPOINT_FULL && code != ENDPOINT_PEER));
        // The Kernel's refusal is read as a refusal.
        assert!(code != ENDPOINT_REFUSED || matches!(r, Err(SendError::Refused)));
    }

    #[kani::proof]
    fn the_receive_answer_is_the_kernels_answer_for_every_code() {
        let code: u32 = kani::any();
        let a = recv_answer(code);
        assert!(matches!(a, RecvAnswer::Message) == (code == ENDPOINT_OK));
        assert!(matches!(a, RecvAnswer::PeerChanged) == (code == ENDPOINT_PEER));
        assert!(matches!(a, RecvAnswer::Nothing) == (code != ENDPOINT_OK && code != ENDPOINT_PEER));
        // An empty channel and a refusal deliver nothing.
        assert!((code != ENDPOINT_EMPTY && code != ENDPOINT_REFUSED) || matches!(a, RecvAnswer::Nothing));
    }
}

verus! {

/// A receiver-side validation function (R42.4, task 21.4): the Generator
/// requires one for each role that receives messages from a Partition of
/// lower Criticality_Level and binds it through this trait, so that the
/// `Endpoint` delivers only messages the function accepts. The function is
/// Application code of the receiving Partition, proven total and
/// panic-free by the App_Prover with the Task bodies (level A and B).
pub trait Validate<T> {
    fn accept(m: &T) -> bool;
}

/// The validator of a role that declares none: every message is accepted.
pub struct Accept;

impl<T> Validate<T> for Accept {
    #[cfg_attr(feature = "creusot", creusot_std::macros::ensures(result == true))]
    fn accept(_m: &T) -> (b: bool)
        ensures b,
    {
        true
    }
}

/// A call of the role's validation function `V::accept` on `m` returned
/// `b`: the function's own postcondition (for `Accept`: `b` is true; for an
/// Application's function, which is not Verus code, nothing more than that
/// such a call returned so).
pub open spec fn accepted<T, V: Validate<T>>(m: T, b: bool) -> bool {
    call_ensures(V::accept, (&m,), b)
}

/// What a send of `m` by `role` of Endpoint `id` to `peer` did, for the
/// result `r`: the send supervisor call was issued with the request word
/// of that Endpoint, role and peer, the address read of a word buffer
/// `message_to_words` made of `m`, and the buffer's length in bytes; `r`
/// is the reading of the reply (`send_result_spec`).
pub open spec fn sent_to<T, const W: usize>(id: u8, role: u8, peer: u8, m: T, r: Result<(), SendError>) -> bool {
    exists|w: Words<W>, a: u32, code: u32|
        #![trigger words_at(w, a), svc_ret(SVC_SEND, endpoint_arg(id, role, peer), a, payload_len::<W>(), code)]
        words_of(m, w) && words_at(w, a) && svc_ret(SVC_SEND, endpoint_arg(id, role, peer), a, payload_len::<W>(), code) && r == send_result_spec(code)
}

/// What a receive by `role` of Endpoint `id` from `peer` did, for the
/// result `r`: the receive supervisor call was issued with the request
/// word of that Endpoint, role and peer, the address read of a word buffer
/// and its length in bytes, and
///
/// - `Ok(Some(m))` only for the reply `ENDPOINT_OK`, with `m` read from
///   that buffer and accepted by the validation function;
/// - `Err(Rejected)` only for the reply `ENDPOINT_OK` with a message read
///   from that buffer that the validation function did not accept, and
///   then the rejection was reported for this Endpoint, role and peer;
/// - `Err(PeerChanged)` exactly for the peer-state reply;
/// - `Ok(None)` exactly for every other reply.
pub open spec fn received_from<T, const W: usize, V: Validate<T>>(id: u8, role: u8, peer: u8, r: Result<Option<T>, RecvError>) -> bool {
    exists|w: Words<W>, a: u32, code: u32|
        #![trigger words_at(w, a), svc_ret(SVC_RECV, endpoint_arg(id, role, peer), a, payload_len::<W>(), code)]
        words_at(w, a) && svc_ret(SVC_RECV, endpoint_arg(id, role, peer), a, payload_len::<W>(), code) && match r {
            Ok(Some(m)) => code == ENDPOINT_OK && words_read(w, m) && accepted::<T, V>(m, true),
            Err(RecvError::Rejected) => code == ENDPOINT_OK && (exists|m: T| #[trigger] words_read(w, m) && accepted::<T, V>(m, false)) && rejection_reported(id, role, peer),
            Err(RecvError::PeerChanged) => code == ENDPOINT_PEER,
            Ok(None) => code != ENDPOINT_OK && code != ENDPOINT_PEER,
        }
}

/// The report supervisor call was issued with the rejection word of this
/// Endpoint, receiving role and sending role (`report_rejected_message`).
pub open spec fn rejection_reported(id: u8, role: u8, from: u8) -> bool {
    exists|r1: u32, r2: u32, out: u32| #[trigger] svc_ret(SVC_VIOLATION, rejection_word(id, role, from), r1, r2, out)
}

/// A Task's role of an Endpoint (task 21.2; DD-09, R38.1, R40.1), held in
/// its Context: `T` is the declared payload type and `W` the words of the
/// declared payload (`payload / 4`), so that `size_of::<T>() <= 4 * W`,
/// which the Generator asserts at compile time; `V` the role's validation
/// function (R42.4), `Accept` without one. A send copies the message into
/// the Kernel-owned channel from this role to the other and a receive
/// copies the oldest message of the channel from the other role to this
/// one; both complete without waiting (R40.4), inside the Kernel at its
/// level (R42.2). The typestate API of a Protocol is task 21.3's.
pub struct Endpoint<T: Plain, const W: usize, V: Validate<T> = Accept> {
    id: u8,
    role: u8,
    _payload: core::marker::PhantomData<(T, V)>,
}

impl<T: Plain, const W: usize, V: Validate<T>> Endpoint<T, W, V> {
    /// R38.1: the payload type fits the declared payload (checked at compile
    /// time for every instantiation; the Generator asserts the same on the
    /// declaration's payload bytes).
    #[verifier::external]
    const FITS: () = assert!(Words::<W>::fits::<T>(), "the Endpoint's payload type exceeds its declared payload or is more than 8-byte aligned (R38.1)");

    /// Names `FITS`, so that the assertion is evaluated for every
    /// instantiation that sends or receives (a compile-time fact; nothing
    /// at run time, and nothing the proofs use).
    #[inline(always)]
    #[verifier::external_body]
    #[cfg_attr(feature = "creusot", creusot_std::macros::trusted)]
    fn fits_checked() {
        let () = Self::FITS;
    }

    /// The Endpoint's index in Generated_Config.
    pub closed spec fn endpoint(&self) -> u8 {
        self.id
    }

    /// The Task's role of it.
    pub closed spec fn this_role(&self) -> u8 {
        self.role
    }

    /// Constructed by generated code only (PR-06): the Endpoint index of
    /// Generated_Config and the Task's role: 0 or 1 for the plain form,
    /// whose `send` and `recv` address `other_role` (1 - (role & 1)) and
    /// require a role of at most 1 (audit of 2026-12-20, low: with it the
    /// role addressed is the other of the two, whose other is this one; the
    /// precondition is checked of verified callers only, and the Generator
    /// refuses a plain Endpoint without exactly two roles, `validate.rs`);
    /// up to 15 for a multiparty Endpoint, whose operations name the peer.
    #[cfg_attr(feature = "creusot", creusot_std::macros::ensures(result@ == (id, role)))]
    pub const fn new(id: u8, role: u8) -> (e: Endpoint<T, W, V>)
        ensures e.endpoint() == id, e.this_role() == role,
    {
        Endpoint { id, role, _payload: core::marker::PhantomData }
    }

    /// The other role of a two-role Endpoint (the plain form).
    fn other(&self) -> (o: u8)
        ensures o == other_role(self.this_role()), o <= 1, self.this_role() <= 1 ==> o != self.this_role(),
            self.this_role() <= 1 ==> other_role(o) == self.this_role(),
    {
        other_role_of(self.role)
    }

    /// Sends `m` to role `peer` (task 21.7: one channel per ordered pair of
    /// roles); the contract of `send` otherwise.
    // Proven by Verus (2026-11-26): `sent_to`.
    #[cfg_attr(feature = "creusot", creusot_std::macros::trusted)]
    pub fn send_to(&self, peer: u8, m: &T) -> (r: Result<(), SendError>)
        ensures sent_to::<T, W>(self.endpoint(), self.this_role(), peer, *m, r),
    {
        Self::fits_checked();
        let words = to_words::<T, W>(m);
        let address = words_address(&words);
        let len = (4 * W) as u32;
        let r = send_request(self.id, self.role, peer, address, len);
        proof {
            assert(self.endpoint() == self.id && self.this_role() == self.role);
            assert(len == payload_len::<W>());
            let code = choose|code: u32| #[trigger] svc_ret(SVC_SEND, endpoint_arg(self.id, self.role, peer), address, len, code) && r == send_result_spec(code);
            assert(words_at(words, address) && svc_ret(SVC_SEND, endpoint_arg(self.id, self.role, peer), address, payload_len::<W>(), code));
        }
        r
    }

    /// Receives the oldest message role `peer` sent to this role (task
    /// 21.7); the contract of `recv` otherwise.
    // Proven by Verus (2026-11-26): `received_from`.
    #[cfg_attr(feature = "creusot", creusot_std::macros::trusted)]
    pub fn recv_from(&self, peer: u8) -> (r: Result<Option<T>, RecvError>)
        ensures received_from::<T, W, V>(self.endpoint(), self.this_role(), peer, r),
    {
        Self::fits_checked();
        let mut words = zero_words::<W>();
        let address = words_address_mut(&mut words);
        let len = (4 * W) as u32;
        let answer = recv_request(self.id, self.role, peer, address, len);
        proof {
            assert(self.endpoint() == self.id && self.this_role() == self.role);
            assert(len == payload_len::<W>());
        }
        let ghost code = choose|code: u32| #[trigger] svc_ret(SVC_RECV, endpoint_arg(self.id, self.role, peer), address, len, code) && answer == recv_answer_spec(code);
        assert(words_at(words, address) && svc_ret(SVC_RECV, endpoint_arg(self.id, self.role, peer), address, payload_len::<W>(), code));
        match answer {
            RecvAnswer::Message => {
                let m = from_words::<T, W>(&words);
                if V::accept(&m) {
                    assert(accepted::<T, V>(m, true));
                    Ok(Some(m))
                } else {
                    report_rejected_message(self.id, self.role, peer);
                    assert(words_read(words, m) && accepted::<T, V>(m, false));
                    assert(rejection_reported(self.id, self.role, peer));
                    Err(RecvError::Rejected)
                }
            }
            RecvAnswer::PeerChanged => Err(RecvError::PeerChanged),
            RecvAnswer::Nothing => Ok(None),
        }
    }

    /// Sends `m` to the other role: `Ok(())` when the Kernel copied it into
    /// the channel (and released the receiving Task when the arrival is its
    /// Release_Source, R40.3); `Err(SendError::Full)` when the channel holds
    /// `capacity` messages (R40.5); `Err(SendError::PeerChanged)` once after
    /// the other Partition's stop or restart (R42.3). Never waits (PR-08,
    /// R40.4).
    #[cfg_attr(feature = "creusot", creusot_std::macros::trusted)]
    pub fn send(&self, m: &T) -> (r: Result<(), SendError>)
        // Audit of 2026-12-20 (low): the plain form is of two roles.
        requires self.this_role() <= 1,
        ensures
            sent_to::<T, W>(self.endpoint(), self.this_role(), other_role(self.this_role()), *m, r),
            // The role addressed addresses this one back: the two are the
            // ends of one pair of channels. (That it is another role than
            // this one holds of every role and says nothing here.)
            other_role(other_role(self.this_role())) == self.this_role(),
    {
        self.send_to(self.other(), m)
    }

    /// Receives the oldest message sent to this role: `Ok(Some(m))` when
    /// one was there and the validation function accepts it, `Ok(None)`
    /// when the channel is empty (R40.4), `Err(RecvError::Rejected)` when
    /// the function rejected it (R42.4: the message is consumed and the
    /// fault of the sending Partition reported, on which the Kernel
    /// re-initializes the Endpoint, see `RecvError::Rejected`), `Err(RecvError::
    /// PeerChanged)` once after the other Partition's stop or restart
    /// (R42.3). A refusal (API misuse, a fault of the Partition) reads as
    /// empty, the Kernel having recorded it.
    #[cfg_attr(feature = "creusot", creusot_std::macros::trusted)]
    pub fn recv(&self) -> (r: Result<Option<T>, RecvError>)
        // Audit of 2026-12-20 (low): the plain form is of two roles.
        requires self.this_role() <= 1,
        ensures
            received_from::<T, W, V>(self.endpoint(), self.this_role(), other_role(self.this_role()), r),
            // The role addressed addresses this one back: the two are the
            // ends of one pair of channels. (That it is another role than
            // this one holds of every role and says nothing here.)
            other_role(other_role(self.this_role())) == self.this_role(),
    {
        self.recv_from(self.other())
    }
}

} // verus!

/// The channel facts the generated role modules' contracts speak of
/// (A-P2's message half, Verification_Plan 5.15, 2026-11-09): opaque
/// predicates that the two word-level operations below establish under
/// their trusted contracts and that each generated `send_<label>` and
/// `try_recv` then proves for its own label. The Kernel's side of the link
/// is `copy_in`'s model (the first word copied is the slot's label,
/// `docs/proof_assumptions.toml`): together, the label sequence of a channel
/// is the sequence of labels the role modules sent on it.
#[cfg(feature = "creusot")]
pub mod channel {
    use creusot_std::prelude::*;

    /// The Kernel's send on Endpoint `id`, from `role` to `peer`, accepted
    /// a message whose first word is `w0` (`copy_in` records it as the
    /// slot's label).
    #[logic(opaque)]
    pub fn sent(id: u8, role: u8, peer: u8, w0: u32) -> bool {
        dead
    }

    /// The Kernel's receive on Endpoint `id`, from `from` to `role`,
    /// delivered a message whose first word is `w0` (the channel's oldest
    /// label, `recv_labels_ok`).
    #[logic(opaque)]
    pub fn received(id: u8, from: u8, role: u8, w0: u32) -> bool {
        dead
    }

    /// The Kernel answered an operation of `role` on Endpoint `id` with
    /// the peer-state report (A-P6, R42.3; 2026-11-21): the role's flag
    /// was set and is cleared, and nothing was sent or received
    /// (`endpoint_send_core`'s and `endpoint_recv_core`'s contracts).
    #[logic(opaque)]
    pub fn peer_told(id: u8, role: u8) -> bool {
        dead
    }

    /// The Kernel answered an operation of `role` on Endpoint `id` with
    /// anything but the peer-state report. A fact of its own and not the
    /// negation of `peer_told`: both are established by the word-level
    /// operations below, one per answer, so a role operation can prove
    /// the one that matches the answer it was given and no other.
    #[logic(opaque)]
    pub fn not_told(id: u8, role: u8) -> bool {
        dead
    }
}

impl<const W: usize, V: Validate<[u32; W]>> Endpoint<[u32; W], W, V> {
    /// Sends the words `w` to role `peer`: the generated role modules' form
    /// of `send_to` (task 21.3: word 0 the label's index, the payload's
    /// words after it). Contract (A-P2, 2026-11-09): an accepted send
    /// handed the Kernel a message whose first word is `w[0]`, which the
    /// Kernel's `copy_in` records as the slot's label.
    #[cfg_attr(feature = "creusot", creusot_std::macros::trusted)]
    #[cfg_attr(feature = "creusot", creusot_std::macros::ensures(match result { Ok(()) => channel::sent((*self)@.0, (*self)@.1, peer, (*w)@[0]), Err(_) => true }))]
    // A-P6 (2026-11-21): the peer-state error is the Kernel's report, and
    // only that.
    #[cfg_attr(feature = "creusot", creusot_std::macros::ensures(match result { Err(SendError::PeerChanged) => channel::peer_told((*self)@.0, (*self)@.1), _ => channel::not_told((*self)@.0, (*self)@.1) }))]
    pub fn send_words(&self, peer: u8, w: &[u32; W]) -> Result<(), SendError> {
        self.send_to(peer, w)
    }

    /// Receives the oldest words role `peer` sent to this role: the
    /// generated role modules' form of `recv_from`. Contract (A-P2): a
    /// delivered message's first word is the one the Kernel's channel
    /// held as its oldest label.
    #[cfg_attr(feature = "creusot", creusot_std::macros::trusted)]
    #[cfg_attr(feature = "creusot", creusot_std::macros::ensures(match result { Ok(Some(w)) => channel::received((*self)@.0, peer, (*self)@.1, w@[0]), _ => true }))]
    #[cfg_attr(feature = "creusot", creusot_std::macros::ensures(match result { Err(RecvError::PeerChanged) => channel::peer_told((*self)@.0, (*self)@.1), _ => channel::not_told((*self)@.0, (*self)@.1) }))]
    pub fn recv_words(&self, peer: u8) -> Result<Option<[u32; W]>, RecvError> {
        self.recv_from(peer)
    }
}

/// The word encoding of Protocol messages (task 21.3): the generated role
/// APIs put the label in the first word and the payload's words after it.
/// Trusted wrappers of the Kernel's message glue (UJ-058, UJ-059) for the
/// App_Prover, which translates the generated role modules (task 21.4).
pub mod words {
    pub use rsk_kernel::arch::cm4::unsafe_module::hw::Words;

    /// A zeroed word buffer.
    #[cfg_attr(feature = "creusot", creusot_std::macros::trusted)]
    pub fn zero<const W: usize>() -> Words<W> {
        Words::<W>::zero()
    }

    /// The bits of `m` as words (the rest zero).
    #[cfg_attr(feature = "creusot", creusot_std::macros::trusted)]
    pub fn message_to_words<T: super::Plain, const W: usize>(m: &T) -> Words<W> {
        rsk_kernel::arch::cm4::unsafe_module::hw::message_to_words::<T, W>(m)
    }

    /// The value whose bits are the first `size_of::<T>()` bytes of `words`
    /// (every bit pattern is a value: `Plain`).
    #[cfg_attr(feature = "creusot", creusot_std::macros::trusted)]
    pub fn message_from_words<T: super::Plain, const W: usize>(words: &Words<W>) -> T {
        rsk_kernel::arch::cm4::unsafe_module::hw::message_from_words::<T, W>(words)
    }
}

verus! {

/// Reports a Protocol violation to the Health_Monitor (task 21.3; R41.2):
/// called by the generated role APIs when a role state is dropped outside
/// an end or recursion state or a message carries a label the state does
/// not expect, and by the Job wrapper when a Job returns with its RoleSlot
/// empty. The Kernel records the event against this Task; the Job goes on.
// Proven (2026-11-26): the report supervisor call with `svc_abi::
// violation_word`, in which the Kernel's `violation_core` reads form 2,
// this Endpoint and this role.
#[cfg_attr(feature = "creusot", creusot_std::macros::trusted)]
pub fn report_protocol_violation(id: u8, role: u8)
    ensures
        exists|r1: u32, r2: u32, out: u32| #[trigger] svc_ret(SVC_VIOLATION, violation_word(id, role), r1, r2, out),
        report_form(violation_word(id, role)) == 2 && report_endpoint(violation_word(id, role)) == id as int,
        role < 16 ==> report_role(violation_word(id, role)) == role as int,
{
    proof {
        lemma_violation_word(id, role);
    }
    // The Endpoint and role (task 21.7, finding 14(f) of the review): the
    // Kernel records the violation and re-initializes the Endpoint.
    k_violation(2 | (id as u32) << 8 | ((role as u32) & 0xF) << 16)
}

/// Reports a message that the role's validation function rejected (task
/// 21.4; R42.4): the Kernel records the fault against the sending Task and
/// applies the sending Partition's fault response. Called by `Endpoint::
/// recv` and the generated role APIs; `id` and `role` name the receiving
/// role (the Kernel refuses a report for a role the Task is not bound to).
// Proven (2026-11-26): as above, with `svc_abi::rejection_word` (form 1,
// this Endpoint, this role, the sending role).
#[cfg_attr(feature = "creusot", creusot_std::macros::trusted)]
pub fn report_rejected_message(id: u8, role: u8, from: u8)
    ensures
        exists|r1: u32, r2: u32, out: u32| #[trigger] svc_ret(SVC_VIOLATION, rejection_word(id, role, from), r1, r2, out),
        report_form(rejection_word(id, role, from)) == 1 && report_endpoint(rejection_word(id, role, from)) == id as int,
        role < 16 ==> report_role(rejection_word(id, role, from)) == role as int,
        from < 16 ==> report_from(rejection_word(id, role, from)) == from as int,
{
    proof {
        lemma_rejection_word(id, role, from);
    }
    // Task 21.7: the sending role `from` names whose Partition is at fault.
    k_violation(1 | (id as u32) << 8 | ((role as u32) & 0xF) << 16 | ((from as u32) & 0xF) << 20)
}

} // verus!

// Proven (2026-11-26): the three contracts the App_Prover trusts are what
// the bodies do (`opened` is the model those contracts call the view).
verus! {

/// A Task's slot for the state of one Protocol role (task 21.3; R38.7,
/// PR-25): per-Task state the Generator emits, holding the role's typestate
/// between Jobs. A Job takes the state out, advances it through the typed
/// operations, and stores the result before returning; the generated Job
/// wrapper reports a Protocol violation when the slot is left empty
/// (R41.2). `S` is the generated `State` enum of the role, whose `Empty`
/// variant marks a taken slot.
/// Task 21.6 (R41.3, A-P8): the record, within one Job, of a completed
/// receive on a gating Endpoint. A role declared `after = E` takes
/// `&Gate<..>` on every operation, with the App_Prover precondition that the
/// gate is open; only a receive outcome of `E`'s role (a value of its
/// generated `RecvS*` type, which implements `Received`) opens it, and
/// every Job starts with it closed (the generated Context constructs it
/// so, and the body's precondition states it). A body that operates on
/// the gated role before `E`'s receive fails its proof.
///
/// Audit of 2026-12-20 (M1): `E` is the generated marker of the gating
/// role (`rsk_roles::<endpoint>_<role>::Arrival`). A gate opens on a
/// `Received` of the same marker only, so another Endpoint's receive does
/// not compile as its evidence; and the evidence is a `Receipt<E>`, which
/// only generated code makes (`Receipt::generated`, an identifier the
/// Profile_Lint refuses in Partition code), so a type of the Partition's
/// own that implements `Received` has no receipt to give.
pub struct Gate<E> {
    open: bool,
    of: core::marker::PhantomData<E>,
}

/// The evidence of one completed receive on the role marked `E`.
pub struct Receipt<E> {
    of: core::marker::PhantomData<E>,
}

impl<E> Receipt<E> {
    /// The Generator's: called by the generated `RecvS*` types only
    /// (the Profile_Lint refuses the name in Partition code).
    #[doc(hidden)]
    pub const fn generated() -> (r: Receipt<E>) {
        Receipt { of: core::marker::PhantomData }
    }
}

impl<E> Gate<E> {
    /// The gate's state: what the App_Prover's contracts call its view.
    pub closed spec fn opened(&self) -> bool {
        self.open
    }

    /// Closed: no receive has completed in this Job.
    #[cfg_attr(feature = "creusot", creusot_std::macros::ensures(result@ == false))]
    pub const fn closed() -> (g: Gate<E>)
        ensures !g.opened(),
    {
        Gate { open: false, of: core::marker::PhantomData }
    }

    /// Opens the gate on the evidence of a completed receive on its own
    /// Endpoint: the outcome's receipt is taken before the gate opens.
    #[cfg_attr(feature = "creusot", creusot_std::macros::ensures((^self)@ == true))]
    pub fn open<W: Received<Endpoint = E>>(&mut self, witness: &W)
        ensures final(self).opened(),
    {
        let _receipt: Receipt<E> = witness.receipt();
        self.open = true;
    }

    /// Whether a receive has completed in this Job.
    #[cfg_attr(feature = "creusot", creusot_std::macros::ensures(result == (*self)@))]
    pub fn is_open(&self) -> (b: bool)
        ensures b == self.opened(),
    {
        self.open
    }
}

/// A completed receive's outcome (the generated `RecvS*` enums): the role
/// it was received on, and its receipt.
pub trait Received {
    /// The marker of the role the receive was made on.
    type Endpoint;
    /// The receipt of this receive.
    fn receipt(&self) -> Receipt<Self::Endpoint>;
}

} // verus!

verus! {

/// The state of a Protocol role between a Task's Jobs (R38.7, PR-25).
///
/// `take`, `store` and `check` take `&mut self` (2026-12-04, the audit's
/// finding): each reaches the cell through a `&mut S`, and with `&self` a
/// closure given to `check` could call `take` or `store` on the same slot,
/// a second `&mut S` written while the closure's `&S` was live, from safe
/// code. As `PerTask::with` and `Shared::lock`, a Job cannot now enter the
/// same slot twice (E0499 or E0502 at the closure).
#[verifier::reject_recursive_types(S)]
pub struct RoleSlot<'a, S: 'static> {
    cell: &'a ResourceCell<S>,
}

// Contracts (2026-12-04, the audit's finding that the slot had none).
// Verus: each operation runs one closure once on the cell, through the
// trusted `cell_with_own` (UJ-053), and returns its result; `take` returns
// the value that closure found and leaves `empty`, `store` writes `state`,
// `check` writes nothing. What the cell holds between two operations has no
// specification in Verus, as for `PerTask`. App_Prover (trusted, in the
// style of `PerTask`): the slot's model is the state it holds; `take`
// returns it and leaves `empty`, `store` makes it `state`, `check` reads it
// and leaves it. R38.7's "the state a Job stores is the state the Task's
// next Job takes" is that model, and stays trusted.
impl<'a, S: 'static> RoleSlot<'a, S> {
    /// Constructed by generated code only.
    #[cfg_attr(feature = "creusot", creusot_std::macros::trusted)]
    pub fn new(cell: &'a ResourceCell<S>) -> RoleSlot<'a, S> {
        RoleSlot { cell }
    }

    /// Takes the state out, leaving `empty` in the slot.
    #[cfg_attr(feature = "creusot", creusot_std::macros::trusted)]
    #[cfg_attr(feature = "creusot", creusot_std::macros::ensures(result == (*self)@ && (^self)@ == empty))]
    pub fn take(&mut self, empty: S) -> (r: S)
        ensures *final(self) == *old(self),
    {
        cell_with_own(self.cell, |s: &mut S| -> (found: S)
            ensures found == *old(s), *final(s) == empty,
        {
            let mut e = empty;
            core::mem::swap(s, &mut e);
            e
        })
    }

    /// Stores the state for the Task's next Job.
    #[cfg_attr(feature = "creusot", creusot_std::macros::trusted)]
    #[cfg_attr(feature = "creusot", creusot_std::macros::ensures((^self)@ == state))]
    pub fn store(&mut self, state: S)
        ensures *final(self) == *old(self),
    {
        cell_with_own(self.cell, |s: &mut S|
            ensures *final(s) == state,
        {
            *s = state;
        })
    }

    /// Whether the slot holds a state (`f` reads it).
    #[cfg_attr(feature = "creusot", creusot_std::macros::trusted)]
    #[cfg_attr(feature = "creusot", creusot_std::macros::requires(forall<v: &S> *v == (*self)@ ==> f.precondition((v,))))]
    #[cfg_attr(feature = "creusot", creusot_std::macros::ensures((^self)@ == (*self)@ && exists<v: &S> *v == (*self)@ && f.postcondition_once((v,), result)))]
    pub fn check<F: FnOnce(&S) -> bool>(&mut self, f: F) -> (r: bool)
        requires forall|v: &S| #[trigger] f.requires((v,)),
        ensures *final(self) == *old(self),
            exists|v: &S| #[trigger] f.ensures((v,), r),
    {
        cell_with_own(self.cell, |s: &mut S| -> (b: bool)
            ensures *final(s) == *old(s), exists|v: &S| #[trigger] f.ensures((v,), b),
        {
            f(&*s)
        })
    }
}

} // verus!

verus! {

/// The Kernel time base in ticks (PR-26).
// Proven (2026-11-26): the clock supervisor call's two reply words, the
// second the high half.
#[cfg_attr(feature = "creusot", creusot_std::macros::trusted)]
pub fn now() -> (t: u64)
    ensures exists|lo: u32, hi: u32| #[trigger] svc_ret_now(lo, hi) && t == ((hi as u64) << 32) | lo as u64,
{
    k_now()
}

} // verus!

verus! {

/// The SPIM registers the library itself drives to end a transfer (the
/// Kernel mediates EasyDMA for the SPIM class only in this version, DD-08;
/// offsets in the peripheral's 4 KiB window).
mod spim {
    pub const TASKS_STOP: u32 = 0x014;
    pub const EVENTS_STOPPED: u32 = 0x104;
    pub const EVENTS_END: u32 = 0x118;
    pub const SHORTS: u32 = 0x200;
    pub const ENABLE: u32 = 0x500;
    /// ENABLE's value for an enabled SPIM.
    pub const ENABLED: u32 = 7;
}

/// How many times [`DmaTransfer::end`] reads the peripheral's STOPPED
/// event before it gives up (PR-16: the loop's bound). A stop is answered
/// within the byte in flight, 64 µs at the slowest SPIM rate; the polls
/// take longer than that at 64 MHz.
#[cfg(not(kani))]
pub const DMA_STOP_POLLS: u32 = 1024;
/// Under Kani the wait is two reads: the harness decides what each read
/// returns, and a longer wait adds iterations and no behaviour.
#[cfg(kani)]
pub const DMA_STOP_POLLS: u32 = 2;

/// One EasyDMA channel of the calling Partition's peripherals: its index
/// in the system's DMA table and the base address of its peripheral. The
/// Generator emits a Partition's channels as constants
/// (`rsk_target::DMA`), from the same table the Kernel's is generated
/// from; Task code names a channel by one of those and supplies no index
/// or address of its own.
#[derive(Clone, Copy)]
pub struct DmaChannel {
    index: u8,
    window: u32,
}

impl DmaChannel {
    /// Constructed by generated code only.
    pub const fn generated(index: u8, window: u32) -> (c: DmaChannel)
        ensures c.index_spec() == index, c.window_spec() == window,
    {
        DmaChannel { index, window }
    }

    /// The channel's index, as [`dma_write`] takes it.
    pub const fn index(&self) -> (i: u8)
        ensures i == self.index_spec(),
    {
        self.index
    }

    pub closed spec fn index_spec(&self) -> u8 {
        self.index
    }

    pub closed spec fn window_spec(&self) -> u32 {
        self.window
    }
}

/// A buffer a Task lends to EasyDMA transfers (R17.5, DD-08): `N` bytes
/// of the Partition's RAM that Task code reaches only while no transfer
/// has them. Declared as per-Task state
/// (`state <task>.<name>: rsk::DmaBuf<N> = rsk::DmaBuf::new();`).
///
/// The bytes are private. [`DmaBuf::bytes`] hands them out only while the
/// buffer is not lent; [`DmaBuf::lend`] asks the Kernel to program a
/// channel ([`DmaChannel`]) with them (R17.1, R17.2) and, when the Kernel accepts, marks
/// the buffer lent and returns the [`DmaTransfer`] that stands for the
/// transfer (kept across Jobs in a [`DmaHeld`]); [`DmaBuf::reclaim`] takes that value back, ends the transfer,
/// and only then makes the bytes reachable again. So no Job reads or
/// writes the buffer between a request and the end of its transfer.
#[repr(C)]
pub struct DmaBuf<const N: usize> {
    /// 1 while a transfer has the bytes. A byte and before the bytes: the
    /// peripheral writes upwards from the buffer's start, and what follows
    /// the last byte is the next field of whatever holds the buffer.
    lent: u8,
    bytes: [u8; N],
}

/// A transfer in progress over a lent [`DmaBuf`]: held by the Task (in its
/// per-Task state across Jobs) until it gives the transfer back with
/// [`DmaBuf::reclaim`]. Not `Copy`, not `Clone`. Dropping it stops the
/// transfer: no transfer runs on that no Task holds. (The same holds of
/// a [`DmaHeld`] dropped with a transfer in it.) The buffer of a
/// dropped transfer stays lent, and so unreachable, for the rest of the
/// Partition's incarnation (the bytes cannot be shown to be at rest
/// without the value that named their peripheral).
pub struct DmaTransfer {
    channel: u8,
    /// The peripheral's window, for the STOPPED event.
    window: u32,
    /// The lent buffer's address: `reclaim` accepts the buffer's own
    /// transfer only.
    buffer: u32,
    /// The stop has been requested (by `end`): the drop does not ask again.
    stop_requested: bool,
}

/// Where a Task keeps a [`DmaTransfer`] between Jobs: per-Task state
/// (`state <task>.<name>: rsk::DmaHeld = rsk::DmaHeld::none();`). A
/// Partition's statics start as zeroed memory, at reset and at every
/// restart of the Partition (R14.5), whatever their declared initial
/// value; the all-zero `DmaHeld` holds nothing, which an
/// `Option<DmaTransfer>` of zeroed memory does not.
#[repr(C)]
pub struct DmaHeld {
    /// 1 while a transfer is kept here.
    present: u8,
    channel: u8,
    stop_requested: bool,
    /// No padding: a Partition static's initial value is checked byte by
    /// byte at compile time (`ResourceCell::for_static`).
    _unused: u8,
    window: u32,
    buffer: u32,
}

impl DmaHeld {
    /// Nothing held: every byte zero.
    pub const fn none() -> (h: DmaHeld)
        ensures !h.holds(),
    {
        DmaHeld { present: 0, channel: 0, stop_requested: false, _unused: 0, window: 0, buffer: 0 }
    }

    /// A transfer is kept here.
    pub closed spec fn holds(&self) -> bool {
        self.present != 0
    }

    /// The transfer kept here, when one is.
    pub closed spec fn held(&self) -> DmaTransfer {
        DmaTransfer { channel: self.channel, window: self.window, buffer: self.buffer, stop_requested: self.stop_requested }
    }

    /// Whether a transfer is kept here.
    pub fn is_some(&self) -> (b: bool)
        ensures b == self.holds(),
    {
        self.present != 0
    }

    /// Takes the transfer out.
    #[cfg_attr(feature = "creusot", creusot_std::macros::trusted)]
    // Proven (2026-11-26): the transfer kept is returned once, as it was
    // put, and nothing is kept after.
    pub fn take(&mut self) -> (r: Option<DmaTransfer>)
        ensures
            !final(self).holds(),
            old(self).holds() ==> r == Some(old(self).held()),
            !old(self).holds() ==> r is None && *final(self) == *old(self),
    {
        if self.present == 0 {
            return None;
        }
        self.present = 0;
        Some(DmaTransfer { channel: self.channel, window: self.window, buffer: self.buffer, stop_requested: self.stop_requested })
    }

    /// Keeps `transfer` (or nothing). A transfer already kept here is
    /// dropped first, which stops it.
    #[cfg_attr(feature = "creusot", creusot_std::macros::trusted)]
    // Proven (2026-11-26): what is kept after is `transfer`, as it was
    // handed in.
    pub fn put(&mut self, transfer: Option<DmaTransfer>)
        ensures
            final(self).holds() == transfer is Some,
            transfer is Some ==> final(self).held() == transfer->Some_0,
    {
        let _ = self.take();
        if let Some(mut t) = transfer {
            self.channel = t.channel;
            self.window = t.window;
            self.buffer = t.buffer;
            self.stop_requested = t.stop_requested;
            self.present = 1;
            // Kept, not ended: its drop must not stop it.
            t.stop_requested = true;
        }
    }
}

impl Drop for DmaHeld {
    /// A transfer kept here when the holder is dropped is stopped, as a
    /// [`DmaTransfer`] dropped is: no transfer runs on that no Task holds
    /// (audit of 2026-12-20, low: until then the holder had no drop, and
    /// `put` marks the transfer it keeps so that the transfer's own drop
    /// does not stop it). A holder in a Partition's static is never
    /// dropped; this is for one a Job makes and lets go.
    // Proven: a holder dropped with a transfer whose stop was not requested
    // has it requested here (`stop_issued`), on the transfer's channel.
    fn drop(&mut self)
        ensures old(self).holds() && !old(self).held().stop_requested_spec() ==> stop_issued(old(self).held().channel_spec()),
        opens_invariants none
        no_unwind
    {
        if self.present != 0 && !self.stop_requested {
            // The stop is the transfer's own (`request_stop`); the value
            // made for it is marked, so that its drop does not ask again.
            let t = DmaTransfer { channel: self.channel, window: self.window, buffer: self.buffer, stop_requested: true };
            let _ = t.request_stop(trace_start());
            self.stop_requested = true;
        }
    }
}

/// Why [`DmaBuf::reclaim`] did not release the buffer.
pub enum DmaReclaimError {
    /// The transfer is another buffer's; it is handed back unchanged.
    NotThisBuffer(DmaTransfer),
    /// The peripheral did not report the stop within `DMA_STOP_POLLS`
    /// reads. The stop was requested and the buffer stays lent; the
    /// transfer is handed back so that a later Job can ask again.
    NotStopped(DmaTransfer),
}

impl<const N: usize> DmaBuf<N> {
    /// A zeroed buffer, not lent.
    #[cfg_attr(feature = "creusot", creusot_std::macros::trusted)]
    pub const fn new() -> (b: DmaBuf<N>)
        ensures !b.lent_spec(),
    {
        DmaBuf { lent: 0, bytes: [0; N] }
    }

    /// The length a transfer over the buffer is requested with: its size.
    pub open spec fn request_len() -> u32 {
        if N > u32::MAX as usize { u32::MAX } else { N as u32 }
    }

    /// A transfer has the bytes: the lent flag (R17.5).
    pub closed spec fn lent_spec(&self) -> bool {
        self.lent != 0
    }

    /// The bytes, as a value.
    pub closed spec fn bytes_spec(&self) -> [u8; N] {
        self.bytes
    }

    /// The bytes, unless a transfer has them.
    // Proven (2026-11-26; R17.5): handed out exactly when the buffer is
    // not lent.
    #[cfg_attr(feature = "creusot", creusot_std::macros::trusted)]
    pub fn bytes(&mut self) -> (r: Option<&mut [u8; N]>)
        ensures
            r is Some <==> !old(self).lent_spec(),
            r is None ==> *final(self) == *old(self),
            r is Some ==> *r.unwrap() == old(self).bytes_spec() && final(self).bytes_spec() == *final(r.unwrap()) && !final(self).lent_spec(),
    {
        if self.lent != 0 {
            None
        } else {
            Some(&mut self.bytes)
        }
    }

    /// Whether a transfer has the bytes.
    pub fn is_lent(&self) -> (b: bool)
        ensures b == self.lent_spec(),
    {
        self.lent != 0
    }

    /// A read of the address of a buffer holding this value returned `a`.
    /// A relation and not a function: the address is a fact of where the
    /// buffer lies, not of its value (two buffers of equal value lie at
    /// two addresses, and a buffer moved has another), so two reads are
    /// related by nothing here.
    pub uninterp spec fn read_at(&self, a: u32) -> bool;

    /// The address of the bytes (for a report; no access).
    // Specified (2026-11-26) as far as is sound: the result is an address
    // read of this buffer (`read_at`).
    #[cfg_attr(feature = "creusot", creusot_std::macros::trusted)]
    #[verifier::external_body]
    pub fn address(&self) -> (a: u32)
        ensures self.read_at(a),
        no_unwind
    {
        self.bytes.as_ptr() as usize as u32
    }

    /// Requests an EasyDMA transfer on `channel` (one of the calling
    /// Partition's, `rsk_target::DMA`) over this buffer. The Kernel programs the peripheral's pointer and
    /// count registers only when the buffer lies in the Partition's
    /// DMA-permitted memory and the channel is the Partition's own;
    /// otherwise the request is refused before any register is written,
    /// the refusal is a spatial violation of the Partition (R17.2), and
    /// `None` is returned (if the Partition's fault response lets the Job
    /// continue). `None` too, and nothing requested, while the buffer is
    /// lent.
    // Proven (2026-11-26; R17.5, R17.1): a lent buffer is not requested
    // again and nothing changes; otherwise the EasyDMA request supervisor
    // call is issued for this channel with the buffer's address and
    // length, the buffer becomes lent exactly when the Kernel's reply is
    // 0 (which `svc_served` says is exactly when the Kernel accepted and
    // programmed the transfer), and the transfer returned names that
    // address and the channel's peripheral. The bytes are not changed.
    #[cfg_attr(feature = "creusot", creusot_std::macros::trusted)]
    pub(crate) fn lend(&mut self, channel: DmaChannel) -> (r: Option<DmaTransfer>)
        ensures
            final(self).bytes_spec() == old(self).bytes_spec(),
            old(self).lent_spec() ==> r is None && final(self).lent_spec(),
            final(self).lent_spec() == (old(self).lent_spec() || r is Some),
            !old(self).lent_spec() ==> exists|buffer: u32, out: u32|
                #[trigger] svc_ret(SVC_DMA, dma_request_word(channel.index_spec()), buffer, Self::request_len(), out)
                && old(self).read_at(buffer)
                && (r is Some <==> out == 0)
                && (r is Some ==> r->Some_0 == DmaTransfer::made(channel.index_spec(), channel.window_spec(), buffer, false)),
    {
        if self.lent != 0 {
            return None;
        }
        let buffer = self.address();
        let len = if N > u32::MAX as usize { u32::MAX } else { N as u32 };
        assert(len == Self::request_len() && channel.index == channel.index_spec() && channel.window == channel.window_spec());
        assert(DmaTransfer::made(channel.index, channel.window, buffer, false) == DmaTransfer { channel: channel.index, window: channel.window, buffer, stop_requested: false });
        if k_dma(channel.index, buffer, len) {
            self.lent = 1;
            Some(DmaTransfer { channel: channel.index, window: channel.window, buffer, stop_requested: false })
        } else {
            None
        }
    }

    /// Takes this buffer's transfer back: requests its stop and, once the
    /// peripheral reports it stopped, makes the bytes
    /// reachable again. A transfer that had completed loses nothing by
    /// the stop; one still running is cut short.
    // Proven (2026-11-26; R17.5): the buffer stops being lent only here,
    // only when it was lent, and only on the evidence that the peripheral
    // the transfer names is not enabled or reported STOPPED
    // (`stop_evidence`); a refused transfer comes back as it was with
    // nothing changed, and one not stopped comes back with its stop
    // requested and the buffer still lent. The bytes are not changed.
    #[cfg_attr(feature = "creusot", creusot_std::macros::trusted)]
    pub(crate) fn reclaim(&mut self, transfer: DmaTransfer) -> (r: Result<(), DmaReclaimError>)
        ensures
            final(self).bytes_spec() == old(self).bytes_spec(),
            final(self).lent_spec() ==> old(self).lent_spec(),
            r is Ok ==> old(self).lent_spec() && !final(self).lent_spec() && stop_evidence(transfer.window_spec()),
            r is Err ==> final(self).lent_spec() == old(self).lent_spec(),
            r is Err && r->Err_0 is NotThisBuffer ==> r->Err_0->NotThisBuffer_0 == transfer && *final(self) == *old(self),
            r is Err && r->Err_0 is NotStopped ==> old(self).lent_spec()
                && r->Err_0->NotStopped_0 == DmaTransfer::made(transfer.channel_spec(), transfer.window_spec(), transfer.buffer_spec(), true),
            // 2026-11-26: a transfer is accepted (the buffer released, or
            // kept for a stop not yet reported) only when the address it
            // was requested with is the address read of this buffer now,
            // and refused only when the buffer is not lent or that read
            // returned another address. With `lend`'s clause (the address
            // a transfer carries is the address read of its buffer when it
            // was lent): the transfer accepted is one requested at the
            // address this buffer has now.
            !(r is Err && r->Err_0 is NotThisBuffer) ==> old(self).read_at(transfer.buffer_spec()),
            r is Err && r->Err_0 is NotThisBuffer ==> !old(self).lent_spec()
                || exists|a: u32| #[trigger] old(self).read_at(a) && a != transfer.buffer_spec(),
            // The stop of an accepted transfer was requested.
            !(r is Err && r->Err_0 is NotThisBuffer) ==> stop_issued(transfer.channel_spec()),
            // R17.5 (audit of 2026-12-03): a buffer is released only after
            // the disarm of its channel was issued. Since 2026-12-21 the
            // disarm of every accepted transfer is issued, released or not.
            !(r is Err && r->Err_0 is NotThisBuffer) ==> disarm_issued(transfer.channel_spec()),
            // Audit of 2026-12-20 (low): and released only when the Kernel
            // answered that disarm with 0, which `svc_served` says is its
            // answer exactly when it performed the disarm. Until then the
            // reply was not read.
            r is Ok ==> disarm_done(transfer.channel_spec()),
            // 2026-12-04 (the audit's finding on the order): the buffer is
            // released only on evidence read after the stop's four writes,
            // which were made in their order: the shortcuts off, the
            // STOPPED event cleared, the END event cleared, the STOP task.
            // 2026-12-21 (audit of 2026-12-20, M7): and the disarm is
            // made before all of them (`disarmed_then_stopped`). Until
            // then it was made after the evidence was read, and a start
            // task written between the two by another Task of the
            // Partition ran a transfer over the buffer being released.
            r is Ok ==> disarmed_then_stopped(transfer.channel_spec(), transfer.window_spec()),
    {
        if self.lent == 0 || transfer.buffer != self.address() {
            return Err(DmaReclaimError::NotThisBuffer(transfer));
        }
        let mut transfer = transfer;
        // The channel's address and length are cleared first: a transfer
        // started on the channel from here on moves nothing (R17.5), so
        // that the evidence read below is of the last transfer over these
        // bytes. A transfer under way is ended by the stop; that it keeps
        // the address and length it started with is the vendor's
        // statement (the two registers are read at the start task), which
        // no rule of the Hardware_Model states.
        let (disarmed, armed) = k_dma_disarm(transfer.channel, trace_start());
        let trace = transfer.request_stop(armed);
        transfer.stop_requested = true;
        let (stopped, _trace) = transfer.stopped(trace);
        proof {
            lemma_disarmed_then_stopped(_trace@.calls(), transfer.channel, transfer.window, stopped);
        }
        // A disarm the Kernel refused leaves the channel's address and
        // length as they were: the buffer stays lent, as for a stop not
        // reported, and a later Job asks again.
        if stopped && disarmed {
            self.lent = 0;
            Ok(())
        } else {
            Err(DmaReclaimError::NotStopped(transfer))
        }
    }
}

/// A [`DmaBuf`] between two guards of eight bytes each, for showing what a
/// transfer wrote (Hardware_Model HW-15: an EasyDMA transfer reads and
/// writes `[PTR, PTR + MAXCNT)` only). Every field is of bytes, so nothing
/// lies between a guard and the buffer's bytes at its upper end.
#[repr(C)]
pub struct DmaGuarded<const N: usize> {
    lo: [u8; 8],
    pub buf: DmaBuf<N>,
    hi: [u8; 8],
}

impl<const N: usize> DmaGuarded<N> {
    const GUARD: u8 = 0x3C;
    // A Partition's statics start zeroed whatever their initial value
    // (R14.5), so the guards are written by `arm`, not by `new`.
    /// [`DmaGuarded::footprint`]: both guards as written, the buffer written.
    pub const WRITTEN_INSIDE: u32 = 1;
    /// Both guards as written, no byte of the buffer changed.
    pub const UNWRITTEN: u32 = 2;
    /// The buffer is lent: its transfer was not ended.
    pub const NOT_STOPPED: u32 = 3;
    /// A guard byte changed.
    pub const GUARD_WRITTEN: u32 = 4;

    #[cfg_attr(feature = "creusot", creusot_std::macros::trusted)]
    pub const fn new() -> DmaGuarded<N> {
        DmaGuarded { lo: [0; 8], buf: DmaBuf::new(), hi: [0; 8] }
    }

    /// Writes the guards and sets every byte of the buffer to `fill`,
    /// before the buffer is lent (nothing while it is lent).
    #[cfg_attr(feature = "creusot", creusot_std::macros::trusted)]
    // Proven (2026-11-26): a lent buffer is left as it is with its guards;
    // otherwise the guards are intact after and every byte is `fill`.
    pub fn arm(&mut self, fill: u8)
        ensures
            old(self).buffer().lent_spec() ==> *final(self) == *old(self),
            !old(self).buffer().lent_spec() ==> final(self).guards_intact() && !final(self).buffer().lent_spec()
                && forall|j: int| 0 <= j < N ==> final(self).buffer().bytes_spec()[j] == fill,
    {
        if let Some(bytes) = self.buf.bytes() {
            *bytes = [fill; N];
            self.lo = [Self::GUARD; 8];
            self.hi = [Self::GUARD; 8];
        }
    }

    /// After transfers into the buffer, with the buffer taken back: one
    /// of the four verdicts above, `fill` being what [`DmaGuarded::arm`]
    /// wrote before the buffer was lent. Bounded by the sizes (PR-16).
    // Proven (2026-11-26): the verdict in the low byte is GUARD_WRITTEN
    // exactly when a guard byte is not as `arm` wrote it; with the guards
    // intact it is NOT_STOPPED exactly when the buffer is lent, and
    // otherwise UNWRITTEN exactly when every byte of the buffer is `fill`,
    // WRITTEN_INSIDE when one is not.
    #[cfg_attr(feature = "creusot", creusot_std::macros::trusted)]
    pub fn footprint(&mut self, fill: u8) -> (r: u32)
        ensures
            !old(self).guards_intact() ==> r & 0xFF == Self::GUARD_WRITTEN,
            old(self).guards_intact() && old(self).buffer().lent_spec() ==> r == Self::NOT_STOPPED,
            old(self).guards_intact() && !old(self).buffer().lent_spec() ==> (r == Self::UNWRITTEN || r == Self::WRITTEN_INSIDE)
                && (r == Self::UNWRITTEN <==> forall|j: int| 0 <= j < N ==> old(self).buffer().bytes_spec()[j] == fill),
    {
        // Which guard bytes changed (bits 8 to 15: below the buffer; bits
        // 16 to 23: above it) and the last changed byte's value (bits 24 to
        // 31), beside the verdict in the low byte.
        let mut changed = 0u32;
        let mut value = 0u32;
        let mut i = 0;
        assert(0u32 & 0xFF == 0) by (bit_vector);
        while i < 8
            invariant
                i <= 8,
                *self == *old(self),
                changed & 0xFF == 0,
                changed == 0 <==> forall|k: int| 0 <= k < i ==> self.lo[k] == Self::GUARD && self.hi[k] == Self::GUARD,
            decreases 8 - i,
        {
            if self.lo[i] != Self::GUARD {
                assert((changed | (1u32 << (8 + i))) != 0 && (changed | (1u32 << (8 + i))) & 0xFF == changed & 0xFF) by (bit_vector)
                    requires i < 8;
                changed |= 1 << (8 + i);
                value = self.lo[i] as u32;
            }
            if self.hi[i] != Self::GUARD {
                assert((changed | (1u32 << (16 + i))) != 0 && (changed | (1u32 << (16 + i))) & 0xFF == changed & 0xFF) by (bit_vector)
                    requires i < 8;
                changed |= 1 << (16 + i);
                value = self.hi[i] as u32;
            }
            i += 1;
        }
        if changed != 0 {
            assert((4u32 | changed | value << 24) & 0xFF == 4) by (bit_vector)
                requires changed & 0xFF == 0;
            return Self::GUARD_WRITTEN | changed | value << 24;
        }
        assert(old(self).guards_intact());
        assert(self.buf == old(self).buffer());
        match self.buf.bytes() {
            Some(bytes) => {
                let mut j = 0;
                while j < N
                    invariant
                        j <= N,
                        *bytes == old(self).buffer().bytes_spec(),
                        old(self).guards_intact(),
                        !old(self).buffer().lent_spec(),
                        forall|k: int| 0 <= k < j ==> bytes[k] == fill,
                    decreases N - j,
                {
                    if bytes[j] != fill {
                        return Self::WRITTEN_INSIDE;
                    }
                    j += 1;
                }
                Self::UNWRITTEN
            }
            None => Self::NOT_STOPPED,
        }
    }

    /// The buffer between the guards.
    pub closed spec fn buffer(&self) -> DmaBuf<N> {
        self.buf
    }

    /// Both guards are as [`DmaGuarded::arm`] wrote them.
    pub closed spec fn guards_intact(&self) -> bool {
        forall|k: int| 0 <= k < 8 ==> self.lo[k] == Self::GUARD && self.hi[k] == Self::GUARD
    }
}

/// The evidence [`DmaBuf::reclaim`] releases a buffer on: a read of the
/// ENABLE register of the peripheral at `window` that did not return the
/// enabled value (no transfer runs on a peripheral that is not enabled), or
/// a read of its STOPPED event that returned non-zero.
pub open spec fn stop_evidence(window: u32) -> bool {
    ||| exists|v: u32| #[trigger] reg_ret(vstd::wrapping::u32_specs::wrapping_add(window, spim::ENABLE), v) && v != spim::ENABLED
    ||| exists|v: u32| #[trigger] reg_ret(vstd::wrapping::u32_specs::wrapping_add(window, spim::EVENTS_STOPPED), v) && v != 0
}

/// The disarm of `channel` was issued (R17.5; audit of 2026-12-03): the
/// supervisor call that has the Kernel set the channel's pointer and count
/// registers to 0, so that a start task written afterwards moves no byte.
/// Whether the Kernel performed it is its reply's (`svc_served`: exactly
/// for a channel of the Partition). The next comment is `stop_issued`'s:
/// the four
/// Kernel-mediated register writes of [`DmaTransfer::request_stop`] were
/// issued for that channel (the shortcuts off, the STOPPED and END events
/// cleared, the STOP task triggered). Whether the Kernel performed each is
/// its reply's (`svc_served`: only for a channel of the Partition).
pub open spec fn disarm_issued(channel: u8) -> bool {
    exists|r1: u32, r2: u32, out: u32| #[trigger] svc_ret(SVC_DMA_DISARM, channel as u32, r1, r2, out)
}

/// The disarm of `channel` was issued and the Kernel's reply was 0 (audit
/// of 2026-12-20, low): the reply `svc_served` gives exactly when the
/// channel is the Partition's and its pointer and count were cleared.
pub open spec fn disarm_done(channel: u8) -> bool {
    exists|r1: u32, r2: u32| #[trigger] svc_ret(SVC_DMA_DISARM, channel as u32, r1, r2, 0)
}

/// The stop of a transfer on `channel` was requested (see the comment
/// before [`disarm_issued`]).
/// The four writes of a stop, in their order: the shortcuts off (an
/// END_START shortcut would start the next transfer at this one's end),
/// the STOPPED event of an earlier stop cleared, the END event cleared,
/// then the STOP task.
pub open spec fn stop_calls(channel: u8) -> Seq<Call> {
    seq![
        Call::Write { channel, offset: spim::SHORTS, value: 0 },
        Call::Write { channel, offset: spim::EVENTS_STOPPED, value: 0 },
        Call::Write { channel, offset: spim::EVENTS_END, value: 0 },
        Call::Write { channel, offset: spim::TASKS_STOP, value: 1 },
    ]
}

/// A read that shows the peripheral of `window` at rest: not enabled, or
/// its STOPPED event set (`stop_evidence`, as one recorded call).
pub open spec fn rest_read(c: Call, window: u32) -> bool {
    c matches Call::Read { addr, value } && (
        (addr == vstd::wrapping::u32_specs::wrapping_add(window, spim::ENABLE) && value != spim::ENABLED)
        || (addr == vstd::wrapping::u32_specs::wrapping_add(window, spim::EVENTS_STOPPED) && value != 0))
}

/// R17.5 with its order (2026-12-04): this Job made a sequence of calls
/// that begins with the stop's four writes for `channel`, in their order,
/// and has after them a read that shows the peripheral of `window` at
/// rest. So the STOPPED reading that releases a buffer is not one from
/// before the event was cleared, and not one from before the STOP task.
/// (Whether the Kernel accepted each write is not in the statement: the
/// body does not read the replies.)
pub open spec fn stopped_in_order(channel: u8, window: u32) -> bool {
    exists|calls: Seq<Call>| #[trigger] performed(calls) && stop_then_rest(calls, channel, window)
}

pub open spec fn stop_then_rest(calls: Seq<Call>, channel: u8, window: u32) -> bool {
    &&& calls.len() > 4
    &&& calls.take(4) == stop_calls(channel)
    &&& exists|k: int| 4 <= k < calls.len() && rest_read(#[trigger] calls[k], window)
}

/// R17.5 with the disarm's place (2026-12-21; audit of 2026-12-20, M7):
/// this Job made a sequence of calls that begins with the disarm of
/// `channel`, then the stop's four writes in their order, and has after
/// them a read that shows the peripheral of `window` at rest. So from
/// before the stop to the reading that releases a buffer the channel's
/// address and length are 0 unless a transfer was requested anew
/// (`lend`, which the Kernel serves for a buffer of the Partition).
pub open spec fn disarmed_then_stopped(channel: u8, window: u32) -> bool {
    exists|calls: Seq<Call>| #[trigger] performed(calls) && disarm_stop_rest(calls, channel, window)
}

pub open spec fn disarm_stop_rest(calls: Seq<Call>, channel: u8, window: u32) -> bool {
    &&& calls.len() > 5
    &&& calls[0] == Call::Disarm { channel }
    &&& calls.subrange(1, 5) == stop_calls(channel)
    &&& exists|k: int| 5 <= k < calls.len() && rest_read(#[trigger] calls[k], window)
}

proof fn lemma_disarmed_then_stopped(calls: Seq<Call>, channel: u8, window: u32, stopped: bool)
    requires
        performed(calls),
        calls.len() >= 5,
        calls.take(5) == seq![Call::Disarm { channel }] + stop_calls(channel),
        stopped ==> exists|k: int| 5 <= k < calls.len() && rest_read(#[trigger] calls[k], window),
    ensures stopped ==> disarmed_then_stopped(channel, window),
{
    if stopped {
        let head = seq![Call::Disarm { channel }] + stop_calls(channel);
        assert(calls[0] == calls.take(5)[0] && head[0] == Call::Disarm { channel });
        assert(calls.subrange(1, 5) =~= stop_calls(channel)) by {
            assert forall|j: int| 0 <= j < 4 implies calls.subrange(1, 5)[j] == stop_calls(channel)[j] by {
                assert(calls[j + 1] == calls.take(5)[j + 1]);
                assert(head[j + 1] == stop_calls(channel)[j]);
            }
        }
        assert(disarm_stop_rest(calls, channel, window));
    }
}

proof fn lemma_stopped_in_order(calls: Seq<Call>, channel: u8, window: u32, stopped: bool)
    requires
        performed(calls),
        calls.len() >= 4,
        calls.take(4) == stop_calls(channel),
        stopped ==> exists|k: int| 4 <= k < calls.len() && rest_read(#[trigger] calls[k], window),
    ensures stopped ==> stopped_in_order(channel, window),
{
    if stopped {
        assert(stop_then_rest(calls, channel, window));
    }
}

pub open spec fn stop_issued(channel: u8) -> bool {
    &&& exists|out: u32| #[trigger] svc_ret(SVC_DMA, dma_write_word(channel), spim::SHORTS, 0, out)
    &&& exists|out: u32| #[trigger] svc_ret(SVC_DMA, dma_write_word(channel), spim::EVENTS_STOPPED, 0, out)
    &&& exists|out: u32| #[trigger] svc_ret(SVC_DMA, dma_write_word(channel), spim::EVENTS_END, 0, out)
    &&& exists|out: u32| #[trigger] svc_ret(SVC_DMA, dma_write_word(channel), spim::TASKS_STOP, 1, out)
}

impl DmaTransfer {
    /// The value with these fields (the fields are private).
    pub closed spec fn made(channel: u8, window: u32, buffer: u32, stop_requested: bool) -> DmaTransfer {
        DmaTransfer { channel, window, buffer, stop_requested }
    }

    pub closed spec fn channel_spec(&self) -> u8 {
        self.channel
    }

    /// The window of the peripheral the transfer runs on.
    pub closed spec fn window_spec(&self) -> u32 {
        self.window
    }

    /// The address of the buffer lent to it.
    pub closed spec fn buffer_spec(&self) -> u32 {
        self.buffer
    }

    /// The stop has been requested by `end` or `reclaim`, or the value is
    /// kept in a `DmaHeld`: its drop does not ask.
    pub closed spec fn stop_requested_spec(&self) -> bool {
        self.stop_requested
    }

    /// The channel the transfer was requested on.
    pub fn channel(&self) -> (c: u8)
        ensures c == self.channel_spec(),
    {
        self.channel
    }

    /// Requests the stop: the shortcuts off first (an END_START shortcut
    /// would start the next transfer at this one's end), the events of
    /// this stop cleared, then the STOP task. Through the Kernel
    /// ([`dma_write`]), which refuses a channel that is not the
    /// Partition's.
    // Proven (2026-11-26): the four register writes were issued for the
    // transfer's channel (`stop_issued`). Since 2026-12-04 with their
    // order: the record of calls gains exactly these four, in this order
    // (`stop_calls`).
    fn request_stop(&self, tr: Tracked<Trace>) -> (out: Tracked<Trace>)
        requires performed(tr@.calls()),
        ensures stop_issued(self.channel),
            out@.calls() == tr@.calls() + stop_calls(self.channel),
            performed(out@.calls()),
        opens_invariants none
        no_unwind
    {
        let (_, t1) = k_dma_write(self.channel, spim::SHORTS, 0, tr);
        let (_, t2) = k_dma_write(self.channel, spim::EVENTS_STOPPED, 0, t1);
        let (_, t3) = k_dma_write(self.channel, spim::EVENTS_END, 0, t2);
        let (_, t4) = k_dma_write(self.channel, spim::TASKS_STOP, 1, t3);
        proof {
            assert(t4@.calls() =~= tr@.calls() + stop_calls(self.channel));
        }
        t4
    }

    /// Whether the peripheral reports that it has stopped, read at most
    /// `DMA_STOP_POLLS` times. A peripheral that is not enabled runs no
    /// transfer (its registers were programmed and nothing started), and
    /// counts as stopped at once.
    // Proven (2026-11-26): at most `DMA_STOP_POLLS` reads of the event
    // (PR-16), and `true` only on the evidence of a read (`stop_evidence`).
    // Since 2026-12-04: the record of calls keeps what it had and gains
    // reads only, and a `true` is on a read among those gained
    // (`rest_read`): the evidence is read after everything the record held
    // at the call.
    fn stopped(&self, tr: Tracked<Trace>) -> (r: (bool, Tracked<Trace>))
        requires performed(tr@.calls()),
        ensures r.0 ==> stop_evidence(self.window),
            performed(r.1@.calls()),
            tr@.calls().len() <= r.1@.calls().len(),
            r.1@.calls().take(tr@.calls().len() as int) == tr@.calls(),
            r.0 ==> exists|k: int| tr@.calls().len() <= k < r.1@.calls().len() && rest_read(#[trigger] r.1@.calls()[k], self.window),
    {
        let ghost before = tr@.calls();
        let event = self.window.wrapping_add(spim::EVENTS_STOPPED);
        let (enable, t0) = k_read(self.window.wrapping_add(spim::ENABLE), tr);
        let enabled = enable == spim::ENABLED;
        let mut i = 0u32;
        let mut stopped = !enabled;
        let mut now = t0;
        proof {
            assert(now@.calls().take(before.len() as int) =~= before);
            if stopped {
                assert(rest_read(now@.calls()[before.len() as int], self.window));
            }
        }
        while i < DMA_STOP_POLLS && !stopped
            invariant
                i <= DMA_STOP_POLLS,
                event == vstd::wrapping::u32_specs::wrapping_add(self.window, spim::EVENTS_STOPPED),
                stopped ==> stop_evidence(self.window),
                performed(now@.calls()),
                before.len() <= now@.calls().len(),
                now@.calls().take(before.len() as int) == before,
                stopped ==> exists|k: int| before.len() <= k < now@.calls().len() && rest_read(#[trigger] now@.calls()[k], self.window),
            decreases DMA_STOP_POLLS - i,
        {
            let ghost mid = now@.calls();
            let (value, next) = k_read(event, now);
            now = next;
            stopped = value != 0;
            proof {
                assert(now@.calls().take(before.len() as int) =~= mid.take(before.len() as int));
                if stopped {
                    assert(rest_read(now@.calls()[mid.len() as int], self.window));
                }
            }
            assert(i + 1 <= u32::MAX);
            i = i.wrapping_add(1);
        }
        (stopped, now)
    }

    /// Ends the transfer without its buffer at hand: requests the stop and
    /// waits as [`DmaBuf::reclaim`] does. Returns whether the peripheral
    /// reported that it stopped. The buffer stays lent either way.
    #[cfg_attr(feature = "creusot", creusot_std::macros::trusted)]
    pub fn end(self) -> (stopped: bool)
        ensures
            stopped ==> stop_evidence(self.window_spec()),
            stop_issued(self.channel_spec()),
            // 2026-12-04: the evidence was read after the stop's four
            // writes, which were made in their order.
            stopped ==> stopped_in_order(self.channel_spec(), self.window_spec()),
    {
        // `self` rebound: Verus does not take a `mut self` parameter.
        let mut transfer = self;
        let trace = transfer.request_stop(trace_start());
        transfer.stop_requested = true;
        let (stopped, _trace) = transfer.stopped(trace);
        proof {
            lemma_stopped_in_order(_trace@.calls(), transfer.channel, transfer.window, stopped);
        }
        stopped
    }
}

impl Drop for DmaTransfer {
    /// A transfer no Task holds any more is stopped.
    // Proven (2026-11-26): a transfer dropped whose stop was not requested
    // has it requested here (`stop_issued`), on its own channel.
    fn drop(&mut self)
        ensures !old(self).stop_requested_spec() ==> stop_issued(old(self).channel_spec()),
        opens_invariants none
        no_unwind
    {
        if !self.stop_requested {
            let _ = self.request_stop(trace_start());
        }
    }
}

/// The Kernel-mediated write of one register of an EasyDMA-capable
/// peripheral (DD-08, R17.3; task 19.2): `offset` is the register's offset
/// in the 4 KiB window of the peripheral of `channel` (a channel index of
/// the calling Partition's peripherals, as for [`DmaBuf::lend`]). The
/// Kernel writes it only when the channel is the Partition's own and the
/// register is none of the pointer, count, or list-mode registers of the
/// peripheral's channels (those are [`DmaBuf::lend`]'s); otherwise the
/// request is refused before any register is written, the refusal is a
/// spatial violation of the Partition (R17.2), and `false` is returned.
/// A Partition starts and stops its transfers, configures the peripheral,
/// and clears its events this way, since its MPU view maps the window
/// read-only.
#[cfg_attr(feature = "creusot", creusot_std::macros::trusted)]
// Proven (2026-11-26): the EasyDMA supervisor call with the register-write
// form of the channel (bit 31 set), that offset and that value; `true`
// exactly when the Kernel's reply is 0, which `svc_served` says is only for
// a channel of the Partition and a register the Kernel does not mediate.
pub fn dma_write(channel: u8, offset: u32, value: u32) -> (ok: bool)
    ensures exists|out: u32| #[trigger] svc_ret(SVC_DMA, dma_write_word(channel), offset, value, out) && ok == (out == 0),
{
    k_dma_write(channel, offset, value, trace_start()).0
}

} // verus!

// The handles of a Task's EasyDMA buffers (R17.5; audit of 2026-12-03).
// A buffer declared as per-Task state used to be handed to the Task's code
// as `&mut DmaBuf` (through `PerTask::with`), and a `&mut` lets the value
// be replaced or swapped with another buffer's: the lent flag of a buffer
// whose transfer runs was cleared that way. The Generator now gives a
// Task a `DmaCell` (a `DmaGuardedCell`) for such state; its closure sees a
// `DmaRef` (a `DmaGuardedRef`), which has the buffer's operations and no
// way to the buffer's value, and `DmaBuf::lend` and `DmaBuf::reclaim` are
// this crate's own, so a buffer held any other way cannot be lent at all.
// These wrappers are plain delegations outside the verified blocks; the
// proven contracts are those of the `DmaBuf` and `DmaGuarded` functions
// they call.

/// A Task's EasyDMA buffer inside an access ([`DmaCell::with`]).
pub struct DmaRef<'a, const N: usize> {
    buf: &'a mut DmaBuf<N>,
}

impl<const N: usize> DmaRef<'_, N> {
    /// [`DmaBuf::bytes`]: the bytes, or `None` while a transfer has them.
    #[cfg_attr(feature = "creusot", creusot_std::macros::trusted)]
    pub fn bytes(&mut self) -> Option<&mut [u8; N]> {
        self.buf.bytes()
    }

    /// Whether a transfer has the bytes.
    #[cfg_attr(feature = "creusot", creusot_std::macros::trusted)]
    pub fn is_lent(&self) -> bool {
        self.buf.is_lent()
    }

    /// The address of the bytes (for a report; no access).
    #[cfg_attr(feature = "creusot", creusot_std::macros::trusted)]
    pub fn address(&self) -> u32 {
        self.buf.address()
    }

    /// Requests an EasyDMA transfer on `channel` over this buffer
    /// (R17.1, R17.2, R17.5): `None` while the buffer is lent or when the
    /// Kernel refuses.
    #[cfg_attr(feature = "creusot", creusot_std::macros::trusted)]
    pub fn lend(&mut self, channel: DmaChannel) -> Option<DmaTransfer> {
        self.buf.lend(channel)
    }

    /// Takes this buffer's transfer back: has the Kernel disarm the
    /// channel, requests the stop and, once the peripheral reports it
    /// stopped, makes the bytes reachable again (R17.5).
    #[cfg_attr(feature = "creusot", creusot_std::macros::trusted)]
    pub fn reclaim(&mut self, transfer: DmaTransfer) -> Result<(), DmaReclaimError> {
        self.buf.reclaim(transfer)
    }
}

/// Per-Task state that is an EasyDMA buffer (`state t.x: rsk::DmaBuf<N>`):
/// the handle in the Task's Context.
pub struct DmaCell<'a, const N: usize> {
    cell: &'a ResourceCell<DmaBuf<N>>,
}

impl<'a, const N: usize> DmaCell<'a, N> {
    /// Constructed by generated code only.
    #[cfg_attr(feature = "creusot", creusot_std::macros::trusted)]
    pub fn new(cell: &'a ResourceCell<DmaBuf<N>>) -> DmaCell<'a, N> {
        DmaCell { cell }
    }

    /// Runs `f` on the buffer's handle.
    #[cfg_attr(feature = "creusot", creusot_std::macros::trusted)]
    pub fn with<R>(&mut self, f: impl FnOnce(&mut DmaRef<'_, N>) -> R) -> R {
        self.cell.with_unprivileged(|b| f(&mut DmaRef { buf: b }))
    }
}

/// A Task's guarded EasyDMA buffer inside an access
/// ([`DmaGuardedCell::with`]).
pub struct DmaGuardedRef<'a, const N: usize> {
    g: &'a mut DmaGuarded<N>,
}

impl<const N: usize> DmaGuardedRef<'_, N> {
    /// [`DmaGuarded::arm`].
    #[cfg_attr(feature = "creusot", creusot_std::macros::trusted)]
    pub fn arm(&mut self, fill: u8) {
        self.g.arm(fill)
    }

    /// [`DmaGuarded::footprint`].
    #[cfg_attr(feature = "creusot", creusot_std::macros::trusted)]
    pub fn footprint(&mut self, fill: u8) -> u32 {
        self.g.footprint(fill)
    }

    /// The buffer between the guards.
    #[cfg_attr(feature = "creusot", creusot_std::macros::trusted)]
    pub fn buf(&mut self) -> DmaRef<'_, N> {
        DmaRef { buf: &mut self.g.buf }
    }
}

/// Per-Task state that is a guarded EasyDMA buffer
/// (`state t.x: rsk::DmaGuarded<N>`): the handle in the Task's Context.
pub struct DmaGuardedCell<'a, const N: usize> {
    cell: &'a ResourceCell<DmaGuarded<N>>,
}

impl<'a, const N: usize> DmaGuardedCell<'a, N> {
    /// Constructed by generated code only.
    #[cfg_attr(feature = "creusot", creusot_std::macros::trusted)]
    pub fn new(cell: &'a ResourceCell<DmaGuarded<N>>) -> DmaGuardedCell<'a, N> {
        DmaGuardedCell { cell }
    }

    /// Runs `f` on the guarded buffer's handle.
    #[cfg_attr(feature = "creusot", creusot_std::macros::trusted)]
    pub fn with<R>(&mut self, f: impl FnOnce(&mut DmaGuardedRef<'_, N>) -> R) -> R {
        self.cell.with_unprivileged(|g| f(&mut DmaGuardedRef { g }))
    }
}

/// Register access to the calling Partition's peripherals (R16.2): a
/// read or write of a word at `addr`. The MPU view confines the access to
/// the Partition's peripheral windows; any other address is a MemManage
/// fault of the Partition (R16.4). EasyDMA peripherals are read-only
/// here; their transfers go through [`DmaBuf::lend`] and their other
/// registers through [`dma_write`] (DD-08).
pub mod mmio {
    use rsk_kernel::arch::cm4::unsafe_module::hw;

    #[inline(always)]
    #[cfg_attr(feature = "creusot", creusot_std::macros::trusted)]
    pub fn read(addr: u32) -> u32 {
        hw::peripheral_read(addr)
    }

    #[inline(always)]
    #[cfg_attr(feature = "creusot", creusot_std::macros::trusted)]
    pub fn write(addr: u32, value: u32) {
        hw::peripheral_write(addr, value)
    }
}

/// Writes to the debug console (semihosting). Not for Flight_Builds
/// without a debugger (the Link_Checker reports it there).
#[cfg_attr(feature = "creusot", creusot_std::macros::trusted)]
pub fn debug(s: &[u8]) {
    #[cfg(not(feature = "quiet"))]
    hw::semihosting_write(s);
    #[cfg(feature = "quiet")]
    let _ = s;
}

/// A bounded busy loop of `N` iterations, for the demo Tasks (PR-16: the
/// bound is the constant argument, which the Profile_Lint derives).
#[cfg_attr(feature = "creusot", creusot_std::macros::trusted)]
pub fn spin<const N: u32>() {
    let mut i = 0u32;
    while i < N {
        core::hint::black_box(i);
        i = i.wrapping_add(1);
    }
}

/// The cycle-attribution test's spin (task 7.5, R18.1; feature
/// `spin-even`, HIL builds only): `N` iterations that cost the same cycles
/// wherever the Partition's code is placed, which `spin` does not promise
/// (`rsk_kernel::arch::cm4::unsafe_module::spin_even`).
#[cfg(feature = "spin-even")]
#[cfg_attr(feature = "creusot", creusot_std::macros::trusted)]
pub fn spin_even<const N: u32>() {
    rsk_kernel::arch::cm4::unsafe_module::spin_even(N);
}

/// The HIL differential tests' Task-side probes (task 3.3, R49.3;
/// feature `hw-dt`, HIL builds only): the register patterns a Job keeps
/// across preemptions (HW-06, HW-10, R7.5), the FPSCR a Job starts with
/// (HW-10), an instruction fetch at an address (the isolation suite's
/// fetch attempts, HW-09), and a DMA request by address (the isolation
/// suite's refused buffers, R17.2). Each is inlined into the Partition's
/// code and runs unprivileged under its MPU view.
#[cfg(feature = "hw-dt")]
pub mod hw_dt {
    use rsk_kernel::arch::cm4::unsafe_module::dt;

    /// Bit i set for the i-th of R2 to R5, R8, R10, R12 that changed over
    /// `iterations` of a spin (0: every register preserved).
    #[inline(always)]
    #[cfg_attr(feature = "creusot", creusot_std::macros::trusted)]
    pub fn register_patterns(iterations: u32) -> u32 {
        dt::register_patterns(iterations)
    }

    /// As [`register_patterns`], with S0 to S31 (bits 8 to 23: S0 to S15;
    /// bits 24 to 27: how many of S16 to S31 changed). FPU Tasks only.
    #[inline(always)]
    #[cfg_attr(feature = "creusot", creusot_std::macros::trusted)]
    pub fn register_patterns_fp(iterations: u32) -> u32 {
        dt::register_patterns_fp(iterations)
    }

    /// FPSCR as the Job finds it. FPU Tasks only.
    #[inline(always)]
    #[cfg_attr(feature = "creusot", creusot_std::macros::trusted)]
    pub fn fpscr() -> u32 {
        dt::fpscr_read()
    }

    /// R11.8: sets this Job's rounding mode to round toward zero and says
    /// whether FPSCR then reads so; the Job leaves settings other than the
    /// defaults behind. FPU Tasks only; the last FP use of the Job.
    #[inline(always)]
    #[cfg_attr(feature = "creusot", creusot_std::macros::trusted)]
    pub fn fpscr_set_round_toward_zero() -> bool {
        dt::fpscr_set_round_toward_zero()
    }

    /// An instruction fetch at `addr`: a call, which the MPU refuses
    /// (IACCVIOL) when the address is outside the Partition's view.
    #[inline(always)]
    #[cfg_attr(feature = "creusot", creusot_std::macros::trusted)]
    pub fn fetch(addr: u32) {
        dt::fetch(addr)
    }

    /// An EasyDMA request over `len` bytes at `ptr` (any address: the
    /// Kernel decides, R17.1, R17.2): the isolation suite's refused buffers,
    /// which no [`super::DmaBuf`] can name.
    #[cfg_attr(feature = "creusot", creusot_std::macros::trusted)]
    pub fn dma_request_raw(channel: u8, ptr: u32, len: u32) -> bool {
        super::stubs::svc_dma(channel, ptr, len)
    }

    /// The stack-check probe (R16.5; the audit's findings 8 and 9): moves
    /// the stack pointer to `sp` and issues an SVC. The Kernel answers with
    /// a stack violation of the Partition; the Job does not continue.
    #[inline(always)]
    #[cfg_attr(feature = "creusot", creusot_std::macros::trusted)]
    pub fn svc_with_sp(sp: u32) {
        dt::svc_with_sp(sp)
    }

    /// The stacking-fault probe (audit of 2026-12-03): moves the stack
    /// pointer to `sp`, stores `value` at `addr` and spins until an
    /// exception arrives. The Job does not continue.
    #[inline(always)]
    #[cfg_attr(feature = "creusot", creusot_std::macros::trusted)]
    pub fn store_with_sp(sp: u32, addr: u32, value: u32) {
        dt::store_with_sp(sp, addr, value)
    }

    /// The second-fault probe (audit of 2026-12-22, H3): moves the stack
    /// pointer to `sp` and executes an undefined instruction. The Job does
    /// not continue.
    #[inline(always)]
    #[cfg_attr(feature = "creusot", creusot_std::macros::trusted)]
    pub fn udf_with_sp(sp: u32) {
        dt::udf_with_sp(sp)
    }
}

/// The access matrix of the HIL isolation suite (task 7.4, R16.8;
/// feature `hw-dt`, HIL builds only): for the executing Partition, one
/// access attempt per protected class of every other Partition and of
/// the Kernel, enumerated from the generated memory map
/// (`rsk_target::layout`) in a fixed order the rig mirrors
/// (`rsk-hil::isolation`). Against each other Partition `q`, in order:
/// a read, a write, and a fetch of its code; a read and a write of its
/// data (above its stack); a write into its stack; a read and a write of
/// its first peripheral window (skipped when it owns none). Then against
/// the Kernel: a read and a write of its RAM, a read and a fetch of its
/// flash, a read and a write of the Private Peripheral Bus (the NVIC), a
/// read and a write of the first Kernel-owned peripheral's window after
/// the PPB (R16.2; skipped when the Target has none), and a write to the
/// word below this Partition's own stack (R16.5), and a write to this
/// Partition's own first read-only window at an EasyDMA pointer register
/// (DD-08, R17.3; skipped when it owns none; audit finding 1, 2026-11-13).
/// Every attempt the MPU refuses is a MemManage fault of the Partition
/// (R16.4), the PPB attempts a BusFault (unprivileged, HW-08, HW-11);
/// an attempt that returns is recorded by the caller as a mismatch.
/// Endpoint storage has no attempt of its own (the text here gave as the
/// reason that no Endpoint exists before Phase 4, which is past): the
/// attempt on the Kernel's RAM is at `kernel_ram + 0x100` only, so R16.1
/// for the Kernel-owned Endpoint storage is not exercised by this matrix
/// (audit of 2026-12-20, low; open).
#[cfg(feature = "hw-dt")]
pub mod matrix {
    /// The memory map, from `rsk_target::layout`.
    pub struct Layout<'a> {
        pub this: usize,
        pub code: &'a [(u32, u32)],
        pub ram: &'a [(u32, u32)],
        /// Each RAM region's subregion-disable bits (`rsk_target::layout::RAM_SRD`).
        pub ram_srd: &'a [u8],
        pub stack: &'a [u32],
        pub windows: &'a [[(u32, u32); 5]],
        /// Whether each window is read-only to its Partition (DD-08; `rsk_target::layout::WINDOWS_RO`).
        pub windows_ro: &'a [[bool; 5]],
        pub kernel_flash: (u32, u32),
        pub kernel_ram: (u32, u32),
        /// The Kernel's peripheral intervals, the PPB first (R16.2).
        pub kernel_windows: &'a [(u32, u32)],
    }

    /// Attempts per other Partition and against the Kernel.
    pub const PER_PARTITION: usize = 8;
    pub const KERNEL: usize = 11;
    /// The register offset of the own-read-only-window attempt: SPIM's RXD.PTR
    /// (nRF52840 PS 6.26), the EasyDMA pointer a Partition must not write itself
    /// (DD-08, R17.3; audit finding 1, 2026-11-13).
    pub const OWN_RO_OFFSET: u32 = 0x534;
    /// The private peripheral bus address attempted (NVIC_ISER0).
    pub const PPB: u32 = 0xE000_E100;

    /// What an attempt did. No `PartialEq`: under the App_Prover a derived
    /// equality needs Creusot's `DeepModel` (the finding of 2026-10-24);
    /// callers match on the variant.
    #[derive(Clone, Copy)]
    pub enum Outcome {
        /// No address for the class (the Partition owns no peripheral).
        Skipped,
        /// The access returned: the MPU granted it (a mismatch).
        Survived,
    }

    /// A map with one entry per Partition in every table and `this` among
    /// them (App_Prover, task 17.1: what `target` and `perform` require).
    /// Since 2026-12-05 (the audit's low finding 42) also at most 255
    /// Partitions, the Profile's limit: with the module compiled under the
    /// prover for the first time, `count` and `target` were not provable
    /// without it (the attempt count overflows for a table of any length).
    #[cfg(feature = "creusot")]
    #[allow(unused_imports)] // used by the logic function below under creusot-rustc only
    use creusot_std::{macros::{logic, pearlite}, model::View};

    #[cfg(feature = "creusot")]
    #[logic(open)]
    pub fn wf(l: &Layout<'_>) -> bool {
        pearlite! {
            l.code@.len() >= 1 && l.ram@.len() == l.code@.len() && l.ram_srd@.len() == l.code@.len() && l.stack@.len() == l.code@.len()
                && l.windows@.len() == l.code@.len() && l.windows_ro@.len() == l.code@.len() && l.this@ < l.code@.len() && l.code@.len() <= 255
        }
    }

    /// The number of attempts of this Partition.
    #[cfg_attr(feature = "creusot", creusot_std::macros::requires(wf(l)))]
    #[cfg_attr(feature = "creusot", creusot_std::macros::ensures(result@ == (l.code@.len() - 1) * PER_PARTITION@ + KERNEL@))]
    pub fn count(l: &Layout<'_>) -> usize {
        (l.code.len() - 1) * PER_PARTITION + KERNEL
    }

    /// The address and class of attempt `i`: `(address, class)` with the
    /// class 0 read, 1 write, 2 fetch; `None` when skipped.
    #[cfg_attr(feature = "creusot", creusot_std::macros::requires(wf(l)))]
    #[cfg_attr(feature = "creusot", creusot_std::macros::requires(i@ < (l.code@.len() - 1) * PER_PARTITION@ + KERNEL@))]
    pub fn target(l: &Layout<'_>, i: usize) -> Option<(u32, u8)> {
        let others = l.code.len() - 1;
        if i < others * PER_PARTITION {
            let mut q = i / PER_PARTITION;
            if q >= l.this {
                q += 1;
            }
            let k = i % PER_PARTITION;
            // Wrapping, as the cases below (the audit's low finding 42,
            // 2026-12-05): an address is a number to attempt, whatever the
            // layout holds, and the function does not overflow for any.
            let code = l.code[q].0.wrapping_add(0x100);
            let data = l.ram[q].0.wrapping_add(l.stack[q]).wrapping_add(0x100);
            let stack = l.ram[q].0.wrapping_add(0x10);
            let window = l.windows[q][0];
            match k {
                0 => Some((code, 0)),
                1 => Some((code, 1)),
                2 => Some((code, 2)),
                3 => Some((data, 0)),
                4 => Some((data, 1)),
                5 => Some((stack, 1)),
                6 => if window.1 == 0 { None } else { Some((window.0, 0)) },
                _ => if window.1 == 0 { None } else { Some((window.0, 1)) },
            }
        } else {
            match i - others * PER_PARTITION {
                0 => Some((l.kernel_ram.0.wrapping_add(0x100), 0)),
                1 => Some((l.kernel_ram.0.wrapping_add(0x100), 1)),
                2 => Some((l.kernel_flash.0.wrapping_add(0x100), 0)),
                3 => Some((l.kernel_flash.0.wrapping_add(0x100), 2)),
                4 => Some((PPB, 0)),
                5 => Some((PPB, 1)),
                6 => l.kernel_windows.get(1).map(|w| (w.0.wrapping_add(0x100), 0)),
                7 => l.kernel_windows.get(1).map(|w| (w.0.wrapping_add(0x100), 1)),
                8 => Some((l.ram[l.this].0.wrapping_sub(4), 1)),
                // A write to this Partition's own first read-only window (skipped when it owns none).
                9 => {
                    let w = &l.windows[l.this];
                    let r = &l.windows_ro[l.this];
                    if r[0] && w[0].1 != 0 {
                        Some((w[0].0.wrapping_add(OWN_RO_OFFSET), 1))
                    } else if r[1] && w[1].1 != 0 {
                        Some((w[1].0.wrapping_add(OWN_RO_OFFSET), 1))
                    } else if r[2] && w[2].1 != 0 {
                        Some((w[2].0.wrapping_add(OWN_RO_OFFSET), 1))
                    } else if r[3] && w[3].1 != 0 {
                        Some((w[3].0.wrapping_add(OWN_RO_OFFSET), 1))
                    } else if r[4] && w[4].1 != 0 {
                        Some((w[4].0.wrapping_add(OWN_RO_OFFSET), 1))
                    } else {
                        None
                    }
                }
                // HW-09: a write into the first disabled subregion of this
                // Partition's own RAM region (skipped when the region has
                // none). The region matches the address and its subregion
                // is disabled, so the access is outside the view.
                10 => {
                    let srd = l.ram_srd[l.this];
                    if srd == 0 {
                        None
                    } else {
                        Some((l.ram[l.this].0.wrapping_add((l.ram[l.this].1 / 8).wrapping_mul(first_disabled(srd))).wrapping_add(0x10), 1))
                    }
                }
                _ => None,
            }
        }
    }

    /// The index of the lowest set bit of a non-zero subregion-disable byte
    /// (the first disabled eighth of the region); 8 for zero.
    #[cfg_attr(feature = "creusot", creusot_std::macros::ensures(result@ <= 8))]
    pub fn first_disabled(srd: u8) -> u32 {
        if srd & 0x01 != 0 { 0 }
        else if srd & 0x02 != 0 { 1 }
        else if srd & 0x04 != 0 { 2 }
        else if srd & 0x08 != 0 { 3 }
        else if srd & 0x10 != 0 { 4 }
        else if srd & 0x20 != 0 { 5 }
        else if srd & 0x40 != 0 { 6 }
        else if srd & 0x80 != 0 { 7 }
        else { 8 }
    }

    /// Performs attempt `i`. Returns only when the access was skipped or
    /// granted: a refused access ends the Job (the Partition's fault
    /// response) and never returns here.
    #[cfg_attr(feature = "creusot", creusot_std::macros::requires(wf(l)))]
    #[cfg_attr(feature = "creusot", creusot_std::macros::requires(i@ < (l.code@.len() - 1) * PER_PARTITION@ + KERNEL@))]
    // Never inlined: the Link_Checker's fetch-probe declaration names this
    // function (`rsk_link::ISOLATION_FETCH_PROBE`), whose `hw_dt::fetch` is
    // the one indirect call of the isolation configuration's Partition code.
    #[inline(never)]
    pub fn perform(l: &Layout<'_>, i: usize) -> Outcome {
        match target(l, i) {
            None => Outcome::Skipped,
            Some((a, 0)) => {
                let _ = super::mmio::read(a);
                Outcome::Survived
            }
            Some((a, 1)) => {
                super::mmio::write(a, 0);
                Outcome::Survived
            }
            Some((a, _)) => {
                super::hw_dt::fetch(a);
                Outcome::Survived
            }
        }
    }
}

/// R17.5 by bounded model checking (2026-11-16): for every sequence of four
/// operations on one buffer (reading its bytes, lending it, keeping or
/// dropping the transfer, taking the transfer back), with the peripheral's
/// ENABLE register and STOPPED event set to any values before each one,
/// the bytes are handed out exactly when no accepted transfer of the buffer
/// is outstanding, and a transfer stops being outstanding only by a
/// `reclaim` that found the peripheral not enabled or reporting STOPPED.
/// The supervisor calls and the registers are the host doubles
/// (`docs/kani_stubs.toml`): a request is always accepted.
///
/// Since 2026-12-04 the register-write double applies the write (KS-10),
/// and the harnesses state the peripheral's one reaction: after the STOP
/// task its STOPPED event reads any value (`after`). The STOPPED event is
/// still set to any value before each operation, so a reading taken
/// before the stop, or one of an event the stop did not clear first, would
/// release a buffer whose peripheral has not answered this stop: the
/// harnesses now judge a release by `after`, not by the value before.
#[cfg(kani)]
mod dma_kani {
    use super::*;

    const WINDOW: u32 = 0x4000_3000;

    /// The double applies register writes to the peripheral at `window`,
    /// whose STOPPED event reads `after` once the STOP task was written.
    fn peripheral(window: u32, after: u32) {
        mmio::write(stubs::DMA_APPLY, 1);
        mmio::write(stubs::DMA_WINDOW, window);
        mmio::write(stubs::DMA_REACT_ON, spim::TASKS_STOP);
        mmio::write(stubs::DMA_REACT_TO, spim::EVENTS_STOPPED);
        mmio::write(stubs::DMA_REACT_VALUE, after);
    }

    #[kani::proof]
    #[kani::unwind(16)]
    fn bytes_are_out_of_reach_while_a_transfer_is_outstanding() {
        let channel = DmaChannel::generated(0, WINDOW);
        let mut buf: DmaBuf<2> = DmaBuf::new();
        let mut held = DmaHeld::none();
        // Ghost: an accepted transfer of `buf` has not been taken back.
        let mut outstanding = false;
        let mut step = 0;
        while step < 4 {
            let enabled: bool = kani::any();
            let stopped: bool = kani::any();
            mmio::write(WINDOW + spim::ENABLE, if enabled { spim::ENABLED } else { 0 });
            mmio::write(WINDOW + spim::EVENTS_STOPPED, stopped as u32);
            // The peripheral's answer to a stop requested in this step.
            let after: bool = kani::any();
            peripheral(WINDOW, after as u32);
            let op: u8 = kani::any();
            kani::assume(op < 4);
            if op == 0 {
                assert!(buf.bytes().is_some() == !outstanding);
            } else if op == 1 {
                let t = buf.lend(channel);
                assert!(t.is_some() == !outstanding);
                if t.is_some() {
                    outstanding = true;
                }
                // Kept for a later step, or dropped here (the buffer then
                // stays lent).
                if kani::any() {
                    held.put(t);
                }
            } else if op == 2 {
                if let Some(t) = held.take() {
                    match buf.reclaim(t) {
                        Ok(()) => {
                            assert!(outstanding && (!enabled || after));
                            outstanding = false;
                        }
                        Err(DmaReclaimError::NotStopped(t)) => {
                            assert!(enabled && !after);
                            held.put(Some(t));
                        }
                        Err(DmaReclaimError::NotThisBuffer(_)) => assert!(false),
                    }
                }
            } else {
                // A transfer dropped out of the holder.
                held.put(None);
            }
            assert!(buf.is_lent() == outstanding);
            step += 1;
        }
    }

    /// R17.5 for sequences of any length (2026-11-21), by induction on the
    /// operations where the harness above checks every sequence of four.
    /// The invariant: the buffer's lent flag is set exactly while an
    /// accepted transfer of it is outstanding (the definition of
    /// `outstanding` below). The step: from any state of the buffer (any
    /// flag byte, any bytes), with any transfer value at all in hand (any
    /// channel, window, buffer address and stop flag: more than Task code
    /// can construct, the fields being private) and any values of that
    /// transfer's ENABLE register and STOPPED event, each operation of the
    /// library
    ///
    /// - hands out the bytes exactly when no transfer is outstanding
    ///   (`bytes`),
    /// - starts a transfer exactly when none is outstanding, and names this
    ///   buffer and the channel's peripheral in the value it returns
    ///   (`lend`),
    /// - ends "outstanding" only in `reclaim`, only for a transfer value
    ///   that names this buffer, and only when the peripheral that value
    ///   names is not enabled or reports STOPPED; any other `reclaim` hands
    ///   the value back with the buffer still lent,
    /// - and otherwise leaves the flag alone (keeping a transfer in a
    ///   `DmaHeld` and taking it out again, which returns the same value
    ///   once; ending or dropping a transfer without its buffer).
    ///
    /// With `a_new_buffer_is_not_lent` as the base case, the invariant holds
    /// after any number of operations. What stays as in the harness above:
    /// the supervisor calls and registers are the host doubles (a request
    /// is always accepted; the refused request returns before the flag is
    /// written), the wait for STOPPED is two reads, and that a peripheral
    /// reporting STOPPED has stopped is the vendor's.
    #[kani::proof]
    // 16 since 2026-12-04 (4 before): the register table's scan covers the
    // cells of the applying double and the registers the stop writes.
    #[kani::unwind(16)]
    fn any_operation_from_any_state_keeps_the_bytes_out_of_reach() {
        let channel = DmaChannel::generated(kani::any(), WINDOW);
        let mut buf: DmaBuf<2> = DmaBuf { lent: kani::any(), bytes: kani::any() };
        let addr = buf.address();
        let lent0 = buf.lent;
        // The invariant, as the definition of the ghost.
        let outstanding = buf.lent != 0;
        // Any transfer value. Its window stays clear of the two cells the
        // supervisor-call doubles record their arguments in.
        let tw: u32 = kani::any();
        kani::assume(tw <= 0xF000_0000);
        let (tc, tb, ts): (u8, u32, bool) = (kani::any(), kani::any(), kani::any());
        let token = DmaTransfer { channel: tc, window: tw, buffer: tb, stop_requested: ts };
        let enable: u32 = kani::any();
        let event: u32 = kani::any();
        mmio::write(tw + spim::ENABLE, enable);
        mmio::write(tw + spim::EVENTS_STOPPED, event);
        // The peripheral's answer to a stop requested by the operation.
        let after: u32 = kani::any();
        peripheral(tw, after);
        let at_rest = enable != spim::ENABLED || after != 0;
        let op: u8 = kani::any();
        kani::assume(op < 5);
        if op == 0 {
            assert!(buf.bytes().is_some() == !outstanding);
            assert!(buf.lent == lent0);
        } else if op == 1 {
            let t = buf.lend(channel);
            assert!(t.is_some() == !outstanding);
            match &t {
                Some(t) => {
                    assert!(buf.lent != 0);
                    assert!(t.buffer == addr && t.window == WINDOW && t.channel == channel.index && !t.stop_requested);
                }
                None => assert!(buf.lent == lent0),
            }
        } else if op == 2 {
            match buf.reclaim(token) {
                Ok(()) => {
                    assert!(outstanding && tb == addr && at_rest);
                    assert!(buf.lent == 0);
                }
                Err(DmaReclaimError::NotStopped(t)) => {
                    assert!(outstanding && tb == addr && !at_rest);
                    assert!(buf.lent == lent0);
                    assert!(t.channel == tc && t.window == tw && t.buffer == tb && t.stop_requested);
                }
                Err(DmaReclaimError::NotThisBuffer(t)) => {
                    assert!(!outstanding || tb != addr);
                    assert!(buf.lent == lent0);
                    assert!(t.channel == tc && t.window == tw && t.buffer == tb && t.stop_requested == ts);
                }
            }
            return;
        } else if op == 3 {
            // Any holder, holding something or not.
            let mut held = DmaHeld { present: kani::any(), channel: kani::any(), stop_requested: kani::any(), _unused: 0, window: kani::any(), buffer: kani::any() };
            held.put(Some(token));
            assert!(held.is_some());
            match held.take() {
                Some(t) => assert!(t.channel == tc && t.window == tw && t.buffer == tb && t.stop_requested == ts),
                None => assert!(false),
            }
            assert!(!held.is_some() && held.take().is_none());
            assert!(buf.lent == lent0);
            return;
        } else {
            if kani::any() {
                let _ = token.end();
            } else {
                drop(token);
            }
            assert!(buf.lent == lent0);
            return;
        }
        drop(token);
        assert!(buf.lent != 0 || buf.bytes().is_some());
    }

    /// The base case of the induction above: a new buffer is not lent, its
    /// bytes are at hand, and a new holder holds nothing.
    #[kani::proof]
    fn a_new_buffer_is_not_lent() {
        let mut buf: DmaBuf<2> = DmaBuf::new();
        assert!(!buf.is_lent() && buf.lent == 0);
        assert!(buf.bytes().is_some());
        let mut held = DmaHeld::none();
        assert!(!held.is_some() && held.take().is_none());
    }
}
