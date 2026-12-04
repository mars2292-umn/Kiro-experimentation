// Spike 6 reproducer: which assertions of a function's query are Prelude,
// which come from a Source_Element, and which are uncertain.
// Every construct below is referenced by name in FINDINGS.md.
use vstd::prelude::*;

verus! {

// ---- datatypes (datatype axioms) -------------------------------------------
pub struct Point {
    pub x: int,
    pub y: int,
}

pub enum Shape {
    Circle { r: nat },
    Rect { w: nat, h: nat },
}

// ---- user spec functions ---------------------------------------------------
pub open spec fn area(s: Shape) -> nat {
    match s {
        Shape::Circle { r } => 3 * r * r,
        Shape::Rect { w, h } => w * h,
    }
}

pub closed spec fn secret(x: int) -> int {
    x + 1
}

pub open spec fn sum_to(n: nat) -> nat
    decreases n,
{
    if n == 0 {
        0
    } else {
        n + sum_to((n - 1) as nat)
    }
}

// ---- broadcast lemma (verified) and group -----------------------------------
pub broadcast proof fn lemma_sum_to_ge(n: nat)
    ensures
        #[trigger] sum_to(n) >= n,
    decreases n,
{
    if n > 0 {
        lemma_sum_to_ge((n - 1) as nat);
    }
}

// Monotonicity needs induction: with the default fuel of 1, unfolding
// sum_to's definition cannot relate sum_to(n) and sum_to(n + 5).
pub broadcast proof fn lemma_sum_to_mono(a: nat, b: nat)
    requires
        a <= b,
    ensures
        #[trigger] sum_to(a) <= #[trigger] sum_to(b),
    decreases b,
{
    if a < b {
        lemma_sum_to_mono(a, (b - 1) as nat);
    }
}

pub broadcast group group_sum {
    lemma_sum_to_ge,
    lemma_sum_to_mono,
}

// ---- user axioms (external_body proof fns) ---------------------------------
#[verifier::external_body]
pub proof fn axiom_secret_pos(x: int)
    ensures
        x >= 0 ==> secret(x) > 0,
{
}

// An uninterpreted spec fn: only the axiom below says anything about it.
pub uninterp spec fn g(x: int) -> int;

#[verifier::external_body]
pub broadcast proof fn axiom_g_mono(a: int, b: int)
    requires
        a <= b,
    ensures
        #[trigger] g(a) <= #[trigger] g(b),
{
}

// ---- type invariant ---------------------------------------------------------
pub struct Even {
    v: u64,
}

impl Even {
    #[verifier::type_invariant]
    spec fn inv(self) -> bool {
        self.v % 2 == 0
    }

    pub fn get(&self) -> (r: u64)
        ensures
            r % 2 == 0,
    {
        proof {
            use_type_invariant(self);
        }
        self.v
    }
}

// ---- trait with a requires clause, and an impl ------------------------------
pub trait Measure {
    spec fn size(&self) -> nat;

    fn measure(&self) -> (r: u64)
        requires
            self.size() < 100,
        ensures
            r as nat == self.size();
}

pub struct Small {
    pub n: u8,
}

impl Measure for Small {
    open spec fn size(&self) -> nat {
        self.n as nat
    }

    fn measure(&self) -> (r: u64) {
        self.n as u64
    }
}

// ---- functions under test ---------------------------------------------------

// Precondition contradictory by plain arithmetic.
pub fn contra_arith(x: u64, y: u64) -> (r: u64)
    requires
        x > 10,
        x < 5,
    ensures
        r == 0,
{
    // body irrelevant: vacuous
    x + y
}

// Precondition contradictory only through a spec fn definition (area).
pub fn contra_spec(s: Shape)
    requires
        s is Rect,
        s->w == 0,
        area(s) > 0,
{
}

// Precondition contradictory only through a type constraint (u8 bound).
pub fn contra_type(b: u8)
    requires
        b > 300,
{
}

// Precondition contradictory only through a broadcast lemma (monotonicity),
// enabled by a `broadcast use` statement in the body.
pub fn contra_broadcast(n: u64)
    requires
        sum_to(n as nat) > sum_to(n as nat + 5),
{
    proof {
        broadcast use group_sum;
    }
}

// Precondition contradictory only through a user axiom used in a broadcast.
pub fn contra_axiom(a: u64)
    requires
        g(a as int) > g(a as int + 1),
{
    proof {
        broadcast use axiom_g_mono;
    }
}

// Precondition contradictory only through the type invariant of a parameter.
pub fn contra_typeinv(e: &Even)
    requires
        e.get_v() % 2 == 1,
{
    proof {
        use_type_invariant(e);
    }
}

impl Even {
    pub closed spec fn get_v(&self) -> u64 {
        self.v
    }
}

// Satisfiable precondition touching spec fns, datatypes, and a closed fn.
pub fn sat_fn(x: u64, p: Point, s: Shape) -> (r: u64)
    requires
        x > 10,
        x < 1000,
        p.x < p.y,
        area(s) > 5,
        secret(p.x) > 0,
    ensures
        r > 10,
{
    proof {
        axiom_secret_pos(p.y);
        lemma_sum_to_ge(3);
    }
    let mut i: u64 = x;
    while i > 11
        invariant
            10 < i <= x,
        decreases i,
    {
        i = i - 1;
    }
    assert(i == 11);
    let t = if x > 500 { x - 1 } else { x + 1 };
    assume(t > 0);
    i
}

// Generic function: trait-bound type constraint plus contradictory requires
// through the trait's spec fn.
pub fn contra_generic<T: Measure>(t: &T)
    requires
        t.size() > 5,
        t.size() < 3,
{
}

// Opaque spec fn: the contradiction needs its definition, which is hidden
// unless a body statement reveals it.
#[verifier::opaque]
pub open spec fn opq(x: int) -> bool {
    x > 0
}

pub fn contra_opaque(x: u64)
    requires
        opq(x as int),
        x == 0,
{
    proof {
        reveal(opq);
    }
}

// User quantifier inside a requires clause; contradictory by instantiation.
pub fn contra_forall(x: u64)
    requires
        forall|i: int| #[trigger] secret(i) > i + 5,
        secret(x as int) == x as int + 1,
{
}

// Mutable reference parameter.
pub fn contra_mut(v: &mut u64)
    requires
        *old(v) > 5,
        *old(v) < 3,
{
}

// Satisfiable precondition with a mutable reference and a generic.
pub fn sat_mut<T: Measure>(v: &mut u64, t: &T)
    requires
        *old(v) < 100,
        t.size() < 10,
    ensures
        *final(v) <= 100,
{
    *v = *v + 1;
}

// Proof fn with a nat parameter: its type constraint (0 <= n) is printed
// exactly like a user requires `0 <= i` on an int parameter.
pub proof fn contra_nat(n: nat, i: int)
    requires
        0 <= i,
        n < 0,
{
}

// Caller of a trait method (callee requires/ensures as hypotheses).
pub fn call_measure(s: &Small) -> (r: u64)
    requires
        s.n < 50,
    ensures
        r < 50,
{
    s.measure()
}

// Module-level `broadcast use`: the broadcast lemma becomes part of every
// query of this module (a separate module context, logs/m2.smt2).
pub mod m2 {
    use super::*;

    broadcast use group_sum;

    pub fn contra_broadcast_mod(n: u64)
        requires
            sum_to(n as nat) > sum_to(n as nat + 5),
    {
    }

    pub fn sat_mod(n: u64)
        requires
            sum_to(n as nat) > 3,
    {
    }
}

// A module that uses vstd collections: how big is the dependency background?
pub mod m3 {
    use vstd::prelude::*;

    pub fn contra_vec(v: &Vec<u64>, i: usize)
        requires
            i < v.len(),
            v@.len() == 0,
    {
    }

    pub fn sat_vec(v: &Vec<u64>, i: usize) -> (r: u64)
        requires
            i < v.len(),
            v@[i as int] < 7,
        ensures
            r < 7,
    {
        v[i]
    }
}

} // verus!
