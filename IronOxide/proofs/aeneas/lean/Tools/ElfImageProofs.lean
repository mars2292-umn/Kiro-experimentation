/-
  The ELF reader's one-image check on the code as compiled (2026-12-04):
  what Verus proves of `reader_v::placed_in`, `first_overlap`,
  `one_image_check` and `segment_bytes`, proven of the functions as Aeneas
  extracts them (`Tools/Elf.lean`), and `lemma_read_is_loaded` restated.
  The audit of 2026-12-03 asked for the check in Verus and in Lean; the
  Verus side was done that day.

  - `placed_in_spec`: the answer is `true` exactly when some load segment
    places the section.
  - `first_overlap_spec`: the section returned is after `i`, occupies
    addresses and shares one with section `i`; `none` only when no later
    section does.
  - `one_image_check_spec`: the check returns; `Ok` only for section and
    program headers that describe one image (`OneImage`); a refusal names
    a section no load segment places, or two that share an address.
  - `segment_bytes_spec`: the file bytes of a segment's extent, or `none`
    when the extent is outside the file.
  - `read_is_loaded`: under `OneImage`, the bytes `read_at` returns for a
    section with file content are the bytes of one load segment at the
    same virtual address, and no other section holds the address.

  The specification (`Loaded`, `Held`, `Placed`, `Apart`, `OneImage`)
  restates the Verus definitions of `reader_v.rs`; that the two texts say
  the same is by reading. Handwritten; no `sorry`.
-/
import Tools.ElfProofs
open Aeneas Aeneas.Std Result

namespace rsk_elf

deriving instance Inhabited for reader_v.Segment

/-- The section has bytes in the file that are loaded (`reader_v::loaded`). -/
def Loaded (s : reader_v.SecHdr) : Prop :=
  s.flags.bv &&& reader_v.SHF_ALLOC.bv ≠ 0#32 ∧ 0 < s.size.val ∧ s.kind ≠ reader_v.SHT_NOBITS

/-- The section occupies addresses (`reader_v::held`). -/
def Held (s : reader_v.SecHdr) : Prop :=
  s.flags.bv &&& reader_v.SHF_ALLOC.bv ≠ 0#32 ∧ 0 < s.size.val

/-- The section lies in the file extent of the load segment, at the file
offset the segment gives its address (`reader_v::placed`). -/
def Placed (s : reader_v.SecHdr) (g : reader_v.Segment) : Prop :=
  g.kind = reader_v.PT_LOAD ∧ g.vaddr.val ≤ s.addr.val ∧
  s.addr.val + s.size.val ≤ g.vaddr.val + g.filesz.val ∧
  s.offset.val = g.offset.val + (s.addr.val - g.vaddr.val)

/-- The two sections share no address (`reader_v::apart`). -/
def Apart (a b : reader_v.SecHdr) : Prop :=
  a.addr.val + a.size.val ≤ b.addr.val ∨ b.addr.val + b.size.val ≤ a.addr.val

/-- The section headers and the program headers describe one image
(`reader_v::one_image`). -/
def OneImage (secs : List reader_v.SecHdr) (segs : List reader_v.Segment) : Prop :=
  (∀ i, i < secs.length → Loaded secs[i]! → ∃ j, j < segs.length ∧ Placed secs[i]! segs[j]!) ∧
  ∀ i k, i < k → k < secs.length → Held secs[i]! → Held secs[k]! → Apart secs[i]! secs[k]!

