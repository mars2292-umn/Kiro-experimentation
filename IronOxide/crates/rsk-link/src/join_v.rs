//! The certificate's nodes joined to the bodies' calls (R37.1; audit of
//! 2026-12-20, M6), verified.
//!
//! `cert::check` proves its theorems of the nodes it is handed: chains of
//! the calls the nodes list (`walked`) stay within the usage. The nodes'
//! lists were written by `graph::CallGraph::certificate` from `callees`,
//! plain Rust, and nothing said that they hold every call a body makes: a
//! call left out of a node was a call no theorem spoke of.
//!
//! `join_check` compares, for every function the walk gave a bound, the
//! node's two lists with what the body can pass control to:
//!
//! - its **direct targets**, the result of `bound_v::direct_of` on the
//!   body's instructions (verified: the target of every call, and of every
//!   branch that leaves the body), each looked up here among the
//!   functions' start addresses (`starts`, in the nodes' order: the lookup
//!   is this module's, not the call graph's map);
//! - when the body has an indirect call or branch the graph follows, the
//!   **candidates**, the result of `targets_v::candidates_of` (verified:
//!   every function whose address a body materialises or a table the
//!   caller can read holds).
//!
//! What it accepts satisfies `joined`: every such function is one of the
//! node's followed calls or one of its panic edges. With the certificate,
//! `theorem_calls_within_usage`: a chain of such calls from a bounded
//! function follows the nodes' followed calls up to its end or up to its
//! first panic edge, takes no more stack up to there than the usage
//! reported for the first function, and at a panic edge the first function
//! is marked as able to panic (so the panic path's charge is in its total,
//! `cert::theorem_one_panic_within_total`).
//!
//! Taken as given: which bodies have an indirect call the graph follows
//! (the refused fetch of the isolation probes and the exception returns
//! of the stubs are not followed, `graph::CallGraph::callees`), that the
//! three lists of candidates are every value an indirect call can take
//! (PR-18), and the decoders. A direct target that is no function's start
//! is not this module's: a body with one has no bound (`targets_v::strays_of`).

use crate::cert::Node;
#[cfg(verus_keep_ghost)]
use crate::cert::{certified, cut_ok, cuts, follows, node_ok, path_bytes, theorem_walk_within_usage, walk_path};
use vstd::prelude::*;

