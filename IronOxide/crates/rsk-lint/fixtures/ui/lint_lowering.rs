//@ scope: application
//@ R3.4: attributes that lower a Profile_Lint lint below error fail; other lints may be allowed.
#![allow(clippy::disallowed_methods)]
#![allow(dead_code)]

#[allow(clippy::all)]
fn a() {}

#[cfg_attr(test, allow(clippy::disallowed_macros))]
fn b() {}

#[expect(warnings)]
fn c() {}

#[allow(unused_variables, clippy::needless_return)]
fn d() {}

#[warn(clippy::disallowed_types)]
fn e() {}

// Audit of 2026-12-03: the same attribute in the places an item check
// does not reach.
trait Helper {
    #[allow(clippy::disallowed_methods)]
    fn go(&self) {}
}

fn f(x: u32) -> u32 {
    let y = match x {
        #[allow(clippy::disallowed_methods)]
        0 => 1,
        _ => 2,
    };
    g(
        #[allow(clippy::disallowed_types)]
        y,
    )
}

fn g(#[allow(clippy::disallowed_macros)] x: u32) -> u32 {
    x
}

struct S {
    #[expect(clippy::disallowed_types)]
    a: u32,
}
