import Sched.ArchInv
import Sched.CrcJoin
import Sched.ResetAll
open Aeneas Aeneas.Std Result

/-!
# Three more witnesses, and the tables' vectors for every configuration (2026-12-11)

- `witness_Popped`: **`Arch.Popped` of a concrete unwind**: no Job on the
  Kernel's stack, one record active at level 3 (a Job the Kernel has ended
  and Kernel_Arch has not yet unwound), and the records after its unwind.
- `tables_same_ex`, `layout_same_ex`: **for every configuration and every
  layout of the Kernel's types there are tables and a layout image of the
  Config_Checker's types with the same values** (`TablesSame`,
  `LayoutSame`): each field copied, the three Kernel intervals with the
  subregion byte 0, a window with its read-only flag beside it. The closed
  instances on the QEMU demo's `CONFIG` and `LAYOUT` are in
  `Tab/Qemu/WitnessSame.lean`.
- `dvt_of_facts`: **the tables bind a dispatch vector to every Task**
  (`hdvt` of `jr_sim`), from the facts every configuration's `Join.lean`
  proves of its generated tables (`TablesFacts`). Until this file it was
  proven of the QEMU configuration alone (`witness_hdvt`).

Handwritten; no `sorry`.
-/

namespace Arch

def popV : KV := ⟨0, fun _ => 0, fun _ => 3, fun _ => 1⟩

def popL : LV := ⟨fun l => decide (l = 3), fun _ => 0, fun _ => 255, fun _ => 1, fun _ => 255,
  fun _ => 36⟩

def popL' : LV := ⟨fun _ => false, fun _ => 0, fun _ => 255, fun _ => 1, fun _ => 255,
  fun _ => 36⟩

theorem popL_act {l : Nat} (h : popL.act l = true) : l = 3 := by
  simpa [popL] using h

