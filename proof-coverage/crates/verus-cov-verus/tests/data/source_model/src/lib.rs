// Fixture for the SourceModel extraction tests (task 22.4). It verifies with
// the pinned Verus; the tests check the model the walk builds from it.
use vstd::prelude::*;

// Statements whose spans lie in this definition (Requirement 17.4). Verus
// syntax does not apply inside macro_rules!, so the assume is in proof!.
macro_rules! bump {
    () => {
        let y: u32 = 5;
        proof! { assume(y > 1); }
    };
}

// An item macro: Verus syntax applies only through the verus! inside it.
macro_rules! make_helper {
    () => {
        verus! {
            fn helper() -> (r: u8)
                ensures r == 7,
            {
                7
            }
        }
    };
}

mod a;
mod b;

verus! {

spec fn triangle(n: nat) -> nat
    decreases n,
{
    if n == 0 { 0 } else { n + triangle((n - 1) as nat) }
}

fn count(n: u32) -> (r: u32)
    requires n < 100, n > 0,
    ensures r == n,
{
    let mut i: u32 = 0;
    while i < n
        invariant
            i <= n,
            n < 100,
        decreases n - i,
    {
        i = i + 1;
    }
    proof {
        assume(i == n);
    }
    i
}

proof fn lemma_admit(x: int)
    ensures x == x,
{
    admit();
}

fn with_nested() -> (r: u8)
    ensures r == 3,
{
    fn inner() -> (r: u8)
        ensures r == 3,
    {
        3
    }
    inner()
}

fn expanded() -> (r: u32)
    ensures r > 1,
{
    let mut x: u32 = 1;
    proof { }
    x = 2;
    bump!();
    x
}

#[verifier::external_body]
fn trusted(v: u8) -> (r: u8)
    ensures r == v,
{
    v
}

pub trait Shape {
    fn area(&self) -> (r: u32)
        ensures r > 0;
}

pub struct Square;

impl Shape for Square {
    fn area(&self) -> (r: u32) {
        1
    }
}

impl Clone for Square {
    fn clone(&self) -> (r: Self) {
        Square
    }
}

#[verifier::external_body]
pub struct Opaque {
    inner: u8,
}

pub assume_specification[ plain ](x: u8) -> (r: u8)
    requires x < 255,
    ensures r == x + 1;

} // verus!

make_helper!();

include!("inc.rs");

pub fn plain(x: u8) -> u8 {
    x + 1
}
