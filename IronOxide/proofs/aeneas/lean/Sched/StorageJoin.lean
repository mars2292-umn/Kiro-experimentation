import Sched.CrcJoin
import Sched.IsolationBoot
import Sched.LinkedKernel
open Aeneas Aeneas.Std Result

/-! # The Config_Checker's storage checks are the Kernel's premises (2026-12-02)

The Kernel's statements about a message (`send_message_ok`,
`recv_message_ok`; Verus, `entry.rs`) hold under `storage_placed`, a fact
of the linked configuration that no Kernel code tests, and the statement
that the Endpoint storage keeps its words while Jobs run
(`theorem_storage_kept_between_entries`) under "the storage lies in the
Kernel's RAM interval". The Config_Checker checks both of each binary
(`storage_placed_ok`, `storage_in_kernel_ram_ok`), over its own decoding of
the `LAYOUT` image and of the Endpoint table (R26.1: the two tools share
no code). That the checker's two statements are the Kernel's two premises
was by reading the texts side by side (assumption A14). This file proves
it on the two extracted codes:

- `storage_placed_join`: when the Config_Checker's `storage_placed_ok`
  returns `true` for a layout and an Endpoint table that hold the Kernel's
  values (`LayoutSame`, `EndpointSame`), the Kernel's premise holds
  (`KStoragePlaced`): the storage starts at a word, every Endpoint's slots
  lie in it at a word-aligned offset, and **every buffer the linked
  Kernel's `message_permitted` accepts ends below the last byte of the
  address space and shares no byte with the storage**.
- `dma_apart`: likewise **no buffer the linked Kernel's `dma_permitted`
  accepts shares a byte with the storage**, so no EasyDMA transfer the
  Kernel programs (`dma_request_apart`: `dma_request_core` programs one
  only for such a buffer) reads or writes a stored message, given HW-15.
- `storage_in_kernel_ram_join`: when `storage_in_kernel_ram_ok` returns
  `true`, the storage lies in the Kernel layout's `kernel_ram` interval.

`LayoutSame` is discharged where the checksums are (`Sched/CrcJoin.lean`:
the Config_Checker decodes the bytes whose CRC-32 the boot compares).

Not here: that the address and size the Config_Checker reads from the
symbol table are the storage's (the ELF reader and the linker);
`EndpointSame` for a binary (the Endpoint table is not under the boot's
checksum; the Config_Checker compares its image with the Task_Model); the
Hardware_Model's rule that a Job writes only what its view grants (HW-09)
and the footprint of a transfer (HW-15); and the Verus statements
themselves, which this file does not restate. Handwritten; no `sorry`. -/

namespace P18
open rsk_kernel rsk_kernel.rsk_logic

variable {NT NR NP NL NS NE : Usize}

