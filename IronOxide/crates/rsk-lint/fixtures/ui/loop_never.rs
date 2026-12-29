//@ scope: application
//@ PR-16 (audit of 2026-12-22, H10): a loop without an end is admitted only in a function that returns `!`, and no function that is to return names such a function.
pub fn task(stuck: bool) {
    if stuck {
        loop {}
    }
}

pub fn waits() {
    loop {
        hw::safe_state_idle()
    }
}

#[rsk::bounds('spin = 1)]
pub fn annotated() {
    'spin: loop {}
}

pub fn safe() -> ! {
    loop {}
}

pub fn halt() -> ! {
    loop {
        hw::safe_state_idle()
    }
}

pub fn caller() {
    safe()
}

pub fn binder() {
    let f = halt;
    f()
}

pub fn last() -> ! {
    report();
    halt()
}

fn report() {}

struct S;

impl S {
    fn stop(&self) -> ! {
        loop {}
    }
    fn go(&self) {
        self.stop()
    }
    fn end(&self) -> ! {
        Self::stop(self)
    }
}

macro_rules! twice {
    ($e:expr) => {
        $e
    };
}

pub fn through_macro() {
    twice!(safe())
}

pub fn in_closure(run: bool) {
    let f = || if run { safe() };
    f()
}

pub fn shadows(n: u32) -> u32 {
    let halt = n;
    halt + 1
}
