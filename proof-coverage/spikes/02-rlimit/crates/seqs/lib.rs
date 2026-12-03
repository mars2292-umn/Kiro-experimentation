// Spike 2 crate `seqs`: loops over Vec with quantified invariants, recursive
// spec functions and inductive lemmas. Costs here are non-trivial.
use vstd::prelude::*;

verus! {

pub open spec fn sorted(s: Seq<u64>) -> bool {
    forall|i: int, j: int| 0 <= i < j < s.len() ==> s[i] <= s[j]
}

pub open spec fn sum(s: Seq<int>) -> int
    decreases s.len(),
{
    if s.len() == 0 { 0 } else { sum(s.drop_last()) + s.last() }
}

pub proof fn lemma_sum_push(s: Seq<int>, x: int)
    ensures sum(s.push(x)) == sum(s) + x,
{
    assert(s.push(x).drop_last() =~= s);
}

pub proof fn lemma_sum_nonneg(s: Seq<int>)
    requires forall|i: int| 0 <= i < s.len() ==> s[i] >= 0,
    ensures sum(s) >= 0,
    decreases s.len(),
{
    if s.len() > 0 {
        lemma_sum_nonneg(s.drop_last());
    }
}

pub proof fn lemma_sum_bound(s: Seq<int>, b: int)
    requires forall|i: int| 0 <= i < s.len() ==> 0 <= #[trigger] s[i] <= b,
    ensures sum(s) <= b * s.len(),
    decreases s.len(),
{
    if s.len() > 0 {
        lemma_sum_bound(s.drop_last(), b);
        assert(b * (s.len() - 1) + b == b * s.len()) by (nonlinear_arith);
    }
}

pub fn max_vec(v: &Vec<u64>) -> (r: u64)
    requires v.len() > 0,
    ensures
        forall|i: int| 0 <= i < v.len() ==> v[i] <= r,
        exists|i: int| 0 <= i < v.len() && v[i] == r,
{
    let mut m = v[0];
    let mut k: usize = 0;
    let mut i: usize = 1;
    while i < v.len()
        invariant
            1 <= i <= v.len(),
            k < i,
            m == v[k as int],
            forall|j: int| 0 <= j < i ==> v[j] <= m,
        decreases v.len() - i,
    {
        if v[i] > m {
            m = v[i];
            k = i;
        }
        i = i + 1;
    }
    m
}

pub fn linear_search(v: &Vec<u64>, x: u64) -> (r: Option<usize>)
    ensures
        match r {
            Some(i) => i < v.len() && v[i as int] == x,
            None => forall|j: int| 0 <= j < v.len() ==> v[j] != x,
        },
{
    let mut i: usize = 0;
    while i < v.len()
        invariant
            i <= v.len(),
            forall|j: int| 0 <= j < i ==> v[j] != x,
        decreases v.len() - i,
    {
        if v[i] == x {
            return Some(i);
        }
        i = i + 1;
    }
    None
}

pub fn binary_search(v: &Vec<u64>, x: u64) -> (r: Option<usize>)
    requires sorted(v@),
    ensures
        match r {
            Some(i) => i < v.len() && v[i as int] == x,
            None => forall|j: int| 0 <= j < v.len() ==> v[j] != x,
        },
{
    let mut lo: usize = 0;
    let mut hi: usize = v.len();
    while lo < hi
        invariant
            lo <= hi <= v.len(),
            sorted(v@),
            forall|j: int| 0 <= j < lo ==> v[j] < x,
            forall|j: int| hi <= j < v.len() ==> v[j] > x,
        decreases hi - lo,
    {
        let mid = lo + (hi - lo) / 2;
        if v[mid] == x {
            return Some(mid);
        } else if v[mid] < x {
            lo = mid + 1;
        } else {
            hi = mid;
        }
    }
    None
}

pub fn reverse(v: &Vec<u64>) -> (r: Vec<u64>)
    ensures
        r.len() == v.len(),
        forall|i: int| 0 <= i < v.len() ==> r[i] == v[v.len() - 1 - i],
{
    let mut r: Vec<u64> = Vec::new();
    let mut i: usize = v.len();
    while i > 0
        invariant
            i <= v.len(),
            r.len() == v.len() - i,
            forall|j: int| 0 <= j < r.len() ==> r[j] == v[v.len() - 1 - j],
        decreases i,
    {
        i = i - 1;
        r.push(v[i]);
    }
    r
}

pub fn all_below(v: &Vec<u64>, b: u64) -> (r: bool)
    ensures r == (forall|i: int| 0 <= i < v.len() ==> v[i] < b),
{
    let mut i: usize = 0;
    while i < v.len()
        invariant
            i <= v.len(),
            forall|j: int| 0 <= j < i ==> v[j] < b,
        decreases v.len() - i,
    {
        if v[i] >= b {
            return false;
        }
        i = i + 1;
    }
    true
}

pub fn sum_vec(v: &Vec<u32>) -> (r: u64)
    requires v.len() <= 1000,
    ensures r == sum(v@.map_values(|x: u32| x as int)),
{
    let ghost s = v@.map_values(|x: u32| x as int);
    let mut acc: u64 = 0;
    let mut i: usize = 0;
    while i < v.len()
        invariant
            i <= v.len(),
            v.len() <= 1000,
            s == v@.map_values(|x: u32| x as int),
            acc == sum(s.subrange(0, i as int)),
            acc <= i * 0xffff_ffff,
        decreases v.len() - i,
    {
        proof {
            lemma_sum_push(s.subrange(0, i as int), s[i as int]);
            assert(s.subrange(0, i as int).push(s[i as int]) =~= s.subrange(0, i + 1));
            assert(s.subrange(0, i + 1).drop_last() =~= s.subrange(0, i as int));
        }
        acc = acc + v[i] as u64;
        i = i + 1;
    }
    assert(s.subrange(0, v.len() as int) =~= s);
    acc
}

pub fn copy_sorted_prefix(v: &Vec<u64>) -> (r: Vec<u64>)
    requires sorted(v@),
    ensures sorted(r@), r.len() <= v.len(),
        forall|i: int| 0 <= i < r.len() ==> r[i] == v[i],
{
    let mut r: Vec<u64> = Vec::new();
    let mut i: usize = 0;
    while i < v.len() && i < 10
        invariant
            i <= v.len(),
            sorted(v@),
            r.len() == i,
            forall|j: int| 0 <= j < i ==> r[j] == v[j],
        decreases v.len() - i,
    {
        r.push(v[i]);
        i = i + 1;
    }
    r
}

pub proof fn lemma_sorted_subrange(s: Seq<u64>, a: int, b: int)
    requires sorted(s), 0 <= a <= b <= s.len(),
    ensures sorted(s.subrange(a, b)),
{
}

pub fn count_eq(v: &Vec<u64>, x: u64) -> (r: usize)
    ensures r <= v.len(),
{
    let mut c: usize = 0;
    let mut i: usize = 0;
    while i < v.len()
        invariant i <= v.len(), c <= i,
        decreases v.len() - i,
    {
        if v[i] == x { c = c + 1; }
        i = i + 1;
    }
    c
}

} // verus!
