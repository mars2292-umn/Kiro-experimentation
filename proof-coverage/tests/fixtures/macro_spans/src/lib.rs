// Macro-span fixture (task 25.5): elements produced by macro expansion and
// the Source_Span rules of Requirement 17.4 to 17.6. Every function verifies
// with the pinned Verus. Lines the test looks for carry a `MARK:` comment.
use vstd::prelude::*;
use vstd::assert_seqs_equal;

verus! {

// A macro_rules macro whose expansion is one proof statement.
macro_rules! arith_fact {
    () => {
        proof! { assert(2 + 2 == 4); } // MARK: arith_fact definition
    };
}

// A macro_rules macro that invokes another one: the element comes from
// `arith_fact`'s definition through two invocations.
macro_rules! two_facts {
    () => {
        arith_fact!(); // MARK: two_facts inner invocation
    };
}

// Statements written directly inside `verus!` map direct.
fn direct(x: u32) -> (r: u32)
    requires
        x < 100, // MARK: direct requires
    ensures
        r == x + 1,
{
    assert(x + 1 > x); // MARK: direct assert
    x + 1
}

// An element produced by one macro_rules invocation.
fn one_level(x: u32) -> (r: u32)
    ensures
        r == x,
{
    arith_fact!(); // MARK: one_level invocation
    x
}

// An element produced through nested macro_rules invocations.
fn nested(x: u32) -> (r: u32)
    ensures
        r == x,
{
    two_facts!(); // MARK: nested invocation
    x
}

// A vstd macro: its goals lie in vstd's source.
proof fn seqs(s: Seq<int>)
    ensures
        s == s.subrange(0, s.len() as int),
{
    assert_seqs_equal!(s, s.subrange(0, s.len() as int)); // MARK: vstd macro
}

} // verus!
