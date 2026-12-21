//@ scope: application
//@ PR-16: bounded loops pass; unbounded ones, a dangling label, and a non-constant bound fail.
const N: usize = 8;

fn unbounded(n: usize, tag: &[u8]) {
    let mut i = 0;
    while i < n {
        i += 1;
    }
    for _b in tag {}
    loop {
        i += 1;
    }
}

#[rsk::bounds('scan = N * 2, 'retry = 3)]
fn annotated(n: usize) {
    let mut i = 0;
    'scan: while i < n {
        i += 1;
    }
    'retry: loop {
        if i == 0 {
            break;
        }
        i -= 1;
    }
}

fn derived(n: u32) {
    for _i in 0..N {}
    for _i in 0..=u32::MAX {}
    for _x in [1, 2, 3] {}
    let mut i = 0;
    while i < n && i < 10_000 {
        i += 1;
    }
    while (i < n) && (i <= N as u32) {
        i += 1;
    }
}

fn exempt() -> ! {
    diverge();
    loop {}
}

fn idle() -> ! {
    loop {
        wait_for_interrupt();
    }
}

#[rsk::bounds('nothing = 4)]
fn dangling() {
    for _i in 0..N {}
}

#[rsk::bounds('a = n)]
fn not_constant(n: usize) {
    let mut i = 0;
    'a: while i < n {
        i += 1;
    }
}

fn computed(n: u32) {
    let start = now();
    while now() - start < 8 * 25_000 {
        let _ = n;
    }
}

fn now() -> u32 {
    0
}

fn diverge() -> ! {
    loop {}
}
fn wait_for_interrupt() {}

// Audit of 2026-12-03: a counter against a constant bounds the loop only
// when every pass advances it or leaves the loop.
fn advancing(n: u32) {
    let mut i = 0u32;
    while i < 8 {
        if n == 0 {
            i += 1;
        }
    }
    while i < 8 {
        let _ = n;
    }
    while i < 8 {
        i += 1;
        i -= 1;
    }
    while i < 8 {
        if n == 1 {
            continue;
        }
        i += 1;
    }
    while i < 8 {
        bump(&mut i);
        i += 1;
    }
    // Accepted: an arm that advances and an arm that leaves; a write of
    // the limit; `wrapping_add` by 1 under `<`; `<=` counts one more.
    while i < 16 {
        match n {
            0 => i += 1,
            _ => break,
        }
    }
    while i < 32 {
        i += 1;
        if n == 2 {
            i = 32;
        }
    }
    while i < 64 {
        i = i.wrapping_add(1);
    }
    while i <= 99 {
        i += 2;
    }
}

fn bump(_i: &mut u32) {}

macro_rules! spin_forever {
    () => {
        loop {
            now();
        }
    };
}

fn in_a_macro() {
    spin_forever!();
    wrap!(while now() > 0 {});
    wrap!(for _i in 0..N {});
}
