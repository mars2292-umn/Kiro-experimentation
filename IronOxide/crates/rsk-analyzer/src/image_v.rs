//! The analysed Priorities against the binary, verified (2026-12-15).
//!
//! The response-time analysis says something of a binary only if the
//! Priorities it was computed with are the ones the binary's Kernel
//! schedules by. The Task_Model's checksum (R28.8) ties the model to the
//! binary; that this tool read the model's Priorities as the Generator
//! wrote them into the configuration was an assumption (`hprio` of the
//! Property 18 theorems). `priorities_agree` decides it: the Task list the
//! analysis ran on against `RSK_CONFIG_IMAGE`, the bytes of the
//! configuration in the analysed binary, whose CRC-32 the Kernel compares
//! with its own tables at boot (R12.3). `lib::analyze_binary` refuses a
//! binary that disagrees.
//!
//! The image's order is restated here (the three counts as `u32`, then 33
//! bytes per Task of which the first is the Priority); that it is the
//! Kernel's is proven in Lean (`Sched/PrioImage.lean`, against
//! `P18.kImage`, the image the Kernel hashes).

use vstd::prelude::*;

use crate::terms::TaskIn;

verus! {

/// The bytes before the first Task: three counts of four bytes.
pub const HEAD: usize = 12;
/// The bytes of one Task.
pub const TASK: usize = 33;

/// The first count of the image, least significant byte first.
pub open spec fn count_at_head(b: Seq<u8>) -> int {
    b[0] as int + 256 * b[1] as int + 65536 * b[2] as int + 16777216 * b[3] as int
}

/// The image has these Tasks: their number, and each one's Priority.
pub open spec fn has_priorities(tasks: Seq<TaskIn>, b: Seq<u8>) -> bool {
    &&& b.len() >= HEAD + TASK * tasks.len()
    &&& count_at_head(b) == tasks.len()
    &&& forall|k: int| 0 <= k < tasks.len() ==> b[HEAD + TASK * k] == (#[trigger] tasks[k]).priority
}

/// **Whether the image holds the analysed Tasks' Priorities**, each at its
/// index, and no other number of Tasks.
pub fn priorities_agree(tasks: &Vec<TaskIn>, image: &[u8]) -> (r: bool)
    ensures r == has_priorities(tasks@, image@),
{
    let n = tasks.len();
    if image.len() < HEAD {
        return false;
    }
    if n > (image.len() - HEAD) / TASK {
        return false;
    }
    let count = image[0] as u64 + 256 * (image[1] as u64) + 65536 * (image[2] as u64) + 16777216 * (image[3] as u64);
    if count != n as u64 {
        return false;
    }
    let mut k: usize = 0;
    let mut at: usize = HEAD;
    while k < n
        invariant
            k <= n,
            n == tasks@.len(),
            at == HEAD + TASK * k,
            HEAD + TASK * n <= image@.len(),
            forall|j: int| 0 <= j < k ==> image@[HEAD + TASK * j] == (#[trigger] tasks@[j]).priority,
        decreases n - k,
    {
        assert(HEAD + TASK * (k + 1) <= image@.len());
        if image[at] != tasks[k].priority {
            assert(image@[HEAD + TASK * (k as int)] != tasks@[k as int].priority);
            return false;
        }
        k += 1;
        at += TASK;
    }
    true
}

} // verus!

#[cfg(test)]
mod tests {
    use super::*;

    fn task(priority: u8) -> TaskIn {
        TaskIn { priority, partition: 0, budget: 100, stops_overruns: true, periodic: true, defer: false, endpoint_cost: 0 }
    }

    /// Two Tasks of Priorities 5 and 2 as the Generator lays them out.
    fn image() -> Vec<u8> {
        let mut b = vec![2, 0, 0, 0, 0, 0, 0, 0, 1, 0, 0, 0];
        for p in [5u8, 2] {
            b.push(p);
            b.extend([0; 32]);
        }
        b.extend([0; 40]);
        b
    }

    #[test]
    fn r28_8_the_images_priorities_are_the_analysed_ones() {
        assert!(priorities_agree(&vec![task(5), task(2)], &image()));
        for wrong in [vec![task(2), task(5)], vec![task(5)], vec![task(5), task(3)], vec![task(5), task(2), task(0)], vec![]] {
            assert!(!priorities_agree(&wrong, &image()), "{wrong:?}");
        }
        assert!(!priorities_agree(&vec![task(5), task(2)], &image()[..77]));
        assert!(!priorities_agree(&vec![], &[]));
    }
}
