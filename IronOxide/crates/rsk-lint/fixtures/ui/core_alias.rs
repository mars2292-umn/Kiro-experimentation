//@ scope: application
//@ PR-21 and PR-05 (audit of 2026-12-20): `core` under another name, and an interior-mutable type inside a type of the file.
use core as k;
use ::core as k2;
extern crate core as k3;
extern crate core;

struct Inner { v: k::sync::atomic::AtomicU32 }
struct Outer { i: Inner, n: u32 }
type Alias = Outer;
enum Either { A(Alias), B }
struct Plain { n: u32 }

static A: Inner = Inner { v: k::sync::atomic::AtomicU32::new(0) };
static B: Outer = Outer { i: Inner { v: k::sync::atomic::AtomicU32::new(0) }, n: 0 };
static C: [Alias; 1] = [Outer { i: Inner { v: k::sync::atomic::AtomicU32::new(0) }, n: 0 }];
static D: Either = Either::B;
static E: Plain = Plain { n: 0 };

verus! {
use core as kv;
}
