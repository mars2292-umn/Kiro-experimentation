use vstd::prelude::*;

verus! {

// The closure in the assert is lifted to a fresh function, with an axiom
// that defines it inside this function's query.
fn count(v: &Vec<u8>) -> (r: usize)
    ensures
        r == v@.len(),
{
    proof {
        assert(v@.map(|i: int, x: u8| x as int + 1).len() == v@.len());
    }
    v.len()
}

// A `char` parameter's type constraint, `(charInv c!)`, is an axiom of the
// query.
proof fn lemma_char(c: char)
    ensures
        c == c,
{
}

// The bound `F: FnOnce(u8) -> bool` gives the query the associated type
// binding `Output = bool`, a `proj%` equation.
fn call<F: FnOnce(u8) -> bool>(f: F) -> (r: bool)
    requires
        f.requires((1u8,)),
    ensures
        f.ensures((1u8,), r),
{
    f(1)
}

} // verus!
