//! The response-time fixed point of R29.1 (Property 16, R32.1): for one
//! Task, `w = base + Σ_j ⌈(w + J_j) / T_j⌉ · E_j` with `base = C + B + O`,
//! iterated from `base` upwards. The loop is inside `verus!`: Verus proves
//! that it terminates, that `Ok(w)` is the least fixed point of the
//! recurrence (in unbounded integer arithmetic), that `NotSchedulable(w)`
//! is returned only once the iterate (plus the Task's own jitter) exceeds
//! the deadline and is then a lower bound on every fixed point (R29.7),
//! and that every arithmetic step is checked for `u64` overflow (R29.6;
//! `Overflow` is returned instead of a wrong result).
//!
//! Interferers are the Tasks of equal or higher Priority (R29.1 `hep(i)`,
//! `j ≠ i`); the caller builds the `Term` list.

use vstd::prelude::*;

verus! {

/// One interfering Task: its release jitter, its period or MIT, and its
/// interference bound E_j (R29.4), all in CPU cycles.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Term {
    pub jitter: u64,
    pub period: u64,
    pub bound: u64,
}

/// `⌈a / t⌉` for `t > 0`.
pub open spec fn ceil_div(a: int, t: int) -> int
    recommends t > 0,
{
    (a + t - 1) / t
}

/// The interference of the terms at iterate `w` (spec, unbounded).
pub open spec fn interference(terms: Seq<Term>, w: int) -> int
    decreases terms.len(),
{
    if terms.len() == 0 {
        0
    } else {
        let t = terms[0];
        ceil_div(w + t.jitter as int, t.period as int) * (t.bound as int) + interference(terms.skip(1), w)
    }
}

/// The recurrence `f(w) = base + interference(w)`.
pub open spec fn step(base: int, terms: Seq<Term>, w: int) -> int {
    base + interference(terms, w)
}

pub open spec fn is_fixpoint(base: int, terms: Seq<Term>, w: int) -> bool {
    step(base, terms, w) == w
}

pub open spec fn terms_ok(terms: Seq<Term>) -> bool {
    forall|i: int| 0 <= i < terms.len() ==> #[trigger] terms[i].period > 0
}

proof fn lemma_ceil_div_monotone(a: int, b: int, t: int)
    requires a <= b, t > 0,
    ensures ceil_div(a, t) <= ceil_div(b, t),
{
    assert((a + t - 1) / t <= (b + t - 1) / t) by (nonlinear_arith)
        requires a <= b, t > 0;
}

proof fn lemma_ceil_div_nonneg(a: int, t: int)
    requires a >= 0, t > 0,
    ensures ceil_div(a, t) >= 0,
{
    assert((a + t - 1) / t >= 0) by (nonlinear_arith)
        requires a >= 0, t > 0;
}

/// Monotonicity of the interference in `w` (the heart of Property 16).
proof fn lemma_interference_monotone(terms: Seq<Term>, w1: int, w2: int)
    requires terms_ok(terms), w1 <= w2,
    ensures interference(terms, w1) <= interference(terms, w2),
    decreases terms.len(),
{
    if terms.len() > 0 {
        let t = terms[0];
        lemma_ceil_div_monotone(w1 + t.jitter as int, w2 + t.jitter as int, t.period as int);
        assert(terms_ok(terms.skip(1))) by {
            assert forall|i: int| 0 <= i < terms.skip(1).len() implies #[trigger] terms.skip(1)[i].period > 0 by {
                assert(terms.skip(1)[i] == terms[i + 1]);
            }
        }
        lemma_interference_monotone(terms.skip(1), w1, w2);
        let c1 = ceil_div(w1 + t.jitter as int, t.period as int);
        let c2 = ceil_div(w2 + t.jitter as int, t.period as int);
        assert(c1 * (t.bound as int) <= c2 * (t.bound as int)) by (nonlinear_arith)
            requires c1 <= c2, t.bound as int >= 0;
    }
}

