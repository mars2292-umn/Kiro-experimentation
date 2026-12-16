import Sched.PrioImageGen
import Sched.PrioJoin
import Sched.ResetChecked
import Sched.BootCfg
open Aeneas Aeneas.Std Result

/-! # The Analyzer's Priorities are the binary's (2026-12-15)

`Sched/PrioJoin.lean` reduces `hprio` (every Task of the analysis has a
positive Priority and it is the Kernel's) to two statements outside its
proof: `himg` (the bytes the Config_Checker read are the image of the
Kernel's configuration) and `hm` (the Analyzer and the Config_Checker read
the same Priorities from one JSON file). `hm` is gone here. The Analyzer
itself compares the Tasks it analysed with the configuration image of the
binary (`rsk_analyzer::image_v::priorities_agree`, its option `--binary`),
and refuses a binary that disagrees; this file is about that function as
compiled (`Sched/PrioImageGen.lean`).

- `priorities_agree_true`: when it returns `true`, the image's first count
  is the number of Tasks and byte `12 + 33 k` is the Priority of Task `k`.
- `hprio_of_agree`: **`hprio`, and that the analysis has as many Tasks as
  the Kernel, from the function's answer**, for an image that begins with
  the image the Kernel hashes of its configuration (`kImage`; behind it may
  stand the channel table, PM33.4).
- `property18_analyzed_from_reset`: Property 18 from the boot, with the
  Priorities from the Analyzer's own comparison. Of the two statements only
  one is left (`himg`), and it speaks of the configuration the boot is
  called with (`boot_core_cfg`, `Sched/BootCfg.lean`): the value of the
  system crate's `KERNEL`.

What is left of `himg`, for the 14 configurations with tables: that
`RSK_CONFIG_IMAGE` is the image of `CONFIG` is proven
(`Tab/<Configuration>/Image.lean`, `config_image`). Not proven: that the
static `KERNEL`, which the generated crate writes as `Bound { cfg: CONFIG,
.. }`, holds `CONFIG`, and that the bytes of the symbol in the ELF file are
the constant's. Both are rustc and the linker writing a static (G1).
Handwritten; no `sorry`. -/

namespace P18
open rsk_kernel rsk_kernel.rsk_logic
open rsk_analyzer.terms (TaskIn)

/-- What the loop has found when it stands at Task `k`. -/
def AgreeTo (tasks : List TaskIn) (image : List U8) (k : Nat) : Prop :=
  ∀ j, j < k → ∃ t b, tasks[j]? = some t ∧ image[12 + 33 * j]? = some b ∧ b = t.priority

/-- The loop returns, and `true` only when every Task from `0` agrees. -/
theorem agree_loop (tasks : alloc.vec.Vec TaskIn) (image : Slice U8) (n : Usize)
    (hn : n.val = tasks.val.length) (hi : 12 + 33 * n.val ≤ image.val.length) :
    rsk_analyzer.image_v.priorities_agree_loop tasks image n 0#usize rsk_analyzer.image_v.HEAD
      ⦃ r => r = true → AgreeTo tasks.val image.val n.val ⦄ := by
  unfold rsk_analyzer.image_v.priorities_agree_loop
  apply loop.spec_decr_nat
    (fun (x : Usize × Usize) => n.val - x.1.val)
    (fun x => x.1.val ≤ n.val ∧ x.2.val = 12 + 33 * x.1.val ∧ AgreeTo tasks.val image.val x.1.val)
  · rintro ⟨k, at1⟩ ⟨h1, h2, h3⟩
    simp only at h1 h2 h3
    unfold rsk_analyzer.image_v.priorities_agree_loop.body
    by_cases hlt : k < n
    · simp only [hlt, ↓reduceIte]
      have hk : k.val < n.val := by scalar_tac
      have hkt : k.val < tasks.val.length := by omega
      have hat : at1.val < image.val.length := by omega
      step as ⟨ b, hb ⟩
      step as ⟨ t, ht ⟩
      by_cases he : b = t.priority
      · simp only [he, bne_self_eq_false, Bool.false_eq_true, ↓reduceIte]
        step as ⟨ k1, hk1 ⟩
        have hT : rsk_analyzer.image_v.TASK.val = 33 := by simp [rsk_analyzer.image_v.TASK]
        step as ⟨ a1, ha1 ⟩
        refine ⟨by scalar_tac, by rw [ha1, hT, h2, hk1]; ring, ?_, by scalar_tac⟩
        intro j hj
        rcases Nat.lt_or_ge j k.val with hjk | hjk
        · exact h3 j hjk
        · have : j = k.val := by omega
          subst this
          refine ⟨t, b, ?_, ?_, he⟩
          · rw [ht]; exact List.getElem?_eq_getElem hkt
          · rw [← h2, hb]; exact List.getElem?_eq_getElem hat
      · simp [he]
    · simp only [hlt, ↓reduceIte, WP.spec_ok]
      intro _
      have : k.val = n.val := by scalar_tac
      rw [← this]; exact h3
  · refine ⟨Nat.zero_le _, by simp [rsk_analyzer.image_v.HEAD], ?_⟩
    intro j hj
    simp at hj

/-- **The function returns for every Task list and every byte string, and
its `true` means**: the first four bytes are the number of Tasks and byte
`12 + 33 k` is the Priority of Task `k`. -/
theorem priorities_agree_true (tasks : alloc.vec.Vec TaskIn) (image : Slice U8) :
    rsk_analyzer.image_v.priorities_agree tasks image ⦃ r => r = true →
      ∃ b0 b1 b2 b3 : U8, image.val[0]? = some b0 ∧ image.val[1]? = some b1
        ∧ image.val[2]? = some b2 ∧ image.val[3]? = some b3
        ∧ b0.val + 256 * b1.val + 65536 * b2.val + 16777216 * b3.val = tasks.val.length
        ∧ AgreeTo tasks.val image.val tasks.val.length ⦄ := by
  have hH : rsk_analyzer.image_v.HEAD.val = 12 := by simp [rsk_analyzer.image_v.HEAD]
  have hT : rsk_analyzer.image_v.TASK.val = 33 := by simp [rsk_analyzer.image_v.TASK]
  unfold rsk_analyzer.image_v.priorities_agree
  by_cases h0 : Slice.len image < rsk_analyzer.image_v.HEAD
  · simp [h0]
  · simp only [h0, ↓reduceIte]
    have h12 : 12 ≤ image.val.length := by scalar_tac
    step as ⟨ i2, hi2 ⟩
    step as ⟨ i3, hi3 ⟩
    by_cases h1 : alloc.vec.Vec.len tasks > i3
    · simp [h1]
    · simp only [h1, ↓reduceIte]
      have hfit : 12 + 33 * tasks.val.length ≤ image.val.length := by
        have a : tasks.val.length ≤ i3.val := by scalar_tac
        have b : i2.val = image.val.length - 12 := by scalar_tac
        rw [hi3, hT, b] at a
        omega
      step as ⟨ b0, hb0 ⟩
      step as ⟨ c0, hc0 ⟩
      step as ⟨ b1, hb1 ⟩
      step as ⟨ c1, hc1 ⟩
      step as ⟨ m1, hm1 ⟩
      step as ⟨ s1, hs1 ⟩
      step as ⟨ b2, hb2 ⟩
      step as ⟨ c2, hc2 ⟩
      step as ⟨ m2, hm2 ⟩
      step as ⟨ s2, hs2 ⟩
      step as ⟨ b3, hb3 ⟩
      step as ⟨ c3, hc3 ⟩
      step as ⟨ m3, hm3 ⟩
      step as ⟨ cnt, hcnt ⟩
      step as ⟨ nn, hnn ⟩
      by_cases h2 : cnt = nn
      · simp only [h2, bne_self_eq_false, Bool.false_eq_true, ↓reduceIte]
        refine WP.spec_mono (agree_loop tasks image _ (by simp) (by simpa using hfit)) ?_
        intro r hr ht
        refine ⟨b0, b1, b2, b3, ?_, ?_, ?_, ?_, ?_, by simpa using hr ht⟩
        · rw [hb0]; exact List.getElem?_eq_getElem (by omega)
        · rw [hb1]; exact List.getElem?_eq_getElem (by omega)
        · rw [hb2]; exact List.getElem?_eq_getElem (by omega)
        · rw [hb3]; exact List.getElem?_eq_getElem (by omega)
        · have hv := congrArg UScalar.val h2
          have e0 : c0.val = b0.val := by rw [hc0]; simp
          have e1 : c1.val = b1.val := by rw [hc1]; simp
          have e2 : c2.val = b2.val := by rw [hc2]; simp
          have e3 : c3.val = b3.val := by rw [hc3]; simp
          have en : nn.val = tasks.val.length := by
            rw [hnn]; simp
          omega
      · simp [h2]

/-- Four bytes of a 32-bit word, least significant first, add up to it. -/
theorem le32_sum (v : BitVec 32) :
    (v.setWidth 8).toNat + 256 * ((v >>> 8).setWidth 8).toNat
      + 65536 * ((v >>> 16).setWidth 8).toNat + 16777216 * ((v >>> 24).setWidth 8).toNat = v.toNat := by
  have := v.isLt
  simp only [BitVec.toNat_setWidth, BitVec.toNat_ushiftRight, Nat.shiftRight_eq_div_pow]
  omega

/-- In a concatenation of entries of 33 bytes, entry `k` starts at `33 k`. -/
theorem flatMap_head {α γ} {f : α → List γ} (hf : ∀ a, (f a).length = 33) :
    ∀ (l : List α) (k : Nat) (a : α) (r : List γ), l[k]? = some a →
      (l.flatMap f ++ r)[33 * k]? = (f a)[0]?
  | [], _, _, _, h => by simp at h
  | x :: l, 0, a, r, h => by
    simp only [List.getElem?_cons_zero, Option.some.injEq] at h
    subst h
    simp only [List.flatMap_cons, List.append_assoc, Nat.mul_zero]
    exact List.getElem?_append_left (by rw [hf]; omega)
  | x :: l, k + 1, a, r, h => by
    simp only [List.getElem?_cons_succ] at h
    simp only [List.flatMap_cons, List.append_assoc]
    rw [List.getElem?_append_right (by rw [hf]; omega), hf,
      show 33 * (k + 1) - 33 = 33 * k by omega]
    exact flatMap_head hf l k a r h

variable {NT NR NP : Usize}

/-- **`hprio` from the Analyzer's comparison**: for an image that begins
with the image the Kernel hashes of its configuration, the function's
`true` gives that the analysis has as many Tasks as the Kernel, and that
every Task's Priority is positive and the Kernel's. -/
theorem hprio_of_agree {cfg : logic.Config NT NR NP} {bytes : Slice U8} (hNT : NT.val ≤ 256)
    (himg : kImage cfg <+: rsk_confcheck.bvs bytes.val) (hl : Nv.LevelsOk cfg)
    (tasks : alloc.vec.Vec TaskIn)
    (hag : rsk_analyzer.image_v.priorities_agree tasks bytes = ok true) :
    tasks.val.length = NT.val ∧
    ∀ k ti, tasks.val[k]? = some ti → 0 < ti.priority.val ∧ prio cfg k = ti.priority.val := by
  have hs := priorities_agree_true tasks bytes
  rw [hag] at hs
  simp only [WP.spec_ok] at hs
  obtain ⟨b0, b1, b2, b3, e0, e1, e2, e3, hsum, hto⟩ := hs trivial
  obtain ⟨tail, ht⟩ := himg
  have hb : ∀ (i : Nat) (b : U8), bytes.val[i]? = some b → (kImage cfg ++ tail)[i]? = some b.bv := by
    intro i b h
    rw [ht]; unfold rsk_confcheck.bvs; rw [List.getElem?_map, h]; rfl
  have k0 := hb 0 b0 e0
  have k1 := hb 1 b1 e1
  have k2 := hb 2 b2 e2
  have k3 := hb 3 b3 e3
  unfold kImage Crc.le32 at k0 k1 k2 k3
  simp at k0 k1 k2 k3
  have hlen : tasks.val.length = NT.val := by
    have := le32_sum (BitVec.ofNat 32 NT.val)
    simp only [BitVec.toNat_setWidth, BitVec.toNat_ushiftRight, BitVec.toNat_ofNat,
      Nat.shiftRight_eq_div_pow] at this
    have a0 := congrArg BitVec.toNat k0
    have a1 := congrArg BitVec.toNat k1
    have a2 := congrArg BitVec.toNat k2
    have a3 := congrArg BitVec.toNat k3
    simp [Nat.shiftRight_eq_div_pow] at a0 a1 a2 a3
    omega
  refine ⟨hlen, ?_⟩
  intro k ti hk
  have hkl : k < tasks.val.length := (List.getElem?_eq_some_iff.mp hk).1
  have hkc : k < cfg.tasks.val.length := by rw [cfg.tasks.property]; omega
  obtain ⟨t, b, h1, h2, h3⟩ := hto k hkl
  rw [hk] at h1
  cases h1
  have hh := hb _ _ h2
  have hi : (kImage cfg ++ tail)[12 + 33 * k]? = some (cfg.tasks.val[k]).priority.bv := by
    unfold kImage
    simp only [List.append_assoc]
    rw [List.getElem?_append_right (by simp [Crc.le32]; omega),
      List.getElem?_append_right (by simp [Crc.le32]; omega),
      List.getElem?_append_right (by simp [Crc.le32]; omega)]
    simp only [Crc.le32, List.length_cons, List.length_nil]
    rw [show 12 + 33 * k - (0 + 1 + 1 + 1 + 1) - (0 + 1 + 1 + 1 + 1) - (0 + 1 + 1 + 1 + 1) = 33 * k by omega,
      flatMap_head kTask_length _ k _ _ (List.getElem?_eq_getElem hkc)]
    rfl
  rw [hi] at hh
  have hp : (cfg.tasks.val[k]).priority.val = ti.priority.val := by
    rw [← h3]; exact congrArg BitVec.toNat (Option.some.inj hh)
  have hpr : prio cfg k = ti.priority.val := by
    unfold prio
    rw [List.getElem?_eq_getElem hkc]
    exact hp
  have := (hl.1 k (by omega)).1
  omega

/-- `himg` from the constant: the Kernel's image is the constant's bytes
(`config_image`) and the symbol's bytes in the binary begin with them. -/
theorem image_of_const {cfg : logic.Config NT NR NP} {bytes : Slice U8} {const : List U8}
    (hc : kImage cfg = const.map (·.bv)) (hb : const <+: bytes.val) :
    kImage cfg <+: rsk_confcheck.bvs bytes.val := by
  obtain ⟨t, ht⟩ := hb
  exact ⟨t.map (·.bv), by rw [hc, ← List.map_append, ht]; rfl⟩

variable {NL NS NE : Usize}
variable {ki : arch.bound.KernelOps (arch.bound.Bound NT NR NP NL NS NE)}
variable {A T : Type} {ai : arch.cm4.entry.KernelArch A} {ti : arch.cm4.entry.Tables T}
variable {tables : T} {hv : A → HV} {pv : A → PV} {h2 : A → HV2} {vector : Nat → Nat}

open rsk_analyzer (candidateOf) in
open rsk_analyzer.terms (TaskIn Site Window Verdict) in
/-- **Property 18 from a boot that passed its checks, with the Priorities
from the Analyzer's own comparison with the binary.**
`property18_analyzed_from_reset` without the Config_Checker's tables and
without `hm`: `bytes` is the configuration image the Analyzer read from the
binary, its comparison answered `true`, and (`himg`) those bytes begin with
the image of the configuration the boot is called with. That there are as
many Tasks as the Kernel has is derived. -/
theorem property18_analyzed_from_reset [HSpec ai hv] [PSpec ai pv] [HSpec2 ai h2] {I : KSt NT NR NP NL NS NE → Prop}
    (hb : IsBoundT ki) {b0 b1 : arch.bound.Bound NT NR NP NL NS NE} {hw0 hw1 : A}
    {s0 s1 : arch.cm4.plan.ArchState} {τ : MSL NT NR NP NL NS NE A}
    (tasks : alloc.vec.Vec TaskIn) (sites : alloc.vec.Vec Site) (p : rsk_analyzer.terms.Params)
    (any_fpu : Bool) (windows : alloc.vec.Vec Window)
    (ds : alloc.vec.Vec rsk_analyzer.terms.Derived) (vs : alloc.vec.Vec Verdict)
    (tss : alloc.vec.Vec (alloc.vec.Vec rsk_analyzer.terms.TermOf)) (quiet : alloc.vec.Vec Bool)
    (L : Nat → Nat → Nat)
    (hall : rsk_analyzer.terms.analyse_all tasks sites p any_fpu windows
      = ok (some (ds, vs, tss, quiet)))
    (hNT : NT.val ≤ 256)
    (hsok : ∀ s ∈ sites.val, s.task.val < tasks.val.length)
    (hwl : windows.val.length = tasks.val.length)
    {bytes : Slice U8}
    (hag : rsk_analyzer.image_v.priorities_agree tasks bytes = ok true)
    (hbud : ∀ t ∈ tasks.val, 0 < t.budget.val)
    (hDT : ∀ w ∈ windows.val, w.deadline.val ≤ w.period.val)
    (hKd : p.dispatch.val ≤ p.l_kernel.val)
    (hL : ∀ i ti k r, tasks.val[i]? = some ti → k < NT.val → prio b1.cfg k < prio b1.cfg i →
      prio b1.cfg i ≤ ceil b1.cfg r →
      L k r = 0 ∨
      ∃ (j : Nat) (s : Site) (l : TaskIn), sites.val[j]? = some s
        ∧ tasks.val[s.task.val]? = some l
        ∧ l.priority.val < ti.priority.val ∧ ti.priority.val ≤ s.ceiling.val
        ∧ L k r ≤ candidateOf ti l s p)
    (i : Nat) (v : Verdict) (hvd : vs.val[i]? = some v) (hsched : v.schedulable = true)
    {irqs : U16} (hT : TablesFacts ti tables vector NT.val irqs)
    (hbi : IsBound ki) (hbb : IsBoundBoot ki)
    {kr : arch.bound.Bound NT NR NP NL NS NE} {hwr : A} {sr : arch.cm4.plan.ArchState}
    (himg : kImage kr.cfg <+: rsk_confcheck.bvs bytes.val)
    (hboot : arch.cm4.entry.boot_core ki ai ti kr hwr tables sr = ok (true, b0, hw0, s0))
    (hstart : arch.cm4.entry.start_core ki ai ti b0 hw0 tables s0 = ok (false, b1, hw1, s1))
    (F : FollowsHw I (fun _ _ => True) b1.cfg (runParams NT.val tasks.val sites.val p windows.val L))
    (FD : FollowsDefer I (fun _ _ => True) b1.cfg (runParams NT.val tasks.val sites.val p windows.val L)
      (hkSrc NT.val))
    (hI : I (KSt.boot b1.kernel))
    (h : ExecC ki ai ti tables hv pv (groupOf h2 hw0) ⟨b1, hw1, false⟩ τ) :
    ∃ x : KSt NT NR NP NL NS NE, x.k = τ.σ.b.kernel ∧ I x ∧
      (0 < x.pend i + x.run i → ∃ a, x.jl i = some a ∧ x.now < a + v.r.val) := by
  have hc := (start_first hb (boot_core_sched_new hbi hbb hboot) hstart).1
  have hl : Nv.LevelsOk b1.cfg := hc ▸ boot_core_levels hbi hbb hboot
  have hcfg : b1.cfg = kr.cfg := hc.trans (boot_core_cfg hbi hbb hboot)
  obtain ⟨hlen, hprio⟩ := hprio_of_agree hNT (by rw [hcfg]; exact himg) hl tasks hag
  exact property18_of_tables (h2 := h2) hb tasks sites p any_fpu windows ds vs tss quiet L hall
    hlen hNT hsok hwl hprio hbud hDT hKd hL i v
    hvd hsched hT hbi hbb hboot hstart F FD hI (execc_execs h)

end P18
