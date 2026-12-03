/-
  The image the Generator's acceptance check is run on, on the code as
  compiled (2026-12-02). `Tools/GenAcceptProofs.lean` proves `accept` of
  five values and left open that those values are what was derived.
  `accept_image` of `rsk_gen::image_v` builds them; here it is, as Aeneas
  extracts it (`Tools/GenAccept.lean`, translated with `accept` since this
  date).

  - `tasks_a_of_spec`, `levels_a_of_spec`, `ppis_a_of_spec`: each loop
    returns, and its vector is the map of a stated row function over the
    derived vector (`taskA`, `levelCode`, `ppiA`).
  - `endpoint_a_of_spec`, `endpoints_a_of_spec`: an Endpoint's row is
    `EndpointIs` of the derived Endpoint (plain form, capacity, the
    roles' Tasks, the validation rows as they are).
  - `accept_image_spec`: `accept_image` returns for every derived
    configuration and its five values are `AcceptImageIs` of it, the
    statement Verus proves (`image_v::accept_image_is`).
  - `accept_on_image`: the two composed, as `generate` calls them: the
    answer is `true` exactly when `Accepted` holds of the derived
    configuration's own fields.

  What this is not: `Generated` is what `derive` returned, and `derive`
  is not proven (`derives_v::derived_ok` validates its result in Verus,
  not here); `own_image` and `own_accept` are not translated. That
  `AcceptImageIs` and `accept_image_is` say the same is by reading. The
  four loops of `accept_image` are functions of their own over the one
  vector each reads since this date: Aeneas refused them inside
  `accept_image` and over the whole `Generated`. Handwritten; no `sorry`.
-/
import Aeneas
import Tools.GenAcceptProofs
open Aeneas Aeneas.Std Result

namespace rsk_gen
open accept_v

/-- A Task's row of the image. -/
def taskA (t : derive.GenTask) : TaskA :=
  { priority := t.priority, partition := t.partition, period := t.period_ticks,
    deadline := t.deadline_ticks, budget := t.budget_cycles }

theorem task_a_of_eq (t : derive.GenTask) : image_v.task_a_of t = ok (taskA t) := rfl

theorem tasks_a_of_spec (src : alloc.vec.Vec derive.GenTask) :
    image_v.tasks_a_of src ⦃ v => v.val = src.val.map taskA ⦄ := by
  unfold image_v.tasks_a_of image_v.tasks_a_of_loop
  apply loop.spec_decr_nat
    (fun (s : alloc.vec.Vec TaskA × Usize) => src.val.length - s.2.val)
    (fun s => s.2.val ≤ src.val.length ∧ s.1.val = (src.val.take s.2.val).map taskA)
  · intro s hs
    obtain ⟨v, i⟩ := s
    obtain ⟨h1, h2⟩ := hs
    dsimp only at h1 h2 ⊢
    unfold image_v.tasks_a_of_loop.body
    by_cases hlt : i.val < src.val.length
    · rw [if_pos (by scalar_tac)]
      step as ⟨ x, hx ⟩
      rw [task_a_of_eq]
      simp only [bind_ok]
      have hvl : v.val.length = i.val := by rw [h2]; simp; omega
      step as ⟨ v1, hv1 ⟩
      step as ⟨ i2, hi2 ⟩
      refine ⟨by scalar_tac, ?_, by scalar_tac⟩
      rw [hi2, List.take_succ_eq_append_getElem hlt, List.map_append, ← h2, hv1, hx]
      rfl
    · rw [if_neg (by scalar_tac)]
      simp only [WP.spec_ok]
      have : i.val = src.val.length := by omega
      rw [this, List.take_length] at h2
      exact h2
  · exact ⟨by scalar_tac, by simp⟩


/-- The code of a Criticality_Level (`image_v::level_code`). -/
def levelCode (l : decl.Level) : U8 :=
  match l with
  | .A => 0#u8 | .B => 1#u8 | .C => 2#u8 | .D => 3#u8 | .E => 4#u8

theorem level_of_eq (l : decl.Level) : image_v.level_of l = ok (levelCode l) := by
  cases l <;> rfl

theorem levels_a_of_spec (src : alloc.vec.Vec derive.GenPartition) :
    image_v.levels_a_of src ⦃ v => v.val = src.val.map (fun p => levelCode p.level) ⦄ := by
  unfold image_v.levels_a_of image_v.levels_a_of_loop
  apply loop.spec_decr_nat
    (fun (s : alloc.vec.Vec U8 × Usize) => src.val.length - s.2.val)
    (fun s => s.2.val ≤ src.val.length ∧ s.1.val = (src.val.take s.2.val).map (fun p => levelCode p.level))
  · intro s hs
    obtain ⟨v, i⟩ := s
    obtain ⟨h1, h2⟩ := hs
    dsimp only at h1 h2 ⊢
    unfold image_v.levels_a_of_loop.body
    by_cases hlt : i.val < src.val.length
    · rw [if_pos (by scalar_tac)]
      step as ⟨ x, hx ⟩
      rw [level_of_eq]
      simp only [bind_ok]
      have hvl : v.val.length = i.val := by rw [h2]; simp; omega
      step as ⟨ v1, hv1 ⟩
      step as ⟨ i2, hi2 ⟩
      refine ⟨by scalar_tac, ?_, by scalar_tac⟩
      rw [hi2, List.take_succ_eq_append_getElem hlt, List.map_append, ← h2, hv1, hx]
      rfl
    · rw [if_neg (by scalar_tac)]
      simp only [WP.spec_ok]
      have : i.val = src.val.length := by omega
      rw [this, List.take_length] at h2
      exact h2
  · exact ⟨by scalar_tac, by simp⟩

/-- The Partition that owns a register's peripheral, or a value that is
no Partition's index (`image_v::owner_of`). -/
def ownerOf (r : derive.GenPpiReg) : Usize :=
  match r.owner with
  | none => core.num.Usize.MAX
  | some x => x

theorem owner_eq (r : derive.GenPpiReg) : image_v.owner r = ok (ownerOf r) := by
  unfold image_v.owner ownerOf
  cases r.owner <;> rfl

/-- A fixed PPI channel's row of the image (`image_v::ppi_is`). -/
def ppiA (c : derive.GenPpi) : PpiA :=
  { channel := c.channel, event_offset := c.event.offset, event_owner := ownerOf c.event,
    task_offset := c.task.offset, task_owner := ownerOf c.task,
    fork := c.fork.isSome,
    fork_offset := match c.fork with | none => 0#u32 | some f => f.offset,
    fork_owner := match c.fork with | none => 0#usize | some f => ownerOf f }

theorem ppi_a_of_eq (c : derive.GenPpi) : image_v.ppi_a_of c = ok (ppiA c) := by
  unfold image_v.ppi_a_of ppiA
  cases hf : c.fork <;> simp [owner_eq]

theorem ppis_a_of_spec (src : alloc.vec.Vec derive.GenPpi) :
    image_v.ppis_a_of src ⦃ v => v.val = src.val.map ppiA ⦄ := by
  unfold image_v.ppis_a_of image_v.ppis_a_of_loop
  apply loop.spec_decr_nat
    (fun (s : alloc.vec.Vec PpiA × Usize) => src.val.length - s.2.val)
    (fun s => s.2.val ≤ src.val.length ∧ s.1.val = (src.val.take s.2.val).map ppiA)
  · intro s hs
    obtain ⟨v, i⟩ := s
    obtain ⟨h1, h2⟩ := hs
    dsimp only at h1 h2 ⊢
    unfold image_v.ppis_a_of_loop.body
    by_cases hlt : i.val < src.val.length
    · rw [if_pos (by scalar_tac)]
      step as ⟨ x, hx ⟩
      rw [ppi_a_of_eq]
      simp only [bind_ok]
      have hvl : v.val.length = i.val := by rw [h2]; simp; omega
      step as ⟨ v1, hv1 ⟩
      step as ⟨ i2, hi2 ⟩
      refine ⟨by scalar_tac, ?_, by scalar_tac⟩
      rw [hi2, List.take_succ_eq_append_getElem hlt, List.map_append, ← h2, hv1, hx]
      rfl
    · rw [if_neg (by scalar_tac)]
      simp only [WP.spec_ok]
      have : i.val = src.val.length := by omega
      rw [this, List.take_length] at h2
      exact h2
  · exact ⟨by scalar_tac, by simp⟩


/-! ## An Endpoint's row -/

theorem ep_roles_spec (e : derive.GenEndpoint) :
    image_v.endpoint_a_of_loop0 e (alloc.vec.Vec.new Usize) 0#usize
      ⦃ r => r.1 = e.protocol ∧ r.2.1 = e.capacity ∧ r.2.2.1 = e.validates ∧
        r.2.2.2.val = e.roles.val.map Prod.snd ⦄ := by
  unfold image_v.endpoint_a_of_loop0
  apply loop.spec_decr_nat
    (fun (s : alloc.vec.Vec Usize × Usize) => e.roles.val.length - s.2.val)
    (fun s => s.2.val ≤ e.roles.val.length ∧ s.1.val = (e.roles.val.take s.2.val).map Prod.snd)
  · intro s hs
    obtain ⟨v, i⟩ := s
    obtain ⟨h1, h2⟩ := hs
    dsimp only at h1 h2 ⊢
    unfold image_v.endpoint_a_of_loop0.body
    simp only [alloc.vec.Vec.len]
    by_cases hlt : i.val < e.roles.val.length
    · rw [if_pos (by scalar_tac)]
      step as ⟨ x, hx ⟩
      have hvl : v.val.length = i.val := by rw [h2]; simp; omega
      step as ⟨ v1, hv1 ⟩
      step as ⟨ i2, hi2 ⟩
      refine ⟨by scalar_tac, ?_, by scalar_tac⟩
      rename_i hxe
      rw [hi2, List.take_succ_eq_append_getElem hlt, List.map_append, ← h2, hv1, ← hxe]
      rfl
    · rw [if_neg (by scalar_tac)]
      simp only [WP.spec_ok]
      have : i.val = e.roles.val.length := by omega
      rw [this, List.take_length] at h2
      simpa using h2
  · exact ⟨by scalar_tac, by simp⟩

theorem ep_row_spec (vs : alloc.vec.Vec (alloc.vec.Vec Bool)) (r : Usize)
    (hr : r.val < vs.val.length) :
    image_v.endpoint_a_of_loop1_loop0 vs r (alloc.vec.Vec.new Bool) 0#usize
      ⦃ row => row = vs.val[r.val] ⦄ := by
  unfold image_v.endpoint_a_of_loop1_loop0
  apply loop.spec_decr_nat
    (fun (s : alloc.vec.Vec Bool × Usize) => (vs.val[r.val]).val.length - s.2.val)
    (fun s => s.2.val ≤ (vs.val[r.val]).val.length ∧ s.1.val = (vs.val[r.val]).val.take s.2.val)
  · intro s hs
    obtain ⟨v, k⟩ := s
    obtain ⟨h1, h2⟩ := hs
    dsimp only at h1 h2 ⊢
    unfold image_v.endpoint_a_of_loop1_loop0.body
    step as ⟨ w, hw ⟩
    simp only [alloc.vec.Vec.len]
    subst hw
    by_cases hlt : k.val < (vs.val[r.val]).val.length
    · rw [if_pos (by scalar_tac)]
      step as ⟨ b, hb ⟩
      have hvl : v.val.length = k.val := by rw [h2]; simp; omega
      step as ⟨ v1, hv1 ⟩
      step as ⟨ k2, hk2 ⟩
      refine ⟨by scalar_tac, ?_, by scalar_tac⟩
      rw [hk2, List.take_succ_eq_append_getElem hlt, ← h2, hv1, ← hb]
    · rw [if_neg (by scalar_tac)]
      simp only [WP.spec_ok]
      have : k.val = (vs.val[r.val]).val.length := by omega
      rw [this, List.take_length] at h2
      exact alloc.vec.Vec.ext _ _ h2
  · exact ⟨by scalar_tac, by simp⟩

theorem ep_rows_spec (vs : alloc.vec.Vec (alloc.vec.Vec Bool)) :
    image_v.endpoint_a_of_loop1 vs 0#usize (alloc.vec.Vec.new (alloc.vec.Vec Bool))
      ⦃ out => out = vs ⦄ := by
  unfold image_v.endpoint_a_of_loop1
  apply loop.spec_decr_nat
    (fun (s : Usize × alloc.vec.Vec (alloc.vec.Vec Bool)) => vs.val.length - s.1.val)
    (fun s => s.1.val ≤ vs.val.length ∧ s.2.val = vs.val.take s.1.val)
  · intro s hs
    obtain ⟨r, v⟩ := s
    obtain ⟨h1, h2⟩ := hs
    dsimp only at h1 h2 ⊢
    unfold image_v.endpoint_a_of_loop1.body
    simp only [alloc.vec.Vec.len]
    by_cases hlt : r.val < vs.val.length
    · rw [if_pos (by scalar_tac)]
      step with (ep_row_spec vs r hlt) as ⟨ row, hrow ⟩
      have hvl : v.val.length = r.val := by rw [h2]; simp; omega
      step as ⟨ v1, hv1 ⟩
      step as ⟨ r2, hr2 ⟩
      refine ⟨by scalar_tac, ?_, by scalar_tac⟩
      rw [hr2, List.take_succ_eq_append_getElem hlt, ← h2, hv1, hrow]
    · rw [if_neg (by scalar_tac)]
      simp only [WP.spec_ok]
      have : r.val = vs.val.length := by omega
      rw [this, List.take_length] at h2
      exact alloc.vec.Vec.ext _ _ h2
  · exact ⟨by scalar_tac, by simp⟩

/-- An Endpoint's row holds what `accept_v::accepted` reads of the derived
Endpoint (`image_v::endpoint_a_is`). -/
def EndpointIs (e : derive.GenEndpoint) (v : EndpointA) : Prop :=
  v.plain = e.protocol.isNone ∧ v.capacity = e.capacity ∧
  v.roles.val = e.roles.val.map Prod.snd ∧ v.validates = e.validates

theorem endpoint_a_of_spec (e : derive.GenEndpoint) :
    image_v.endpoint_a_of e ⦃ v => EndpointIs e v ⦄ := by
  unfold image_v.endpoint_a_of
  step with (ep_roles_spec e) as ⟨ o, c, vs, roles, h1, h2, h3, h4 ⟩
  step with (ep_rows_spec vs) as ⟨ out, hout ⟩
  subst h1 h2 h3 hout
  exact ⟨by cases e.protocol <;> rfl, rfl, h4, rfl⟩


theorem endpoints_a_of_spec (src : alloc.vec.Vec derive.GenEndpoint) :
    image_v.endpoints_a_of src ⦃ v => List.Forall₂ EndpointIs src.val v.val ⦄ := by
  unfold image_v.endpoints_a_of image_v.endpoints_a_of_loop
  apply loop.spec_decr_nat
    (fun (s : alloc.vec.Vec EndpointA × Usize) => src.val.length - s.2.val)
    (fun s => s.2.val ≤ src.val.length ∧ List.Forall₂ EndpointIs (src.val.take s.2.val) s.1.val)
  · intro s hs
    obtain ⟨v, i⟩ := s
    obtain ⟨h1, h2⟩ := hs
    dsimp only at h1 h2 ⊢
    unfold image_v.endpoints_a_of_loop.body
    by_cases hlt : i.val < src.val.length
    · rw [if_pos (by scalar_tac)]
      step as ⟨ x, hx ⟩
      step with (endpoint_a_of_spec x) as ⟨ ea, hea ⟩
      have hvl : v.val.length = i.val := by rw [← h2.length_eq]; simp; omega
      step as ⟨ v1, hv1 ⟩
      step as ⟨ i2, hi2 ⟩
      refine ⟨by scalar_tac, ?_, by scalar_tac⟩
      rw [hi2, List.take_succ_eq_append_getElem hlt, hv1, ← hx]
      exact List.rel_append h2 (List.Forall₂.cons hea List.Forall₂.nil)
    · rw [if_neg (by scalar_tac)]
      simp only [WP.spec_ok]
      have : i.val = src.val.length := by omega
      rw [this, List.take_length] at h2
      exact h2
  · exact ⟨by scalar_tac, by simp⟩

/-! ## The image, and the acceptance check on it -/

/-- The five values are what `accept_v::accepted` reads of the derived
configuration, field for field (`image_v::accept_image_is`). -/
def AcceptImageIs (g : derive.Generated) (tasks : List TaskA) (levels : List U8)
    (endpoints : List EndpointA) (ppi : List PpiA) (limit : Nat) : Prop :=
  tasks = g.tasks.val.map taskA ∧
  levels = g.partitions.val.map (fun p => levelCode p.level) ∧
  List.Forall₂ EndpointIs g.endpoints.val endpoints ∧
  ppi = g.ppi.val.map ppiA ∧
  limit = g.target.ppi_channels.val

/-- **`accept_image`, as compiled, returns for every derived configuration,
and its five values are the image of it.** -/
theorem accept_image_spec (g : derive.Generated) :
    image_v.accept_image g
      ⦃ r => AcceptImageIs g r.1.val r.2.1.val r.2.2.1.val r.2.2.2.1.val r.2.2.2.2.val ⦄ := by
  unfold image_v.accept_image
  step with (tasks_a_of_spec g.tasks) as ⟨ ts, hts ⟩
  step with (levels_a_of_spec g.partitions) as ⟨ ls, hls ⟩
  step with (endpoints_a_of_spec g.endpoints) as ⟨ es, hes ⟩
  step with (ppis_a_of_spec g.ppi) as ⟨ ps, hps ⟩
  step as ⟨ lim, hlim ⟩
  exact ⟨hts, hls, hes, hps, by scalar_tac⟩

/-- **The Generator's numeric acceptance, run on the image of what was
derived, answers `true` exactly when the conditions hold of the derived
configuration's own fields**: the image and the check composed, both as
compiled. -/
theorem accept_on_image (g : derive.Generated) :
    (do
      let r ← image_v.accept_image g
      accept r.1 r.2.1 r.2.2.1 r.2.2.2.1 r.2.2.2.2)
      ⦃ b => ∃ es, List.Forall₂ EndpointIs g.endpoints.val es ∧
        (b = true ↔ Accepted (g.tasks.val.map taskA)
          (g.partitions.val.map (fun p => levelCode p.level)) es (g.ppi.val.map ppiA)
          g.target.ppi_channels.val) ⦄ := by
  step with (accept_image_spec g) as ⟨ r, h ⟩
  obtain ⟨h1, h2, h3, h4, h5⟩ := h
  step with (accept_spec r.1 r.2.1 r.2.2.1 r.2.2.2.1 r.2.2.2.2) as ⟨ b, hb ⟩
  refine ⟨r.2.2.1.val, h3, ?_⟩
  rw [← h1, ← h2, ← h4, ← h5]
  exact hb

end rsk_gen
