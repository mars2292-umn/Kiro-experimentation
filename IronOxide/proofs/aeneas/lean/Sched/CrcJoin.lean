import Sched.CrcImage
import Tools.CcImageProofs
open Aeneas Aeneas.Std Result

/-! # The Kernel's checksum images are the Config_Checker's (2026-12-02)

`Sched/CrcImage.lean` proves which bytes `config_crc` and `layout_crc`
hash (`kImage`, `kLayoutImage`). `Tools/CcImageProofs.lean` proves that
the Config_Checker accepts an image only when its bytes are, one for one,
the encoding of the tables it expects (`image_is_spec` over `specImage`,
`layout_image_is_spec` over `specLayoutImage`). The two tools share no
code (R26.1) and each has its own table types, so that the two encodings
are one was by reading. This file proves it:

- `TablesSame`, `LayoutSame`: the Kernel's tables in memory and the
  Config_Checker's hold the same values, field for field (the
  Config_Checker's layout keeps a window's read-only flag beside the
  window, the Kernel's in a second table; its three Kernel intervals
  carry a subregion byte that must be 0, where the Kernel feeds 0).
- `kImage_spec`, `kLayoutImage_spec`: **then the two images are the same
  list of bytes.**
- `config_crc_checked`, `layout_crc_checked`: so when the Config_Checker
  accepts the bytes of an image and the Kernel's tables are those it
  expects, **the checksum the Kernel computes at boot is the CRC-32 of
  those bytes**, which is what the Config_Checker computes over them
  (`crc32_spec`) and compares with the recorded value.

Not here: that the tables in the Kernel's memory are the ones the image
was written from (the compiler's layout of the generated statics; the
boot compares the two checksums, and a CRC is no injection); the PPI
channel table's continuation. Handwritten; no `sorry`. -/

namespace P18
open rsk_kernel rsk_kernel.rsk_logic

variable {NT NR NP : Usize}

theorem le32_enc (v : BitVec 32) : Crc.le32 v = rsk_confcheck.encU32 v := rfl

theorem le64_enc (v : BitVec 64) : Crc.le64 v = rsk_confcheck.encU64 v := rfl

theorem kflag_enc (b : Bool) : kFlag b = rsk_confcheck.encFlag b := rfl

theorem flatMap_forall2 {α β γ} {R : α → β → Prop} {f : α → List γ} {g : β → List γ}
    {l : List α} {l' : List β} (h : List.Forall₂ R l l') (hfg : ∀ a b, R a b → f a = g b) :
    l.flatMap f = l'.flatMap g := by
  induction h with
  | nil => rfl
  | cons hab _ ih => rw [List.flatMap_cons, List.flatMap_cons, hfg _ _ hab, ih]

theorem kbyte_bvs (l : List U8) : l.flatMap kByte = rsk_confcheck.bvs l := by
  induction l with
  | nil => rfl
  | cons a l ih => rw [List.flatMap_cons, ih]; rfl

/-- One Task entry holds the same values on both sides. -/
def TaskSame (k : logic.TaskCfg) (c : rsk_confcheck.image_v.TaskCfg) : Prop :=
  k.priority = c.priority ∧ k.partition = c.partition ∧ k.kind = c.kind ∧ k.offset = c.offset ∧
  k.period = c.period ∧ k.deadline = c.deadline ∧ k.budget = c.budget ∧
  k.mit_policy = c.mit_policy ∧ k.fpu = c.fpu

def ResSame (k : logic.ResourceCfg) (c : rsk_confcheck.image_v.ResourceCfg) : Prop :=
  k.ceiling = c.ceiling ∧ k.partition = c.partition

def PartSame (k : logic.PartitionCfg) (c : rsk_confcheck.image_v.PartitionCfg) : Prop :=
  k.level = c.level ∧ k.fault_response = c.fault_response ∧
  k.overrun_response = c.overrun_response ∧ k.deadline_response = c.deadline_response ∧
  k.mit_threshold = c.mit_threshold

/-- The Kernel's tables and the Config_Checker's hold the same values. -/
structure TablesSame (cfg : logic.Config NT NR NP) (t : rsk_confcheck.image_v.Tables) : Prop where
  tasks : List.Forall₂ TaskSame cfg.tasks.val t.tasks.val
  resources : List.Forall₂ ResSame cfg.resources.val t.resources.val
  access : List.Forall₂ (fun (r : Array Bool NR) (v : alloc.vec.Vec Bool) => r.val = v.val)
    cfg.access.val t.access.val
  partitions : List.Forall₂ PartSame cfg.partitions.val t.partitions.val
  operating_duration : cfg.operating_duration = t.operating_duration
  slot_release : cfg.slot_release.val = t.slot_release.val
  slot_deadline : cfg.slot_deadline.val = t.slot_deadline.val
  slot_budget : cfg.slot_budget.val = t.slot_budget.val
  slot_count : cfg.slot_count = t.slot_count

