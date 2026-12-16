import Tab.Qemu.WitnessAnalysis
import Tools.CcImageProofs
open Aeneas Aeneas.Std Result ControlFlow Compute

/-! # The Config_Checker accepts this configuration's image (2026-12-16)

The last of the Property 18 theorems takes the Priorities from the
Config_Checker: its `image_is` returned `true` for the bytes of the image
against its expected tables. Here that answer is evaluated for the QEMU
demo (`image_okQ`): the bytes of the generated `RSK_CONFIG_IMAGE`, and the
tables written here by hand (`tablesQ`) from the Task_Model, as the tool
builds them from its JSON. The evaluation is of the compiled function
(`Rta/Compute.lean`). One configuration. No `sorry`. -/

namespace rsk_system
open P18
open rsk_confcheck.image_v (TaskCfg ResourceCfg PartitionCfg)

/-- The tables the Config_Checker expects of this configuration. -/
def tablesQ : rsk_confcheck.image_v.Tables :=
  { tasks := mkv [
      ⟨7#u8, 0#u8, 0#u8, 0#u64, 250000#u64, 250000#u64, 25000#u32, 0#u8, false⟩,
      ⟨6#u8, 0#u8, 1#u8, 0#u64, 500000#u64, 500000#u64, 7500#u32, 0#u8, false⟩,
      ⟨5#u8, 0#u8, 0#u8, 125000#u64, 500000#u64, 500000#u64, 212500#u32, 0#u8, false⟩,
      ⟨2#u8, 1#u8, 0#u8, 0#u64, 1000000#u64, 1000000#u64, 150000#u32, 0#u8, false⟩,
      ⟨4#u8, 1#u8, 1#u8, 0#u64, 375000#u64, 375000#u64, 12500#u32, 0#u8, false⟩,
      ⟨3#u8, 2#u8, 0#u8, 0#u64, 625000#u64, 625000#u64, 20000#u32, 0#u8, true⟩,
      ⟨1#u8, 2#u8, 0#u8, 0#u64, 2500000#u64, 2500000#u64, 12500#u32, 0#u8, false⟩] (by decide),
    resources := mkv [⟨7#u8, 0#u8⟩, ⟨7#u8, 0#u8⟩, ⟨3#u8, 2#u8⟩] (by decide),
    access := mkv [mkv [true, true, false] (by decide), mkv [false, false, false] (by decide),
      mkv [true, true, false] (by decide), mkv [false, false, false] (by decide),
      mkv [false, false, false] (by decide), mkv [false, false, true] (by decide),
      mkv [false, false, true] (by decide)] (by decide),
    partitions := mkv [⟨0#u8, 1#u8, 5#u8, 4#u8, 10#u32⟩, ⟨2#u8, 2#u8, 0#u8, 4#u8, 10#u32⟩,
      ⟨1#u8, 1#u8, 0#u8, 4#u8, 10#u32⟩] (by decide),
    operating_duration := 5000000#u64,
    slot_release := mkv [0#u8, 3#u8, 6#u8, 9#u8, 12#u8, 15#u8, 18#u8] (by decide),
    slot_deadline := mkv [1#u8, 4#u8, 7#u8, 10#u8, 13#u8, 16#u8, 19#u8] (by decide),
    slot_budget := mkv [2#u8, 5#u8, 8#u8, 11#u8, 14#u8, 17#u8, 20#u8] (by decide),
    slot_count := 23#u8 }

/-- The bytes of the generated image. -/
def bytesQ : Slice U8 := Array.to_slice RSK_CONFIG_IMAGE

open rsk_confcheck in
set_option maxHeartbeats 8000000 in
mirror image_v.rd_u8 image_v.rd_flag image_v.rd_u32 image_v.rd_u64 image_v.rd_task
  image_v.rd_partition image_v.rd_bytes_loop.body image_v.rd_bytes_loop image_v.rd_bytes
  image_v.rd_row_loop.body image_v.rd_row_loop image_v.rd_row image_v.rd_tasks_loop.body
  image_v.rd_tasks_loop image_v.rd_tasks image_v.rd_resources_loop.body image_v.rd_resources_loop
  image_v.rd_resources image_v.rd_rows_loop.body image_v.rd_rows_loop image_v.rd_rows
  image_v.rd_partitions_loop.body image_v.rd_partitions_loop image_v.rd_partitions
  image_v.decode_tables image_v.bytes_agree_loop.body image_v.bytes_agree_loop image_v.bytes_agree
  image_v.flags_agree_loop.body image_v.flags_agree_loop image_v.flags_agree image_v.task_agrees
  image_v.tasks_agree_loop.body image_v.tasks_agree_loop image_v.tasks_agree
  image_v.resources_agree_loop.body image_v.resources_agree_loop image_v.resources_agree
  image_v.rows_agree_loop.body image_v.rows_agree_loop image_v.rows_agree
  image_v.partitions_agree_loop.body image_v.partitions_agree_loop image_v.partitions_agree
  image_v.tables_agree image_v.image_is

set_option maxRecDepth 100000 in
/-- **The Config_Checker's comparison answers `true`.** -/
theorem image_okQ : rsk_confcheck.image_v.image_is bytesQ tablesQ = ok true :=
  Agrees.rsk_confcheck.image_v.image_is _ _ _ (by decide +kernel)

theorem image_lenQ : tablesQ.tasks.val.length ≤ 255 := by decide

/-- The bytes are the image of `CONFIG`. -/
theorem image_bytesQ {g} (hg : CONFIG = ok g) : kImage (toK g) = rsk_confcheck.bvs bytesQ.val := by
  obtain ⟨g', hg', hi⟩ := config_image
  cases ok_inj (hg'.symm.trans hg)
  rw [hi]
  simp only [bytesQ, rsk_confcheck.bvs, Array.to_slice, Slice.from_val]

/-- The Analyzer's Tasks have the Priorities of those tables. -/
theorem image_prioQ (k : Nat) (t : rsk_analyzer.terms.TaskIn) (c : TaskCfg)
    (h : tasksQ.val[k]? = some t) (h' : tablesQ.tasks.val[k]? = some c) :
    c.priority.val = t.priority.val := by
  have e : tablesQ.tasks.val.map (fun c => c.priority.val) = tasksQ.val.map fun t => t.priority.val := by
    decide
  have := congrArg (fun l => l[k]?) e
  simpa only [List.getElem?_map, h, h', Option.map_some, Option.some.injEq] using this

end rsk_system
