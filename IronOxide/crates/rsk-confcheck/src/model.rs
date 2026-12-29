//! The Config_Checker's own reading of the Task_Model (R26.1): plain
//! structures filled from the JSON by name, nothing shared with the
//! Generator or the schema crate.

use serde_json::Value;

use vstd::prelude::*;

// The structures stand inside `verus!` since 2026-11-26: `tables_v` builds
// the `CONFIG` tables from a `Model` and is verified against these fields.
// Nothing of them changed.
verus! {

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Region {
    pub base: u64,
    pub size_log2: u8,
    pub srd: u8,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Window {
    pub region: Region,
    pub peripherals: Vec<String>,
    pub read_only: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Partition {
    pub id: String,
    pub level: String,
    pub fault: String,
    pub overrun: String,
    pub deadline_miss: String,
    pub mit_threshold: u64,
    pub stack: u64,
    pub peripherals: Vec<String>,
    /// The pins the Partition declares (R15.8; 2026-12-29).
    pub pins: Vec<String>,
    pub code: Region,
    pub ram: Region,
    /// The declared bytes of the code and of the RAM (`regions.code`,
    /// `regions.ram`) and the usable bytes the model states for their MPU
    /// regions (`mpu.code.usable_bytes`, `mpu.ram.usable_bytes`); read
    /// since 2026-12-06 (the audit of 2026-12-05, finding 55).
    pub code_bytes: u64,
    pub ram_bytes: u64,
    pub code_usable: u64,
    pub ram_usable: u64,
    pub windows: Vec<Window>,
    pub tasks: Vec<String>,
    pub resources: Vec<String>,
    /// R14.10 (2026-12-04): the stop and restart bound as the model states
    /// it: Jobs ended, Resources released, EasyDMA channels stopped,
    /// Endpoint roles re-initialized.
    pub stop_work: [u64; 4],
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Task {
    pub id: String,
    pub partition: String,
    pub priority: u64,
    pub vector: u64,
    pub sporadic: bool,
    pub offset_ticks: u64,
    /// Period (periodic) or MIT (sporadic).
    pub period_ticks: u64,
    pub deadline_ticks: u64,
    pub budget_cycles: u64,
    pub mit_policy: Option<String>,
    pub fpu: bool,
    pub resources: Vec<String>,
    pub nesting_depth: u64,
    pub slot_release: u64,
    pub slot_deadline: u64,
    pub slot_budget: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Resource {
    pub id: String,
    pub partition: String,
    pub ceiling: u64,
    pub accessors: Vec<String>,
}

/// An Endpoint of the Task_Model (task 21.2): what the Kernel's table
/// must say about it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Endpoint {
    pub id: String,
    pub capacity: u64,
    pub payload_bytes: u64,
    /// (task id, arrival releases the Task) per role, in order.
    pub roles: Vec<(String, bool)>,
    /// Per role: the labels it declares a validation function for (R42.4),
    /// `None` for the payload of the plain form.
    pub validated: Vec<Vec<Option<String>>>,
    /// Per role: its name in the Endpoint's declaration.
    pub role_names: Vec<String>,
    /// The Endpoint has a Protocol (its roles' local types are in
    /// `projections`); otherwise it is of the plain form.
    pub protocol: bool,
    /// (role name, its local type as the Task_Model renders it).
    pub projections: Vec<(String, String)>,
    pub storage_offset: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Model {
    pub target: String,
    pub config_checksum: u32,
    pub layout_checksum: u32,
    pub operating_duration_ticks: u64,
    pub kernel_levels: Vec<u64>,
    /// (level, nvic byte)
    pub priority_map: Vec<(u64, u64)>,
    pub lock_stack: u64,
    pub timer_slots: u64,
    pub event_log: u64,
    pub kernel_flash: Region,
    pub shared_code: Region,
    pub kernel_ram: Region,
    /// The usable bytes the model states for the Kernel's flash, the
    /// shared code and the Kernel's RAM, in that order (finding 55).
    pub kernel_usable: [u64; 3],
    /// The Kernel peripheral intervals of the layout (R16.2).
    pub kernel_windows: Vec<Window>,
    pub partitions: Vec<Partition>,
    pub tasks: Vec<Task>,
    pub resources: Vec<Resource>,
    pub endpoints: Vec<Endpoint>,
    /// The fixed PPI channels (docs/pacemaker PM33.1), in the model's order.
    pub ppi: Vec<PpiChannel>,
}

/// One register of a fixed PPI channel as the Task_Model states it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PpiRegister {
    pub peripheral: String,
    pub offset: u64,
    pub address: u64,
}

/// A fixed PPI channel as the Task_Model states it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PpiChannel {
    pub id: String,
    pub channel: u64,
    pub event: PpiRegister,
    pub task: PpiRegister,
    pub fork: Option<PpiRegister>,
}

} // verus!

fn ppi_register(v: &Value, name: &str, at: &str) -> Result<PpiRegister, String> {
    let r = field(v, name, at)?;
    let rat = format!("{at}.{name}");
    let text = str_of(r, "address", &rat)?;
    let address = u64::from_str_radix(text.trim_start_matches("0x"), 16).map_err(|_| format!("{rat}: address `{text}` is not a hexadecimal word"))?;
    Ok(PpiRegister { peripheral: str_of(r, "peripheral", &rat)?, offset: u64_of(r, "offset", &rat)?, address })
}

fn field<'a>(v: &'a Value, name: &str, at: &str) -> Result<&'a Value, String> {
    v.get(name).ok_or_else(|| format!("{at}: missing field `{name}`"))
}