/-- **The image the Kernel hashes is the image the Config_Checker
decodes**, for tables that hold the same values. -/
theorem kImage_spec {cfg : logic.Config NT NR NP} {t : rsk_confcheck.image_v.Tables}
    (h : TablesSame cfg t) : kImage cfg = rsk_confcheck.specImage t := by
  have lt : t.tasks.val.length = NT.val := h.tasks.length_eq.symm.trans cfg.tasks.property
  have lr : t.resources.val.length = NR.val :=
    h.resources.length_eq.symm.trans cfg.resources.property
  have lp : t.partitions.val.length = NP.val :=
    h.partitions.length_eq.symm.trans cfg.partitions.property
  have e1 : cfg.tasks.val.flatMap kTask = rsk_confcheck.encTasks t.tasks.val :=
    flatMap_forall2 h.tasks (fun a b hab => by
      obtain ⟨h1, h2, h3, h4, h5, h6, h7, h8, h9⟩ := hab
      simp only [kTask, rsk_confcheck.encTask, h1, h2, h3, h4, h5, h6, h7, h8, h9, le32_enc,
        le64_enc, kflag_enc])
  have e2 : cfg.resources.val.flatMap kRes = rsk_confcheck.encResources t.resources.val :=
    flatMap_forall2 h.resources (fun a b hab => by
      obtain ⟨h1, h2⟩ := hab
      simp only [kRes, rsk_confcheck.encResource, h1, h2])
  have e3 : cfg.access.val.flatMap kRow = rsk_confcheck.encRows t.access.val :=
    flatMap_forall2 h.access (fun a b hab => by
      simp only [kRow, rsk_confcheck.encFlags, hab]; rfl)
  have e4 : cfg.partitions.val.flatMap kPart = rsk_confcheck.encPartitions t.partitions.val :=
    flatMap_forall2 h.partitions (fun a b hab => by
      obtain ⟨h1, h2, h3, h4, h5⟩ := hab
      simp only [kPart, rsk_confcheck.encPartition, h1, h2, h3, h4, h5, le32_enc])
  unfold kImage rsk_confcheck.specImage
  rw [e1, e2, e3, e4, kbyte_bvs, kbyte_bvs, kbyte_bvs, h.slot_release, h.slot_deadline,
    h.slot_budget, h.operating_duration, h.slot_count, lt, lr, lp]
  rfl

/-- A Kernel interval: the same base and size, and the image's subregion
byte is 0. -/
def IntervalSame (k : logic.mpu.Interval) (c : rsk_confcheck.image_v.IntervalImg) : Prop :=
  k.base = c.base ∧ k.size_log2 = c.size_log2 ∧ c.srd = 0#u8

def KWindowSame (k : logic.mpu.Interval) (c : U32 × U8) : Prop :=
  k.base = c.1 ∧ k.size_log2 = c.2

def WindowSame (k : logic.mpu.Interval × Bool) (c : U32 × U8 × Bool) : Prop :=
  k.1.base = c.1 ∧ k.1.size_log2 = c.2.1 ∧ k.2 = c.2.2

/-- One Partition's layout: the Config_Checker's holds each interval with
its subregion byte and each window with its read-only flag. -/
def PartLayoutSame (k : logic.mpu.PartitionLayout)
    (c : rsk_confcheck.image_v.PartitionLayoutImg) : Prop :=
  k.code.base = c.code.base ∧ k.code.size_log2 = c.code.size_log2 ∧ k.code_srd = c.code.srd ∧
  k.ram.base = c.ram.base ∧ k.ram.size_log2 = c.ram.size_log2 ∧ k.ram_srd = c.ram.srd ∧
  k.stack_size = c.stack_size ∧ k.window_count = c.window_count ∧
  List.Forall₂ WindowSame (k.windows.val.zip k.windows_ro.val) c.windows.val

/-- The Kernel's layout and the Config_Checker's hold the same values. -/
structure LayoutSame (l : logic.mpu.Layout NP) (g : rsk_confcheck.image_v.LayoutImg) : Prop where
  kernel_flash : IntervalSame l.kernel_flash g.kernel_flash
  shared_code : IntervalSame l.shared_code g.shared_code
  kernel_ram : IntervalSame l.kernel_ram g.kernel_ram
  kernel_window_count : l.kernel_window_count = g.kernel_window_count
  kernel_windows : List.Forall₂ KWindowSame l.kernel_windows.val g.kernel_windows.val
  partitions : List.Forall₂ PartLayoutSame l.partitions.val g.partitions.val

theorem kinterval0_enc {k : logic.mpu.Interval} {c : rsk_confcheck.image_v.IntervalImg}
    (h : IntervalSame k c) : kInterval0 k = rsk_confcheck.encInterval c := by
  obtain ⟨h1, h2, h3⟩ := h
  simp only [kInterval0, rsk_confcheck.encInterval, h1, h2, h3, le32_enc]
  rfl

