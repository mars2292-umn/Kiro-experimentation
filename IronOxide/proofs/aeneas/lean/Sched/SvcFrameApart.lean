import Sched.World
import Sched.ArchHwSvcCheck
import Sched.LayoutIso
open Aeneas Aeneas.Std Result

/-! # A Job's frame lies apart from the main stack, by the layout (2026-12-06)

`svc_stub_world` (`Sched/World.lean`) asks of a supervisor call issued by a
Job that the Job's exception frame, the 32 bytes at the process stack
pointer the service writes its reply into, overlaps neither the two words
the stub pushes nor the main stack's records. Until this file that was a
premise with nothing behind it. Here it follows from three things:

- the Kernel's own check of the frame: `svc_check_core`, which the SVC
  handler runs before it reads or writes anything through the process
  stack pointer, passed for that pointer (`svc_check_core_stack`: the frame
  lies inside the stack region the tables give the executing Job's
  Partition);
- the layout the boot validated (`Layout::validate` returned `true`): a
  Partition's stack is no larger than its RAM interval, and that interval
  shares no address with the Kernel's RAM;
- the tables' stack region of a Partition is the bottom of its RAM
  interval in that layout (`StackTab`, proven of each configuration's
  generated accessors in `Tab/*/Proofs.lean`, `stack_region`).

What stays a premise, stated in `svc_stub_world_layout`:

- the main stack's bytes in use, from the two words the stub pushes up to
  the end of the records, lie inside the layout's `kernel_ram` interval.
  The initial pointer is inside it by the Config_Checker's check of the
  vector table's first word, and the depth is within the room below it by
  the Link_Checker's bound; neither is joined here;
- a supervisor call taken from Thread mode on the process stack was
  issued while a Job executed (`current_partition` is not 255), and the
  check was run on the process stack pointer the machine holds. -/

namespace P18
open rsk_kernel rsk_kernel.rsk_logic Stub

variable {K A T : Type} {ki : arch.bound.KernelOps K} {ai : arch.cm4.entry.KernelArch A}
  {ti : arch.cm4.entry.Tables T} {NP : Usize}

/-- The tables' stack region of a Partition is the bottom of its RAM
interval in the layout `l`: from the interval's base, `stack_size` bytes.
(For an identifier that names no Partition the generated accessors answer
0 for both ends, which holds no frame.) -/
structure StackTab (ti : arch.cm4.entry.Tables T) (tables : T) (l : logic.mpu.Layout NP) :
    Prop where
  region : ∀ (p : U8) (b t : U32), ti.stack_bottom tables p = ok b →
    ti.stack_top tables p = ok t → 32 ≤ t.val →
    p.val < NP.val ∧ b.val = (plAt l.partitions p.val).ram.base.val ∧
      t.val = (plAt l.partitions p.val).ram.base.val + (plAt l.partitions p.val).stack_size.val

/-- **A frame `psp_in_stack` accepts lies between the two ends the tables
give for the executing Job's Partition.** -/
theorem psp_in_stack_bounds {tables : T} {s : arch.cm4.plan.ArchState} {psp : U32}
    (h : arch.cm4.entry.psp_in_stack ti tables s psp = ok true) :
    ∃ b t, ti.stack_bottom tables s.current_partition = ok b ∧
      ti.stack_top tables s.current_partition = ok t ∧
      b.val ≤ psp.val ∧ psp.val + 32 ≤ t.val := by
  unfold arch.cm4.entry.psp_in_stack arch.cm4.plan.frame_in_stack at h
  simp only [arch.cm4.plan.FRAME_BYTES] at h
  peel h
  rename_i hcp b hb t ht hge h32 i hi
  refine ⟨b, t, hb, ht, by scalar_tac, ?_⟩
  have hs := UScalar.sub_equiv t 32#u32
  rw [hi] at hs
  have h1 : psp.val ≤ i.val := by simpa using ok_inj h
  simp at hs
  scalar_tac

/-- **A frame the check accepts lies inside the RAM interval of the
executing Job's Partition, and that interval shares no address with the
Kernel's RAM**, for a layout `Layout::wf` holds of. -/
theorem frame_in_partition_ram {l : logic.mpu.Layout NP} (hl : LWf l) {tables : T}
    (hst : StackTab ti tables l) {s : arch.cm4.plan.ArchState} {psp : U32}
    (h : arch.cm4.entry.psp_in_stack ti tables s psp = ok true) :
    (plAt l.partitions s.current_partition.val).ram.base.val ≤ psp.val ∧
    psp.val + 32 ≤ iEnd (plAt l.partitions s.current_partition.val).ram ∧
    Disj (plAt l.partitions s.current_partition.val).ram l.kernel_ram := by
  obtain ⟨b, t, hb, ht, h1, h2⟩ := psp_in_stack_bounds h
  obtain ⟨hp, eb, et⟩ := hst.region _ b t hb ht (by omega)
  obtain ⟨_, _, _, _, _, _, hpart, _⟩ := hl
  obtain ⟨hpl, _, ⟨_, hrk, _⟩, _⟩ := hpart _ hp
  obtain ⟨_, _, _, _, hss, _⟩ := hpl
  refine ⟨by omega, ?_, hrk⟩
  unfold iEnd
  omega