/-- **`placed_in`** returns: `true` exactly when a load segment places the
section. -/
theorem placed_in_spec (s : reader_v.SecHdr) (segs : alloc.vec.Vec reader_v.Segment) :
    reader_v.placed_in s segs ⦃ r =>
      (r = true → ∃ j, j < segs.val.length ∧ Placed s segs.val[j]!) ∧
      (r = false → ∀ j, j < segs.val.length → ¬ Placed s segs.val[j]!) ⦄ := by
  unfold reader_v.placed_in reader_v.placed_in_loop
  apply loop.spec_decr_nat (fun (j : Usize) => segs.val.length - j.val)
    (fun j => j.val ≤ segs.val.length ∧ ∀ k, k < j.val → ¬ Placed s segs.val[k]!)
  · intro j hj
    obtain ⟨h1, h2⟩ := hj
    unfold reader_v.placed_in_loop.body
    try dsimp only
    split
    · rename_i hlt
      have hlt' : j.val < segs.val.length := by scalar_tac
      have hext : ∀ j1 : Usize, j1.val = j.val + 1 → ¬ Placed s segs.val[j.val]! →
          j1.val ≤ segs.val.length ∧ (∀ k, k < j1.val → ¬ Placed s segs.val[k]!) ∧
          segs.val.length - j1.val < segs.val.length - j.val := by
        intro j1 hj1 hnw
        refine ⟨by omega, ?_, by omega⟩
        intro k hk
        by_cases hkj : k = j.val
        · rw [hkj]; exact hnw
        · exact h2 k (by omega)
      step as ⟨ g, hg ⟩
      have eg : segs.val[j.val]! = g := bang_of_eq hlt' hg rfl
      split
      · rename_i hkind
        split
        · rename_i hge
          have hge' : g.vaddr.val ≤ s.addr.val := by scalar_tac
          step as ⟨ i1, hi1 ⟩
          have hi1v : i1.val = s.addr.val := by rw [hi1]; scalar_tac
          step as ⟨ i2, hi2 ⟩
          have hi2v : i2.val = s.size.val := by rw [hi2]; scalar_tac
          step as ⟨ i3, hi3 ⟩
          step as ⟨ i4, hi4 ⟩
          have hi4v : i4.val = g.vaddr.val := by rw [hi4]; scalar_tac
          step as ⟨ i5, hi5 ⟩
          have hi5v : i5.val = g.filesz.val := by rw [hi5]; scalar_tac
          step as ⟨ i6, hi6 ⟩
          split
          · rename_i hin
            have hin' : i3.val ≤ i6.val := by scalar_tac
            step as ⟨ i7, hi7 ⟩
            have hi7v : i7.val = s.offset.val := by rw [hi7]; scalar_tac
            step as ⟨ i8, hi8 ⟩
            have hi8v : i8.val = g.offset.val := by rw [hi8]; scalar_tac
            step as ⟨ i9, hi9 ⟩
            step as ⟨ i10, hi10 ⟩
            have hi10v : i10.val = i9.val := by rw [hi10]; scalar_tac
            step as ⟨ i11, hi11 ⟩
            split
            · rename_i heq
              have heq' : i7.val = i11.val := by rw [heq]
              simp only [WP.spec_ok]
              refine ⟨fun _ => ⟨j.val, hlt', ?_⟩, fun hc => by cases hc⟩
              rw [eg]
              exact ⟨hkind, hge', by omega, by omega⟩
            · rename_i hne
              have hne' : i7.val ≠ i11.val := fun h => hne (by scalar_tac)
              step as ⟨ j1, hj1 ⟩
              exact hext j1 hj1 (by
                rw [eg]; intro hp; obtain ⟨_, _, _, a4⟩ := hp; omega)
          · rename_i hout
            have hout' : ¬ i3.val ≤ i6.val := by scalar_tac
            step as ⟨ j1, hj1 ⟩
            exact hext j1 hj1 (by
              rw [eg]; intro hp; obtain ⟨_, _, a3, _⟩ := hp; omega)
        · rename_i hlt2
          have hlt2' : ¬ g.vaddr.val ≤ s.addr.val := by scalar_tac
          step as ⟨ j1, hj1 ⟩
          exact hext j1 hj1 (by
            rw [eg]; intro hp; obtain ⟨_, a2, _, _⟩ := hp; omega)
      · rename_i hkind
        step as ⟨ j1, hj1 ⟩
        exact hext j1 hj1 (by
          rw [eg]; intro hp; obtain ⟨a1, _, _, _⟩ := hp; exact hkind a1)
    · rename_i hge
      have hin : j.val = segs.val.length := by scalar_tac
      simp only [WP.spec_ok]
      refine ⟨fun hc => (by cases hc), fun _ k hk => h2 k (by omega)⟩
  · exact ⟨by scalar_tac, fun k hk => absurd hk (by simp)⟩