proof fn lemma_interference_nonneg(terms: Seq<Term>, w: int)
    requires terms_ok(terms), w >= 0,
    ensures interference(terms, w) >= 0,
    decreases terms.len(),
{
    if terms.len() > 0 {
        let t = terms[0];
        lemma_ceil_div_nonneg(w + t.jitter as int, t.period as int);
        assert(terms_ok(terms.skip(1))) by {
            assert forall|i: int| 0 <= i < terms.skip(1).len() implies #[trigger] terms.skip(1)[i].period > 0 by {
                assert(terms.skip(1)[i] == terms[i + 1]);
            }
        }
        lemma_interference_nonneg(terms.skip(1), w);
        let c = ceil_div(w + t.jitter as int, t.period as int);
        assert(c * (t.bound as int) >= 0) by (nonlinear_arith) requires c >= 0, t.bound as int >= 0;
    }
}

/// Every iterate from `base` stays at or below every fixed point.
proof fn lemma_iterate_below_fixpoint(base: int, terms: Seq<Term>, w: int, x: int)
    requires terms_ok(terms), w <= x, is_fixpoint(base, terms, x),
    ensures step(base, terms, w) <= x,
{
    lemma_interference_monotone(terms, w, x);
}

// ------------------------------------------------ R32.2: monotonicity --
//
// 2026-12-03 (the audit's finding: monotonicity of the result in the base
// and the terms was tested only). A larger base, larger jitters and
// bounds and shorter periods never give a smaller least fixed point, and
// never turn "not schedulable" into "schedulable".

/// `a` is at most `b`, term by term: no larger jitter or bound, no
/// shorter period.
pub open spec fn terms_le(a: Seq<Term>, b: Seq<Term>) -> bool {
    &&& a.len() == b.len()
    &&& forall|i: int| 0 <= i < a.len() ==> (#[trigger] a[i]).jitter <= b[i].jitter && a[i].bound <= b[i].bound && a[i].period >= b[i].period
}

proof fn lemma_ceil_div_period(a: int, t1: int, t2: int)
    requires a >= 0, 0 < t2 <= t1,
    ensures ceil_div(a, t1) <= ceil_div(a, t2),
{
    // q1 = ceil(a / t1) is the least q with q * t1 >= a; ceil(a / t2) * t1
    // >= ceil(a / t2) * t2 >= a.
    let q1 = (a + t1 - 1) / t1;
    let q2 = (a + t2 - 1) / t2;
    assert(q2 * t2 >= a) by (nonlinear_arith) requires q2 == (a + t2 - 1) / t2, t2 > 0;
    assert(q2 >= 0) by (nonlinear_arith) requires q2 == (a + t2 - 1) / t2, t2 > 0, a >= 0;
    assert(q2 * t1 >= q2 * t2) by (nonlinear_arith) requires q2 >= 0, t2 <= t1;
    assert(q1 <= q2) by (nonlinear_arith) requires q1 == (a + t1 - 1) / t1, t1 > 0, q2 * t1 >= a;
}

/// The interference of the smaller terms is at most that of the larger.
proof fn lemma_interference_le(a: Seq<Term>, b: Seq<Term>, w: int)
    requires terms_ok(a), terms_ok(b), terms_le(a, b), w >= 0,
    ensures interference(a, w) <= interference(b, w),
    decreases a.len(),
{
    if a.len() > 0 {
        let (ta, tb) = (a[0], b[0]);
        assert(terms_ok(a.skip(1)) && terms_ok(b.skip(1)) && terms_le(a.skip(1), b.skip(1))) by {
            assert forall|i: int| 0 <= i < a.skip(1).len() implies #[trigger] a.skip(1)[i].period > 0 by {
                assert(a.skip(1)[i] == a[i + 1]);
            }
            assert forall|i: int| 0 <= i < b.skip(1).len() implies #[trigger] b.skip(1)[i].period > 0 by {
                assert(b.skip(1)[i] == b[i + 1]);
            }
            assert forall|i: int| 0 <= i < a.skip(1).len() implies (#[trigger] a.skip(1)[i]).jitter <= b.skip(1)[i].jitter
                && a.skip(1)[i].bound <= b.skip(1)[i].bound && a.skip(1)[i].period >= b.skip(1)[i].period by {
                assert(a.skip(1)[i] == a[i + 1] && b.skip(1)[i] == b[i + 1]);
            }
        }
        lemma_interference_le(a.skip(1), b.skip(1), w);
        // Jitter, then period, then bound.
        lemma_ceil_div_monotone(w + ta.jitter as int, w + tb.jitter as int, ta.period as int);
        lemma_ceil_div_period(w + tb.jitter as int, ta.period as int, tb.period as int);
        lemma_ceil_div_nonneg(w + ta.jitter as int, ta.period as int);
        let ca = ceil_div(w + ta.jitter as int, ta.period as int);
        let cb = ceil_div(w + tb.jitter as int, tb.period as int);
        assert(ca * (ta.bound as int) <= cb * (tb.bound as int)) by (nonlinear_arith)
            requires 0 <= ca <= cb, 0 <= ta.bound as int <= tb.bound as int;
    }
}