verus! {

/// What one function's body can pass control to, outside itself.
pub struct Body {
    /// `bound_v::direct_of`: the targets of its calls and of its branches out of the body.
    pub direct: Vec<u32>,
    /// It has an indirect call or branch the graph follows.
    pub indirect: bool,
    /// `targets_v::candidates_of` for it (read when `indirect`).
    pub candidates: Vec<usize>,
}

/// `v` holds `c`.
pub open spec fn holds(v: Seq<usize>, c: int) -> bool {
    exists|k: int| 0 <= k < v.len() && (#[trigger] v[k]) as int == c
}

/// The address is one of the body's direct targets.
pub open spec fn targets(direct: Seq<u32>, a: u32) -> bool {
    exists|d: int| 0 <= d < direct.len() && #[trigger] direct[d] == a
}

/// The body can pass control to function `c`: a direct target is `c`'s
/// start, or the body has a followed indirect call and `c` is a candidate.
pub open spec fn calls(starts: Seq<u32>, b: Body, c: int) -> bool {
    &&& 0 <= c < starts.len()
    &&& targets(b.direct@, starts[c]) || (b.indirect && holds(b.candidates@, c))
}

/// Function `c` is one of node `i`'s followed calls or panic edges.
pub open spec fn covered(g: Seq<Node>, i: int, c: int) -> bool {
    follows(g, i, c) || cuts(g, i, c)
}

/// Node `i`, when the walk gave it a bound, lists every function its body
/// can pass control to.
pub open spec fn body_joined(g: Seq<Node>, starts: Seq<u32>, b: Body, i: int) -> bool {
    g[i].bounded ==> forall|c: int| #[trigger] calls(starts, b, c) ==> covered(g, i, c)
}

/// **The join**: one body and one start address per node, and every
/// bounded node lists its body's calls.
pub open spec fn joined(g: Seq<Node>, starts: Seq<u32>, bodies: Seq<Body>) -> bool {
    &&& starts.len() == g.len()
    &&& bodies.len() == g.len()
    &&& forall|i: int| 0 <= i < g.len() ==> #[trigger] body_joined(g, starts, bodies[i], i)
}

fn holds_x(v: &Vec<usize>, c: usize) -> (r: bool)
    ensures r == holds(v@, c as int),
{
    let mut k: usize = 0;
    while k < v.len()
        invariant k <= v@.len(), forall|j: int| 0 <= j < k ==> (#[trigger] v@[j]) as int != c as int,
        decreases v@.len() - k,
    {
        if v[k] == c {
            return true;
        }
        k += 1;
    }
    false
}

fn targets_x(direct: &Vec<u32>, a: u32) -> (r: bool)
    ensures r == targets(direct@, a),
{
    let mut d: usize = 0;
    while d < direct.len()
        invariant d <= direct@.len(), forall|j: int| 0 <= j < d ==> #[trigger] direct@[j] != a,
        decreases direct@.len() - d,
    {
        if direct[d] == a {
            return true;
        }
        d += 1;
    }
    false
}

fn body_check(g: &Vec<Node>, starts: &Vec<u32>, b: &Body, i: usize) -> (r: bool)
    requires i < g@.len(),
    ensures r ==> body_joined(g@, starts@, *b, i as int),
{
    if !g[i].bounded {
        return true;
    }
    let n = starts.len();
    let mut c: usize = 0;
    while c < n
        invariant
            c <= n, n == starts@.len(), i < g@.len(),
            forall|q: int| 0 <= q < c && #[trigger] calls(starts@, *b, q) ==> covered(g@, i as int, q),
        decreases n - c,
    {
        if targets_x(&b.direct, starts[c]) || (b.indirect && holds_x(&b.candidates, c)) {
            if !(holds_x(&g[i].walked, c) || holds_x(&g[i].cut, c)) {
                return false;
            }
            assert(covered(g@, i as int, c as int));
        }
        c += 1;
    }
    true
}

/// Checks the join: `true` only when it holds.
pub fn join_check(g: &Vec<Node>, starts: &Vec<u32>, bodies: &Vec<Body>) -> (r: bool)
    ensures r ==> joined(g@, starts@, bodies@),
{
    let n = g.len();
    if starts.len() != n || bodies.len() != n {
        return false;
    }
    let mut i: usize = 0;
    while i < n
        invariant
            i <= n, n == g@.len(), starts@.len() == n, bodies@.len() == n,
            forall|a: int| 0 <= a < i ==> #[trigger] body_joined(g@, starts@, bodies@[a], a),
        decreases n - i,
    {
        if !body_check(g, starts, &bodies[i], i) {
            return false;
        }
        i += 1;
    }
    true
}

/// A chain of calls as the bodies make them: each function's body can
/// pass control to the next.
pub open spec fn call_path(starts: Seq<u32>, bodies: Seq<Body>, p: Seq<int>) -> bool {
    &&& p.len() > 0
    &&& forall|j: int| 0 <= j < p.len() ==> 0 <= #[trigger] p[j] < bodies.len()
    &&& forall|j: int| 1 <= j < p.len() ==> calls(starts, bodies[p[j - 1]], #[trigger] p[j])
}

/// What the theorem concludes of the chain's first `m` functions.
pub open spec fn within(g: Seq<Node>, p: Seq<int>, m: int) -> bool {
    &&& 1 <= m <= p.len()
    &&& walk_path(g, p.subrange(0, m))
    &&& path_bytes(g, p.subrange(0, m)) <= g[p[0]].own as int
    &&& m < p.len() ==> cuts(g, p[m - 1], p[m]) && g[p[0]].panics
}

proof fn lemma_extend(g: Seq<Node>, panic_usage: int, starts: Seq<u32>, bodies: Seq<Body>, p: Seq<int>, k: int)
    requires
        certified(g, panic_usage),
        joined(g, starts, bodies),
        call_path(starts, bodies, p),
        g[p[0]].bounded,
        1 <= k <= p.len(),
        walk_path(g, p.subrange(0, k)),
    ensures exists|m: int| within(g, p, m),
    decreases p.len() - k,
{
    let q = p.subrange(0, k);
    assert(q[0] == p[0]);
    theorem_walk_within_usage(g, panic_usage, q);
    assert(q.last() == p[k - 1]);
    if k == p.len() {
        assert(within(g, p, k));
    } else {
        let last = p[k - 1];
        let c = p[k];
        assert(calls(starts, bodies[p[k - 1]], p[k]));
        assert(body_joined(g, starts, bodies[last], last));
        assert(covered(g, last, c));
        if follows(g, last, c) {
            let q2 = p.subrange(0, k + 1);
            assert(walk_path(g, q2)) by {
                assert forall|j: int| 0 <= j < q2.len() implies 0 <= #[trigger] q2[j] < g.len() by {
                    assert(q2[j] == p[j]);
                }
                assert forall|j: int| 1 <= j < q2.len() implies follows(g, q2[j - 1], #[trigger] q2[j]) by {
                    assert(q2[j] == p[j] && q2[j - 1] == p[j - 1]);
                    if j < k {
                        assert(q[j] == p[j] && q[j - 1] == p[j - 1]);
                        assert(follows(g, q[j - 1], q[j]));
                    }
                }
            }
            lemma_extend(g, panic_usage, starts, bodies, p, k + 1);
        } else {
            assert(cuts(g, last, c));
            assert(node_ok(g, last, panic_usage));
            let e = choose|e: int| 0 <= e < g[last].cut@.len() && (#[trigger] g[last].cut@[e]) as int == c;
            assert(cut_ok(g, last, g[last].cut@[e] as int, panic_usage));
            assert(within(g, p, k));
        }
    }
}

/// R37.1 on the bodies' own calls: under the certificate and the join, a
/// chain of calls from a bounded function follows the nodes' followed
/// calls up to its end or its first panic edge, and up to there takes no
/// more stack than the usage reported for the first function; at a panic
/// edge the first function is marked as able to panic.
pub proof fn theorem_calls_within_usage(g: Seq<Node>, panic_usage: int, starts: Seq<u32>, bodies: Seq<Body>, p: Seq<int>)
    requires
        certified(g, panic_usage),
        joined(g, starts, bodies),
        call_path(starts, bodies, p),
        g[p[0]].bounded,
    ensures exists|m: int| within(g, p, m),
{
    let q = p.subrange(0, 1);
    assert(walk_path(g, q)) by {
        assert(q[0] == p[0]);
    }
    lemma_extend(g, panic_usage, starts, bodies, p, 1);
}

} // verus!

#[cfg(test)]
mod tests {
    use super::*;

    fn node(walked: &[usize], cut: &[usize], bounded: bool) -> Node {
        Node { frame: 8, own: 64, bounded, panics: !cut.is_empty(), walked: walked.to_vec(), cut: cut.to_vec() }
    }

    fn body(direct: &[u32], indirect: bool, candidates: &[usize]) -> Body {
        Body { direct: direct.to_vec(), indirect, candidates: candidates.to_vec() }
    }

    /// Three functions at 0x100, 0x200 and 0x300: the first calls the
    /// second directly and has an indirect call whose candidate is the
    /// third, a panic edge.
    #[test]
    fn a_node_that_leaves_out_a_call_of_its_body_is_refused() {
        let starts = vec![0x100, 0x200, 0x300];
        let bodies = || vec![body(&[0x200], true, &[2]), body(&[], false, &[]), body(&[], false, &[2])];
        let rest = || vec![node(&[], &[], true), node(&[], &[], true)];
        let with = |first: Node| {
            let mut g = vec![first];
            g.extend(rest());
            g
        };
        assert!(join_check(&with(node(&[1], &[2], true)), &starts, &bodies()));
        // The direct call left out; the candidate left out.
        assert!(!join_check(&with(node(&[], &[2], true)), &starts, &bodies()));
        assert!(!join_check(&with(node(&[1], &[], true)), &starts, &bodies()));
        // A node without a bound claims nothing.
        assert!(join_check(&with(node(&[], &[], false)), &starts, &bodies()));
        // The candidates of a body with no followed indirect call are not read.
        assert!(join_check(&with(node(&[], &[], true)), &starts, &vec![body(&[], false, &[2]), body(&[], false, &[]), body(&[], false, &[])]));
        // One body and one start per node.
        assert!(!join_check(&with(node(&[1], &[2], true)), &starts[..2].to_vec(), &bodies()));
        assert!(!join_check(&with(node(&[1], &[2], true)), &starts, &bodies()[..2].iter().map(|b| body(&b.direct, b.indirect, &b.candidates)).collect()));
    }
}
