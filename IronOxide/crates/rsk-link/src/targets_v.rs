//! Three inputs of the stack bounds that were filtered by lookups which
//! dropped what they did not find, verified (R37.1 to R37.3; audit of
//! 2026-11-29).
//!
//! - `strays_of`: the direct targets of a function that are not the start
//!   of a function. Until this date `graph::CallGraph::callees` kept the
//!   targets it found in the function map and dropped the others: a `bl`
//!   to a symbol without the function type, or a branch into the middle of
//!   another function, added no bytes to the caller's usage and raised no
//!   violation. A function with a stray target now has no bound.
//! - `unnamed_vectors`: the words 1.. of the vector table that are not 0
//!   and not a function's address with the Thumb bit. Until this date
//!   `stack::kernel_entries` skipped them: a handler the symbol table does
//!   not list as a function was not a Kernel entry point of the MSP bound.
//!   Each is now a violation.
//! - `occupied_of`: the bytes of Kernel RAM the binary's allocated sections
//!   take. Until this date three sections were summed by name, so that a
//!   section of another name placed in Kernel RAM (the coverage counters,
//!   `.kernel.cov`) left the main stack's room overstated.
//!
//! - `candidates_of`: the callees an indirect call is resolved to.
//!
//! What stays outside: that the section headers and the symbol table are
//! the binary's (`rsk-elf`, verified reader), and that the function
//! symbols name every function (a body without a symbol is found here only
//! when something branches to it).

use vstd::prelude::*;