/// From a point at or below its own step and below a pre-fixed point
/// `x`, the iteration reaches a fixed point that is at most `x`.
proof fn lemma_fixpoint_below(base: int, terms: Seq<Term>, cur: int, x: int) -> (f: int)
    requires terms_ok(terms), 0 <= cur <= x, cur <= step(base, terms, cur), step(base, terms, x) <= x,
    ensures cur <= f <= x, is_fixpoint(base, terms, f),
    decreases x - cur,
{
    let next = step(base, terms, cur);
    if next == cur {
        cur
    } else {
        lemma_interference_monotone(terms, cur, x);
        lemma_interference_monotone(terms, cur, next);
        lemma_fixpoint_below(base, terms, next, x)
    }
}

/// **R32.2.** With a base and terms that are no larger, every fixed point
/// of the larger recurrence bounds a fixed point of the smaller one; so
/// the least fixed point `w` of the smaller is at most any fixed point
/// `x` of the larger (its least one among them).
pub proof fn lemma_fixpoint_monotone(base: int, terms: Seq<Term>, base2: int, terms2: Seq<Term>, w: int, x: int)
    requires
        terms_ok(terms), terms_ok(terms2), terms_le(terms, terms2), 0 <= base <= base2,
        x >= 0, is_fixpoint(base2, terms2, x),
        forall|y: int| y >= 0 && is_fixpoint(base, terms, y) ==> w <= y,
    ensures w <= x,
{
    lemma_interference_le(terms, terms2, x);
    lemma_interference_nonneg(terms, base);
    lemma_interference_nonneg(terms2, x);
    let f = lemma_fixpoint_below(base, terms, base, x);
}

/// **R32.2 for the verdict.** A lower bound `w` on the smaller
/// recurrence's fixed points that already misses the deadline is one on
/// the larger recurrence's: with a jitter that is no smaller, no fixed
/// point of the larger meets the deadline (what `fixpoint` returns as
/// `NotSchedulable` stays so).
pub proof fn lemma_not_schedulable_stays(base: int, terms: Seq<Term>, base2: int, terms2: Seq<Term>, w: int, x: int, jitter: int, jitter2: int, deadline: int)
    requires
        terms_ok(terms), terms_ok(terms2), terms_le(terms, terms2), 0 <= base <= base2,
        x >= 0, is_fixpoint(base2, terms2, x),
        forall|y: int| y >= 0 && is_fixpoint(base, terms, y) ==> w <= y,
        jitter + w > deadline, jitter <= jitter2,
    ensures jitter2 + x > deadline,
{
    lemma_fixpoint_monotone(base, terms, base2, terms2, w, x);
}

/// One term's interference at iterate `w`.
pub open spec fn term_cost(t: Term, w: int) -> int {
    ceil_div(w + t.jitter as int, t.period as int) * (t.bound as int)
}

/// The interference of a list with one more term at its end.
pub proof fn lemma_interference_push(ts: Seq<Term>, t: Term, w: int)
    ensures interference(ts.push(t), w) == interference(ts, w) + term_cost(t, w),
    decreases ts.len(),
{
    if ts.len() == 0 {
        assert(ts.push(t).skip(1) =~= Seq::<Term>::empty());
        assert(ts.push(t)[0] == t);
        assert(interference(ts.push(t).skip(1), w) == 0);
    } else {
        assert(ts.push(t).skip(1) =~= ts.skip(1).push(t));
        assert(ts.push(t)[0] == ts[0]);
        lemma_interference_push(ts.skip(1), t, w);
    }
}