fn u64_of(v: &Value, name: &str, at: &str) -> Result<u64, String> {
    field(v, name, at)?.as_u64().ok_or_else(|| format!("{at}: `{name}` is not an unsigned integer"))
}

fn str_of(v: &Value, name: &str, at: &str) -> Result<String, String> {
    field(v, name, at)?.as_str().map(str::to_string).ok_or_else(|| format!("{at}: `{name}` is not a string"))
}

fn bool_of(v: &Value, name: &str, at: &str) -> Result<bool, String> {
    field(v, name, at)?.as_bool().ok_or_else(|| format!("{at}: `{name}` is not a boolean"))
}

fn strings_of(v: &Value, name: &str, at: &str) -> Result<Vec<String>, String> {
    field(v, name, at)?
        .as_array()
        .ok_or_else(|| format!("{at}: `{name}` is not a list"))?
        .iter()
        .map(|x| x.as_str().map(str::to_string).ok_or_else(|| format!("{at}: `{name}` holds a non-string")))
        .collect()
}

fn region_of(v: &Value, at: &str) -> Result<Region, String> {
    Ok(Region {
        base: u64_of(v, "base", at)?,
        size_log2: u8::try_from(u64_of(v, "size_log2", at)?).map_err(|_| format!("{at}: size_log2 out of range"))?,
        srd: u8::try_from(u64_of(v, "srd", at)?).map_err(|_| format!("{at}: srd out of range"))?,
    })
}

