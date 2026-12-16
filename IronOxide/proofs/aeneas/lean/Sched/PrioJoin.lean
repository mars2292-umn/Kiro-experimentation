import Sched.CrcJoin
import Sched.Nvic
open Aeneas Aeneas.Std Result

/-! # The Kernel's Priorities are the Config_Checker's (2026-12-03)

The Property 18 theorems take `hprio`: every Task of the Analyzer's input
has a positive Priority, and it is the Priority of that Task in the
Kernel's configuration. It was assumed whole. `Sched/CrcJoin.lean` proves
that tables holding the same values have the same image (`kImage_spec`);
this file proves the converse for the Tasks' Priorities, and with it
reduces `hprio`:

- `encU32_inj`, `flatMap_fixed`: a 32-bit count is read back from its four
  bytes; two tables of entries of one fixed length with equal
  concatenations agree entry by entry.
- `image_prio`: **if the image of the Kernel's configuration is the image
  of the Config_Checker's tables, the two have the same number of Tasks
  and each Task the same Priority.**
- `hprio_of_image`: `hprio` from that, `Nv.LevelsOk` (which a boot that
  passed gives, `Sched/LevelsVectors.lean`) and the Analyzer's Tasks
  having the Priorities of the Config_Checker's expected tables.
- `hprio_of_checked`: the same from the Config_Checker's own answer: the
  compiled `image_is` returned `true` for the bytes of the image in the
  binary against its expected tables (`image_is_spec`).

Since 2026-12-15 `Sched/PrioImage.lean` gives `hprio` without `hm`, from
the Analyzer's own comparison with the binary's image.

What is left of `hprio` here, each outside these proofs: that the bytes the
Config_Checker reads from the binary are the image of the Kernel's
configuration (`himg`; the generated crate asserts at compile time that
`RSK_CONFIG_IMAGE` is the encoding of `CONFIG`, R26.4, and the Kernel's
boot compares the checksum); and that the Analyzer's Task list and the
Config_Checker's expected tables carry the same Priority for each Task
(`hm`: each is proven in Verus to copy the Priority of its own reading of
the Task_Model, `copy_v` and `tables_v::task_ok`; the two readings are two
JSON readers of one file, R26.1). Handwritten; no `sorry`. -/

namespace P18
open rsk_kernel rsk_kernel.rsk_logic

variable {NT NR NP : Usize}

/-- A 32-bit value is determined by its four bytes. -/
theorem encU32_inj (v w : BitVec 32) (h : rsk_confcheck.encU32 v = rsk_confcheck.encU32 w) :
    v = w := by
  unfold rsk_confcheck.encU32 at h
  simp only [List.cons.injEq, and_true] at h
  obtain ⟨h0, h1, h2, h3⟩ := h
  have a0 := congrArg BitVec.toNat h0
  have a1 := congrArg BitVec.toNat h1
  have a2 := congrArg BitVec.toNat h2
  have a3 := congrArg BitVec.toNat h3
  simp only [BitVec.toNat_setWidth, BitVec.toNat_ushiftRight, Nat.shiftRight_eq_div_pow] at a0 a1 a2 a3
  apply BitVec.eq_of_toNat_eq
  have hv := v.isLt
  have hw := w.isLt
  omega

/-- Two lists of entries encoded at one fixed length, with equal
concatenations (whatever follows), agree entry by entry. -/
theorem flatMap_fixed {α β γ} {f : α → List γ} {g : β → List γ} {L : Nat}
    (hf : ∀ a, (f a).length = L) (hg : ∀ b, (g b).length = L) :
    ∀ (l : List α) (l' : List β) (r r' : List γ), l.length = l'.length →
      l.flatMap f ++ r = l'.flatMap g ++ r' → List.Forall₂ (fun a b => f a = g b) l l'
  | [], [], _, _, _, _ => .nil
  | [], _ :: _, _, _, hl, _ => by simp at hl
  | _ :: _, [], _, _, hl, _ => by simp at hl
  | a :: l, b :: l', r, r', hl, h => by
    simp only [List.flatMap_cons, List.append_assoc] at h
    obtain ⟨h1, h2⟩ := List.append_inj h (by rw [hf, hg])
    exact .cons h1 (flatMap_fixed hf hg l l' r r' (by simpa using hl) h2)

theorem kTask_length (t : logic.TaskCfg) : (kTask t).length = 33 := by
  simp [kTask, Crc.le64, Crc.le32, kFlag]

theorem encTask_length (t : rsk_confcheck.image_v.TaskCfg) :
    (rsk_confcheck.encTask t).length = 33 := by
  simp [rsk_confcheck.encTask, rsk_confcheck.encU64, rsk_confcheck.encU32, rsk_confcheck.encFlag]

