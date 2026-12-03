// Spike 5 reproducer: one crate whose variants switch single constructs on and off.
// A line that ends with `// [tag]` is kept only when the variant enables `tag`
// (scripts/variant.py); a line that ends with `// [!tag]` only when it does not.
use vstd::prelude::*;

verus! {

// ---------------------------------------------------------------------------
// Declarations used by the other modules. Nothing here is verified in an
// interesting way; the module is a source of spec fns and broadcast lemmas.
pub mod lemmas {
    use vstd::prelude::*;

    pub open spec fn triple(x: int) -> int { 3 * x }
    pub open spec fn quad(x: int) -> int { 4 * x }

    // Referenced by nobody in the crate.
    pub open spec fn lonely(x: int) -> int { x + 1000 }

    pub broadcast proof fn lemma_triple_gt(x: int)
        requires x > 0,
        ensures #[trigger] triple(x) > x,
    {}

    pub broadcast proof fn lemma_quad_gt(x: int)
        requires x > 0,
        ensures #[trigger] quad(x) > x,
    {}

    // Members of a group are pruned per bucket by their triggers; a lemma named
    // directly in `broadcast use` is not.
    pub broadcast group group_lemmas {
        lemma_triple_gt,
        lemma_quad_gt,
    }

    // Never called.
    pub proof fn lemma_lonely(x: int)
        ensures lonely(x) > x,
    {}
}

// ---------------------------------------------------------------------------
// Pruning: which declarations reach the queries of m1's functions.
pub mod m1 {
    use vstd::prelude::*;
    use crate::lemmas::*;

    broadcast use {lemma_triple_gt, lemma_quad_gt};  // [!group]
    broadcast use group_lemmas;                       // [group]

    pub open spec fn double(x: int) -> int { 2 * x }

    // In the same module as the verified functions, referenced by nobody.
    pub open spec fn unused_local(x: int) -> int { x + 7 }

    // Needs the broadcast lemma lemma_triple_gt.
    pub proof fn uses_triple(x: int)
        requires x > 0,
        ensures triple(x) > x,
    {}

    // Mentions quad, so lemma_quad_gt becomes reachable for the whole m1 bucket.
    pub proof fn mentions_quad(x: int)       // [quad]
        requires x > 0,                       // [quad]
        ensures quad(x) > x,                  // [quad]
    {}                                        // [quad]

    // The query of interest. Its second requires clause and its first statement are
    // not needed for the proof; they stay in the query anyway.
    #[verifier::spinoff_prover]               // [spin]
    pub proof fn plain(x: int)
        requires
            x > 1,
            x < 1000,
        ensures double(x) > x,
    {
        let y = x + 1;
        assert(y > x);
    }
}

// ---------------------------------------------------------------------------
// Cross-module reach: m2 calls m1::plain only.
pub mod m2 {
    use vstd::prelude::*;

    pub proof fn calls_plain(x: int)
        requires x > 2, x < 500,
        ensures crate::m1::double(x) > x,
    {
        crate::m1::plain(x);
    }
}

// ---------------------------------------------------------------------------
// Query splitting: constructs that put one function's goals into more than one
// SMT query (and, for some, into a separate Z3 process).
pub mod m3 {
    use vstd::prelude::*;

    pub open spec fn sum_to(n: nat) -> nat
        decreases n,
    {
        if n == 0 { 0 } else { n + sum_to((n - 1) as nat) }
    }

    pub fn split_queries(a: u32, b: u32, n: u64, w: usize) -> (r: u64)
        requires n < 100,
        ensures r == n,
    {
        // separate Nonlinear query (spun off to a fresh Z3 process)
        assert((a as int) * (b as int) >= 0) by (nonlinear_arith);
        // separate prelude-free BitVector query (fresh Z3 process)
        assert((a >> 1u32) <= a) by (bit_vector);
        // usize: one query per word width (32 and 64)
        assert((w >> 1usize) <= w) by (bit_vector);
        // interpreter, then an ordinary goal in the body query
        assert(sum_to(3) == 6) by (compute);
        // proof block: inline in the body query
        assert(sum_to(1) == 1) by {
            reveal_with_fuel(sum_to, 2);
        }
        let mut i: u64 = 0;
        // loop body: separate query ("while loop"), same Z3 process
        while i < n
            invariant i <= n,
            decreases n - i,
        {
            i = i + 1;
        }
        i
    }
}

// ---------------------------------------------------------------------------
// Retries: only exercised when a goal fails.
pub mod m4 {
    use vstd::prelude::*;

    pub proof fn three_failures(x: int)       // [fail]
    {                                         // [fail]
        assert(x > 0);                        // [fail]
        assert(x > 1);                        // [fail]
        assert(x > 2);                        // [fail]
    }                                         // [fail]

    pub proof fn expandable(x: int)           // [fail]
        requires x > 0,                       // [fail]
    {                                         // [fail]
        assert(x > 0 && x > 5);               // [fail]
    }                                         // [fail]

    #[verifier::rlimit(0.0001)]               // [rlimit]
    pub proof fn starved(x: int, y: int)      // [rlimit]
        requires x > 3, y > 3,                // [rlimit]
    {                                         // [rlimit]
        assert(x * y > 9) by (nonlinear_arith) requires x > 3, y > 3; // [rlimit]
        assert(x + y > 6);                    // [rlimit]
    }                                         // [rlimit]

    // Extra (recommends) query in a verifying run: spec(checked).
    pub open spec fn pos_only(x: int) -> bool recommends x > 0 { x > 0 }                  // [recommends]
    pub open spec(checked) fn uses_pos(x: int) -> bool recommends x > 0 { pos_only(x) }   // [recommends]

    pub proof fn ok(x: int) requires x > 0 ensures x >= 1 {}
}

} // verus!