/// A term with no larger jitter and bound and no shorter period costs no
/// more; a term costs nothing negative.
pub proof fn lemma_term_cost_le(a: Term, b: Term, w: int)
    requires a.jitter <= b.jitter, a.period >= b.period, b.period > 0, a.bound <= b.bound, w >= 0,
    ensures 0 <= term_cost(a, w) <= term_cost(b, w),
{
    lemma_ceil_div_monotone(w + a.jitter as int, w + b.jitter as int, a.period as int);
    lemma_ceil_div_period(w + b.jitter as int, a.period as int, b.period as int);
    lemma_ceil_div_nonneg(w + a.jitter as int, a.period as int);
    let ca = ceil_div(w + a.jitter as int, a.period as int);
    let cb = ceil_div(w + b.jitter as int, b.period as int);
    assert(ca * (a.bound as int) <= cb * (b.bound as int)) by (nonlinear_arith)
        requires 0 <= ca <= cb, 0 <= a.bound as int <= b.bound as int;
    assert(ca * (a.bound as int) >= 0) by (nonlinear_arith)
        requires 0 <= ca, 0 <= a.bound as int;
}

pub proof fn lemma_terms_ok_push(ts: Seq<Term>, t: Term)
    requires terms_ok(ts), t.period > 0,
    ensures terms_ok(ts.push(t)),
{
    assert forall|i: int| 0 <= i < ts.push(t).len() implies #[trigger] ts.push(t)[i].period > 0 by {
        if i < ts.len() {
            assert(ts.push(t)[i] == ts[i]);
        }
    }
}

/// **R32.2, by the interference at one point.** As
/// `lemma_fixpoint_monotone`, for two term lists that need not have the
/// same shape: it is enough that the smaller recurrence's interference at
/// the larger one's fixed point `x` is no larger. A fixed point of the
/// smaller recurrence then lies at or below `x`.
pub proof fn lemma_fixpoint_at_most(base: int, terms: Seq<Term>, base2: int, terms2: Seq<Term>, x: int) -> (f: int)
    requires
        terms_ok(terms), terms_ok(terms2), 0 <= base <= base2,
        x >= 0, is_fixpoint(base2, terms2, x),
        interference(terms, x) <= interference(terms2, x),
    ensures 0 <= f <= x, is_fixpoint(base, terms, f),
{
    lemma_interference_nonneg(terms, base);
    lemma_interference_nonneg(terms2, x);
    lemma_fixpoint_below(base, terms, base, x)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outcome {
    /// The least fixed point `w` (the response time is `jitter + w`).
    Fixpoint(u64),
    /// The iterate exceeded the deadline (R29.7): a lower bound on `w`.
    NotSchedulable(u64),
    /// `u64` arithmetic would have overflowed (R29.6).
    Overflow,
}

/// `⌈a / t⌉` in `u64`, `None` on overflow.
fn ceil_div_exec(a: u64, t: u64) -> (r: Option<u64>)
    requires t > 0,
    ensures r.is_some() ==> r.unwrap() as int == ceil_div(a as int, t as int),
{
    if a > u64::MAX - (t - 1) {
        return None;
    }
    Some((a + (t - 1)) / t)
}

/// The interference at `w` in `u64`; `None` on overflow. Mirrors the spec
/// term by term so that the postcondition follows the recursion.
fn interference_exec(terms: &Vec<Term>, from: usize, w: u64) -> (r: Option<u64>)
    requires terms_ok(terms@), from <= terms.len(),
    ensures r.is_some() ==> r.unwrap() as int == interference(terms@.skip(from as int), w as int),
    decreases terms.len() - from,
{
    if from == terms.len() {
        assert(terms@.skip(from as int).len() == 0);
        return Some(0);
    }
    let t = terms[from];
    assert(t.period > 0);
    if w > u64::MAX - t.jitter {
        return None;
    }
    let jobs = match ceil_div_exec(w + t.jitter, t.period) {
        Some(j) => j,
        None => return None,
    };
    assert((jobs as int) * (t.bound as int) < 0x1_0000_0000_0000_0000_0000_0000_0000_0000) by (nonlinear_arith)
        requires jobs < 0x1_0000_0000_0000_0000, t.bound < 0x1_0000_0000_0000_0000;
    let product: u128 = (jobs as u128) * (t.bound as u128);
    if product > u64::MAX as u128 {
        return None;
    }
    let product = product as u64;
    assert(terms_ok(terms@.skip(from as int + 1))) by {
        assert forall|i: int| 0 <= i < terms@.skip(from as int + 1).len() implies #[trigger] terms@.skip(from as int + 1)[i].period > 0 by {
            assert(terms@.skip(from as int + 1)[i] == terms@[from as int + 1 + i]);
        }
    }
    let rest = match interference_exec(terms, from + 1, w) {
        Some(r) => r,
        None => return None,
    };
    if product > u64::MAX - rest {
        return None;
    }
    assert(terms@.skip(from as int)[0] == t);
    assert(terms@.skip(from as int).skip(1) =~= terms@.skip(from as int + 1));
    Some(product + rest)
}

