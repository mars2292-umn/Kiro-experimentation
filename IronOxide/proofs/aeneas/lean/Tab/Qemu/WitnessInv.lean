import Tab.Qemu.WitnessBound
import Tab.Qemu.Witness
import Sched.NvicLate
import Sched.StartSafe
open Aeneas Aeneas.Std Result ControlFlow

/-! # `Inv`, `InvW`, `VectorsOk`, `KP` and `Tr` on this configuration (2026-12-10)

The invariant of the pending-bit machine (`Inv`, `Sched/NvicPending.lean`),
its form inside a stub's entry window (`InvW`, `Sched/NvicLate.lean`) and
the vectors' premise (`Nv.VectorsOk`) had no witness: the register asked
for a boot run on the register model.

`Inv` and `InvW` are stated for any reading of the hardware (`hv`, `pv`).
Here they are proven of a state whose Kernel part is real and whose
hardware part is chosen:

- the Kernel state is the one `Bound::start` returns from this
  configuration's boot state (`boundW`, `Tab/Qemu/WitnessBound.lean`; the
  method returns by `bstart_total`): it is started, and not in the safe
  state (`start_safe`, proven here: `Kernel::start` leaves that flag);
- the hardware is a pair of the two models' states with BASEPRI the value
  that Kernel state calls for, every enable bit and every pending bit set.
  So this is a witness that the invariant has an instance on a generated
  configuration with its generated tables, not that the boot's writes
  produce it (that is `start_inv`, from `start_core`'s return).

`Nv.VectorsOk`: the vectors are the generated table's (`vectorOf`), in
ascending Task order (`TablesFacts.asc`), and the group priorities are the
encodings of the configuration's Priorities, which is what the boot writes
(`vectors_ok_of_boot` derives the premise from that write; here the group
function is defined so). Handwritten; no `sorry`. -/

namespace rsk_system
open P18

/-- A reading of the hardware: the two models' states themselves. -/
abbrev AW := P18.HV × P18.PV

/-- BASEPRI `bp`, every enable bit and every pending bit set. -/
def hwW (bp : Nat) : AW := (⟨bp, false, false, false⟩, ⟨fun _ => true, fun _ => true⟩)

abbrev BW := _root_.rsk_kernel.arch.bound.Bound 7#usize 3#usize 3#usize 6#usize 23#usize 32#usize

/-- The Kernel state `Bound::start` returns from this configuration's boot
state: started, not in the safe state. -/
theorem started_config : ∃ b' : BW, b'.kernel.started = true ∧ b'.kernel.safe_state = false := by
  obtain ⟨g, k, _, hbx, hsafe⟩ := bound_config
  obtain ⟨b', hst, _⟩ := spec_returns (P18.bstart_total (boundW g k) hbx.bt)
  refine ⟨b', ?_, ?_⟩
  all_goals
    unfold _root_.rsk_kernel.arch.bound.Bound.Insts.Rsk_kernelArchBoundKernelOps.start at hst
    split at hst
    · have e := ok_inj hst
      subst e
      first | assumption | exact hsafe
    · simp only [bind_eq_ok] at hst
      obtain ⟨k1, hk1, hst⟩ := hst
      have e := ok_inj hst
      subst e
      first
        | exact P18.start_started hk1
        | exact (P18.start_safe hk1).trans hsafe

/-- **`Inv` of that Kernel state with a hardware state that has BASEPRI as
it calls for and every dispatch vector enabled and pending.** -/
theorem witness_Inv (tables : _root_.rsk_kernel.arch.cm4.SysTables Unit) :
    ∃ b' : BW, P18.Inv tiW tables Prod.fst Prod.snd vectorOf ⟨b', hwW (P18.bpB b'), false⟩ := by
  obtain ⟨b', hs, hn⟩ := started_config
  have hf := witness_TablesFacts tables
  refine ⟨b', rfl, fun _ _ => rfl, hn, hs, fun t ht => ?_⟩
  have hlt : t.val < NT.val := by
    have := (P18.select_some (by decide) ht).1.1
    simpa [NT] using this
  obtain ⟨v, hv⟩ := hf.dvt t hlt
  have hb := hf.tab.vec_bind t v hlt hv
  exact ⟨v, (hf.tab.bind_vec v t hb).symm, hb, rfl⟩

/-- **`InvW` of the same state, for any exception number but 0**: the
invariant inside a stub's entry window, when the exception's entry
changed nothing of the hardware models' bits. -/
theorem witness_InvW (tables : _root_.rsk_kernel.arch.cm4.SysTables Unit)
    (a : _root_.rsk_kernel.arch.cm4.plan.ArchState) :
    ∃ b' : BW, P18.InvW tiW tables Prod.fst Prod.snd vectorOf ⟨b', hwW (P18.bpB b'), false⟩ a 16 := by
  obtain ⟨b', hi⟩ := witness_Inv tables
  exact ⟨b', P18.invw_take (hw1 := hwW (P18.bpB b')) hi
    ⟨rfl, fun _ _ => ⟨fun _ h => h, fun h => h⟩⟩ (by decide)⟩

/-- **`KP` and `Tr` of this configuration's boot state and the state
`Bound::start` returns from it**: the two relations the linked Kernel's
methods keep between the state they are called on and the one they return
(the layout, the configuration and the System_Ceiling's bound; a run of
the Kernel's functions from the one to the other). An instance with a
method evaluated, not reflexivity. -/
theorem start_relations : ∃ b b' : BW,
    _root_.rsk_kernel.arch.bound.Bound.Insts.Rsk_kernelArchBoundKernelOps.start b = ok b' ∧
    P18.KP b b' ∧ P18.Tr b b' := by
  obtain ⟨g, k, _, hbx, _⟩ := bound_config
  obtain ⟨b', hst, _⟩ := spec_returns (P18.bstart_total (boundW g k) hbx.bt)
  exact ⟨boundW g k, b', hst, P18.bstart_kp hbx.rc hst, P18.bstart_tr hst⟩

theorem witness_KP : ∃ b b' : BW, P18.KP b b' := by
  obtain ⟨b, b', _, h, _⟩ := start_relations
  exact ⟨b, b', h⟩

theorem witness_Tr : ∃ b b' : BW, P18.Tr b b' := by
  obtain ⟨b, b', _, _, h⟩ := start_relations
  exact ⟨b, b', h⟩

/-- The vector of Task `t` of this configuration is exception 36 + `t`. -/
theorem vec_eq (t : Nat) (ht : t < 7) : vectorOf t = 36 + t := by
  obtain rfl | rfl | rfl | rfl | rfl | rfl | rfl :
      t = 0 ∨ t = 1 ∨ t = 2 ∨ t = 3 ∨ t = 4 ∨ t = 5 ∨ t = 6 := by omega
  all_goals simp [vectorOf, DISPATCH_IRQ, Array.make]

/-- **The tables bind a dispatch vector to every Task of this
configuration** (`hdvt` of `P18.jr_sim`, 2026-12-11). -/
theorem witness_hdvt (tables : _root_.rsk_kernel.arch.cm4.SysTables Unit) :
    ∀ u, u < NT.val → P18.DV tiW tables (vectorOf u) := by
  intro u hu
  have hf := witness_TablesFacts tables
  have hu7 : u < 7 := by simpa [NT] using hu
  obtain ⟨t, ht⟩ : ∃ t : U8, t.val = u := by
    obtain rfl | rfl | rfl | rfl | rfl | rfl | rfl :
        u = 0 ∨ u = 1 ∨ u = 2 ∨ u = 3 ∨ u = 4 ∨ u = 5 ∨ u = 6 := by omega
    · exact ⟨0#u8, rfl⟩
    · exact ⟨1#u8, rfl⟩
    · exact ⟨2#u8, rfl⟩
    · exact ⟨3#u8, rfl⟩
    · exact ⟨4#u8, rfl⟩
    · exact ⟨5#u8, rfl⟩
    · exact ⟨6#u8, rfl⟩
  have htl : t.val < NT.val := by rw [ht]; exact hu
  obtain ⟨v, hv⟩ := hf.dvt t htl
  have hb := hf.tab.vec_bind t v htl hv
  have hvv := hf.tab.bind_vec v t hb
  exact ⟨v, t, by rw [← hvv, ht], hb⟩

/-- The group priority of exception `n` after this configuration's boot:
the encoding of the Priority of the Task whose dispatch vector it is. -/
def groupW (g : rsk_logic.logic.Config 7#usize 3#usize 3#usize) (n : Nat) : Nat :=
  Nv.encodeLevel (P18.prio (toK g) (n - 36))

/-- **`Nv.VectorsOk` of this configuration's vectors**, with the group
priorities that encode its Tasks' Priorities. -/
theorem witness_VectorsOk : ∃ g, CONFIG = ok g ∧ Nv.VectorsOk (toK g) vectorOf (groupW g) := by
  obtain ⟨g, hg, _⟩ := witness_CfgW
  refine ⟨g, hg, fun t u htu hu => ?_, fun t ht => ?_⟩
  · have hu7 : u < 7 := by simpa using hu
    rw [vec_eq t (by omega), vec_eq u hu7]
    omega
  · have ht7 : t < 7 := by simpa using ht
    rw [vec_eq t ht7]
    show Nv.encodeLevel (P18.prio (toK g) (36 + t - 36)) = _
    rw [show 36 + t - 36 = t by omega]

end rsk_system