/-- **The frame of a supervisor call the check passed lies apart from any
stretch of the Kernel's RAM**: below its lowest byte or at or above its
end. `lo` and `hi` are the ends of the stretch (the main stack's bytes in
use). -/
theorem svc_frame_apart {l : logic.mpu.Layout NP}
    (hv : logic.mpu.Layout.validate l = ok true) {tables : T} (hst : StackTab ti tables l)
    {k k' : K} {hw hw' : A} {s s' : arch.cm4.plan.ArchState} {psp exc_return : U32}
    (hc : arch.cm4.entry.svc_check_core ki ai ti k hw tables s psp exc_return
      = ok (none, k', hw', s'))
    (he : exc_return &&& 4#u32 ≠ 0#u32) (hp : s.current_partition ≠ 255#u8)
    {lo hi : Int} (hlo : (l.kernel_ram.base.val : Int) ≤ lo)
    (hhi : hi ≤ (iEnd l.kernel_ram : Int)) :
    (psp.val : Int) + 32 ≤ lo ∨ hi ≤ (psp.val : Int) := by
  obtain ⟨r, hr, hwf⟩ := spec_returns (layout_validate_wf l)
  rw [hv] at hr
  have hr := ok_inj hr
  subst hr
  obtain ⟨h1, h2, hd⟩ := frame_in_partition_ram (hwf rfl) hst (svc_check_core_stack hc he hp)
  unfold Disj at hd
  rcases hd with hd | hd
  · left; omega
  · right; omega

/-- The stack regions the tables give lie apart from the stretch `kb..ke`
of addresses (the Kernel's RAM): each ends at or below `kb` or begins at
or above `ke`. Stated of the tables' own numbers, so that a configuration
proves it from its generated `LAYOUT` with no layout of the Kernel's type
(2026-12-06; `stack_apart` in each `Tab/*/Join.lean`). -/
structure StackApart (ti : arch.cm4.entry.Tables T) (tables : T) (kb ke : Nat) : Prop where
  apart : ∀ (p : U8) (b t : U32), ti.stack_bottom tables p = ok b →
    ti.stack_top tables p = ok t → 32 ≤ t.val → t.val ≤ kb ∨ ke ≤ b.val

/-- A validated layout whose stack regions the tables give has them apart
from its Kernel RAM. -/
theorem stack_apart_of_layout {l : logic.mpu.Layout NP}
    (hv : logic.mpu.Layout.validate l = ok true) {tables : T} (hst : StackTab ti tables l) :
    StackApart ti tables l.kernel_ram.base.val (iEnd l.kernel_ram) := by
  obtain ⟨r, hr, hwf⟩ := spec_returns (layout_validate_wf l)
  rw [hv] at hr
  have hr := ok_inj hr
  subst hr
  refine ⟨fun p b t hb ht h32 => ?_⟩
  obtain ⟨hp, eb, et⟩ := hst.region p b t hb ht h32
  obtain ⟨_, _, _, _, _, _, hpart, _⟩ := hwf rfl
  obtain ⟨hpl, _, ⟨_, hrk, _⟩, _⟩ := hpart _ hp
  obtain ⟨_, _, _, _, hss, _⟩ := hpl
  unfold Disj at hrk
  unfold iEnd at hrk ⊢
  rcases hrk with hd | hd
  · left; omega
  · right; omega

/-- **The frame of a supervisor call the check passed lies apart from any
stretch inside `kb..ke`**, by the tables' stack regions alone. -/
theorem svc_frame_apart_tab {tables : T} {kb ke : Nat} (hsa : StackApart ti tables kb ke)
    {k k' : K} {hw hw' : A} {s s' : arch.cm4.plan.ArchState} {psp exc_return : U32}
    (hc : arch.cm4.entry.svc_check_core ki ai ti k hw tables s psp exc_return
      = ok (none, k', hw', s'))
    (he : exc_return &&& 4#u32 ≠ 0#u32) (hp : s.current_partition ≠ 255#u8)
    {lo hi : Int} (hlo : (kb : Int) ≤ lo) (hhi : hi ≤ (ke : Int)) :
    (psp.val : Int) + 32 ≤ lo ∨
      hi ≤ (psp.val : Int) := by
  obtain ⟨b, t, hb, ht, h1, h2⟩ := psp_in_stack_bounds (svc_check_core_stack hc he hp)
  rcases hsa.apart _ b t hb ht (by omega) with h | h
  · left; omega
  · right; omega

set_option maxHeartbeats 1000000 in
/-- **`rsk_svc_entry` with `svc_core`, the frame's place by the tables'
stack regions** (2026-12-06). `svc_stub_world_layout` without a layout of
the Kernel's type: the regions are apart from `kb..ke`, which holds the
main stack's bytes in use. -/
theorem svc_stub_world_tab {kv : K → Arch.KV} {okK : K → Prop} [KSpecD ki kv okK]
    {k k' : K} {hwd hwd' : A} {tables : T}
    {s0 s1 : arch.cm4.plan.ArchState} {hop : U32} {safe : Bool}
    {frame frame' : Array U32 8#usize} {number : U8} (s h : M) {g : Int}
    {ws : List (Nat × Stub.Frame)} {tp : Bool} {kb ke : Nat}
    (hok : okK k) (hai : AI kv k s0 0) (hw : World s0.levels s.mem (s.sp + g) ws tp)
    (he : hwEntry s.lr g tp) (h8 : hasBit s.lr 8 = true)
    (hsa : StackApart ti tables kb ke)
    (hms : (kb : Int) ≤ s.sp - 8 ∧ s.sp + g + framesLen (ws.map Prod.snd) ≤ (ke : Int))
    (hchk : hasBit s.lr 4 = true → ∃ (psp exc_return : U32) (kc kc' : K) (hc hc' : A)
      (sc sc' : arch.cm4.plan.ArchState), (psp.val : Int) = s.psp ∧
      exc_return &&& 4#u32 ≠ 0#u32 ∧ sc.current_partition ≠ 255#u8 ∧
      arch.cm4.entry.svc_check_core ki ai ti kc hc tables sc psp exc_return
        = ok (none, kc', hc', sc'))
    (hc : arch.cm4.entry.svc_core ki ai ti k hwd tables s0 frame number
      = ok ((hop, safe), k', hwd', s1, frame')) :
    okK k' ∧ AI kv k' s1 hop.val ∧
    World s1.levels
      (kentry_after_call (call_svc (svc_to_call s) h ((svc_to_call s).r 0)
        hop.val)).mem (s.sp + g) ws tp ∧
    (hop.val ≠ 0 → World s1.levels
      (kentry_after_call (call_svc (svc_to_call s) h ((svc_to_call s).r 0)
        hop.val)).mem
      (kentry_after_call (call_svc (svc_to_call s) h ((svc_to_call s).r 0)
        hop.val)).sp ws tp) := by
  refine svc_stub_world s h hok hai hw he h8 (fun hb => ?_) hc
  obtain ⟨psp, exc, kc, kc', hc0, hc0', sc, sc', hpsp, hbit, hcp, hchk'⟩ := hchk hb
  have := svc_frame_apart_tab hsa hchk' hbit hcp hms.1 hms.2
  rw [hpsp] at this
  exact this

set_option maxHeartbeats 1000000 in
/-- **`rsk_svc_entry` with `svc_core`, the frame's place by the layout.**
`svc_stub_world` with its premise on a Job's frame replaced by the
Kernel's check, the validated layout and the tables' stack regions. -/
theorem svc_stub_world_layout {kv : K → Arch.KV} {okK : K → Prop} [KSpecD ki kv okK]
    {k k' : K} {hwd hwd' : A} {tables : T}
    {s0 s1 : arch.cm4.plan.ArchState} {hop : U32} {safe : Bool}
    {frame frame' : Array U32 8#usize} {number : U8} (s h : M) {g : Int}
    {ws : List (Nat × Stub.Frame)} {tp : Bool} {l : logic.mpu.Layout NP}
    (hok : okK k) (hai : AI kv k s0 0) (hw : World s0.levels s.mem (s.sp + g) ws tp)
    (he : hwEntry s.lr g tp) (h8 : hasBit s.lr 8 = true)
    (hv : logic.mpu.Layout.validate l = ok true) (hst : StackTab ti tables l)
    (hms : (l.kernel_ram.base.val : Int) ≤ s.sp - 8 ∧
      s.sp + g + framesLen (ws.map Prod.snd) ≤ (iEnd l.kernel_ram : Int))
    (hchk : hasBit s.lr 4 = true → ∃ (psp exc_return : U32) (kc kc' : K) (hc hc' : A)
      (sc sc' : arch.cm4.plan.ArchState), (psp.val : Int) = s.psp ∧
      exc_return &&& 4#u32 ≠ 0#u32 ∧ sc.current_partition ≠ 255#u8 ∧
      arch.cm4.entry.svc_check_core ki ai ti kc hc tables sc psp exc_return
        = ok (none, kc', hc', sc'))
    (hc : arch.cm4.entry.svc_core ki ai ti k hwd tables s0 frame number
      = ok ((hop, safe), k', hwd', s1, frame')) :
    okK k' ∧ AI kv k' s1 hop.val ∧
    World s1.levels
      (kentry_after_call (call_svc (svc_to_call s) h ((svc_to_call s).r 0)
        hop.val)).mem (s.sp + g) ws tp ∧
    (hop.val ≠ 0 → World s1.levels
      (kentry_after_call (call_svc (svc_to_call s) h ((svc_to_call s).r 0)
        hop.val)).mem
      (kentry_after_call (call_svc (svc_to_call s) h ((svc_to_call s).r 0)
        hop.val)).sp ws tp) := by
  refine svc_stub_world s h hok hai hw he h8 (fun hb => ?_) hc
  obtain ⟨psp, exc, kc, kc', hc0, hc0', sc, sc', hpsp, hbit, hcp, hchk'⟩ := hchk hb
  have := svc_frame_apart hv hst hchk' hbit hcp hms.1 hms.2
  rw [hpsp] at this
  exact this

end P18