/-- **`first_overlap`** returns: a later section that occupies addresses
and shares one with section `i`, or `none` when no later section does. -/
theorem first_overlap_spec (secs : alloc.vec.Vec reader_v.SecHdr) (i : Usize)
    (hi : i.val < secs.val.length) :
    reader_v.first_overlap secs i ⦃ r =>
      match r with
      | some k => i.val < k.val ∧ k.val < secs.val.length ∧ Held secs.val[k.val]! ∧
          ¬ Apart secs.val[i.val]! secs.val[k.val]!
      | none => ∀ b, i.val < b → b < secs.val.length → Held secs.val[b]! →
          Apart secs.val[i.val]! secs.val[b]! ⦄ := by
  unfold reader_v.first_overlap
  try dsimp only
  step as ⟨ s, hs ⟩
  have es : secs.val[i.val]! = s := bang_of_eq hi hs rfl
  step as ⟨ k0, hk0 ⟩
  unfold reader_v.first_overlap_loop
  apply loop.spec_decr_nat (fun (k : Usize) => secs.val.length - k.val)
    (fun k => i.val < k.val ∧ k.val ≤ secs.val.length ∧
      ∀ b, i.val < b → b < k.val → Held secs.val[b]! → Apart s secs.val[b]!)
  · intro k hk
    obtain ⟨h0, h1, h2⟩ := hk
    unfold reader_v.first_overlap_loop.body
    try dsimp only
    split
    · rename_i hlt
      have hlt' : k.val < secs.val.length := by scalar_tac
      have hext : ∀ k1 : Usize, k1.val = k.val + 1 →
          (Held secs.val[k.val]! → Apart s secs.val[k.val]!) →
          i.val < k1.val ∧ k1.val ≤ secs.val.length ∧
            (∀ b, i.val < b → b < k1.val → Held secs.val[b]! → Apart s secs.val[b]!) ∧
          secs.val.length - k1.val < secs.val.length - k.val := by
        intro k1 hk1 hnw
        refine ⟨by omega, by omega, ?_, by omega⟩
        intro b hb1 hb2
        by_cases hbk : b = k.val
        · rw [hbk]; exact hnw
        · exact h2 b hb1 (by omega)
      step as ⟨ t, ht ⟩
      have et : secs.val[k.val]! = t := bang_of_eq hlt' ht rfl
      step as ⟨ f, hf, hfb ⟩
      have hz : f = 0#u32 ↔ t.flags.bv &&& reader_v.SHF_ALLOC.bv = 0#32 := by
        rw [U32.eq_equiv_bv_eq]
        constructor
        · intro h; exact hfb.symm.trans h
        · intro h; exact hfb.trans h
      split
      · rename_i hnz
        simp only [bne_iff_ne, ne_eq] at hnz
        split
        · rename_i hsz
          have hsz' : 0 < t.size.val := by scalar_tac
          step as ⟨ i1, hi1 ⟩
          have hi1v : i1.val = s.addr.val := by rw [hi1]; scalar_tac
          step as ⟨ i2, hi2 ⟩
          have hi2v : i2.val = s.size.val := by rw [hi2]; scalar_tac
          step as ⟨ i3, hi3 ⟩
          step as ⟨ i4, hi4 ⟩
          have hi4v : i4.val = t.addr.val := by rw [hi4]; scalar_tac
          split
          · rename_i hle
            have hle' : i3.val ≤ i4.val := by scalar_tac
            step as ⟨ k1, hk1 ⟩
            exact hext k1 hk1 (by
              rw [et]; intro _; left; omega)
          · rename_i hgt
            have hgt' : ¬ i3.val ≤ i4.val := by scalar_tac
            step as ⟨ i5, hi5 ⟩
            have hi5v : i5.val = t.addr.val := by rw [hi5]; scalar_tac
            step as ⟨ i6, hi6 ⟩
            have hi6v : i6.val = t.size.val := by rw [hi6]; scalar_tac
            step as ⟨ i7, hi7 ⟩
            step as ⟨ i8, hi8 ⟩
            have hi8v : i8.val = s.addr.val := by rw [hi8]; scalar_tac
            split
            · rename_i hle2
              have hle2' : i7.val ≤ i8.val := by scalar_tac
              step as ⟨ k1, hk1 ⟩
              exact hext k1 hk1 (by
                rw [et]; intro _; right; omega)
            · rename_i hgt2
              have hgt2' : ¬ i7.val ≤ i8.val := by scalar_tac
              simp only [WP.spec_ok]
              rw [es, et]
              refine ⟨h0, hlt', ⟨fun hc => hnz (hz.2 hc), hsz'⟩, ?_⟩
              intro ha
              rcases ha with ha | ha <;> omega
        · rename_i hsz
          have hsz' : ¬ 0 < t.size.val := by scalar_tac
          step as ⟨ k1, hk1 ⟩
          exact hext k1 hk1 (by
            rw [et]; intro hh; obtain ⟨_, a2⟩ := hh; omega)
      · rename_i hz0
        simp only [bne_iff_ne, ne_eq, not_not] at hz0
        step as ⟨ k1, hk1 ⟩
        exact hext k1 hk1 (by
          rw [et]; intro hh; obtain ⟨a1, _⟩ := hh; exact absurd (hz.1 hz0) a1)
    · rename_i hge
      have hin : k.val = secs.val.length := by scalar_tac
      simp only [WP.spec_ok]
      rw [es]
      intro b hb1 hb2
      exact h2 b hb1 (by omega)
  · refine ⟨by omega, by scalar_tac, fun b hb1 hb2 => by omega⟩

