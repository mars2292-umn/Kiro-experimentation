//! The Task_Model (`rsk-task-model/1`) as serde types (R25.5: the
//! Analyzer parses every document the printer produces into an equal
//! model; the Config_Checker has its own parser, R26.1).

use serde::{Deserialize, Serialize};

pub const SCHEMA: &str = "rsk-task-model/1";

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TaskModel {
    pub schema: String,
    pub profile: Profile,
    pub generator: String,
    pub kernel: String,
    pub target: String,
    pub core_revision: String,
    pub clock: Clock,
    pub config_checksum: String,
    /// CRC-32 of the canonical `LAYOUT` image (R24.1, R26.4).
    pub layout_checksum: String,
    pub operating_duration_ticks: u64,
    pub safe_state: String,
    /// FPDSCR.FZ for every Job's floating-point context (erratum 839676, task 3.4).
    #[serde(default)]
    pub fp_flush_to_zero: bool,
    pub kernel_levels: Vec<u8>,
    pub priority_map: Vec<PriorityMapping>,
    /// R23.5: the top-level values the Generator derives (`kernel_levels`,
    /// `priority_map`), marked as the derived fields of a Task or a
    /// Resource are.
    pub derived: Vec<String>,
    pub capacities: Capacities,
    pub layout: Layout,
    pub partitions: Vec<Partition>,
    pub tasks: Vec<Task>,
    pub resources: Vec<Resource>,
    pub signals: Vec<Signal>,
    pub endpoints: Vec<Endpoint>,
    /// Task 21.5 (R41.4): the declared end-to-end chains.
    #[serde(default)]
    pub chains: Vec<Chain>,
    pub conversions: Vec<Conversion>,
    /// Fixed PPI channels (docs/pacemaker PM33.1); absent when none is declared.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub ppi: Vec<PpiChannel>,
}

