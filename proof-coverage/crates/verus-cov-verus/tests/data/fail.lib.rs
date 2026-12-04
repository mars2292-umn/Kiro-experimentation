use vstd::prelude::*;
verus! {
macro_rules! add_one {
    ($e:expr) => { $e + 1 };
}
fn inc(x: u8) -> (r: u8)
    ensures r == x + 1,
{
    x
}
fn by_macro(x: u8) -> u8 {
    add_one!(x)
}
proof fn lemma(n: nat)
    requires n > 2,
{
    assert(n > 3);
}
#[verifier::rlimit(0.000001)]
proof fn by_rlimit(s: Seq<int>, t: Seq<int>)
    requires s.len() > 0, t.len() > 0,
    ensures (s + t).len() == s.len() + t.len(), (s + t)[0] == s[0],
{
}
}