/-- What `one_image_check` has established of the sections before `n`. -/
def ImageUpTo (secs : List reader_v.SecHdr) (segs : List reader_v.Segment) (n : Nat) : Prop :=
  (∀ i, i < n → Loaded secs[i]! → ∃ j, j < segs.length ∧ Placed secs[i]! segs[j]!) ∧
  ∀ i k, i < n → i < k → k < secs.length → Held secs[i]! → Held secs[k]! →
    Apart secs[i]! secs[k]!

theorem ImageUpTo.next {secs : List reader_v.SecHdr} {segs : List reader_v.Segment} {n : Nat}
    (h : ImageUpTo secs segs n)
    (h1 : Loaded secs[n]! → ∃ j, j < segs.length ∧ Placed secs[n]! segs[j]!)
    (h2 : ∀ k, n < k → k < secs.length → Held secs[n]! → Held secs[k]! →
      Apart secs[n]! secs[k]!) : ImageUpTo secs segs (n + 1) := by
  refine ⟨fun i hi hl => ?_, fun i k hi hik hk a b => ?_⟩
  · by_cases e : i = n
    · subst e; exact h1 hl
    · exact h.1 i (by omega) hl
  · by_cases e : i = n
    · subst e; exact h2 k hik hk a b
    · exact h.2 i k (by omega) hik hk a b

