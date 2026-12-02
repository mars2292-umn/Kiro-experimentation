import Sched.Crc
import Sched.LayoutTotal
open Aeneas Aeneas.Std Result

/-! # The bytes the Kernel's two checksums hash (2026-12-02)

`config_crc` and `layout_crc` (`crates/rsk-kernel/src/arch/bound.rs`) are
what the boot compares with the checksums the Generator recorded (R12.3).
`Sched/Crc.lean` proves that `Crc32` computes CRC-32 one byte and one word
at a time; `Sched/CrcTotal.lean` that the two functions return. Until this
date nothing stated which bytes the two functions feed, and in what order:
that was by reading the loops against the Generator's `tables_bytes` and
`layout_bytes`.

- `kImage`, `kLayoutImage`: the images, as lists of bytes written from the
  tables in memory.
- `config_crc_image`, `layout_crc_image`: **each function returns the
  CRC-32 (the one definition of `Tools/CrcSpec.lean`) of its image**, for
  every configuration and layout: every field is fed, once, in that
  order, and nothing else is.

`Sched/CrcJoin.lean` proves that these images are the Config_Checker's
(`Tools/CcImageProofs.lean`: `specImage`, `specLayoutImage`), field for
field.

Not here: the Generator's own encoders (`rsk_gen::derive::tables_bytes`,
`layout_bytes`: ordinary Rust over vectors, in no translation; the
Config_Checker compares what they wrote byte for byte with its own image
of the Task_Model, R26.4); the continuation of the checksum over the PPI
channel table (`arch::cm4::ppi::ppi_checksum`, tested); that two tables
with one checksum are one table (a CRC is no injection). Handwritten; the
loop proofs were first produced by a script that is not kept. -/

set_option linter.unusedSimpArgs false
set_option linter.unusedTactic false
set_option linter.unreachableTactic false
set_option linter.unnecessarySeqFocus false

namespace P18
open rsk_kernel rsk_kernel.rsk_logic

variable {NT NR NP : Usize}

