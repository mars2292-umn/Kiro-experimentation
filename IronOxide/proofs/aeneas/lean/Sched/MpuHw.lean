import Sched.MpuDrivers
import Sched.LoopInv
import Sched.LayoutIso
import Hw.Model
import Mathlib.Tactic.IntervalCases
open Aeneas Aeneas.Std Result

/-! # The MPU's region registers after the load of a view (2026-12-15)

`drivers::mpu::mpu_load` is the compiled function the Target runs to load
a Partition's view (DD-07); its translation is `Sched/MpuDrivers.lean`.
The register model of `Hw/Model.lean` keeps one value per address, so it
cannot say what the MPU holds: the eight region register pairs are behind
two addresses, and the region number register chooses the pair. Here the
register file has that bank beside it.

- `Bank`, `Bank.write` (Armv7-M B3.5.7 to B3.5.9): a write of MPU_RNR
  sets the region number; a write of MPU_RBAR with VALID sets the region
  number to its REGION field and writes that region's base, without VALID
  it writes the current region's; a write of MPU_RASR writes the current
  region's attributes.
- `MFile`, `mfile`: the register file of `Hw/Model.lean` with the bank,
  both taking every write.
- `Decodes`: the region a register pair describes, field by field as the
  manual defines the two registers: enabled, the size, the
  subregion-disable bits, the unprivileged permission, execute-never, the
  memory type, and the base with the bits below the size ignored.
- `rasr_encode_val`, `rasrW_fields`, `rbar_encode_val`, `pair_decodes`: the
  two encoders against it.
- `mpu_load_holds`: **after the load of a view every one of the eight
  region register pairs decodes to the view's region of that number**, for
  every view whose enabled regions meet the architecture's size and
  alignment rules, whatever the registers held before.

The Kani_Harness `mpu_register_pair_decodes_to_the_region` says the same
of one pair for every region; what is new is the loop, the selection by
number, and the place of the statement: beside the other register drivers,
so that `Sched/OneFile.lean` can join it to the hardware trait. The model
of the MPU's registers is trusted (HW-09). Handwritten; no `sorry`. -/

namespace Hw
open rsk_kernel rsk_kernel.arch.cm4 rsk_kernel.arch.cm4.drivers

abbrev MRegion := rsk_kernel.rsk_logic.logic.mpu.Region
abbrev MView := rsk_kernel.rsk_logic.logic.mpu.View

/-- The MPU's region registers: the region number, and the two registers
of each region. -/
structure Bank where
  rnr : Nat
  rbar : Nat → U32
  rasr : Nat → U32

def RNR : Nat := 0xE000ED98
def RBAR : Nat := 0xE000ED9C
def RASR : Nat := 0xE000EDA0

/-- A word write as the MPU takes it. -/
def Bank.write (b : Bank) (a : Nat) (v : U32) : Bank :=
  if a = RNR then { b with rnr := v.val }
  else if a = RBAR then
    if v.val / 16 % 2 = 1 then
      { b with rnr := v.val % 16, rbar := Function.update b.rbar (v.val % 16) v }
    else { b with rbar := Function.update b.rbar b.rnr v }
  else if a = RASR then { b with rasr := Function.update b.rasr b.rnr v }
  else b

/-- The register file with the MPU's bank. -/
structure MFile where
  rf : RegFile
  bank : Bank

/-- Every write goes to both: a plain register keeps its last value, and
the bank takes the three addresses that are the MPU's. -/
def mfile : drivers.Regs MFile where
  read := fun s a => ok (s.rf.mem a.val, s)
  write := fun s a v => ok ⟨s.rf.write a v, s.bank.write a.val v⟩
  write_u8 := fun s a v =>
    ok { s with rf := { s.rf with prio := Function.update s.rf.prio a.val v } }

theorem bank_other (b : Bank) {a : Nat} (v : U32) (h : a < RNR ∨ RASR < a) : b.write a v = b := by
  unfold Bank.write RNR RBAR RASR at *
  rw [ite_eq_right (by omega), ite_eq_right (by omega), ite_eq_right (by omega)]

