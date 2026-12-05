use vstd::prelude::*;

verus! {

// The `broadcast use` brings Set::lemma_map_contains into this lemma's
// queries. The proof does not need it: vstd's default broadcast groups
// already give the fact.
proof fn lemma_mapped(s: Set<int>, x: int)
    requires
        s.contains(x),
    ensures
        s.map(|y: int| y + 1).contains(x + 1),
{
    broadcast use Set::lemma_map_contains;
}

} // verus!