impl Model {
    pub fn parse(json: &Value) -> Result<Model, String> {
        let at = "task_model";
        let schema = str_of(json, "schema", at)?;
        if schema != "rsk-task-model/1" {
            return Err(format!("unsupported Task_Model schema `{schema}` (this checker reads rsk-task-model/1)"));
        }
        let checksum_text = str_of(json, "config_checksum", at)?;
        let config_checksum = u32::from_str_radix(checksum_text.trim_start_matches("0x"), 16)
            .map_err(|_| format!("{at}: config_checksum `{checksum_text}` is not a hexadecimal word"))?;
        let layout_text = str_of(json, "layout_checksum", at)?;
        let layout_checksum = u32::from_str_radix(layout_text.trim_start_matches("0x"), 16)
            .map_err(|_| format!("{at}: layout_checksum `{layout_text}` is not a hexadecimal word"))?;
        let caps = field(json, "capacities", at)?;
        let layout = field(json, "layout", at)?;
        let mut kernel_windows = Vec::new();
        for (w, win) in field(layout, "kernel_windows", "layout")?.as_array().ok_or("layout.kernel_windows is not a list")?.iter().enumerate() {
            let wat = format!("layout.kernel_windows[{w}]");
            kernel_windows.push(Window {
                region: region_of(win, &wat)?,
                peripherals: strings_of(win, "peripherals", &wat)?,
                read_only: bool_of(win, "read_only", &wat)?,
            });
        }
        let mut partitions = Vec::new();
        for (i, p) in field(json, "partitions", at)?.as_array().ok_or("partitions is not a list")?.iter().enumerate() {
            let pat = format!("partitions[{i}]");
            let regions = field(p, "regions", &pat)?;
            let mpu = field(p, "mpu", &pat)?;
            let mut windows = Vec::new();
            for (w, win) in field(mpu, "windows", &pat)?.as_array().ok_or("windows is not a list")?.iter().enumerate() {
                let wat = format!("{pat}.mpu.windows[{w}]");
                windows.push(Window {
                    region: region_of(win, &wat)?,
                    peripherals: strings_of(win, "peripherals", &wat)?,
                    read_only: bool_of(win, "read_only", &wat)?,
                });
            }
            partitions.push(Partition {
                id: str_of(p, "id", &pat)?,
                level: str_of(p, "level", &pat)?,
                fault: str_of(p, "fault", &pat)?,
                overrun: str_of(p, "overrun", &pat)?,
                deadline_miss: str_of(p, "deadline_miss", &pat)?,
                mit_threshold: u64_of(p, "mit_threshold", &pat)?,
                stack: u64_of(regions, "stack", &pat)?,
                peripherals: strings_of(p, "peripherals", &pat)?,
                pins: strings_of(p, "pins", &pat)?,
                code: region_of(field(mpu, "code", &pat)?, &pat)?,
                ram: region_of(field(mpu, "ram", &pat)?, &pat)?,
                code_bytes: u64_of(regions, "code", &pat)?,
                ram_bytes: u64_of(regions, "ram", &pat)?,
                code_usable: u64_of(field(mpu, "code", &pat)?, "usable_bytes", &pat)?,
                ram_usable: u64_of(field(mpu, "ram", &pat)?, "usable_bytes", &pat)?,
                windows,
                tasks: strings_of(p, "tasks", &pat)?,
                resources: strings_of(p, "resources", &pat)?,
                stop_work: {
                    let w = field(p, "stop_work", &pat)?;
                    let wat = format!("{pat}.stop_work");
                    [u64_of(w, "tasks", &wat)?, u64_of(w, "resources", &wat)?, u64_of(w, "dma_channels", &wat)?, u64_of(w, "endpoint_roles", &wat)?]
                },
            });
        }
        // Endpoints (task 21.2): absent from older models, an empty list then.
        let mut ppi = Vec::new();
        for (i, c) in json.get("ppi").and_then(|e| e.as_array()).map(|a| a.as_slice()).unwrap_or(&[]).iter().enumerate() {
            let cat = format!("ppi[{i}]");
            ppi.push(PpiChannel {
                id: str_of(c, "id", &cat)?,
                channel: u64_of(c, "channel", &cat)?,
                event: ppi_register(c, "event", &cat)?,
                task: ppi_register(c, "task", &cat)?,
                fork: match c.get("fork") {
                    Some(_) => Some(ppi_register(c, "fork", &cat)?),
                    None => None,
                },
            });
        }
        let mut endpoints = Vec::new();
        for (i, e) in json.get("endpoints").and_then(|e| e.as_array()).map(|a| a.as_slice()).unwrap_or(&[]).iter().enumerate() {
            let eat = format!("endpoints[{i}]");
            let mut roles = Vec::new();
            let mut validated = Vec::new();
            let mut role_names = Vec::new();
            for (j, r) in e.get("roles").and_then(|r| r.as_array()).map(|a| a.as_slice()).unwrap_or(&[]).iter().enumerate() {
                let rat = format!("{eat}.roles[{j}]");
                roles.push((str_of(r, "task", &rat)?, bool_of(r, "release", &rat)?));
                validated.push(r.get("validate").and_then(|v| v.as_array()).map(|a| a.iter().map(|x| x.get("label").and_then(|l| l.as_str()).map(str::to_string)).collect()).unwrap_or_default());
                role_names.push(r.get("role").and_then(|v| v.as_str()).unwrap_or("").to_string());
            }
            endpoints.push(Endpoint {
                id: str_of(e, "id", &eat)?,
                capacity: u64_of(e, "capacity", &eat)?,
                payload_bytes: u64_of(e, "payload_bytes", &eat)?,
                roles,
                validated,
                role_names,
                protocol: e.get("protocol").is_some_and(|p| !p.is_null()),
                projections: e
                    .get("projections")
                    .and_then(|p| p.as_array())
                    .map(|a| a.iter().filter_map(|p| Some((p.get("role")?.as_str()?.to_string(), p.get("local_type")?.as_str()?.to_string()))).collect())
                    .unwrap_or_default(),
                storage_offset: e.get("storage_offset").and_then(|v| v.as_u64()).unwrap_or(0),
            });
        }
        let mut tasks = Vec::new();
        for (i, t) in field(json, "tasks", at)?.as_array().ok_or("tasks is not a list")?.iter().enumerate() {
            let tat = format!("tasks[{i}]");
            let kind = str_of(t, "kind", &tat)?;
            let sporadic = match kind.as_str() {
                "periodic" => false,
                "sporadic" => true,
                other => return Err(format!("{tat}: unknown kind `{other}`")),
            };
            let slots = field(t, "slots", &tat)?;
            tasks.push(Task {
                id: str_of(t, "id", &tat)?,
                partition: str_of(t, "partition", &tat)?,
                priority: u64_of(t, "priority", &tat)?,
                vector: u64_of(t, "vector", &tat)?,
                sporadic,
                offset_ticks: if sporadic { 0 } else { u64_of(t, "offset_ticks", &tat)? },
                period_ticks: if sporadic { u64_of(t, "mit_ticks", &tat)? } else { u64_of(t, "period_ticks", &tat)? },
                deadline_ticks: u64_of(t, "deadline_ticks", &tat)?,
                budget_cycles: u64_of(t, "budget_cycles", &tat)?,
                // The two policies by name: any other text was read as
                // `defer` by the table builders (audit of 2026-12-03).
                mit_policy: if sporadic {
                    let policy = str_of(t, "mit_policy", &tat)?;
                    if policy != "defer" && policy != "discard" {
                        return Err(format!("{tat}: unknown mit_policy `{policy}`"));
                    }
                    Some(policy)
                } else {
                    None
                },
                fpu: bool_of(t, "fpu", &tat)?,
                resources: strings_of(t, "resources", &tat)?,
                nesting_depth: u64_of(t, "nesting_depth", &tat)?,
                // `null` is the Generator's text for "no release slot" (a
                // Sporadic_Task that discards, R9.4); read as the Kernel's
                // NO_SLOT, which is what `recompute` compares it with.
                slot_release: match slots.get("release") {
                    Some(Value::Null) => crate::image::NO_SLOT as u64,
                    _ => u64_of(slots, "release", &tat)?,
                },
                slot_deadline: u64_of(slots, "deadline", &tat)?,
                slot_budget: u64_of(slots, "budget", &tat)?,
            });
        }
        let mut resources = Vec::new();
        for (i, r) in field(json, "resources", at)?.as_array().ok_or("resources is not a list")?.iter().enumerate() {
            let rat = format!("resources[{i}]");
            resources.push(Resource {
                id: str_of(r, "id", &rat)?,
                partition: str_of(r, "partition", &rat)?,
                ceiling: u64_of(r, "ceiling", &rat)?,
                accessors: strings_of(r, "accessors", &rat)?,
            });
        }
        let mut priority_map = Vec::new();
        for (i, e) in field(json, "priority_map", at)?.as_array().ok_or("priority_map is not a list")?.iter().enumerate() {
            let eat = format!("priority_map[{i}]");
            priority_map.push((u64_of(e, "level", &eat)?, u64_of(e, "nvic", &eat)?));
        }
        let kernel_levels = field(json, "kernel_levels", at)?
            .as_array()
            .ok_or("kernel_levels is not a list")?
            .iter()
            .map(|x| x.as_u64().ok_or_else(|| "kernel_levels holds a non-integer".to_string()))
            .collect::<Result<Vec<_>, _>>()?;
        Ok(Model {
            target: str_of(json, "target", at)?,
            config_checksum,
            layout_checksum,
            operating_duration_ticks: u64_of(json, "operating_duration_ticks", at)?,
            kernel_levels,
            priority_map,
            lock_stack: u64_of(caps, "lock_stack", "capacities")?,
            timer_slots: u64_of(caps, "timer_slots", "capacities")?,
            event_log: u64_of(caps, "event_log", "capacities")?,
            kernel_flash: region_of(field(layout, "kernel_flash", "layout")?, "layout.kernel_flash")?,
            shared_code: region_of(field(layout, "shared_code", "layout")?, "layout.shared_code")?,
            kernel_ram: region_of(field(layout, "kernel_ram", "layout")?, "layout.kernel_ram")?,
            kernel_usable: [
                u64_of(field(layout, "kernel_flash", "layout")?, "usable_bytes", "layout.kernel_flash")?,
                u64_of(field(layout, "shared_code", "layout")?, "usable_bytes", "layout.shared_code")?,
                u64_of(field(layout, "kernel_ram", "layout")?, "usable_bytes", "layout.kernel_ram")?,
            ],
            kernel_windows,
            partitions,
            tasks,
            resources,
            endpoints,
            ppi,
        })
    }

    pub fn task_index(&self, id: &str) -> Option<usize> {
        self.tasks.iter().position(|t| t.id == id)
    }

    pub fn partition_index(&self, id: &str) -> Option<usize> {
        self.partitions.iter().position(|p| p.id == id)
    }
}