/-- **`Popped` has an instance.** -/
theorem witness_Popped : Popped popV popL popL' 1 3 := by
  refine ⟨⟨fun i j _ hj => ?_, fun i hi => ?_⟩, ⟨fun l hl => ?_, fun i hi => ?_, fun l hl hle => ?_,
    fun h => ?_, fun l hl => ?_⟩, ⟨3, by simp [popL], by simp [topLevel, popV]⟩,
    ⟨by simp [popL], fun j hj => ?_⟩, fun l hl => ?_, rfl⟩
  · exact absurd hj (by simp [popV])
  · exact absurd hi (by simp [popV])
  · have e := popL_act hl
    subst e
    refine ⟨by omega, by omega, by simp [popL], rfl, by simp [popL], by simp [popL], rfl,
      by simp [popL], fun _ => ⟨rfl, rfl⟩, fun j hj ha => ?_⟩
    have := popL_act ha
    omega
  · exact absurd hi (by simp [popV])
  · have e := popL_act hl
    subst e
    simp [topLevel, popV] at hle
  · have := h 3
    simp [popL] at this
  · have e := popL_act hl.1
    subst e
    rfl
  · simp [popL]
    omega
  · refine ⟨?_, rfl, rfl, rfl, rfl, rfl⟩
    simp [popL', popL, hl]

end Arch

namespace P18
open rsk_kernel rsk_kernel.rsk_logic

variable {NT NR NP : Usize}

theorem forall2_map_right {α β : Type} {R : α → β → Prop} (f : α → β) (h : ∀ a, R a (f a)) :
    ∀ l : List α, List.Forall₂ R l (l.map f)
  | [] => .nil
  | a :: l => .cons (h a) (forall2_map_right f h l)

theorem arr_len_le {α : Type} {n : Usize} (a : Array α n) : a.val.length ≤ Usize.max := by
  have := a.property
  scalar_tac

/-- **`TablesSame` has an instance for every configuration of the
Kernel's.** -/
theorem tables_same_ex (cfg : logic.Config NT NR NP) :
    ∃ t : rsk_confcheck.image_v.Tables, TablesSame cfg t :=
  ⟨{ tasks := alloc.vec.Vec.from (cfg.tasks.val.map (fun k => ⟨k.priority, k.partition, k.kind,
        k.offset, k.period, k.deadline, k.budget, k.mit_policy, k.fpu⟩))
        (by rw [List.length_map]; exact arr_len_le _),
     resources := alloc.vec.Vec.from (cfg.resources.val.map (fun k => ⟨k.ceiling, k.partition⟩))
        (by rw [List.length_map]; exact arr_len_le _),
     access := alloc.vec.Vec.from
        (cfg.access.val.map (fun r => alloc.vec.Vec.from r.val (arr_len_le r)))
        (by rw [List.length_map]; exact arr_len_le _),
     partitions := alloc.vec.Vec.from (cfg.partitions.val.map (fun k => ⟨k.level,
        k.fault_response, k.overrun_response, k.deadline_response, k.mit_threshold⟩))
        (by rw [List.length_map]; exact arr_len_le _),
     operating_duration := cfg.operating_duration,
     slot_release := alloc.vec.Vec.from cfg.slot_release.val (arr_len_le _),
     slot_deadline := alloc.vec.Vec.from cfg.slot_deadline.val (arr_len_le _),
     slot_budget := alloc.vec.Vec.from cfg.slot_budget.val (arr_len_le _),
     slot_count := cfg.slot_count },
   { tasks := by
       rw [alloc.vec.Vec.from_val]
       exact forall2_map_right _ (fun _ => ⟨rfl, rfl, rfl, rfl, rfl, rfl, rfl, rfl, rfl⟩) _
     resources := by
       rw [alloc.vec.Vec.from_val]
       exact forall2_map_right _ (fun _ => ⟨rfl, rfl⟩) _
     access := by
       rw [alloc.vec.Vec.from_val]
       refine forall2_map_right _ (fun r => ?_) _
       show r.val = (alloc.vec.Vec.from r.val _).val
       rw [alloc.vec.Vec.from_val]
     partitions := by
       rw [alloc.vec.Vec.from_val]
       exact forall2_map_right _ (fun _ => ⟨rfl, rfl, rfl, rfl, rfl⟩) _
     operating_duration := rfl
     slot_release := (alloc.vec.Vec.from_val _ _).symm
     slot_deadline := (alloc.vec.Vec.from_val _ _).symm
     slot_budget := (alloc.vec.Vec.from_val _ _).symm
     slot_count := rfl }⟩

/-- **`LayoutSame` has an instance for every layout of the Kernel's.** -/
theorem layout_same_ex (l : logic.mpu.Layout NP) :
    ∃ g : rsk_confcheck.image_v.LayoutImg, LayoutSame l g :=
  ⟨{ kernel_flash := ⟨l.kernel_flash.base, l.kernel_flash.size_log2, 0#u8⟩,
     shared_code := ⟨l.shared_code.base, l.shared_code.size_log2, 0#u8⟩,
     kernel_ram := ⟨l.kernel_ram.base, l.kernel_ram.size_log2, 0#u8⟩,
     kernel_window_count := l.kernel_window_count,
     kernel_windows := alloc.vec.Vec.from
        (l.kernel_windows.val.map (fun k => (k.base, k.size_log2)))
        (by rw [List.length_map]; exact arr_len_le _),
     partitions := alloc.vec.Vec.from (l.partitions.val.map (fun k =>
        ⟨⟨k.code.base, k.code.size_log2, k.code_srd⟩, ⟨k.ram.base, k.ram.size_log2, k.ram_srd⟩,
          k.stack_size, k.window_count,
          alloc.vec.Vec.from
            ((k.windows.val.zip k.windows_ro.val).map (fun p => (p.1.base, p.1.size_log2, p.2)))
            (by rw [List.length_map, List.length_zip]
                exact Nat.le_trans (Nat.min_le_left _ _) (arr_len_le _))⟩))
        (by rw [List.length_map]; exact arr_len_le _) },
   { kernel_flash := ⟨rfl, rfl, rfl⟩, shared_code := ⟨rfl, rfl, rfl⟩, kernel_ram := ⟨rfl, rfl, rfl⟩,
     kernel_window_count := rfl,
     kernel_windows := by
       rw [alloc.vec.Vec.from_val]
       exact forall2_map_right _ (fun _ => ⟨rfl, rfl⟩) _
     partitions := by
       rw [alloc.vec.Vec.from_val]
       refine forall2_map_right _ (fun k => ⟨rfl, rfl, rfl, rfl, rfl, rfl, rfl, rfl, ?_⟩) _
       show List.Forall₂ WindowSame (k.windows.val.zip k.windows_ro.val)
         (alloc.vec.Vec.from _ _).val
       rw [alloc.vec.Vec.from_val]
       exact forall2_map_right _ (fun _ => ⟨rfl, rfl, rfl⟩) _ }⟩

variable {T : Type} {ti : arch.cm4.entry.Tables T}

/-- **The tables bind a dispatch vector to every Task**, for every
configuration whose tables have the facts of `TablesFacts`. -/
theorem dvt_of_facts {tables : T} {vector : Nat → Nat} {nt : Nat} {irqs : U16}
    (hf : TablesFacts ti tables vector nt irqs) (hnt : nt ≤ 256) :
    ∀ u, u < nt → DV ti tables (vector u) := by
  intro u hu
  have hlt : u < 2 ^ UScalarTy.U8.numBits := by
    have e : (2 : Nat) ^ UScalarTy.U8.numBits = 256 := by decide
    omega
  have ht : (U8.ofNatCore u hlt).val = u := U8.ofNatCore_val_eq hlt
  obtain ⟨v, hv⟩ := hf.dvt (U8.ofNatCore u hlt) (by rw [ht]; exact hu)
  have hb := hf.tab.vec_bind (U8.ofNatCore u hlt) v (by rw [ht]; exact hu) hv
  have hvv := hf.tab.bind_vec v _ hb
  exact ⟨v, _, by rw [← hvv, ht], hb⟩

end P18
