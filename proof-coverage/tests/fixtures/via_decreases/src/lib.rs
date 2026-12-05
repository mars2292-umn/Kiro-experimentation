// The via_decreases fixture: a recursive spec function whose termination is
// proven by a `via` function that calls a lemma. See README.md.

use vstd::prelude::*;

verus! {

pub closed spec fn step(n: nat) -> nat {
    if n > 0 { (n - 1) as nat } else { 0 }
}

pub proof fn lemma_step(n: nat)
    requires
        n > 0,
    ensures
        step(n) < n,
{
}

pub open spec fn down(n: nat) -> nat
    decreases n,
    via down_decreases
{
    if n > 0 { down(step(n)) } else { 0 }
}

#[via_fn]
proof fn down_decreases(n: nat) {
    if n > 0 {
        lemma_step(n);  // @via-lemma
    }
}

// The same with a `when` condition: Verus checks termination only where it
// holds.
pub open spec fn down_when(n: nat) -> nat
    decreases n,
    when n < 100
    via down_when_decreases
{
    if n > 0 { down_when(step(n)) } else { 0 }
}

#[via_fn]
proof fn down_when_decreases(n: nat) {
    if n > 0 {
        lemma_step(n);
    }
}

} // verus!