theorem forall2_idx {α β} {R : α → β → Prop} {l : List α} {l' : List β}
    (h : List.Forall₂ R l l') :
    l.length = l'.length ∧ ∀ i (h1 : i < l.length) (h2 : i < l'.length), R l[i] l'[i] := by
  induction h with
  | nil => exact ⟨rfl, fun i h1 => absurd h1 (by simp)⟩
  | cons hab _ ih =>
    refine ⟨by simp [ih.1], fun i h1 h2 => ?_⟩
    cases i with
    | zero => simpa using hab
    | succ i => simpa using ih.2 i (by simpa using h1) (by simpa using h2)

/-- One Endpoint's entry holds the same sizes and offset on both sides. -/
def EndpointSame (k : arch.cm4.plan.EndpointCfg) (c : rsk_confcheck.image_v.EndpointCfg) : Prop :=
  k.capacity = c.capacity ∧ k.payload = c.payload ∧ k.roles = c.roles ∧ k.storage = c.storage

/-- The Kernel's `endpoint_placed` (`entry.rs`). -/
def KEndpointPlaced (cfg : arch.cm4.plan.EndpointCfg) (total : Nat) : Prop :=
  cfg.storage.val % 4 = 0 ∧
  cfg.storage.val + (cfg.roles.val * cfg.roles.val) * cfg.capacity.val * cfg.payload.val ≤ total

/-- A buffer ends below the last byte of the address space and shares no
byte with the storage `[base, base + total)`. -/
def BufApart (ptr len base total : Nat) : Prop :=
  ptr + len ≤ 0xFFFF_FFFF ∧ (ptr + len ≤ base ∨ base + total ≤ ptr)

/-- The Kernel's `storage_placed` (`entry.rs`), its third clause over the
function the entry cores call: the linked Kernel's `message_permitted`. -/
def KStoragePlaced (b : arch.bound.Bound NT NR NP NL NS NE)
    (eps : List arch.cm4.plan.EndpointCfg) (base total : Nat) : Prop :=
  base % 4 = 0 ∧ (∀ e (h : e < eps.length), KEndpointPlaced eps[e] total) ∧
  ∀ (p : U8) (ptr len : U32),
    arch.bound.Bound.Insts.Rsk_kernelArchBoundKernelOps.message_permitted b p ptr len = ok true →
    BufApart ptr.val len.val base total

theorem placed_of_ok {g : rsk_confcheck.image_v.LayoutImg}
    {ceps : alloc.vec.Vec rsk_confcheck.image_v.EndpointCfg} {base total : U32}
    (hc : rsk_confcheck.image_v.storage_placed_ok g ceps base total = ok true) :
    rsk_confcheck.StoragePlaced g ceps.val base.val total.val := by
  have h := rsk_confcheck.storage_placed_ok_spec g ceps base total
  rw [hc] at h
  simp only [WP.spec_ok] at h
  exact h.1 trivial

/-- The RAM interval of Partition `p` of the Kernel's layout is apart from
the storage when the Config_Checker's check passed. -/
theorem ram_apart_k {b : arch.bound.Bound NT NR NP NL NS NE}
    {g : rsk_confcheck.image_v.LayoutImg}
    {ceps : alloc.vec.Vec rsk_confcheck.image_v.EndpointCfg} {base total : U32}
    (hl : LayoutSame b.layout g)
    (hc : rsk_confcheck.image_v.storage_placed_ok g ceps base total = ok true)
    {p : Nat} (hp : p < NP.val) :
    let pl := plAt b.layout.partitions p
    pl.ram.base.val + 2 ^ pl.ram.size_log2.val ≤ 0xFFFF_FFFF ∧
    (pl.ram.base.val + 2 ^ pl.ram.size_log2.val ≤ base.val ∨
      base.val + total.val ≤ pl.ram.base.val) := by
  intro pl
  obtain ⟨_, _, hram⟩ := placed_of_ok hc
  obtain ⟨hlen, hidx⟩ := forall2_idx hl.partitions
  have hk : p < b.layout.partitions.val.length := by
    have := b.layout.partitions.property; scalar_tac
  have hg : p < g.partitions.val.length := by rw [← hlen]; exact hk
  have hs := hidx p hk hg
  have ha := hram p hg
  rw [getElem!_pos g.partitions.val p hg] at ha
  have e : pl = b.layout.partitions.val[p] := (plAt_get b.layout.partitions p hk).symm
  obtain ⟨_, _, _, hb1, hb2, _⟩ := hs
  unfold rsk_confcheck.RamApart rsk_confcheck.intervalEnd at ha
  rw [e, hb1, hb2]
  exact ha

/-- **The Config_Checker's storage-placement check gives the Kernel's
premise `storage_placed`** (A14, R16.1, R39.2). -/
theorem storage_placed_join {b : arch.bound.Bound NT NR NP NL NS NE}
    {g : rsk_confcheck.image_v.LayoutImg} {eps : List arch.cm4.plan.EndpointCfg}
    {ceps : alloc.vec.Vec rsk_confcheck.image_v.EndpointCfg} {base total : U32}
    (hb : BX b) (hl : LayoutSame b.layout g) (he : List.Forall₂ EndpointSame eps ceps.val)
    (hc : rsk_confcheck.image_v.storage_placed_ok g ceps base total = ok true) :
    KStoragePlaced b eps base.val total.val := by
  obtain ⟨h4, heps, _⟩ := placed_of_ok hc
  refine ⟨h4, fun e h => ?_, fun p ptr len hm => ?_⟩
  · obtain ⟨hlen, hidx⟩ := forall2_idx he
    have hg : e < ceps.val.length := by rw [← hlen]; exact h
    have hs := hidx e h hg
    have ha := heps e hg
    rw [getElem!_pos ceps.val e hg] at ha
    obtain ⟨h1, h2, h3, h5⟩ := hs
    unfold rsk_confcheck.EndpointInStorage at ha
    unfold KEndpointPlaced
    rw [h1, h2, h3, h5]
    exact ha
  · have hv := bmessage_permitted_v b p ptr len hb
    rw [hm] at hv
    simp only [WP.spec_ok] at hv
    obtain ⟨hp, _, hlo, hhi⟩ := hv.1 trivial
    have ha := ram_apart_k hl hc hp
    simp only at ha
    unfold BufApart
    omega

/-- **No buffer of an EasyDMA transfer the Kernel accepts shares a byte
with the Endpoint storage** (R17.1, R39.2): what `dma_permitted` accepts on
the linked Kernel lies in a Partition's RAM, which the Config_Checker
found apart from the storage. -/
theorem dma_apart {b : arch.bound.Bound NT NR NP NL NS NE}
    {g : rsk_confcheck.image_v.LayoutImg}
    {ceps : alloc.vec.Vec rsk_confcheck.image_v.EndpointCfg} {base total : U32}
    (hb : BX b) (hl : LayoutSame b.layout g)
    (hc : rsk_confcheck.image_v.storage_placed_ok g ceps base total = ok true)
    {p : U8} {ptr len : U32}
    (hd : arch.bound.Bound.Insts.Rsk_kernelArchBoundKernelOps.dma_permitted b p ptr len = ok true) :
    BufApart ptr.val len.val base.val total.val := by
  have hv := bdma_permitted_v b p ptr len hb
  rw [hd] at hv
  simp only [WP.spec_ok] at hv
  obtain ⟨hp, _, hlo, hhi, _⟩ := hv.1 trivial
  have ha := ram_apart_k hl hc hp
  simp only at ha
  unfold BufApart
  omega

/-- **The transfer `dma_request_core` programs is apart from the
storage**: an accepted request's buffer shares no byte with it. -/
theorem dma_request_apart {A T : Type} {ai : arch.cm4.entry.KernelArch A}
    {ti : arch.cm4.entry.Tables T}
    (ki0 : arch.bound.KernelOps (arch.bound.Bound NT NR NP NL NS NE))
    {b b' : arch.bound.Bound NT NR NP NL NS NE} {hw hw' : A} {tables : T} {i : Usize}
    {g : rsk_confcheck.image_v.LayoutImg}
    {ceps : alloc.vec.Vec rsk_confcheck.image_v.EndpointCfg} {base total ptr len : U32}
    (hb : BX b) (hl : LayoutSame b.layout g)
    (hc : rsk_confcheck.image_v.storage_placed_ok g ceps base total = ok true)
    (h : arch.cm4.entry.dma_request_core (linked ki0) ai ti b hw tables i ptr len
      = ok (true, b', hw')) :
    BufApart ptr.val len.val base.val total.val := by
  obtain ⟨_, d, _, _, _, _, _, _, _, _, hd⟩ := (dma_request_core_iff h).1 rfl
  exact dma_apart hb hl hc hd

/-- **The Config_Checker's Kernel-RAM check gives the premise of "the
storage keeps its words between entries"** (R16.1): the storage lies in
the `kernel_ram` interval of the Kernel's layout. -/
theorem storage_in_kernel_ram_join {l : logic.mpu.Layout NP}
    {g : rsk_confcheck.image_v.LayoutImg} {base total : U32}
    (hl : LayoutSame l g)
    (hc : rsk_confcheck.image_v.storage_in_kernel_ram_ok g.kernel_ram base total = ok true) :
    l.kernel_ram.base.val ≤ base.val ∧ base.val + total.val ≤ iEnd l.kernel_ram := by
  have h := rsk_confcheck.storage_in_kernel_ram_ok_spec g.kernel_ram base total
  rw [hc] at h
  simp only [WP.spec_ok] at h
  have ha := h trivial
  obtain ⟨h1, h2, _⟩ := hl.kernel_ram
  unfold rsk_confcheck.StorageInKernelRam rsk_confcheck.intervalEnd at ha
  unfold iEnd
  rw [h1, h2]
  exact ha

end P18