verus! {

/// `a` is one of `starts`.
pub open spec fn among(starts: Seq<u32>, a: u32) -> bool {
    exists|k: int| 0 <= k < starts.len() && #[trigger] starts[k] == a
}

pub fn is_start(starts: &Vec<u32>, a: u32) -> (r: bool)
    ensures r == among(starts@, a),
{
    let mut k: usize = 0;
    while k < starts.len()
        invariant k <= starts@.len(), forall|j: int| 0 <= j < k ==> #[trigger] starts@[j] != a,
        decreases starts@.len() - k,
    {
        if starts[k] == a {
            return true;
        }
        k += 1;
    }
    false
}

/// **The direct targets that are not a function's start**: every such
/// target of `direct` is in the result and the result holds nothing else;
/// it is empty exactly when every target is a start.
pub fn strays_of(direct: &Vec<u32>, starts: &Vec<u32>) -> (v: Vec<u32>)
    ensures
        forall|i: int| 0 <= i < direct@.len() && !among(starts@, #[trigger] direct@[i]) ==> v@.contains(direct@[i]),
        forall|n: int| 0 <= n < v@.len() ==> direct@.contains(#[trigger] v@[n]) && !among(starts@, v@[n]),
        (v@.len() == 0) == (forall|i: int| 0 <= i < direct@.len() ==> among(starts@, #[trigger] direct@[i])),
{
    let mut v: Vec<u32> = Vec::new();
    let mut i: usize = 0;
    while i < direct.len()
        invariant
            i <= direct@.len(),
            forall|j: int| 0 <= j < i && !among(starts@, #[trigger] direct@[j]) ==> v@.contains(direct@[j]),
            forall|n: int| 0 <= n < v@.len() ==> direct@.contains(#[trigger] v@[n]) && !among(starts@, v@[n]),
            (v@.len() == 0) == (forall|j: int| 0 <= j < i ==> among(starts@, #[trigger] direct@[j])),
        decreases direct@.len() - i,
    {
        if !is_start(starts, direct[i]) {
            let ghost before = v@;
            v.push(direct[i]);
            proof {
                assert(v@[before.len() as int] == direct@[i as int]);
                assert forall|j: int| 0 <= j < i + 1 && !among(starts@, #[trigger] direct@[j]) implies v@.contains(direct@[j]) by {
                    if j < i {
                        let n = choose|n: int| 0 <= n < before.len() && before[n] == direct@[j];
                        assert(v@[n] == direct@[j]);
                    }
                }
                assert forall|n: int| 0 <= n < v@.len() implies direct@.contains(#[trigger] v@[n]) && !among(starts@, v@[n]) by {
                    if n < before.len() {
                        assert(v@[n] == before[n]);
                    }
                }
            }
        }
        i += 1;
    }
    v
}

/// **The candidates of an indirect call**: the functions whose address a
/// body of the binary materialises (`taken`), those a read-only table
/// section holds (`tables`) and those of the tables the caller can read
/// inside code sections (`embedded`): every one of the three lists and
/// nothing else. Until 2026-11-29 a caller that materialised an address
/// itself was given its own addresses only, and one that did not the
/// tables only, so a function whose address another body loaded and
/// passed on was a callee of no one.
pub fn candidates_of(taken: &Vec<usize>, tables: &Vec<usize>, embedded: &Vec<usize>) -> (v: Vec<usize>)
    ensures
        forall|i: int| 0 <= i < taken@.len() ==> v@.contains(#[trigger] taken@[i]),
        forall|i: int| 0 <= i < tables@.len() ==> v@.contains(#[trigger] tables@[i]),
        forall|i: int| 0 <= i < embedded@.len() ==> v@.contains(#[trigger] embedded@[i]),
        forall|n: int| 0 <= n < v@.len() ==> taken@.contains(#[trigger] v@[n]) || tables@.contains(v@[n]) || embedded@.contains(v@[n]),
        (v@.len() == 0) == (taken@.len() == 0 && tables@.len() == 0 && embedded@.len() == 0),
{
    let mut v: Vec<usize> = Vec::new();
    let mut i: usize = 0;
    while i < taken.len()
        invariant
            i <= taken@.len(),
            v@ == taken@.subrange(0, i as int),
        decreases taken@.len() - i,
    {
        v.push(taken[i]);
        i += 1;
        assert(v@ =~= taken@.subrange(0, i as int));
    }
    assert(v@ =~= taken@);
    i = 0;
    while i < tables.len()
        invariant
            i <= tables@.len(),
            v@ == taken@ + tables@.subrange(0, i as int),
        decreases tables@.len() - i,
    {
        v.push(tables[i]);
        i += 1;
        assert(v@ =~= taken@ + tables@.subrange(0, i as int));
    }
    assert(v@ =~= taken@ + tables@);
    i = 0;
    while i < embedded.len()
        invariant
            i <= embedded@.len(),
            v@ == taken@ + tables@ + embedded@.subrange(0, i as int),
        decreases embedded@.len() - i,
    {
        v.push(embedded[i]);
        i += 1;
        assert(v@ =~= taken@ + tables@ + embedded@.subrange(0, i as int));
    }
    assert(v@ =~= taken@ + tables@ + embedded@);
    proof {
        assert forall|k: int| 0 <= k < taken@.len() implies v@.contains(#[trigger] taken@[k]) by {
            assert(v@[k] == taken@[k]);
        }
        assert forall|k: int| 0 <= k < tables@.len() implies v@.contains(#[trigger] tables@[k]) by {
            assert(v@[taken@.len() + k] == tables@[k]);
        }
        assert forall|k: int| 0 <= k < embedded@.len() implies v@.contains(#[trigger] embedded@[k]) by {
            assert(v@[taken@.len() + tables@.len() + k] == embedded@[k]);
        }
        assert forall|n: int| 0 <= n < v@.len() implies taken@.contains(#[trigger] v@[n]) || tables@.contains(v@[n]) || embedded@.contains(v@[n]) by {
            if n < taken@.len() {
                assert(taken@[n] == v@[n]);
            } else if n < taken@.len() + tables@.len() {
                assert(tables@[n - taken@.len()] == v@[n]);
            } else {
                assert(embedded@[n - taken@.len() - tables@.len()] == v@[n]);
            }
        }
    }
    v
}

/// A word of the vector table names a handler or nothing: it is 0 (a
/// reserved entry), or a function's address with the Thumb bit.
pub open spec fn vector_named(starts: Seq<u32>, w: u32) -> bool {
    w == 0 || (w & 1 == 1 && among(starts, w & 0xFFFF_FFFE))
}

/// **The vector words that name no function**: the indices from 1 (word 0
/// is the initial stack pointer) of the words that are not `vector_named`,
/// every one and nothing else, in ascending order.
pub fn unnamed_vectors(words: &Vec<u32>, starts: &Vec<u32>) -> (v: Vec<usize>)
    ensures
        forall|i: int| 1 <= i < words@.len() && !vector_named(starts@, #[trigger] words@[i]) ==> v@.contains(i as usize),
        forall|n: int| 0 <= n < v@.len() ==> 1 <= (#[trigger] v@[n]) < words@.len() && !vector_named(starts@, words@[v@[n] as int]),
{
    let mut v: Vec<usize> = Vec::new();
    let mut i: usize = 1;
    while i < words.len()
        invariant
            1 <= i,
            forall|j: int| 1 <= j < i && j < words@.len() && !vector_named(starts@, #[trigger] words@[j]) ==> v@.contains(j as usize),
            forall|n: int| 0 <= n < v@.len() ==> 1 <= (#[trigger] v@[n]) < words@.len() && !vector_named(starts@, words@[v@[n] as int]),
        decreases words@.len() - i,
    {
        let w = words[i];
        let named = w == 0 || (w & 1 == 1 && is_start(starts, w & 0xFFFF_FFFE));
        if !named {
            let ghost before = v@;
            v.push(i);
            proof {
                assert(v@[before.len() as int] == i);
                assert forall|j: int| 1 <= j < i + 1 && j < words@.len() && !vector_named(starts@, #[trigger] words@[j]) implies v@.contains(j as usize) by {
                    if j < i {
                        let n = choose|n: int| 0 <= n < before.len() && before[n] == j as usize;
                        assert(v@[n] == j as usize);
                    }
                }
                assert forall|n: int| 0 <= n < v@.len() implies 1 <= (#[trigger] v@[n]) < words@.len() && !vector_named(starts@, words@[v@[n] as int]) by {
                    if n < before.len() {
                        assert(v@[n] == before[n]);
                    }
                }
            }
        }
        i += 1;
    }
    v
}

/// A section header as the bound reads it.
pub struct Sect {
    pub addr: u64,
    pub size: u64,
    /// The section occupies memory at run time (SHF_ALLOC).
    pub alloc: bool,
}

/// The section takes bytes of the region `[base, base + len)`.
pub open spec fn takes(s: Sect, base: u64, len: u64) -> bool {
    s.alloc && s.size > 0 && s.addr < base + len && s.addr + s.size > base
}

/// The sizes of the first `k` sections that take bytes of the region.
pub open spec fn taken_sum(ss: Seq<Sect>, base: u64, len: u64, k: int) -> int
    decreases k,
{
    if k <= 0 {
        0
    } else {
        taken_sum(ss, base, len, k - 1) + if takes(ss[k - 1], base, len) { ss[k - 1].size as int } else { 0 }
    }
}

/// **The bytes of a region the allocated sections take**: the sum of the
/// sizes of every allocated section with a byte inside it, whatever its
/// name (a section that straddles the region's end counts whole: an upper
/// bound); `None` exactly when the sum does not fit 64 bits.
pub fn occupied_of(ss: &Vec<Sect>, base: u64, len: u64) -> (r: Option<u64>)
    ensures
        match r {
            Some(n) => n as int == taken_sum(ss@, base, len, ss@.len() as int),
            None => taken_sum(ss@, base, len, ss@.len() as int) > u64::MAX,
        },
{
    let mut sum: u64 = 0;
    let mut k: usize = 0;
    while k < ss.len()
        invariant
            k <= ss@.len(),
            sum as int == taken_sum(ss@, base, len, k as int),
        decreases ss@.len() - k,
    {
        let s = &ss[k];
        let inside = s.alloc && s.size > 0 && (s.addr as u128) < base as u128 + len as u128 && s.addr as u128 + s.size as u128 > base as u128;
        assert(inside == takes(ss@[k as int], base, len));
        if inside {
            match sum.checked_add(s.size) {
                Some(n) => sum = n,
                None => {
                    proof {
                        lemma_taken_grows(ss@, base, len, k as int + 1, ss@.len() as int);
                    }
                    return None;
                }
            }
        }
        k += 1;
    }
    Some(sum)
}

pub proof fn lemma_taken_grows(ss: Seq<Sect>, base: u64, len: u64, a: int, b: int)
    requires a <= b,
    ensures taken_sum(ss, base, len, a) <= taken_sum(ss, base, len, b),
    decreases b - a,
{
    if a < b {
        lemma_taken_grows(ss, base, len, a, b - 1);
    }
}

} // verus!

#[cfg(test)]
mod tests {
    use super::*;

    /// Audit of 2026-11-29: a vector that is neither 0 nor a function's
    /// address with the Thumb bit is reported; word 0 (the initial stack
    /// pointer) is not a vector.
    #[test]
    fn a_vector_word_that_names_no_function_is_found() {
        let starts = vec![0x100, 0x200];
        // Word 0 the stack pointer; a handler; reserved; a handler without
        // the Thumb bit; an address inside a function; a second handler.
        let words = vec![0x2000_8000, 0x101, 0, 0x100, 0x105, 0x201];
        assert_eq!(unnamed_vectors(&words, &starts), vec![3, 4]);
        assert!(unnamed_vectors(&vec![0x2000_8000, 0x101, 0, 0x201], &starts).is_empty());
        assert!(unnamed_vectors(&vec![], &starts).is_empty());
    }

    /// Audit of 2026-11-29: Kernel RAM in use is every allocated section
    /// with a byte in it, whatever its name; a section outside it, an
    /// empty one and one that is not allocated take nothing.
    #[test]
    fn kernel_ram_in_use_counts_every_allocated_section_in_it() {
        let s = |addr: u64, size: u64, alloc: bool| Sect { addr, size, alloc };
        let ss = vec![
            s(0x2000_0000, 0x100, true),  // .kernel.data
            s(0x2000_0100, 0x80, true),   // .kernel.bss
            s(0x2000_0180, 0x40, true),   // a section of any other name (.kernel.cov)
            s(0x2000_0180, 0x1000, false), // debug data: not allocated
            s(0x2000_8000, 0x200, true),  // the first Partition's, at the region's end
            s(0x1000, 0x4000, true),      // code
            s(0x2000_01c0, 0, true),
        ];
        assert_eq!(occupied_of(&ss, 0x2000_0000, 0x8000), Some(0x100 + 0x80 + 0x40));
        // A section that begins below the region and ends inside counts whole.
        assert_eq!(occupied_of(&vec![s(0x1FFF_FFF0, 0x20, true)], 0x2000_0000, 0x8000), Some(0x20));
        assert_eq!(occupied_of(&vec![s(0, u64::MAX, true), s(0, 1, true)], 0, 16), None);
    }

    #[test]
    fn the_candidates_are_the_three_lists() {
        assert_eq!(candidates_of(&vec![3, 1], &vec![7], &vec![1, 9]), vec![3, 1, 7, 1, 9]);
        assert!(candidates_of(&vec![], &vec![], &vec![]).is_empty());
    }
}
