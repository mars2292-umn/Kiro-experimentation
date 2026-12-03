// Spike 3 crate "quant": quantifier-heavy proofs (sequences, sortedness,
// recursive spec functions, broadcast lemmas, loop invariants with foralls).
use vstd::prelude::*;

verus! {

broadcast use vstd::seq_lib::group_seq_properties;

pub open spec fn sorted(s: Seq<u32>) -> bool {
    forall|i: int, j: int| 0 <= i < j < s.len() ==> s[i] <= s[j]
}

pub open spec fn sum(s: Seq<u32>) -> int
    decreases s.len(),
{
    if s.len() == 0 { 0 } else { sum(s.drop_last()) + s.last() as int }
}

pub open spec fn count_le(s: Seq<u32>, k: u32) -> int
    decreases s.len(),
{
    if s.len() == 0 { 0 } else { count_le(s.drop_last(), k) + if s.last() <= k { 1int } else { 0int } }
}

pub proof fn lemma_sum_nonneg(s: Seq<u32>)
    ensures sum(s) >= 0,
    decreases s.len(),
{
    if s.len() > 0 { lemma_sum_nonneg(s.drop_last()); }
}

pub proof fn lemma_sum_bound(s: Seq<u32>, b: u32)
    requires forall|i: int| 0 <= i < s.len() ==> s[i] <= b,
    ensures sum(s) <= s.len() * b,
    decreases s.len(),
{
    if s.len() > 0 {
        lemma_sum_bound(s.drop_last(), b);
        assert(s.drop_last().len() * b + b == s.len() * b) by(nonlinear_arith)
            requires s.drop_last().len() + 1 == s.len();
    }
}

pub proof fn lemma_count_le_bound(s: Seq<u32>, k: u32)
    ensures 0 <= count_le(s, k) <= s.len(),
    decreases s.len(),
{
    if s.len() > 0 { lemma_count_le_bound(s.drop_last(), k); }
}

pub proof fn lemma_sorted_sub(s: Seq<u32>, lo: int, hi: int)
    requires sorted(s), 0 <= lo <= hi <= s.len(),
    ensures sorted(s.subrange(lo, hi)),
{
}

pub proof fn lemma_sorted_count(s: Seq<u32>, k: u32, p: int)
    requires
        sorted(s),
        0 <= p <= s.len(),
        forall|i: int| 0 <= i < p ==> s[i] <= k,
        forall|i: int| p <= i < s.len() ==> s[i] > k,
    ensures count_le(s, k) == p,
    decreases s.len(),
{
    if s.len() > 0 {
        let t = s.drop_last();
        if p == s.len() {
            lemma_sorted_count(t, k, p - 1);
        } else {
            lemma_sorted_count(t, k, p);
        }
    }
}

pub fn binary_search(v: &Vec<u32>, k: u32) -> (r: usize)
    requires sorted(v@),
    ensures
        r <= v.len(),
        forall|i: int| 0 <= i < r ==> v[i] <= k,
        forall|i: int| r <= i < v.len() ==> v[i] > k,
{
    let mut lo: usize = 0;
    let mut hi: usize = v.len();
    while lo < hi
        invariant
            lo <= hi <= v.len(),
            sorted(v@),
            forall|i: int| 0 <= i < lo ==> v[i] <= k,
            forall|i: int| hi <= i < v.len() ==> v[i] > k,
        decreases hi - lo,
    {
        let mid = lo + (hi - lo) / 2;
        if v[mid] <= k { lo = mid + 1; } else { hi = mid; }
    }
    lo
}

pub fn max_index(v: &Vec<u32>) -> (r: usize)
    requires v.len() > 0,
    ensures
        r < v.len(),
        forall|i: int| 0 <= i < v.len() ==> v[i] <= v[r as int],
{
    let mut best: usize = 0;
    let mut i: usize = 1;
    while i < v.len()
        invariant
            0 < i <= v.len(),
            best < i,
            forall|j: int| 0 <= j < i ==> v[j] <= v[best as int],
        decreases v.len() - i,
    {
        if v[i] > v[best] { best = i; }
        i = i + 1;
    }
    best
}

pub fn insert_sorted(v: &mut Vec<u32>, x: u32)
    requires sorted(old(v)@), old(v).len() < 1000,
    ensures sorted(final(v)@), final(v)@.to_multiset() =~= old(v)@.to_multiset().insert(x),
{
    let p = binary_search(v, x);
    proof {
        assert(v@ =~= v@.subrange(0, p as int) + v@.subrange(p as int, v@.len() as int));
    }
    v.insert(p, x);
    proof {
        vstd::seq_lib::lemma_multiset_commutative(old(v)@.subrange(0, p as int), old(v)@.subrange(p as int, old(v)@.len() as int));
        assert(v@ =~= old(v)@.subrange(0, p as int).push(x) + old(v)@.subrange(p as int, old(v)@.len() as int));
        vstd::seq_lib::lemma_multiset_commutative(old(v)@.subrange(0, p as int).push(x), old(v)@.subrange(p as int, old(v)@.len() as int));
    }
}

pub fn sum_vec(v: &Vec<u32>) -> (r: u64)
    requires v.len() < 1000,
    ensures r == sum(v@),
{
    let mut acc: u64 = 0;
    let mut i: usize = 0;
    while i < v.len()
        invariant
            i <= v.len(), v.len() < 1000,
            acc == sum(v@.subrange(0, i as int)),
            acc <= i * 0xffff_ffffu64,
        decreases v.len() - i,
    {
        proof {
            assert(v@.subrange(0, i as int + 1).drop_last() =~= v@.subrange(0, i as int));
            lemma_sum_bound(v@.subrange(0, i as int + 1), 0xffff_ffffu32);
            assert(acc + v[i as int] <= (i + 1) * 0xffff_ffffu64) by(nonlinear_arith)
                requires acc <= i * 0xffff_ffffu64, v[i as int] <= 0xffff_ffffu64;
        }
        acc = acc + v[i] as u64;
        i = i + 1;
    }
    proof { assert(v@.subrange(0, i as int) =~= v@); }
    acc
}

// Redundant hypotheses on purpose, so that some Shrink_Checks return unsat.
pub proof fn redundant(s: Seq<u32>, k: u32)
    requires
        sorted(s),
        s.len() > 3,
        s[0] <= k,
        s[1] <= k,
        forall|i: int| 0 <= i < s.len() ==> s[i] <= k,
        k < 100,
        k < 200,
    ensures
        s[1] <= k,
        s[0] + s[1] <= 2 * k,
        sum(s.subrange(0, 2)) <= 200,
{
    assert(s[0] <= s[1]);
    assert(s.subrange(0, 2).drop_last() =~= s.subrange(0, 1));
    assert(s.subrange(0, 1).drop_last() =~= Seq::<u32>::empty());
    reveal_with_fuel(sum, 3);
    lemma_sum_nonneg(s);
}

} // verus!
