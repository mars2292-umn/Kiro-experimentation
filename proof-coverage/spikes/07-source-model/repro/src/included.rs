// S7-06 pulled in by include!("included.rs") at the crate root (item position).
verus! {

pub fn included_fn(x: u32) -> (r: u32)
    ensures
        r == x,
{
    proof {
        assume(x == x);
    }
    x
}

} // verus!