/-- **`one_image_check`** returns: `Ok` only for headers that describe one
image; a refusal names a section with loaded bytes that no load segment
places, or two sections that occupy addresses and share one. -/
theorem one_image_check_spec (secs : alloc.vec.Vec reader_v.SecHdr)
    (segs : alloc.vec.Vec reader_v.Segment) :
    reader_v.one_image_check secs segs ⦃ r =>
      match r with
      | .Ok _ => OneImage secs.val segs.val
      | .Err (.Unplaced i) => i.val < secs.val.length ∧ Loaded secs.val[i.val]! ∧
          ∀ j, j < segs.val.length → ¬ Placed secs.val[i.val]! segs.val[j]!
      | .Err (.Overlap i k) => i.val < k.val ∧ k.val < secs.val.length ∧
          Held secs.val[i.val]! ∧ Held secs.val[k.val]! ∧
          ¬ Apart secs.val[i.val]! secs.val[k.val]! ⦄ := by
  unfold reader_v.one_image_check reader_v.one_image_check_loop
  apply loop.spec_decr_nat (fun (i : Usize) => secs.val.length - i.val)
    (fun i => i.val ≤ secs.val.length ∧ ImageUpTo secs.val segs.val i.val)
  · intro i hi
    obtain ⟨h1, h2⟩ := hi
    unfold reader_v.one_image_check_loop.body
    try dsimp only
    split
    · rename_i hlt
      have hlt' : i.val < secs.val.length := by scalar_tac
      have hext : ∀ i1 : Usize, i1.val = i.val + 1 →
          (Loaded secs.val[i.val]! → ∃ j, j < segs.val.length ∧ Placed secs.val[i.val]! segs.val[j]!) →
          (∀ k, i.val < k → k < secs.val.length → Held secs.val[i.val]! → Held secs.val[k]! →
            Apart secs.val[i.val]! secs.val[k]!) →
          i1.val ≤ secs.val.length ∧ ImageUpTo secs.val segs.val i1.val ∧
          secs.val.length - i1.val < secs.val.length - i.val := by
        intro i1 hi1 a b
        refine ⟨by omega, ?_, by omega⟩
        rw [hi1]
        exact h2.next a b
      step as ⟨ s, hs ⟩
      have es : secs.val[i.val]! = s := bang_of_eq hlt' hs rfl
      step as ⟨ f, hf, hfb ⟩
      have hz : f = 0#u32 ↔ s.flags.bv &&& reader_v.SHF_ALLOC.bv = 0#32 := by
        rw [U32.eq_equiv_bv_eq]
        constructor
        · intro h; exact hfb.symm.trans h
        · intro h; exact hfb.trans h
      split
      · rename_i hnz
        simp only [bne_iff_ne, ne_eq] at hnz
        have hfl : s.flags.bv &&& reader_v.SHF_ALLOC.bv ≠ 0#32 := fun hc => hnz (hz.2 hc)
        split
        · rename_i hsz
          have hsz' : 0 < s.size.val := by scalar_tac
          have hheld : Held s := ⟨hfl, hsz'⟩
          split
          · rename_i hk
            simp only [bne_iff_ne, ne_eq] at hk
            step with (placed_in_spec s segs) as ⟨ b, hb1, hb2 ⟩
            split
            · rename_i hbt
              step with (first_overlap_spec secs i hlt') as ⟨ o, ho ⟩
              rcases o with _ | k
              · dsimp only at ho ⊢
                step as ⟨ i3, hi3 ⟩
                exact hext i3 hi3 (fun _ => by rw [es]; exact hb1 hbt)
                  (fun k hk1 hk2 _ hk3 => ho k hk1 hk2 hk3)
              · dsimp only at ho ⊢
                simp only [WP.spec_ok]
                obtain ⟨a1, a2, a3, a4⟩ := ho
                exact ⟨a1, a2, by rw [es]; exact hheld, a3, a4⟩
            · rename_i hbf
              simp only [Bool.not_eq_true] at hbf
              simp only [WP.spec_ok]
              rw [es]
              exact ⟨hlt', ⟨hfl, hsz', hk⟩, hb2 hbf⟩
          · rename_i hk
            simp only [bne_iff_ne, ne_eq, not_not] at hk
            step with (first_overlap_spec secs i hlt') as ⟨ o, ho ⟩
            rcases o with _ | k
            · dsimp only at ho ⊢
              step as ⟨ i3, hi3 ⟩
              exact hext i3 hi3 (fun hl => by rw [es] at hl; exact absurd hk hl.2.2)
                (fun k hk1 hk2 _ hk3 => ho k hk1 hk2 hk3)
            · dsimp only at ho ⊢
              simp only [WP.spec_ok]
              obtain ⟨a1, a2, a3, a4⟩ := ho
              exact ⟨a1, a2, by rw [es]; exact hheld, a3, a4⟩
        · rename_i hsz
          have hsz' : ¬ 0 < s.size.val := by scalar_tac
          step as ⟨ i3, hi3 ⟩
          exact hext i3 hi3 (fun hl => by rw [es] at hl; exact absurd hl.2.1 hsz')
            (fun k _ _ hh _ => by rw [es] at hh; exact absurd hh.2 hsz')
      · rename_i hz0
        simp only [bne_iff_ne, ne_eq, not_not] at hz0
        step as ⟨ i3, hi3 ⟩
        exact hext i3 hi3 (fun hl => by rw [es] at hl; exact absurd (hz.1 hz0) hl.1)
          (fun k _ _ hh _ => by rw [es] at hh; exact absurd (hz.1 hz0) hh.1)
    · rename_i hge
      have hin : i.val = secs.val.length := by scalar_tac
      simp only [WP.spec_ok]
      rw [hin] at h2
      exact ⟨h2.1, fun a b hab hb => h2.2 a b (by omega) hab hb⟩
  · exact ⟨by scalar_tac, fun i hi => absurd hi (by simp), fun i k hi => absurd hi (by simp)⟩

/-- **`segment_bytes`** returns the file bytes of the segment's extent, or
`none` when the extent is outside the file. -/
theorem segment_bytes_spec (d : Slice U8) (g : reader_v.Segment) :
    reader_v.segment_bytes d g ⦃ r =>
      match r with
      | some v => g.offset.val + g.filesz.val ≤ d.val.length ∧
          v.val = (d.val.drop g.offset.val).take g.filesz.val
      | none => d.val.length < g.offset.val + g.filesz.val ⦄ := by
  unfold reader_v.segment_bytes
  try dsimp only
  step as ⟨ n, hn ⟩
  have hnv : n.val = d.val.length := by rw [hn, cast_usize_u64, slice_len_val]
  step as ⟨ i1, hi1 ⟩
  have hi1v : i1.val = g.offset.val := by rw [hi1]; scalar_tac
  step as ⟨ i2, hi2 ⟩
  have hi2v : i2.val = g.filesz.val := by rw [hi2]; scalar_tac
  step as ⟨ i3, hi3 ⟩
  split
  · rename_i hgt
    have hgt' : n.val < i3.val := by scalar_tac
    simp only [WP.spec_ok]
    omega
  · rename_i hle
    have hle' : i3.val ≤ n.val := by scalar_tac
    step as ⟨ i4, hi4 ⟩
    have hi4v : i4.val = g.offset.val := by
      rw [hi4, UScalar.cast_val_eq]
      exact Nat.mod_eq_of_lt (Nat.lt_of_le_of_lt (by rw [slice_len_val]; omega) d.len.hBounds)
    step as ⟨ i5, hi5 ⟩
    have hi5v : i5.val = g.filesz.val := by
      rw [hi5, UScalar.cast_val_eq]
      exact Nat.mod_eq_of_lt (Nat.lt_of_le_of_lt (by rw [slice_len_val]; omega) d.len.hBounds)
    step with (copy_range_spec d i4 i5 (by omega)) as ⟨ v, hv ⟩
    exact ⟨by omega, by rw [hv, hi4v, hi5v]⟩

/-- **Under `OneImage`, the bytes `read_at` returns are loaded bytes.**
For the first section that holds `addr`, with file content: no other
section holds the address, and the `len` bytes at it are the bytes of one
load segment at the same virtual address (`reader_v::lemma_read_is_loaded`). -/
theorem read_is_loaded {d : List U8} {secs : List reader_v.SecHdr}
    {segs : List reader_v.Segment} {addr : U32} {len i : Nat} {v : List U8}
    (h : OneImage secs segs) (hi : i < secs.length) (hh : SecHolds secs[i]! addr)
    (hb : BytesAt d secs[i]! addr len v) (hk : secs[i]!.kind ≠ reader_v.SHT_NOBITS) :
    (∀ k, k < secs.length → SecHolds secs[k]! addr → k = i) ∧
    ∃ j, j < segs.length ∧ segs[j]!.kind = reader_v.PT_LOAD ∧ segs[j]!.vaddr.val ≤ addr.val ∧
      addr.val + len ≤ segs[j]!.vaddr.val + segs[j]!.filesz.val ∧
      v = (d.drop (segs[j]!.offset.val + (addr.val - segs[j]!.vaddr.val))).take len := by
  obtain ⟨hp, ha⟩ := h
  obtain ⟨f1, f2, f3, f4⟩ := hh
  refine ⟨fun k hkl hkh => ?_, ?_⟩
  · obtain ⟨g1, g2, g3, g4⟩ := hkh
    by_contra hne
    rcases Nat.lt_or_gt_of_ne hne with c | c
    · have := ha k i c hi ⟨g1, g2⟩ ⟨f1, f2⟩
      rcases this with t | t <;> omega
    · have := ha i k c hkl ⟨f1, f2⟩ ⟨g1, g2⟩
      rcases this with t | t <;> omega
  · obtain ⟨j, hj, p1, p2, p3, p4⟩ := hp i hi ⟨f1, f2, hk⟩
    obtain ⟨b1, b2⟩ := hb
    rw [if_neg hk] at b2
    refine ⟨j, hj, p1, by omega, by omega, ?_⟩
    rw [b2.2]
    congr 2
    omega

#print axioms one_image_check_spec
#print axioms segment_bytes_spec
#print axioms read_is_loaded

end rsk_elf