/// A fixed PPI channel: one event register triggers one task register and,
/// with a fork, a second one. Written by the Kernel at Init only.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PpiChannel {
    pub id: String,
    /// The channel number (derived: the position in the declaration).
    pub channel: u8,
    pub event: PpiRegister,
    pub task: PpiRegister,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fork: Option<PpiRegister>,
    pub derived: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PpiRegister {
    pub peripheral: String,
    pub offset: u32,
    /// The register's address in hexadecimal with `0x` (derived).
    pub address: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Profile {
    pub version: String,
    pub variant: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Clock {
    pub cpu_hz: u64,
    pub tick_hz: u64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PriorityMapping {
    pub level: u8,
    pub nvic: u8,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Capacities {
    pub lock_stack: u64,
    pub timer_slots: u64,
    pub event_log: u64,
    pub derived: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Region {
    pub base: u32,
    pub size_log2: u8,
    pub srd: u8,
    pub usable_bytes: u32,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Layout {
    pub kernel_flash: Region,
    pub shared_code: Region,
    pub kernel_ram: Region,
    /// The Kernel peripheral intervals (R16.2): the PPB, then the
    /// Kernel-owned peripherals of the Target; no Partition view reaches them.
    pub kernel_windows: Vec<Window>,
    pub derived: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Window {
    pub base: u32,
    pub size_log2: u8,
    pub srd: u8,
    pub peripherals: Vec<String>,
    pub read_only: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PartitionMpu {
    pub code: Region,
    pub ram: Region,
    pub windows: Vec<Window>,
    pub derived: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RegionSizes {
    pub code: u64,
    pub ram: u64,
    pub stack: u64,
    pub init_arena: u64,
}

/// The bound of a Partition's stop or restart (R14.10): at most this many
/// Jobs ended, Resources released, EasyDMA channels stopped and Endpoint
/// roles re-initialized.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StopWork {
    pub tasks: u32,
    pub resources: u32,
    pub dma_channels: u32,
    pub endpoint_roles: u32,
    pub derived: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Partition {
    pub id: String,
    #[serde(rename = "crate")]
    pub krate: String,
    pub level: String,
    pub fault: String,
    pub overrun: String,
    pub deadline_miss: String,
    pub mit_threshold: u32,
    /// R14.10, R24.1 (2026-12-04): the items a stop or a restart of the
    /// Partition can act on.
    pub stop_work: StopWork,
    pub regions: RegionSizes,
    pub peripherals: Vec<String>,
    /// The pins the Partition declares (R15.8), by the Target's names.
    pub pins: Vec<String>,
    pub mpu: PartitionMpu,
    pub tasks: Vec<String>,
    pub resources: Vec<String>,
    pub signals: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, untagged)]
pub enum Source {
    Interrupt { interrupt: String, irq: u16 },
    Signal { signal: String },
    /// A message arriving at the Task's role of an Endpoint (R40.3; task 21.2).
    Endpoint { endpoint: String, role: String },
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Slots {
    pub release: Option<u8>,
    pub deadline: u8,
    pub budget: u8,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Task {
    pub id: String,
    pub core: u8,
    pub partition: String,
    pub priority: u8,
    pub vector: u16,
    pub kind: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub offset_ticks: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub period_ticks: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mit_ticks: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mit_policy: Option<String>,
    pub source: Option<Source>,
    pub deadline_ticks: u64,
    pub budget_cycles: u32,
    pub fpu: bool,
    pub resources: Vec<String>,
    pub raises: Vec<String>,
    /// Task 21.2: `endpoint.role` for each Endpoint role the Task is bound to.
    #[serde(default)]
    pub endpoint_roles: Vec<String>,
    pub nesting_depth: u8,
    pub slots: Slots,
    pub cs_sites: Vec<String>,
    pub entry: String,
    pub derived: Vec<String>,
}

impl Task {
    /// Period of a Periodic_Task or MIT of a Sporadic_Task, in ticks.
    pub fn window_ticks(&self) -> u64 {
        self.period_ticks.or(self.mit_ticks).unwrap_or(0)
    }
    pub fn is_periodic(&self) -> bool {
        self.kind == "periodic"
    }
}

/// The core of a Resource as the Task_Model writes it: a core's number, or
/// a text for a Resource that is not core-local (`"global"`; R27.2). In
/// JSON it is the number or the text itself, as the schema says. A type
/// of this crate since 2026-12-06 (it was a `serde_json::Value`), so that
/// the Analyzer's comparison with core 0 is checked code.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum ResourceCore {
    Number(u64),
    Text(String),
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Resource {
    pub id: String,
    pub core: ResourceCore,
    pub partition: String,
    pub ceiling: u8,
    pub accessors: Vec<String>,
    #[serde(rename = "type")]
    pub ty: String,
    /// R21.1, R25.2 (the audit of 2026-12-05, finding 47): the declared
    /// initialization of the Resource, as the expression of the
    /// declaration. The Generator writes it for every Resource; a model
    /// written before that date has none and reads as the empty text.
    #[serde(default)]
    pub init: String,
    pub derived: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Signal {
    pub id: String,
    pub partition: String,
    pub bound_task: String,
    pub raised_by: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Endpoint {
    pub id: String,
    pub cores: Vec<u8>,
    pub capacity: u32,
    pub k: u32,
    pub ceiling: String,
    pub payload_bytes: u32,
    /// Task 21.2: the payload type as declared, the roles with their Tasks
    /// and arrival-release flags, and the channels' offset in the Kernel's
    /// Endpoint storage.
    #[serde(default)]
    pub payload_type: String,
    /// Task 21.1: the governing Protocol, the Protocol_Checker's bound per
    /// directed channel (R41.1), and each role's projection (R38.3); the
    /// field order is the Generator's (the demo model round-trips).
    #[serde(default)]
    pub protocol: Option<String>,
    /// Task 21.6 (R41.3, A-P8): the Endpoint's rank in the acyclic gating
    /// order (every `after` edge rises in rank); 0 when nothing gates it.
    #[serde(default)]
    pub gating_rank: u32,
    #[serde(default)]
    pub channels: Vec<EndpointChannel>,
    #[serde(default)]
    pub projections: Vec<EndpointProjection>,
    #[serde(default)]
    pub roles: Vec<EndpointRole>,
    #[serde(default)]
    pub storage_offset: u32,
    #[serde(default)]
    pub derived: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EndpointChannel {
    pub from: String,
    pub to: String,
    pub k: u32,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EndpointProjection {
    pub role: String,
    pub local_type: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EndpointRole {
    pub role: String,
    pub task: String,
    pub release: bool,
    /// Task 21.5 (R40.2): the declared operations per Job of the role.
    #[serde(default = "one")]
    pub ops: u32,
    /// Task 21.6 (R41.3, A-P8): the Endpoints whose receives this role's
    /// operations may wait for (emitted before `validate`; the field order
    /// is the Generator's, so the demo model round-trips).
    #[serde(default)]
    pub after: Vec<String>,
    /// Task 21.4 (R42.4): the role's validation functions.
    #[serde(default)]
    pub validate: Vec<Validator>,
}

fn one() -> u32 {
    1
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Validator {
    /// The Protocol label validated, `None` for a plain Endpoint's payload.
    pub label: Option<String>,
    pub function: String,
}

/// An end-to-end chain (task 21.5; R41.4): Tasks in order, each pair
/// connected by the named Endpoint, and the declared deadline.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Chain {
    pub id: String,
    pub hops: Vec<Hop>,
    pub deadline_ticks: u64,
    pub derived: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Hop {
    pub from: String,
    pub to: String,
    pub endpoint: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DeclaredTime {
    pub value: u64,
    pub unit: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Conversion {
    pub item: String,
    pub declared: DeclaredTime,
    pub converted: u64,
    pub unit: String,
}

impl TaskModel {
    pub fn task(&self, id: &str) -> Option<&Task> {
        self.tasks.iter().find(|t| t.id == id)
    }
    pub fn resource(&self, id: &str) -> Option<&Resource> {
        self.resources.iter().find(|r| r.id == id)
    }
    pub fn partition(&self, id: &str) -> Option<&Partition> {
        self.partitions.iter().find(|p| p.id == id)
    }
}