/-- **The layout image the Kernel hashes is the one the Config_Checker
decodes**, for layouts that hold the same values. -/
theorem kLayoutImage_spec {l : logic.mpu.Layout NP} {g : rsk_confcheck.image_v.LayoutImg}
    (h : LayoutSame l g) : kLayoutImage l = rsk_confcheck.specLayoutImage g := by
  have lp : g.partitions.val.length = NP.val :=
    h.partitions.length_eq.symm.trans l.partitions.property
  have e1 : l.kernel_windows.val.flatMap kKWindow =
      rsk_confcheck.encKWindows g.kernel_windows.val :=
    flatMap_forall2 h.kernel_windows (fun a b hab => by
      obtain ⟨h1, h2⟩ := hab
      simp only [kKWindow, rsk_confcheck.encKWindow, h1, h2, le32_enc])
  have e2 : l.partitions.val.flatMap kPartLayout =
      rsk_confcheck.encPartLayouts g.partitions.val :=
    flatMap_forall2 h.partitions (fun a b hab => by
      obtain ⟨h1, h2, h3, h4, h5, h6, h7, h8, h9⟩ := hab
      have ew : (a.windows.val.zip a.windows_ro.val).flatMap kWindow =
          rsk_confcheck.encWindows b.windows.val :=
        flatMap_forall2 h9 (fun x y hxy => by
          obtain ⟨g1, g2, g3⟩ := hxy
          simp only [kWindow, rsk_confcheck.encWindow, g1, g2, g3, le32_enc, kflag_enc])
      simp only [kPartLayout, rsk_confcheck.encPartLayout, rsk_confcheck.encInterval, ew, h1, h2,
        h3, h4, h5, h6, h7, h8, le32_enc, List.append_assoc, List.cons_append, List.nil_append])
  unfold kLayoutImage rsk_confcheck.specLayoutImage
  rw [e1, e2, kinterval0_enc h.kernel_flash, kinterval0_enc h.shared_code,
    kinterval0_enc h.kernel_ram, h.kernel_window_count, lp]
  rfl

/-- **The boot's configuration checksum is the checksum of the image the
Config_Checker accepted**: when `image_is` answers `true` for the bytes
against tables that hold what the Kernel's hold, `config_crc` returns the
value `crc32` returns over those bytes. -/
theorem config_crc_checked {cfg : logic.Config NT NR NP} {t : rsk_confcheck.image_v.Tables}
    (h : TablesSame cfg t) {bytes : Slice U8}
    (hacc : rsk_confcheck.image_v.image_is bytes t = ok true) :
    ∃ r, arch.bound.config_crc cfg = ok r ∧ rsk_confcheck.image_v.crc32 bytes = ok r := by
  obtain ⟨r, hr, hrb⟩ := spec_returns (config_crc_image cfg)
  obtain ⟨r', hr', hrb'⟩ := spec_returns (rsk_confcheck.crc32_spec bytes)
  obtain ⟨b, hb, himg⟩ := spec_returns (rsk_confcheck.image_is_spec bytes t)
  have eb : b = true := by simpa using hb.symm.trans hacc
  have e : r = r' := by
    rw [U32.eq_equiv_bv_eq]
    exact hrb.trans ((congrArg Crc.crc32 ((kImage_spec h).trans (himg eb).symm)).trans hrb'.symm)
  exact ⟨r, hr, by rw [e]; exact hr'⟩

/-- **The boot's layout checksum is the checksum of the layout image the
Config_Checker accepted.** -/
theorem layout_crc_checked {l : logic.mpu.Layout NP} {g : rsk_confcheck.image_v.LayoutImg}
    (h : LayoutSame l g) {bytes : Slice U8}
    (hacc : rsk_confcheck.image_v.layout_image_is bytes g = ok true) :
    ∃ r, arch.bound.layout_crc l = ok r ∧ rsk_confcheck.image_v.crc32 bytes = ok r := by
  obtain ⟨r, hr, hrb⟩ := spec_returns (layout_crc_image l)
  obtain ⟨r', hr', hrb'⟩ := spec_returns (rsk_confcheck.crc32_spec bytes)
  obtain ⟨b, hb, himg⟩ := spec_returns (rsk_confcheck.layout_image_is_spec bytes g)
  have eb : b = true := by simpa using hb.symm.trans hacc
  have e : r = r' := by
    rw [U32.eq_equiv_bv_eq]
    exact hrb.trans ((congrArg Crc.crc32 ((kLayoutImage_spec h).trans (himg eb).symm)).trans hrb'.symm)
  exact ⟨r, hr, by rw [e]; exact hr'⟩

end P18
