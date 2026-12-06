//! The audit of 2026-12-05, findings 82 and 83 on the Protocol_Checker.

#![forbid(unsafe_code)]

use rsk_protocol::{check_protocol, parse::parse, theory::choice_shaped_x, Channel};

fn ch(from: &str, to: &str, k: u32) -> Channel {
    Channel { from: from.into(), to: to.into(), k }
}

/// Finding 82: the channels `check_protocol` returns are the verified
/// exploration's, one bound per directed channel that carries a message,
/// and no entry for a channel that carries none.
#[test]
fn r41_1_the_bound_of_each_directed_channel_is_the_verified_one() {
    // One message, one way: the other direction is not listed.
    assert_eq!(check_protocol("M(u32): ctl -> sink; end;", &["ctl", "sink"], 1).unwrap().channels, vec![ch("ctl", "sink", 1)]);
    // Two before the reply: 2 one way, 1 the other, and the scalar is the larger.
    let c = check_protocol("rec L { A(u8): a -> b; B(u8): a -> b; C(u8): b -> a; continue L; }", &["a", "b"], 2).unwrap();
    assert_eq!(c.channels, vec![ch("a", "b", 2), ch("b", "a", 1)]);
    assert_eq!(c.k, 2);
    // Three roles in a ring: three of the six directed channels, in name order.
    let c = check_protocol("rec L { M(u8): a -> b; N(u8): b -> c; K(u8): c -> a; continue L; }", &["a", "b", "c"], 2).unwrap();
    assert_eq!(c.channels, vec![ch("a", "b", 1), ch("b", "c", 1), ch("c", "a", 1)]);
    // The roles in another order than the names': still by name.
    let c = check_protocol("M(u32): ctl -> sink; end;", &["sink", "ctl"], 1).unwrap();
    assert_eq!(c.channels, vec![ch("ctl", "sink", 1)]);
}

/// Finding 83: the verified decision of the shape `gconv` relies on. A
/// branch from another role, a branch to another receiver and a branch
/// that is no message are each refused, wherever the choice stands.
#[test]
fn r38_5_every_branch_of_a_choice_is_a_message_from_the_chooser_to_one_receiver() {
    let shaped = |text: &str| choice_shaped_x(&parse(text).unwrap());
    assert!(shaped("rec L { choice at a { Q(u8): a -> b; R(u8): b -> a; continue L; } or { S(): a -> b; end; } }"));
    assert!(shaped("M(): a -> b; end"));
    assert!(!shaped("choice at a { L(): a -> b; end } or { R(): c -> b; end }"));
    assert!(!shaped("choice at a { L(): a -> b; end } or { R(): a -> c; end }"));
    assert!(!shaped("choice at a { L(): a -> b; end } or { end }"));
    assert!(!shaped("choice at a { end } or { L(): a -> b; end }"));
    assert!(!shaped("M(): a -> b; rec X { choice at a { L(): a -> b; continue X; } or { R(): b -> a; end } }"));
    assert!(!shaped("choice at a { L(): a -> b; choice at b { P(): b -> a; end } or { Q(): a -> b; end } } or { R(): a -> b; end }"));
}