/-- The register pair describes the region `r`. -/
def Decodes (rbar rasr : U32) (r : MRegion) : Prop :=
  rasr.bv.getLsbD 0 = r.enabled ∧
  (r.enabled = true →
    (rasr.bv.extractLsb' 1 5).toNat + 1 = r.interval.size_log2.val ∧
    rasr.bv.extractLsb' 8 8 = r.srd.bv ∧
    rasr.bv.extractLsb' 16 6 = (if r.device then 0#6 else 3#6) ∧
    rasr.bv.extractLsb' 24 3 = (if r.write then 3#3 else 2#3) ∧
    rasr.bv.getLsbD 28 = r.xn ∧
    rasr.bv.extractLsb' 6 2 = 0#2 ∧ rasr.bv.extractLsb' 22 2 = 0#2 ∧
    rasr.bv.getLsbD 27 = false ∧ rasr.bv.extractLsb' 29 3 = 0#3 ∧
    rbar.val / 2 ^ r.interval.size_log2.val * 2 ^ r.interval.size_log2.val = r.interval.base.val)

theorem shl32 {x : U32} {i : I32} {m : U32} (k : Nat) (hp : 0 ≤ i.val) (hk : i.toNat = k)
    (h : x <<< i = ok m) : m.bv = x.bv <<< k := by
  simp only [HShiftLeft.hShiftLeft, UScalar.shiftLeft_IScalar, UScalar.shiftLeft] at h
  rw [ite_eq_left (show i.val ≥ 0 from hp)] at h
  by_cases hc : IScalar.toNat i < UScalarTy.U32.numBits
  · rw [ite_eq_left hc] at h
    have h := ok_inj h
    subst h
    rw [← hk]; rfl
  · rw [ite_eq_right hc] at h
    simp at h

/-- The size field: the exponent less one, in five bits. -/
def sz (r : MRegion) : BitVec 32 := BitVec.ofNat 32 ((r.interval.size_log2.val - 1) % 32)

/-- The attribute word, as one expression. -/
def rasrW (r : MRegion) : BitVec 32 :=
  1#32 ||| (sz r <<< 1) ||| (r.srd.bv.setWidth 32 <<< 8) |||
    (if r.device then 0#32 else 0x30000#32) ||| (if r.write then 0x3000000#32 else 0x2000000#32) |||
    (if r.xn then 0x10000000#32 else 0#32)

theorem sat_sub_one (x : U32) : (core.num.U32.saturating_sub x 1#u32).val = x.val - 1 := by
  simp only [core.num.U32.saturating_sub, UScalar.saturating_sub]
  show (BitVec.ofNat 32 (x.val - 1)).toNat = _
  have := x.bv.isLt
  have e : x.bv.toNat = x.val := rfl
  rw [BitVec.toNat_ofNat]; omega

theorem sz_val (r : MRegion) : (core.num.U32.saturating_sub (UScalar.cast .U32 r.interval.size_log2) 1#u32
    &&& 31#u32).bv = sz r := by
  apply BitVec.eq_of_toNat_eq
  have e := sat_sub_one (UScalar.cast .U32 r.interval.size_log2)
  have ec : (UScalar.cast .U32 r.interval.size_log2 : U32).val = r.interval.size_log2.val := by
    scalar_tac
  rw [ec] at e
  have e2 : (core.num.U32.saturating_sub (UScalar.cast .U32 r.interval.size_log2) 1#u32
      &&& 31#u32).bv.toNat = (r.interval.size_log2.val - 1) &&& 31 := by
    rw [← e]; simp
  rw [e2]
  have e3 : (sz r).toNat = (r.interval.size_log2.val - 1) % 32 := by
    unfold sz
    rw [BitVec.toNat_ofNat]
    exact Nat.mod_eq_of_lt (by omega)
  rw [e3]
  exact Nat.and_two_pow_sub_one_eq_mod (r.interval.size_log2.val - 1) 5

theorem or6 {a b c d e f : U32} {a' b' c' d' e' f' : BitVec 32} (ha : a.bv = a') (hb : b.bv = b')
    (hc : c.bv = c') (hd : d.bv = d') (he : e.bv = e') (hf : f.bv = f') :
    (a ||| b ||| c ||| d ||| e ||| f).bv = a' ||| b' ||| c' ||| d' ||| e' ||| f' := by
  subst ha hb hc hd he hf; rfl

theorem rasr_encode_val {r : MRegion} {v : U32} (h : mpu.rasr_encode r = ok v) :
    v.bv = if r.enabled then rasrW r else 0#32 := by
  unfold mpu.rasr_encode at h
  split at h
  · rename_i he
    rw [ite_eq_left he]
    simp only [bind_eq_ok, lift] at h
    obtain ⟨i, hi, i1, hi1, i2, hi2, size, hsz, i3, hi3, srd, hsrd, at_, hat, ap, hap, xn, hxn,
      i4, hi4, i5, hi5, i6, hi6, i7, hi7, h⟩ := h
    cases ok_inj hi; cases ok_inj hi1; cases ok_inj hi2; cases ok_inj hi3
    cases ok_inj hi4; cases ok_inj hi5; cases ok_inj hi6; cases ok_inj hi7; cases ok_inj h
    have e1 := shl32 1 (by decide) (by rfl) hsz
    replace e1 := e1.trans (congrArg (fun z : BitVec 32 => z <<< 1) (sz_val r))
    have e2 := shl32 8 (by decide) (by rfl) hsrd
    have e2' : (UScalar.cast .U32 r.srd : U32).bv = r.srd.bv.setWidth 32 := by rfl
    replace e2 := e2.trans (congrArg (fun z : BitVec 32 => z <<< 8) e2')
    have e3 : at_.bv = if r.device then 0#32 else 0x30000#32 := by
      split at hat
      · rename_i hd; cases ok_inj hat; rw [ite_eq_left hd]; rfl
      · rename_i hd
        rw [shl_1_17, shl_1_16] at hat
        simp only [bind_ok] at hat
        cases ok_inj hat; rw [ite_eq_right hd]; rfl
    have e4 : ap.bv = if r.write then 0x3000000#32 else 0x2000000#32 := by
      split at hap
      · rename_i hd; rw [ite_eq_left hd]; exact (shl32 24 (by decide) (by rfl) hap).trans (by rfl)
      · rename_i hd; rw [ite_eq_right hd]; exact (shl32 24 (by decide) (by rfl) hap).trans (by rfl)
    have e5 : xn.bv = if r.xn then 0x10000000#32 else 0#32 := by
      split at hxn
      · rename_i hd; rw [ite_eq_left hd]; exact (shl32 28 (by decide) (by rfl) hxn).trans (by rfl)
      · rename_i hd; cases ok_inj hxn; rw [ite_eq_right hd]; rfl
    exact or6 rfl e1 e2 e3 e4 e5
  · rename_i he
    rw [ite_eq_right he]
    cases ok_inj h; rfl

/-- A bit of the size field. -/
theorem sz_bit (r : MRegion) (i : Nat) (h : 5 ≤ i) : (sz r).getLsbD i = false := by
  unfold sz
  rw [BitVec.getLsbD_ofNat]
  have h1 : (r.interval.size_log2.val - 1) % 32 < 2 ^ i :=
    Nat.lt_of_lt_of_le (show _ < 2 ^ 5 from Nat.mod_lt _ (Nat.zero_lt_succ 31)) (Nat.pow_le_pow_right Nat.two_pos h)
  rw [Nat.testBit_lt_two_pow h1]; simp

/-- **The attribute word describes the region.** -/
theorem rasrW_fields (r : MRegion) :
    (rasrW r).getLsbD 0 = true ∧ (rasrW r).extractLsb' 1 5 = (sz r).setWidth 5 ∧
    (rasrW r).extractLsb' 8 8 = r.srd.bv ∧
    (rasrW r).extractLsb' 16 6 = (if r.device then 0#6 else 3#6) ∧
    (rasrW r).extractLsb' 24 3 = (if r.write then 3#3 else 2#3) ∧
    (rasrW r).getLsbD 28 = r.xn ∧
    (rasrW r).extractLsb' 6 2 = 0#2 ∧ (rasrW r).extractLsb' 22 2 = 0#2 ∧
    (rasrW r).getLsbD 27 = false ∧ (rasrW r).extractLsb' 29 3 = 0#3 := by
  have hz := sz_bit r
  unfold rasrW
  have hs : ∀ i, 8 ≤ i → r.srd.bv.getLsbD i = false := fun i hi => BitVec.getLsbD_of_ge _ _ hi
  generalize sz r = z at hz
  have hz' : ∀ i (h : i < 32), 5 ≤ i → z[i] = false := fun i h h5 => by
    rw [← BitVec.getLsbD_eq_getElem]; exact hz i h5
  cases r.device <;> cases r.write <;> cases r.xn <;>
    (refine ⟨?_, ?_, ?_, ?_, ?_, ?_, ?_, ?_, ?_, ?_⟩ <;>
     first
      | (simp [hz, hz', hs]; done)
      | (apply BitVec.eq_of_getLsbD_eq
         intro i hi
         interval_cases i <;> simp [hz, hz', hs]))

theorem base_mask (b : BitVec 32) : (b &&& ~~~31#32).toNat = 32 * (b.toNat / 32) := by
  have hlt := b.isLt
  have e : b &&& ~~~31#32 = BitVec.ofNat 32 (2 ^ 5 * (b.toNat / 2 ^ 5)) := by
    apply BitVec.eq_of_getLsbD_eq
    intro j hj
    rw [BitVec.getLsbD_and, BitVec.getLsbD_ofNat, Nat.testBit_two_pow_mul, Nat.testBit_div_two_pow]
    by_cases h5 : 5 ≤ j
    · have : (~~~31#32).getLsbD j = true := by
        interval_cases j <;> first | omega | decide
      rw [this, Bool.and_true, show j - 5 + 5 = j by omega]
      simp [h5, hj, BitVec.getLsbD]
    · have : (~~~31#32).getLsbD j = false := by
        interval_cases j <;> first | omega | decide
      rw [this, Bool.and_false]
      simp [h5]
  rw [e, BitVec.toNat_ofNat]
  omega

/-- **The base word**: for a region number below 16 it is the base with
its low five bits clear, the VALID bit and the number, side by side. -/
theorem rbar_encode_val {n : U32} {r : MRegion} {v : U32} (h : mpu.rbar_encode n r = ok v)
    (hn : n.val < 16) : v.val = 32 * (r.interval.base.val / 32) + 16 + n.val := by
  unfold mpu.rbar_encode at h
  simp only [bind_eq_ok, lift] at h
  obtain ⟨i, hi, i1, hi1, i2, hi2, i3, hi3, i4, hi4, h⟩ := h
  cases ok_inj hi; cases ok_inj hi1; cases ok_inj hi3; cases ok_inj hi4; cases ok_inj h
  have e2 : i2.val = 16 := by
    have e := shl32 4 (by decide) (by rfl) hi2
    show i2.bv.toNat = 16
    rw [show i2.bv = _ from e]; rfl
  have e1 : (r.interval.base &&& ~~~31#u32 : U32).val = 32 * (r.interval.base.val / 32) :=
    base_mask r.interval.base.bv
  have e4 : (n &&& 15#u32 : U32).val = n.val := by
    have e : (n &&& 15#u32 : U32).val = n.val &&& 15 := by simp
    rw [e]
    have := Nat.and_two_pow_sub_one_eq_mod n.val 4
    have h16 : n.val % 2 ^ 4 = n.val := Nat.mod_eq_of_lt (by omega)
    rw [h16] at this
    exact this
  have ev : ((r.interval.base &&& ~~~31#u32) ||| i2 ||| (n &&& 15#u32) : U32).val =
      (32 * (r.interval.base.val / 32) ||| 16) ||| n.val := by
    rw [← e1, ← e2, ← e4]; simp
  rw [ev]
  have a1 := Nat.two_pow_add_eq_or_of_lt (i := 5) (b := 16) (by decide) (r.interval.base.val / 32)
  have a2 := Nat.two_pow_add_eq_or_of_lt (i := 4) (b := n.val) (by omega)
    (2 * (r.interval.base.val / 32) + 1)
  rw [show 32 * (r.interval.base.val / 32) ||| 16 = 32 * (r.interval.base.val / 32) + 16 from a1.symm,
    show 32 * (r.interval.base.val / 32) + 16 = 2 ^ 4 * (2 * (r.interval.base.val / 32) + 1) by omega,
    ← a2]

/-- **The pair the Kernel writes for a region describes it**, and the base
word names the region's number. -/
theorem pair_decodes {n : U32} {r : MRegion} {b a : U32} (hb : mpu.rbar_encode n r = ok b)
    (ha : mpu.rasr_encode r = ok a) (hn : n.val < 8)
    (hr : r.enabled = true → P18.RulesOk r.interval) : Decodes b a r := by
  have ea := rasr_encode_val ha
  by_cases he : r.enabled = true
  · rw [ite_eq_left he] at ea
    obtain ⟨h5, h31, hal, _⟩ := hr he
    obtain ⟨f0, f1, f2, f3, f4, f5, f6, f7, f8, f9⟩ := rasrW_fields r
    have hdvd : 32 ∣ r.interval.base.val :=
      Nat.dvd_trans (Nat.pow_dvd_pow 2 h5) (Nat.dvd_of_mod_eq_zero hal)
    have hv := rbar_encode_val hb (by omega)
    rw [Nat.mul_div_cancel' hdvd] at hv
    refine ⟨by rw [he]; exact (congrArg (fun z : BitVec 32 => z.getLsbD 0) ea).trans f0, fun _ => ?_⟩
    have g : ∀ {β} (F : BitVec 32 → β), F a.bv = F (rasrW r) := fun F => congrArg F ea
    refine ⟨?_, (g (·.extractLsb' 8 8)).trans f2, (g (·.extractLsb' 16 6)).trans f3,
      (g (·.extractLsb' 24 3)).trans f4, (g (·.getLsbD 28)).trans f5,
      (g (·.extractLsb' 6 2)).trans f6, (g (·.extractLsb' 22 2)).trans f7,
      (g (·.getLsbD 27)).trans f8, (g (·.extractLsb' 29 3)).trans f9, ?_⟩
    · rw [(g (·.extractLsb' 1 5)).trans f1]
      unfold sz
      simp only [BitVec.toNat_setWidth, BitVec.toNat_ofNat]
      omega
    · rw [hv]
      obtain ⟨q, hq⟩ := Nat.dvd_of_mod_eq_zero hal
      have hpos : 0 < 2 ^ r.interval.size_log2.val := Nat.two_pow_pos _
      have h32 : 32 ≤ 2 ^ r.interval.size_log2.val := Nat.pow_le_pow_right Nat.two_pos h5
      rw [hq, Nat.add_assoc, Nat.mul_add_div hpos, Nat.div_eq_of_lt (by omega), Nat.add_zero,
        Nat.mul_comm]
  · rw [ite_eq_right he] at ea
    refine ⟨?_, fun h => absurd h he⟩
    have : r.enabled = false := by simpa using he
    rw [this]
    exact (congrArg (fun z : BitVec 32 => z.getLsbD 0) ea).trans (by decide)

/-- What a load of a view leaves of the register file: every register but
the MPU's three. -/
def RfKept (r r' : RegFile) : Prop :=
  r'.enabled = r.enabled ∧ r'.pending = r.pending ∧ r'.inten = r.inten ∧ r'.prio = r.prio ∧
  ∀ a, a < RNR ∨ RASR < a → r'.mem a = r.mem a

theorem RfKept.trans {a b c : RegFile} (h : RfKept a b) (g : RfKept b c) : RfKept a c :=
  ⟨g.1.trans h.1, g.2.1.trans h.2.1, g.2.2.1.trans h.2.2.1, g.2.2.2.1.trans h.2.2.2.1,
    fun x hx => (g.2.2.2.2 x hx).trans (h.2.2.2.2 x hx)⟩

theorem rfkept_write {r : RegFile} {a : U32} (v : U32) (ha : RNR ≤ a.val ∧ a.val ≤ RASR) :
    RfKept r (r.write a v) := by
  unfold RNR RASR at ha
  rw [write_plain r a v (by omega)]
  refine ⟨rfl, rfl, rfl, rfl, fun x hx => ?_⟩
  unfold RNR RASR at hx
  exact Function.update_of_ne (by omega) _ _

theorem a_rnr : mpu.MPU_RNR.val = RNR := by unfold mpu.MPU_RNR; rfl
theorem a_rbar : mpu.MPU_RBAR.val = RBAR := by unfold mpu.MPU_RBAR; rfl
theorem a_rasr : mpu.MPU_RASR.val = RASR := by unfold mpu.MPU_RASR; rfl

/-- The region register pair `j` holds region `j` of the view. -/
def HoldsRegion (b : Bank) (v : MView) (j : Nat) : Prop :=
  Decodes (b.rbar j) (b.rasr j) (v.regions.val[j]!)

/-- **The bank holds the view.** -/
def HoldsView (b : Bank) (v : MView) : Prop := ∀ j, j < 8 → HoldsRegion b v j

/-- The enabled regions of a view meet the architecture's rules. -/
def ViewRules (v : MView) : Prop :=
  ∀ j, j < 8 → (v.regions.val[j]!).enabled = true → P18.RulesOk (v.regions.val[j]!).interval

/-- The four writes for one region, on the bank. -/
theorem region_writes (b : Bank) {i : Nat} {n rb ra : U32} (hn : n.val = i) (hi : i < 8)
    (hv : rb.val / 16 % 2 = 1) (hm : rb.val % 16 = i) :
    (((b.write RNR n).write RASR 0#u32).write RBAR rb).write RASR ra =
      { rnr := i, rbar := Function.update b.rbar i rb, rasr := Function.update b.rasr i ra } := by
  have h1 : ¬ RASR = RNR := by decide
  have h2 : ¬ RASR = RBAR := by decide
  have h3 : ¬ RBAR = RNR := by decide
  simp only [Bank.write, h1, h2, h3, if_true, if_false, hv, hm, hn, Function.update_idem]

set_option maxHeartbeats 1000000 in
/-- **After the load of a view the MPU holds it**, whatever it held
before; and no other register changes. -/
theorem mpu_load_holds {m m' : MFile} {v : MView} (h : mpu.mpu_load mfile m v = ok m') :
    (ViewRules v → HoldsView m'.bank v) ∧ RfKept m.rf m'.rf := by
  unfold mpu.mpu_load mpu.mpu_load_loop at h
  refine P18.loop_inv _
    (fun x : MFile × Usize => x.2.val ≤ 8 ∧
      (ViewRules v → ∀ j, j < x.2.val → HoldsRegion x.1.bank v j) ∧
      RfKept m.rf x.1.rf)
    (fun y : MFile => (ViewRules v → HoldsView y.bank v) ∧ RfKept m.rf y.rf) ?_ ?_ (m, 0#usize) m'
    ⟨Nat.zero_le 8, fun _ j hj => absurd hj (by simp), rfl, rfl, rfl, rfl, fun _ _ => rfl⟩ h
  · rintro ⟨r, i⟩ ⟨r', i'⟩ ⟨hle, hold, hk⟩ hb
    dsimp only at hb hle hold hk ⊢
    unfold mpu.mpu_load_loop.body at hb
    split at hb
    · rename_i hlt
      have h8 : i.val < 8 := by
        have : (rsk_kernel.rsk_logic.logic.mpu.MPU_REGIONS).val = 8 := by
          unfold rsk_kernel.rsk_logic.logic.mpu.MPU_REGIONS; rfl
        scalar_tac
      simp only [bind_eq_ok, lift] at hb
      obtain ⟨g, hg, i1, hi1, r1, hr1, r2, hr2, i2, hi2, i3, hi3, r3, hr3, i4, hi4, r4, hr4, i5,
        hi5, hb⟩ := hb
      cases ok_inj hi1; cases ok_inj hi2
      have en : (UScalar.cast .U32 i : U32).val = i.val := by scalar_tac
      have eg : g = v.regions.val[i.val]! := by
        have := Array.index_usize_spec v.regions i (by simpa using h8)
        rw [hg] at this
        simp only [WP.spec_ok] at this
        rw [this]; simp [h8]
      have e5 : i5.val = i.val + 1 := by
        have := UScalar.add_equiv i 1#usize
        rw [hi5] at this
        simpa using this.2.1
      cases ok_inj hr1; cases ok_inj hr2; cases ok_inj hr3; cases ok_inj hr4
      have hb := ok_inj hb
      simp only [ControlFlow.cont.injEq, Prod.mk.injEq] at hb
      obtain ⟨rfl, rfl⟩ := hb
      have hv := rbar_encode_val hi3 (by omega)
      have hw := region_writes r.bank (n := UScalar.cast .U32 i) (ra := i4) en h8
        (rb := i3) (by omega) (by omega)
      refine ⟨by omega, fun hr j hj => ?_, ?_⟩
      · rw [a_rnr, a_rbar, a_rasr, hw]
        unfold HoldsRegion
        dsimp only
        by_cases hji : j = i.val
        · rw [hji, Function.update_self, Function.update_self, ← eg]
          refine pair_decodes hi3 hi4 (by omega) fun he => ?_
          rw [eg] at he ⊢
          exact hr _ h8 he
        · rw [Function.update_of_ne hji, Function.update_of_ne hji]
          exact hold hr j (by omega)
      · refine (((hk.trans (rfkept_write _ ?_)).trans (rfkept_write _ ?_)).trans
          (rfkept_write _ ?_)).trans (rfkept_write _ ?_) <;>
          simp only [a_rnr, a_rbar, a_rasr] <;> decide
    · simp at hb
  · rintro ⟨r, i⟩ y ⟨hle, hold, hk⟩ hb
    dsimp only at hb hle hold hk
    unfold mpu.mpu_load_loop.body at hb
    split at hb
    · simp only [bind_eq_ok] at hb
      obtain ⟨_, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, hb⟩ := hb
      simp at hb
    · rename_i hlt
      have h8 : 8 ≤ i.val := by
        have : (rsk_kernel.rsk_logic.logic.mpu.MPU_REGIONS).val = 8 := by
          unfold rsk_kernel.rsk_logic.logic.mpu.MPU_REGIONS; rfl
        scalar_tac
      have hb := ok_inj hb
      simp only [ControlFlow.done.injEq] at hb
      subst hb
      exact ⟨fun hr j hj => hold hr j (by omega), hk⟩

/-- **Every view of a validated layout meets the architecture's rules**:
the premise of `mpu_load_holds`, for the views the Kernel has. -/
theorem view_rules_of_layout {NP : Usize} {l : rsk_kernel.rsk_logic.logic.mpu.Layout NP}
    (hl : P18.LWf l) {p : Usize} {v : MView}
    (h : rsk_kernel.rsk_logic.logic.mpu.Layout.view l p = ok v) : ViewRules v := by
  obtain ⟨hp, ha⟩ := P18.view_ok h
  obtain ⟨⟨hsh, _, _⟩, _, _, _, _, _, hpart, _⟩ := hl
  obtain ⟨⟨hc, hrm, _, _, _, hwc, hws, _⟩, _⟩ := hpart p.val hp
  have hpl : l.partitions.val.length = NP.val := l.partitions.property
  rw [← P18.plAt_bang _ _ (by omega)] at hc hrm hwc hws
  intro j hj he
  rcases ha j hj with h0 | ⟨e, _⟩ | ⟨e, _⟩ | ⟨e, _⟩ | ⟨w, hw, e, _⟩
  · rw [he] at h0; exact absurd h0 (by decide)
  · rw [e]; exact hsh
  · rw [e]; exact hc
  · rw [e]; exact hrm
  · have hwl : (l.partitions.val[p.val]!).windows.val.length = 5 :=
      (l.partitions.val[p.val]!).windows.property
    rw [e, P18.ivAt_bang _ _ (by omega)]; exact hws w hw

end Hw
