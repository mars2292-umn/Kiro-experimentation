//@ scope: application
//@ PR-16 (audit of 2026-12-20, M9): six ways a loop was given a derived bound it does not have.
const N: u32 = 10;

fn by_ref_mut() {
    let mut i = 0u32;
    while i < N {
        let ref mut j = i;
        *j = 0;
        i += 1;
    }
}

fn wrapping() {
    let mut i = 0u8;
    while i <= 255 {
        i = i.wrapping_add(1);
    }
    let mut k = 0u8;
    while k <= 255 {
        k = k.saturating_add(1);
    }
}

fn started_below_zero(from: i32) {
    let mut i = -1_000;
    while i < 10 {
        i += 1;
    }
    let mut k = from;
    while k < 10 {
        k += 1;
    }
}

fn inclusive() {
    for _i in 0..=10u32 {}
    for _i in 0..=N {}
}

fn safe_state_idle() {}

fn named_like_the_kernels() {
    loop {
        safe_state_idle();
    }
}

fn capitals(n: u32) {
    let LIMIT = n;
    let mut i = 0u32;
    while i < LIMIT {
        i += 1;
    }
    for _i in 0..LIMIT {}
}

// Still derived: a start that is visibly not negative, and saturation
// under `<`.
fn still_derived(from: usize, n: u32) {
    let mut i: usize = from;
    while i < 16 {
        i += 1;
    }
    let mut j: u32 = n;
    while j < 32 {
        j = j.saturating_add(1);
    }
    let mut k = n as usize;
    while k < 64 {
        k += 1;
    }
}

fn wraps_past_the_limit() {
    let mut i = 0u8;
    while i < 250 {
        i = i.wrapping_add(100);
    }
}
