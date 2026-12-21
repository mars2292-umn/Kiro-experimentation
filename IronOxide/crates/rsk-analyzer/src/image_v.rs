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
//! 2026-12-21 (audit of 2026-12-20, M9): the Ceilings as well
//! (`ceilings_agree`): the blocking term (R29.2) is computed from them,
//! and until this date only the Config_Checker compared the binary's.
//! Their place in the image (after the Tasks, two bytes per Resource of
//! which the first is the Ceiling) is restated here and joined to the
//! Kernel's image by no proof.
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

/// The second count of the image (the Resources), least significant byte
/// first.
pub open spec fn count_at_4(b: Seq<u8>) -> int {
    b[4] as int + 256 * b[5] as int + 65536 * b[6] as int + 16777216 * b[7] as int
}

/// The bytes of one Resource: its Ceiling, then its Partition.
pub const RESOURCE: usize = 2;

/// The image of `nt` Tasks has these Resources: their number, and each
/// one's Ceiling (2026-12-21; audit of 2026-12-20, M9). The Resources
/// follow the Tasks.
pub open spec fn has_ceilings(nt: int, ceilings: Seq<u8>, b: Seq<u8>) -> bool {
    &&& b.len() >= HEAD + TASK * nt + RESOURCE * ceilings.len()
    &&& count_at_4(b) == ceilings.len()
    &&& forall|r: int| 0 <= r < ceilings.len() ==> b[HEAD + TASK * nt + RESOURCE * r] == #[trigger] ceilings[r]
}

/// **Whether the image holds the analysed Resources' Ceilings**, each at
/// its index after `nt` Tasks, and no other number of Resources. The
/// blocking term of a Task is computed from them (R29.2).
pub fn ceilings_agree(nt: usize, ceilings: &Vec<u8>, image: &[u8]) -> (r: bool)
    ensures r == has_ceilings(nt as int, ceilings@, image@),
{
    let n = ceilings.len();
    if image.len() < HEAD {
        return false;
    }
    if nt > (image.len() - HEAD) / TASK {
        assert(HEAD + TASK * nt > image@.len());
        return false;
    }
    let base = HEAD + TASK * nt;
    if n > (image.len() - base) / RESOURCE {
        return false;
    }
    let declared = image[4] as u64 + 256 * (image[5] as u64) + 65536 * (image[6] as u64) + 16777216 * (image[7] as u64);
    if declared != n as u64 {
        return false;
    }
    let mut k: usize = 0;
    let mut at: usize = base;
    while k < n
        invariant
            k <= n,
            n == ceilings@.len(),
            base == HEAD + TASK * nt,
            at == base + RESOURCE * k,
            base + RESOURCE * n <= image@.len(),
            forall|j: int| 0 <= j < k ==> image@[HEAD + TASK * nt + RESOURCE * j] == #[trigger] ceilings@[j],
        decreases n - k,
    {
        assert(base + RESOURCE * (k + 1) <= image@.len());
        if image[at] != ceilings[k] {
            assert(image@[HEAD + TASK * (nt as int) + RESOURCE * (k as int)] != ceilings@[k as int]);
            return false;
        }
        k += 1;
        at += RESOURCE;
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

    #[test]
    fn r28_8_the_images_ceilings_are_the_analysed_ones() {
        // Two Tasks, then two Resources of Ceilings 5 and 4 (each followed
        // by its Partition).
        let mut b = vec![2, 0, 0, 0, 2, 0, 0, 0, 1, 0, 0, 0];
        b.extend([0; 66]);
        b.extend([5, 0, 4, 1]);
        b.extend([0; 40]);
        assert!(ceilings_agree(2, &vec![5, 4], &b));
        for wrong in [vec![4, 5], vec![5], vec![5, 3], vec![5, 4, 0], vec![]] {
            assert!(!ceilings_agree(2, &wrong, &b), "{wrong:?}");
        }
        assert!(!ceilings_agree(1, &vec![5, 4], &b));
        assert!(!ceilings_agree(2, &vec![5, 4], &b[..81]));
        assert!(!ceilings_agree(0, &vec![], &[]));
        // No Resource: the count is 0 and nothing follows the Tasks.
        let mut none = vec![1, 0, 0, 0, 0, 0, 0, 0, 1, 0, 0, 0];
        none.extend([0; 33]);
        assert!(ceilings_agree(1, &vec![], &none));
    }
}
