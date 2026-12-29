//@ scope: application
//@ PR-16 (audit of 2026-12-22, H10) inside `verus!` in Application code: an empty loop is admitted only in a function that returns `!`, and no function that is to return names such a function.
verus! {

fn task(stuck: bool) {
    if stuck {
        loop {}
    }
}

fn safe() -> ! {
    loop {}
}

fn caller() {
    safe()
}

fn last() -> ! {
    safe()
}

} // verus!