/-- **Equal images have the same Tasks' Priorities**: if the image the
Kernel hashes is the image of the Config_Checker's tables, the tables have
as many Tasks as the configuration and each Task the same Priority. -/
theorem image_prio {cfg : logic.Config NT NR NP} {t : rsk_confcheck.image_v.Tables}
    (hNT : NT.val ≤ 256) (hwf : t.tasks.val.length ≤ 255)
    (h : kImage cfg = rsk_confcheck.specImage t) :
    t.tasks.val.length = NT.val ∧
    List.Forall₂ (fun (a : logic.TaskCfg) (b : rsk_confcheck.image_v.TaskCfg) =>
      a.priority.val = b.priority.val) cfg.tasks.val t.tasks.val := by
  unfold kImage rsk_confcheck.specImage rsk_confcheck.encTasks at h
  simp only [List.append_assoc, le32_enc] at h
  obtain ⟨c1, h⟩ := List.append_inj h (by simp [rsk_confcheck.encU32])
  obtain ⟨_, h⟩ := List.append_inj h (by simp [rsk_confcheck.encU32])
  obtain ⟨_, h⟩ := List.append_inj h (by simp [rsk_confcheck.encU32])
  have e := encU32_inj _ _ c1
  have hlen : t.tasks.val.length = NT.val := by
    have := congrArg BitVec.toNat e
    simp only [BitVec.toNat_ofNat] at this
    omega
  refine ⟨hlen, ?_⟩
  have hf := flatMap_fixed kTask_length encTask_length cfg.tasks.val t.tasks.val _ _
    (by rw [hlen]; exact cfg.tasks.property) h
  refine hf.imp (fun a b hab => ?_)
  unfold kTask rsk_confcheck.encTask at hab
  simp only [List.cons_append, List.cons.injEq] at hab
  have := congrArg BitVec.toNat hab.1
  exact this

open rsk_analyzer.terms (TaskIn) in
/-- **`hprio` from the images**: with the Kernel's image that of the
Config_Checker's expected tables, the levels well formed, and the
Analyzer's Tasks carrying the Priorities of those tables, every Task of
the Analyzer's input has a positive Priority and it is the Kernel's. -/
theorem hprio_of_image {cfg : logic.Config NT NR NP} {t : rsk_confcheck.image_v.Tables}
    (hNT : NT.val ≤ 256) (hwf : t.tasks.val.length ≤ 255)
    (himg : kImage cfg = rsk_confcheck.specImage t) (hl : Nv.LevelsOk cfg)
    (tasks : alloc.vec.Vec TaskIn) (hlen : tasks.val.length = NT.val)
    (hm : ∀ (k : Nat) (ti : TaskIn) (c : rsk_confcheck.image_v.TaskCfg),
      tasks.val[k]? = some ti → t.tasks.val[k]? = some c →
      c.priority.val = ti.priority.val) :
    ∀ k ti, tasks.val[k]? = some ti → 0 < ti.priority.val ∧ prio cfg k = ti.priority.val := by
  obtain ⟨hlt, hf⟩ := image_prio hNT hwf himg
  intro k ti hk
  have hkl : k < tasks.val.length := (List.getElem?_eq_some_iff.mp hk).1
  have hkc : k < cfg.tasks.val.length := by rw [cfg.tasks.property]; omega
  have hkt : k < t.tasks.val.length := by omega
  have hp := (List.forall₂_iff_get.mp hf).2 k hkc hkt
  simp only [List.get_eq_getElem] at hp
  have hc := hm k ti _ hk (List.getElem?_eq_getElem hkt)
  have hpr : prio cfg k = ti.priority.val := by
    unfold prio
    rw [List.getElem?_eq_getElem hkc]
    show (cfg.tasks.val[k]).priority.val = _
    rw [hp, hc]
  have := (hl.1 k (by omega)).1
  omega

open rsk_analyzer.terms (TaskIn) in
/-- **`hprio` from the Config_Checker's answer**: the compiled `image_is`
returned `true` for the bytes `bytes` against its expected tables, and
those bytes are the image of the Kernel's configuration. -/
theorem hprio_of_checked {cfg : logic.Config NT NR NP} {expected : rsk_confcheck.image_v.Tables}
    {bytes : Slice U8} (hNT : NT.val ≤ 256) (hwf : expected.tasks.val.length ≤ 255)
    (hck : rsk_confcheck.image_v.image_is bytes expected = ok true)
    (himg : kImage cfg = rsk_confcheck.bvs bytes.val) (hl : Nv.LevelsOk cfg)
    (tasks : alloc.vec.Vec TaskIn) (hlen : tasks.val.length = NT.val)
    (hm : ∀ (k : Nat) (ti : TaskIn) (c : rsk_confcheck.image_v.TaskCfg),
      tasks.val[k]? = some ti → expected.tasks.val[k]? = some c →
      c.priority.val = ti.priority.val) :
    ∀ k ti, tasks.val[k]? = some ti → 0 < ti.priority.val ∧ prio cfg k = ti.priority.val := by
  have hs := rsk_confcheck.image_is_spec bytes expected
  rw [hck] at hs
  simp only [WP.spec_ok] at hs
  exact hprio_of_image hNT hwf (himg.trans (hs trivial)) hl tasks hlen hm

end P18