/// The fixed-point iteration (R29.1, R29.6, R29.7). `deadline` and
/// `jitter` are the Task's own (R = J + w must stay within D).
pub fn fixpoint(base: u64, terms: &Vec<Term>, jitter: u64, deadline: u64) -> (r: Outcome)
    requires terms_ok(terms@),
    ensures
        (r matches Outcome::Fixpoint(w) ==> is_fixpoint(base as int, terms@, w as int)
            && (forall|x: int| x >= 0 && is_fixpoint(base as int, terms@, x) ==> w as int <= x)
            && jitter as int + w as int <= deadline as int),
        (r matches Outcome::NotSchedulable(w) ==> jitter as int + w as int > deadline as int
            && (forall|x: int| x >= 0 && is_fixpoint(base as int, terms@, x) ==> w as int <= x)),
{
    let ghost tseq = terms@;
    // Every nonnegative fixed point is at least `base`.
    assert forall|x: int| x >= 0 && is_fixpoint(base as int, tseq, x) implies base as int <= x by {
        lemma_interference_nonneg(tseq, x);
    }
    let mut w: u64 = base;
    if jitter > deadline || w > deadline - jitter {
        return Outcome::NotSchedulable(w);
    }
    // The iterates from `base` never decrease: `base <= step(base)` because
    // the interference is nonnegative, and `w <= step(w)` is preserved by
    // the monotonicity of `step` (w <= step(w) ==> step(w) <= step(step(w))).
    assert(w as int <= step(base as int, tseq, w as int)) by {
        lemma_interference_nonneg(tseq, w as int);
    }
    loop
        invariant
            terms_ok(tseq), tseq == terms@,
            w >= base,
            w as int <= step(base as int, tseq, w as int),
            forall|x: int| x >= 0 && is_fixpoint(base as int, tseq, x) ==> w as int <= x,
            jitter as int + w as int <= deadline as int,
        decreases deadline - w,
    {
        let i = match interference_exec(terms, 0, w) {
            Some(i) => i,
            None => return Outcome::Overflow,
        };
        assert(tseq.skip(0) =~= tseq);
        if i > u64::MAX - base {
            return Outcome::Overflow;
        }
        let next = base + i;
        assert(next as int == step(base as int, tseq, w as int));
        assert(next >= w);
        if next == w {
            return Outcome::Fixpoint(w);
        }
        // next > w: next stays below every fixed point, and below its image.
        assert forall|x: int| x >= 0 && is_fixpoint(base as int, tseq, x) implies next as int <= x by {
            lemma_iterate_below_fixpoint(base as int, tseq, w as int, x);
        }
        assert(next as int <= step(base as int, tseq, next as int)) by {
            lemma_interference_monotone(tseq, w as int, next as int);
        }
        if next > deadline - jitter {
            return Outcome::NotSchedulable(next);
        }
        w = next;
    }
}

} // verus!
