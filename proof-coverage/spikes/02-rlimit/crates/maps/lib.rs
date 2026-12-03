// Spike 2 crate `maps`: Set and Map reasoning with broadcast lemmas, a trait
// with a specification, bit-vector and nonlinear assertions (separate solver
// contexts), and a small state machine with a well-formedness invariant.
use vstd::prelude::*;
use vstd::set_lib::*;

verus! {

broadcast use {vstd::set::group_set_lemmas, vstd::map::group_map_lemmas, vstd::set_lib::group_set_lib_default};

pub proof fn lemma_insert_len(s: Set<int>, x: int)
    requires !s.contains(x),
    ensures s.insert(x).len() == s.len() + 1,
{
}

pub proof fn lemma_union_subset(a: Set<int>, b: Set<int>)
    ensures a.subset_of(a.union(b)), b.subset_of(a.union(b)),
{
}

pub proof fn lemma_range_len(lo: int, hi: int)
    requires lo <= hi,
    ensures set_int_range(lo, hi).len() == hi - lo,
{
    lemma_int_range(lo, hi);
}

pub proof fn lemma_map_insert_remove(m: Map<int, int>, k: int, v: int)
    requires !m.dom().contains(k),
    ensures m.insert(k, v).remove(k) =~= m,
{
}

pub proof fn lemma_map_values(m: Map<int, int>, k1: int, k2: int)
    requires m.dom().contains(k1), m.dom().contains(k2), k1 != k2,
    ensures m.insert(k1, 0)[k2] == m[k2], m.insert(k1, 0).dom() == m.dom(),
{
    assert(m.insert(k1, 0).dom() =~= m.dom());
}

pub struct Registry {
    pub ids: Ghost<Set<int>>,
    pub owner: Ghost<Map<int, int>>,
    pub count: u64,
}

impl Registry {
    pub open spec fn wf(&self) -> bool {
        &&& self.ids@.len() == self.count
        &&& self.owner@.dom() == self.ids@
    }

    pub fn new() -> (r: Self)
        ensures r.wf(), r.count == 0,
    {
        Registry { ids: Ghost(Set::empty()), owner: Ghost(Map::empty()), count: 0 }
    }

    pub fn add(&mut self, id: Ghost<int>, who: Ghost<int>)
        requires old(self).wf(), !old(self).ids@.contains(id@), old(self).count < 1000,
        ensures final(self).wf(), final(self).count == old(self).count + 1,
            final(self).ids@ == old(self).ids@.insert(id@),
            final(self).owner@[id@] == who@,
    {
        proof { lemma_insert_len(self.ids@, id@); }
        self.ids = Ghost(self.ids@.insert(id@));
        self.owner = Ghost(self.owner@.insert(id@, who@));
        self.count = self.count + 1;
    }
}

pub trait Measure {
    spec fn measure(&self) -> nat;
    fn get(&self) -> (r: u64)
        ensures r as nat == self.measure();
}

pub struct Pair { pub a: u32, pub b: u32 }

impl Measure for Pair {
    open spec fn measure(&self) -> nat { (self.a + self.b) as nat }
    fn get(&self) -> (r: u64) {
        self.a as u64 + self.b as u64
    }
}

pub fn total<T: Measure>(x: &T, y: &T) -> (r: u128)
    ensures r == x.measure() + y.measure(),
{
    let a = x.get();
    let b = y.get();
    a as u128 + b as u128
}

pub fn low_bit(x: u32) -> (r: u32)
    ensures r == x % 2,
{
    assert(x & 1 == x % 2) by (bit_vector);
    x & 1
}

pub fn mask_low(x: u32, k: u32) -> (r: u32)
    requires k < 32,
    ensures r <= x,
{
    assert((x & !(1u32 << k)) <= x) by (bit_vector);
    x & !(1u32 << k)
}

pub proof fn lemma_mul_mono(a: int, b: int, c: int)
    requires 0 <= a <= b, 0 <= c,
    ensures a * c <= b * c,
{
    assert(a * c <= b * c) by (nonlinear_arith) requires 0 <= a <= b, 0 <= c {}
}

pub proof fn lemma_square_sum(a: int, b: int)
    ensures (a + b) * (a + b) == a * a + 2 * a * b + b * b,
{
    assert((a + b) * (a + b) == a * a + 2 * a * b + b * b) by (nonlinear_arith);
}

pub enum State { Idle, Running(u32), Done(u32) }

pub open spec fn step_ok(s: State, t: State) -> bool {
    match (s, t) {
        (State::Idle, State::Running(n)) => n == 0,
        (State::Running(n), State::Running(m)) => m == n + 1,
        (State::Running(n), State::Done(m)) => m == n,
        _ => false,
    }
}

pub fn step(s: State) -> (t: State)
    requires match s { State::Running(n) => n < 100, State::Idle => true, State::Done(_) => false },
    ensures step_ok(s, t),
{
    match s {
        State::Idle => State::Running(0),
        State::Running(n) => if n < 10 { State::Running(n + 1) } else { State::Done(n) },
        State::Done(n) => State::Done(n),
    }
}

pub proof fn lemma_set_filter(s: Set<int>)
    ensures s.filter(|x: int| x > 0).subset_of(s), s.filter(|x: int| x > 0).len() <= s.len(),
{
    assert(s.filter(|x: int| x > 0).subset_of(s));
    vstd::set_lib::lemma_len_subset(s.filter(|x: int| x > 0), s);
}

} // verus!