/-- A flag is one byte, 1 or 0. -/
def kFlag (b : Bool) : List (BitVec 8) := [if b then 1#8 else 0#8]

theorem take_flatMap_succ {α β} (l : List α) (f : α → List β) (t : Nat) (h : t < l.length) :
    (l.take (t + 1)).flatMap f = (l.take t).flatMap f ++ f l[t] := by
  rw [List.take_succ_eq_append_getElem h, List.flatMap_append]
  simp

theorem run_nil (c : BitVec 32) : Crc.run c [] = c := rfl

theorem run_cons (c : BitVec 32) (b : BitVec 8) (bs : List (BitVec 8)) :
    Crc.run c (b :: bs) = Crc.run (Crc.byte c b) bs := rfl

/-- The loop rule for a table: when one turn feeds the bytes `f` of entry
`t` and the loop ends at the table's length with the state it has, the
loop from the first entry feeds every entry in order. -/
theorem crc_table_loop {α β : Type} (l : List α) (f : α → List (BitVec 8))
    (proj : β → arch.bound.Crc32) (P : β → Prop)
    (body : arch.bound.Crc32 × Usize → Result (ControlFlow (arch.bound.Crc32 × Usize) β))
    (hbody : ∀ (c : arch.bound.Crc32) (t : Usize), t.val ≤ l.length → body (c, t) ⦃ r =>
      match r with
      | .done y => ¬ t.val < l.length ∧ proj y = c ∧ P y
      | .cont x => ∃ h : t.val < l.length, x.2.val = t.val + 1 ∧
          x.1.bv = Crc.run c.bv (f (l[t.val]'h)) ⦄)
    (c0 : arch.bound.Crc32) :
    loop body (c0, 0#usize) ⦃ r => (proj r).bv = Crc.run c0.bv (l.flatMap f) ∧ P r ⦄ := by
  apply loop.spec_decr_nat (fun (x : arch.bound.Crc32 × Usize) => l.length - x.2.val)
    (fun x => x.2.val ≤ l.length ∧ x.1.bv = Crc.run c0.bv ((l.take x.2.val).flatMap f))
  · rintro ⟨c, t⟩ ⟨hle, hinv⟩
    dsimp only at hle hinv ⊢
    refine WP.spec_mono (hbody c t hle) ?_
    intro r hr
    cases r with
    | done y =>
      dsimp only at hr ⊢
      obtain ⟨hn, hp, hP⟩ := hr
      have e : t.val = l.length := by omega
      rw [hp, hinv, e, List.take_length]
      exact ⟨rfl, hP⟩
    | cont x =>
      obtain ⟨c1, t1⟩ := x
      dsimp only at hr ⊢
      obtain ⟨hlt, ht1, hc1⟩ := hr
      refine ⟨⟨by omega, ?_⟩, by omega⟩
      rw [hc1, hinv, ht1, take_flatMap_succ l f t.val hlt, Crc.run_append]
  · exact ⟨Nat.zero_le _, rfl⟩

/-- One Task entry, in the order `config_crc` feeds it. -/
def kTask (t : logic.TaskCfg) : List (BitVec 8) :=
  [t.priority.bv, t.partition.bv, t.kind.bv] ++ Crc.le64 t.offset.bv ++ Crc.le64 t.period.bv ++
    Crc.le64 t.deadline.bv ++ Crc.le32 t.budget.bv ++ [t.mit_policy.bv] ++ kFlag t.fpu

/-- One Resource entry. -/
def kRes (r : logic.ResourceCfg) : List (BitVec 8) := [r.ceiling.bv, r.partition.bv]

/-- One row of the access matrix: a flag per Resource. -/
def kRow (row : Array Bool NR) : List (BitVec 8) := row.val.flatMap kFlag

/-- One Partition entry. -/
def kPart (p : logic.PartitionCfg) : List (BitVec 8) :=
  [p.level.bv, p.fault_response.bv, p.overrun_response.bv, p.deadline_response.bv] ++
    Crc.le32 p.mit_threshold.bv

def kByte (b : U8) : List (BitVec 8) := [b.bv]

/-- **The image `config_crc` hashes**: the three counts, the Tasks, the
Resources, the access matrix row by row, the Partitions, the operating
duration, the three slot tables and the slot count. -/
def kImage (cfg : logic.Config NT NR NP) : List (BitVec 8) :=
  Crc.le32 (BitVec.ofNat 32 NT.val) ++ Crc.le32 (BitVec.ofNat 32 NR.val) ++
    Crc.le32 (BitVec.ofNat 32 NP.val) ++ cfg.tasks.val.flatMap kTask ++
    cfg.resources.val.flatMap kRes ++ cfg.access.val.flatMap kRow ++
    cfg.partitions.val.flatMap kPart ++ Crc.le64 cfg.operating_duration.bv ++
    cfg.slot_release.val.flatMap kByte ++ cfg.slot_deadline.val.flatMap kByte ++
    cfg.slot_budget.val.flatMap kByte ++ [cfg.slot_count.bv]

/-- A Kernel interval of the layout: base, size, and a zero byte where the
image has the subregion mask. -/
def kInterval0 (i : logic.mpu.Interval) : List (BitVec 8) :=
  Crc.le32 i.base.bv ++ [i.size_log2.bv, 0#8]

/-- A Kernel peripheral slot. -/
def kKWindow (i : logic.mpu.Interval) : List (BitVec 8) := Crc.le32 i.base.bv ++ [i.size_log2.bv]

/-- A window slot with its read-only flag. -/
def kWindow (w : logic.mpu.Interval × Bool) : List (BitVec 8) :=
  Crc.le32 w.1.base.bv ++ [w.1.size_log2.bv] ++ kFlag w.2

/-- One Partition's layout. -/
def kPartLayout (pl : logic.mpu.PartitionLayout) : List (BitVec 8) :=
  Crc.le32 pl.code.base.bv ++ [pl.code.size_log2.bv, pl.code_srd.bv] ++ Crc.le32 pl.ram.base.bv ++
    [pl.ram.size_log2.bv, pl.ram_srd.bv] ++ Crc.le32 pl.stack_size.bv ++ [pl.window_count.bv] ++
    (pl.windows.val.zip pl.windows_ro.val).flatMap kWindow

/-- **The image `layout_crc` hashes.** -/
def kLayoutImage (l : logic.mpu.Layout NP) : List (BitVec 8) :=
  kInterval0 l.kernel_flash ++ kInterval0 l.shared_code ++ kInterval0 l.kernel_ram ++
    [l.kernel_window_count.bv] ++ l.kernel_windows.val.flatMap kKWindow ++
    Crc.le32 (BitVec.ofNat 32 NP.val) ++ l.partitions.val.flatMap kPartLayout

theorem config_crc_loop0_img (cfg : logic.Config NT NR NP) (c : arch.bound.Crc32) :
    arch.bound.config_crc_loop0 cfg c 0#usize
      ⦃ r => r.2.bv = Crc.run c.bv (cfg.tasks.val.flatMap kTask) ∧ r.1 = cfg ⦄ := by
  unfold arch.bound.config_crc_loop0
  refine crc_table_loop (cfg.tasks.val) kTask Prod.snd (fun r => r.1 = cfg) _ ?_ c
  intro c t hle
  dsimp only
  unfold arch.bound.config_crc_loop0.body
  try simp only [max_windows, max_kwindows]
  have hlen : (cfg.tasks.val).length = NT.val := by exact cfg.tasks.property
  split
  · rename_i hlt
    have hlt' : t.val < (cfg.tasks.val).length := by scalar_tac
    step as ⟨ x, hx ⟩
    step with crc_byte_spec as ⟨ c1, hc1 ⟩
    step with crc_byte_spec as ⟨ c2, hc2 ⟩
    step with crc_byte_spec as ⟨ c3, hc3 ⟩
    step with crc_u64_spec as ⟨ c4, hc4 ⟩
    step with crc_u64_spec as ⟨ c5, hc5 ⟩
    step with crc_u64_spec as ⟨ c6, hc6 ⟩
    step with crc_u32_spec as ⟨ c7, hc7 ⟩
    step with crc_byte_spec as ⟨ c8, hc8 ⟩
    split
    · step with crc_byte_spec as ⟨ c9, hc9 ⟩
      step as ⟨ t1, ht1 ⟩
      refine ⟨hlt', ht1, ?_⟩
      subst hx
      simp only [*, kTask, Crc.run_append, run_cons, run_nil, List.append_assoc, List.cons_append,
        List.nil_append, kFlag, List.getElem_zip, ite_true, ite_false, Bool.false_eq_true] <;> rfl
    · step with crc_byte_spec as ⟨ c9, hc9 ⟩
      step as ⟨ t1, ht1 ⟩
      refine ⟨hlt', ht1, ?_⟩
      subst hx
      simp only [*, kTask, Crc.run_append, run_cons, run_nil, List.append_assoc, List.cons_append,
        List.nil_append, kFlag, List.getElem_zip, ite_true, ite_false, Bool.false_eq_true] <;> rfl
  · simp only [WP.spec_ok]
    first | exact ⟨by scalar_tac, rfl, rfl⟩ | exact ⟨by scalar_tac, rfl, trivial⟩ | exact ⟨by scalar_tac, trivial, trivial⟩ | exact ⟨by scalar_tac, trivial⟩

theorem config_crc_loop1_img (cfg : logic.Config NT NR NP) (c : arch.bound.Crc32) :
    arch.bound.config_crc_loop1 cfg c 0#usize
      ⦃ r => r.2.bv = Crc.run c.bv (cfg.resources.val.flatMap kRes) ∧ r.1 = cfg ⦄ := by
  unfold arch.bound.config_crc_loop1
  refine crc_table_loop (cfg.resources.val) kRes Prod.snd (fun r => r.1 = cfg) _ ?_ c
  intro c t hle
  dsimp only
  unfold arch.bound.config_crc_loop1.body
  try simp only [max_windows, max_kwindows]
  have hlen : (cfg.resources.val).length = NR.val := by exact cfg.resources.property
  split
  · rename_i hlt
    have hlt' : t.val < (cfg.resources.val).length := by scalar_tac
    step as ⟨ x, hx ⟩
    step with crc_byte_spec as ⟨ c1, hc1 ⟩
    step with crc_byte_spec as ⟨ c2, hc2 ⟩
    step as ⟨ t1, ht1 ⟩
    refine ⟨hlt', ht1, ?_⟩
    subst hx
    simp only [*, kRes, Crc.run_append, run_cons, run_nil, List.append_assoc, List.cons_append,
      List.nil_append, kFlag, List.getElem_zip, ite_true, ite_false, Bool.false_eq_true] <;> rfl
  · simp only [WP.spec_ok]
    first | exact ⟨by scalar_tac, rfl, rfl⟩ | exact ⟨by scalar_tac, rfl, trivial⟩ | exact ⟨by scalar_tac, trivial, trivial⟩ | exact ⟨by scalar_tac, trivial⟩

theorem config_crc_loop3_img (cfg : logic.Config NT NR NP) (c : arch.bound.Crc32) :
    arch.bound.config_crc_loop3 cfg c 0#usize
      ⦃ r => r.2.bv = Crc.run c.bv (cfg.partitions.val.flatMap kPart) ∧ r.1 = cfg ⦄ := by
  unfold arch.bound.config_crc_loop3
  refine crc_table_loop (cfg.partitions.val) kPart Prod.snd (fun r => r.1 = cfg) _ ?_ c
  intro c t hle
  dsimp only
  unfold arch.bound.config_crc_loop3.body
  try simp only [max_windows, max_kwindows]
  have hlen : (cfg.partitions.val).length = NP.val := by exact cfg.partitions.property
  split
  · rename_i hlt
    have hlt' : t.val < (cfg.partitions.val).length := by scalar_tac
    step as ⟨ x, hx ⟩
    step with crc_byte_spec as ⟨ c1, hc1 ⟩
    step with crc_byte_spec as ⟨ c2, hc2 ⟩
    step with crc_byte_spec as ⟨ c3, hc3 ⟩
    step with crc_byte_spec as ⟨ c4, hc4 ⟩
    step with crc_u32_spec as ⟨ c5, hc5 ⟩
    step as ⟨ t1, ht1 ⟩
    refine ⟨hlt', ht1, ?_⟩
    subst hx
    simp only [*, kPart, Crc.run_append, run_cons, run_nil, List.append_assoc, List.cons_append,
      List.nil_append, kFlag, List.getElem_zip, ite_true, ite_false, Bool.false_eq_true] <;> rfl
  · simp only [WP.spec_ok]
    first | exact ⟨by scalar_tac, rfl, rfl⟩ | exact ⟨by scalar_tac, rfl, trivial⟩ | exact ⟨by scalar_tac, trivial, trivial⟩ | exact ⟨by scalar_tac, trivial⟩

theorem config_crc_loop4_img (a : Array U8 NT) (c : arch.bound.Crc32) :
    arch.bound.config_crc_loop4 a c 0#usize
      ⦃ r => r.bv = Crc.run c.bv (a.val.flatMap kByte) ∧ True ⦄ := by
  unfold arch.bound.config_crc_loop4
  refine crc_table_loop (a.val) kByte id (fun _ => True) _ ?_ c
  intro c t hle
  dsimp only
  unfold arch.bound.config_crc_loop4.body
  try simp only [max_windows, max_kwindows]
  have hlen : (a.val).length = NT.val := by exact a.property
  split
  · rename_i hlt
    have hlt' : t.val < (a.val).length := by scalar_tac
    step as ⟨ x, hx ⟩
    step with crc_byte_spec as ⟨ c1, hc1 ⟩
    step as ⟨ t1, ht1 ⟩
    refine ⟨hlt', ht1, ?_⟩
    subst hx
    simp only [*, kByte, Crc.run_append, run_cons, run_nil, List.append_assoc, List.cons_append,
      List.nil_append, kFlag, List.getElem_zip, ite_true, ite_false, Bool.false_eq_true] <;> rfl
  · simp only [WP.spec_ok]
    first | exact ⟨by scalar_tac, rfl, rfl⟩ | exact ⟨by scalar_tac, rfl, trivial⟩ | exact ⟨by scalar_tac, trivial, trivial⟩ | exact ⟨by scalar_tac, trivial⟩

theorem config_crc_loop5_img (a : Array U8 NT) (c : arch.bound.Crc32) :
    arch.bound.config_crc_loop5 a c 0#usize
      ⦃ r => r.bv = Crc.run c.bv (a.val.flatMap kByte) ∧ True ⦄ := by
  unfold arch.bound.config_crc_loop5
  refine crc_table_loop (a.val) kByte id (fun _ => True) _ ?_ c
  intro c t hle
  dsimp only
  unfold arch.bound.config_crc_loop5.body
  try simp only [max_windows, max_kwindows]
  have hlen : (a.val).length = NT.val := by exact a.property
  split
  · rename_i hlt
    have hlt' : t.val < (a.val).length := by scalar_tac
    step as ⟨ x, hx ⟩
    step with crc_byte_spec as ⟨ c1, hc1 ⟩
    step as ⟨ t1, ht1 ⟩
    refine ⟨hlt', ht1, ?_⟩
    subst hx
    simp only [*, kByte, Crc.run_append, run_cons, run_nil, List.append_assoc, List.cons_append,
      List.nil_append, kFlag, List.getElem_zip, ite_true, ite_false, Bool.false_eq_true] <;> rfl
  · simp only [WP.spec_ok]
    first | exact ⟨by scalar_tac, rfl, rfl⟩ | exact ⟨by scalar_tac, rfl, trivial⟩ | exact ⟨by scalar_tac, trivial, trivial⟩ | exact ⟨by scalar_tac, trivial⟩

theorem config_crc_loop6_img (a : Array U8 NT) (c : arch.bound.Crc32) :
    arch.bound.config_crc_loop6 a c 0#usize
      ⦃ r => r.bv = Crc.run c.bv (a.val.flatMap kByte) ∧ True ⦄ := by
  unfold arch.bound.config_crc_loop6
  refine crc_table_loop (a.val) kByte id (fun _ => True) _ ?_ c
  intro c t hle
  dsimp only
  unfold arch.bound.config_crc_loop6.body
  try simp only [max_windows, max_kwindows]
  have hlen : (a.val).length = NT.val := by exact a.property
  split
  · rename_i hlt
    have hlt' : t.val < (a.val).length := by scalar_tac
    step as ⟨ x, hx ⟩
    step with crc_byte_spec as ⟨ c1, hc1 ⟩
    step as ⟨ t1, ht1 ⟩
    refine ⟨hlt', ht1, ?_⟩
    subst hx
    simp only [*, kByte, Crc.run_append, run_cons, run_nil, List.append_assoc, List.cons_append,
      List.nil_append, kFlag, List.getElem_zip, ite_true, ite_false, Bool.false_eq_true] <;> rfl
  · simp only [WP.spec_ok]
    first | exact ⟨by scalar_tac, rfl, rfl⟩ | exact ⟨by scalar_tac, rfl, trivial⟩ | exact ⟨by scalar_tac, trivial, trivial⟩ | exact ⟨by scalar_tac, trivial⟩

theorem layout_crc_loop0_img (a : Array logic.mpu.Interval 8#usize) (c : arch.bound.Crc32) :
    arch.bound.layout_crc_loop0 a c 0#usize
      ⦃ r => r.bv = Crc.run c.bv (a.val.flatMap kKWindow) ∧ True ⦄ := by
  unfold arch.bound.layout_crc_loop0
  refine crc_table_loop (a.val) kKWindow id (fun _ => True) _ ?_ c
  intro c t hle
  dsimp only
  unfold arch.bound.layout_crc_loop0.body
  try simp only [max_windows, max_kwindows]
  have hlen : (a.val).length = 8 := by exact a.property
  split
  · rename_i hlt
    have hlt' : t.val < (a.val).length := by scalar_tac
    step as ⟨ x, hx ⟩
    step with crc_u32_spec as ⟨ c1, hc1 ⟩
    step with crc_byte_spec as ⟨ c2, hc2 ⟩
    step as ⟨ t1, ht1 ⟩
    refine ⟨hlt', ht1, ?_⟩
    subst hx
    simp only [*, kKWindow, Crc.run_append, run_cons, run_nil, List.append_assoc, List.cons_append,
      List.nil_append, kFlag, List.getElem_zip, ite_true, ite_false, Bool.false_eq_true] <;> rfl
  · simp only [WP.spec_ok]
    first | exact ⟨by scalar_tac, rfl, rfl⟩ | exact ⟨by scalar_tac, rfl, trivial⟩ | exact ⟨by scalar_tac, trivial, trivial⟩ | exact ⟨by scalar_tac, trivial⟩

/-- One row of the access matrix. -/
theorem config_crc_loop2_loop0_img (cfg : logic.Config NT NR NP) (c : arch.bound.Crc32) (t : Usize)
    (ht : t.val < cfg.access.val.length) :
    arch.bound.config_crc_loop2_loop0 cfg c t 0#usize
      ⦃ r => r.2.bv = Crc.run c.bv (kRow (cfg.access.val[t.val]'ht)) ∧ r.1 = cfg ⦄ := by
  unfold arch.bound.config_crc_loop2_loop0 kRow
  refine crc_table_loop ((cfg.access.val[t.val]'ht).val) kFlag Prod.snd (fun r => r.1 = cfg) _ ?_ c
  intro c r hle
  dsimp only
  unfold arch.bound.config_crc_loop2_loop0.body
  have hlen : ((cfg.access.val[t.val]'ht).val).length = NR.val := (cfg.access.val[t.val]'ht).property
  split
  · rename_i hlt
    have hlt' : r.val < ((cfg.access.val[t.val]'ht).val).length := by scalar_tac
    step as ⟨ a, ha ⟩
    subst ha
    step as ⟨ b, hb ⟩
    subst hb
    split
    · step with crc_byte_spec as ⟨ c1, hc1 ⟩
      step as ⟨ t1, ht1 ⟩
      refine ⟨hlt', ht1, ?_⟩
      simp only [*, kTask, kRes, kPart, kByte, kKWindow, kWindow, kPartLayout, Crc.run_append, run_cons, run_nil, List.append_assoc, List.cons_append,
      List.nil_append, kFlag, List.getElem_zip, ite_true, ite_false, Bool.false_eq_true] <;> rfl
    · step with crc_byte_spec as ⟨ c1, hc1 ⟩
      step as ⟨ t1, ht1 ⟩
      refine ⟨hlt', ht1, ?_⟩
      simp only [*, kTask, kRes, kPart, kByte, kKWindow, kWindow, kPartLayout, Crc.run_append, run_cons, run_nil, List.append_assoc, List.cons_append,
      List.nil_append, kFlag, List.getElem_zip, ite_true, ite_false, Bool.false_eq_true] <;> rfl
  · simp only [WP.spec_ok]
    first | exact ⟨by scalar_tac, rfl, rfl⟩ | exact ⟨by scalar_tac, rfl, trivial⟩ | exact ⟨by scalar_tac, trivial, trivial⟩ | exact ⟨by scalar_tac, trivial⟩

/-- The access matrix, row by row. -/
theorem config_crc_loop2_img (cfg : logic.Config NT NR NP) (c : arch.bound.Crc32) :
    arch.bound.config_crc_loop2 cfg c 0#usize
      ⦃ r => r.2.bv = Crc.run c.bv (cfg.access.val.flatMap kRow) ∧ r.1 = cfg ⦄ := by
  unfold arch.bound.config_crc_loop2
  apply loop.spec_decr_nat
    (fun (x : logic.Config NT NR NP × arch.bound.Crc32 × Usize) => NT.val - x.2.2.val)
    (fun x => x.1 = cfg ∧ x.2.2.val ≤ NT.val ∧
      x.2.1.bv = Crc.run c.bv ((cfg.access.val.take x.2.2.val).flatMap kRow))
  · rintro ⟨cfg1, c1, t⟩ ⟨hcfg, hle, hinv⟩
    dsimp only at hcfg hle hinv ⊢
    subst hcfg
    unfold arch.bound.config_crc_loop2.body
    have hlen : cfg1.access.val.length = NT.val := cfg1.access.property
    split
    · rename_i hlt
      have hlt' : t.val < cfg1.access.val.length := by scalar_tac
      step with (config_crc_loop2_loop0_img cfg1 c1 t hlt') as ⟨ r, cr, hr1, hr2 ⟩
      step as ⟨ t1, ht1 ⟩
      refine ⟨hr2, by scalar_tac, ?_, by scalar_tac⟩
      rw [hr1, hinv, ht1, take_flatMap_succ _ _ _ hlt', Crc.run_append]
    · simp only [WP.spec_ok]
      refine ⟨?_, trivial⟩
      have e : t.val = cfg1.access.val.length := by scalar_tac
      rw [hinv, e, List.take_length]
  · exact ⟨rfl, Nat.zero_le _, rfl⟩

/-- A Partition's window slots with their read-only flags. -/
theorem layout_crc_loop1_loop0_img (a : Array logic.mpu.Interval 5#usize) (a1 : Array Bool 5#usize)
    (c : arch.bound.Crc32) :
    arch.bound.layout_crc_loop1_loop0 c a a1 0#usize
      ⦃ r => r.bv = Crc.run c.bv ((a.val.zip a1.val).flatMap kWindow) ∧ True ⦄ := by
  unfold arch.bound.layout_crc_loop1_loop0
  refine crc_table_loop (a.val.zip a1.val) kWindow id (fun _ => True) _ ?_ c
  intro c w hle
  dsimp only
  unfold arch.bound.layout_crc_loop1_loop0.body
  simp only [max_windows]
  have hla : a.val.length = 5 := a.property
  have hlb : a1.val.length = 5 := a1.property
  have hlen : (a.val.zip a1.val).length = 5 := by rw [List.length_zip, hla, hlb]; rfl
  split
  · rename_i hlt
    have hlt' : w.val < (a.val.zip a1.val).length := by scalar_tac
    step as ⟨ x, hx ⟩
    subst hx
    step with crc_u32_spec as ⟨ c1, hc1 ⟩
    step with crc_byte_spec as ⟨ c2, hc2 ⟩
    step as ⟨ b, hb ⟩
    subst hb
    split
    · step with crc_byte_spec as ⟨ c3, hc3 ⟩
      step as ⟨ t1, ht1 ⟩
      refine ⟨hlt', ht1, ?_⟩
      simp only [*, kTask, kRes, kPart, kByte, kKWindow, kWindow, kPartLayout, Crc.run_append, run_cons, run_nil, List.append_assoc, List.cons_append,
      List.nil_append, kFlag, List.getElem_zip, ite_true, ite_false, Bool.false_eq_true] <;> rfl
    · step with crc_byte_spec as ⟨ c3, hc3 ⟩
      step as ⟨ t1, ht1 ⟩
      refine ⟨hlt', ht1, ?_⟩
      simp only [*, kTask, kRes, kPart, kByte, kKWindow, kWindow, kPartLayout, Crc.run_append, run_cons, run_nil, List.append_assoc, List.cons_append,
      List.nil_append, kFlag, List.getElem_zip, ite_true, ite_false, Bool.false_eq_true] <;> rfl
  · simp only [WP.spec_ok]
    first | exact ⟨by scalar_tac, rfl, rfl⟩ | exact ⟨by scalar_tac, rfl, trivial⟩ | exact ⟨by scalar_tac, trivial, trivial⟩ | exact ⟨by scalar_tac, trivial⟩

/-- The Partitions' layouts. -/
theorem layout_crc_loop1_img (a : Array logic.mpu.PartitionLayout NP) (c : arch.bound.Crc32) :
    arch.bound.layout_crc_loop1 a c 0#usize
      ⦃ r => r.bv = Crc.run c.bv (a.val.flatMap kPartLayout) ∧ True ⦄ := by
  unfold arch.bound.layout_crc_loop1
  refine crc_table_loop a.val kPartLayout id (fun _ => True) _ ?_ c
  intro c p hle
  dsimp only
  unfold arch.bound.layout_crc_loop1.body
  have hlen : a.val.length = NP.val := a.property
  split
  · rename_i hlt
    have hlt' : p.val < a.val.length := by scalar_tac
    step as ⟨ x, hx ⟩
    subst hx
    step with crc_u32_spec as ⟨ c1, hc1 ⟩
    step with crc_byte_spec as ⟨ c2, hc2 ⟩
    step with crc_byte_spec as ⟨ c3, hc3 ⟩
    step with crc_u32_spec as ⟨ c4, hc4 ⟩
    step with crc_byte_spec as ⟨ c5, hc5 ⟩
    step with crc_byte_spec as ⟨ c6, hc6 ⟩
    step with crc_u32_spec as ⟨ c7, hc7 ⟩
    step with crc_byte_spec as ⟨ c8, hc8 ⟩
    step with layout_crc_loop1_loop0_img as ⟨ c9, hc9 ⟩
    step as ⟨ t1, ht1 ⟩
    refine ⟨hlt', ht1, ?_⟩
    simp only [*, kTask, kRes, kPart, kByte, kKWindow, kWindow, kPartLayout, Crc.run_append, run_cons, run_nil, List.append_assoc, List.cons_append,
      List.nil_append, kFlag, List.getElem_zip, ite_true, ite_false, Bool.false_eq_true] <;> rfl
  · simp only [WP.spec_ok]
    first | exact ⟨by scalar_tac, rfl, rfl⟩ | exact ⟨by scalar_tac, rfl, trivial⟩ | exact ⟨by scalar_tac, trivial, trivial⟩ | exact ⟨by scalar_tac, trivial⟩

/-- The count the code feeds is the table's length as a 32-bit word. -/
theorem count_cast (n : Usize) : (UScalar.cast .U32 n).bv = BitVec.ofNat 32 n.val := by
  apply BitVec.eq_of_toNat_eq
  rw [UScalar.cast_bv_eq]
  simp only [BitVec.toNat_setWidth, BitVec.toNat_ofNat]
  rfl

theorem crc_new_spec' : arch.bound.Crc32.new ⦃ r => r.bv = 0xFFFFFFFF#32 ⦄ := by
  unfold arch.bound.Crc32.new
  simp only [WP.spec_ok]
  rfl

/-- **`config_crc` is the CRC-32 of the image `kImage`**: the fields are
fed in that order, and nothing else is. -/
theorem config_crc_image (cfg : logic.Config NT NR NP) :
    arch.bound.config_crc cfg ⦃ r => r.bv = Crc.crc32 (kImage cfg) ⦄ := by
  unfold arch.bound.config_crc
  step with crc_new_spec' as ⟨ c, hc ⟩
  step as ⟨ i, hi ⟩
  step with crc_u32_spec as ⟨ c1, hc1 ⟩
  step as ⟨ i1, hi1 ⟩
  step with crc_u32_spec as ⟨ c2, hc2 ⟩
  step as ⟨ i2, hi2 ⟩
  step with crc_u32_spec as ⟨ c3, hc3 ⟩
  step with config_crc_loop0_img as ⟨ g4, c4, hc4, e4 ⟩
  subst e4
  step with config_crc_loop1_img as ⟨ g5, c5, hc5, e5 ⟩
  subst e5
  step with config_crc_loop2_img as ⟨ g6, c6, hc6, e6 ⟩
  subst e6
  step with config_crc_loop3_img as ⟨ g7, c7, hc7, e7 ⟩
  subst e7
  step with crc_u64_spec as ⟨ c8, hc8 ⟩
  step with config_crc_loop4_img as ⟨ c9, hc9 ⟩
  step with config_crc_loop5_img as ⟨ c10, hc10 ⟩
  step with config_crc_loop6_img as ⟨ c11, hc11 ⟩
  step with crc_byte_spec as ⟨ c12, hc12 ⟩
  step with crc_finish_spec as ⟨ r, hr ⟩
  have hi' : i.bv = BitVec.ofNat 32 NT.val := by rw [hi]; exact count_cast NT
  have hi1' : i1.bv = BitVec.ofNat 32 NR.val := by rw [hi1]; exact count_cast NR
  have hi2' : i2.bv = BitVec.ofNat 32 NP.val := by rw [hi2]; exact count_cast NP
  rw [hr, hc12, hc11, hc10, hc9, hc8, hc7, hc6, hc5, hc4, hc3, hc2, hc1, hc, hi', hi1', hi2']
  simp only [kImage, Crc.crc32, Crc.state, Crc.run_append, run_cons, run_nil]

/-- **`layout_crc` is the CRC-32 of the image `kLayoutImage`.** -/
theorem layout_crc_image (l : logic.mpu.Layout NP) :
    arch.bound.layout_crc l ⦃ r => r.bv = Crc.crc32 (kLayoutImage l) ⦄ := by
  unfold arch.bound.layout_crc
  step with crc_new_spec' as ⟨ c, hc ⟩
  step with crc_u32_spec as ⟨ c1, hc1 ⟩
  step with crc_byte_spec as ⟨ c2, hc2 ⟩
  step with crc_byte_spec as ⟨ c3, hc3 ⟩
  step with crc_u32_spec as ⟨ c4, hc4 ⟩
  step with crc_byte_spec as ⟨ c5, hc5 ⟩
  step with crc_byte_spec as ⟨ c6, hc6 ⟩
  step with crc_u32_spec as ⟨ c7, hc7 ⟩
  step with crc_byte_spec as ⟨ c8, hc8 ⟩
  step with crc_byte_spec as ⟨ c9, hc9 ⟩
  step with crc_byte_spec as ⟨ c10, hc10 ⟩
  step with layout_crc_loop0_img as ⟨ c11, hc11 ⟩
  step as ⟨ i, hi ⟩
  step with crc_u32_spec as ⟨ c12, hc12 ⟩
  step with layout_crc_loop1_img as ⟨ c13, hc13 ⟩
  step with crc_finish_spec as ⟨ r, hr ⟩
  have hi' : i.bv = BitVec.ofNat 32 NP.val := by rw [hi]; exact count_cast NP
  rw [hr, hc13, hc12, hc11, hc10, hc9, hc8, hc7, hc6, hc5, hc4, hc3, hc2, hc1, hc, hi']
  simp only [kLayoutImage, kInterval0, Crc.crc32, Crc.state, Crc.run_append, run_cons, run_nil,
    List.append_assoc, List.cons_append, List.nil_append]
  rfl

end P18
