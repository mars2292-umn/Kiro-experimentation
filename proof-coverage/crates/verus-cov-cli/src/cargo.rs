//! `cargo verus-cov`: run Verus_Cov on one package of a Cargo workspace
//! (Requirement 24; README, "Crates with dependencies").
//!
//! Verus_Cov runs `verus` on a crate root file, not `cargo verus`, so a
//! package with dependencies needs a command line that names each of them.
//! [`plan`] works it out from `cargo metadata`:
//!
//! - the features each package of the target's normal-dependency graph has,
//!   resolved as Cargo's resolver 2 does for `cargo build -p <target>`:
//!   from the target's own (default and requested) features, through
//!   `dep:`, `dep/feature` and `dep?/feature` entries and each dependency
//!   declaration's `features` and `default-features`;
//! - the features of `vstd` in that graph, which choose the patched Verus
//!   root (`std` → the std root, `alloc` only → the alloc root, neither →
//!   the no-std root): a direct `verus` run takes vstd from its root, and
//!   the proofs can depend on which vstd that is;
//! - the Verus packages (those with a normal dependency on `vstd`) the target
//!   depends on, in dependency order: each is exported with the same root
//!   (`--no-verify --compile --export`) and passed with `--extern` and
//!   `--import`;
//! - the other dependencies, passed with `--extern` to the artifacts of a
//!   `cargo verus check` of the target into a private target directory.
//!
//! The binary (`src/bin/cargo-verus-cov.rs`) runs those steps and then
//! `verus-cov` in the target's directory with the computed arguments and
//! the `CARGO_PKG_*` variables Cargo would set.

use serde::Deserialize;
use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::fmt;
use std::path::{Path, PathBuf};

/// The packages Verus itself provides to a direct `verus` run.
pub const VERUS_PROVIDED: [&str; 4] = [
    "vstd",
    "verus_builtin",
    "verus_builtin_macros",
    "verus_state_machines_macros",
];

/// `cargo metadata --format-version 1`, the parts read here.
#[derive(Debug, Clone, Deserialize)]
pub struct Metadata {
    pub packages: Vec<Package>,
    pub resolve: Option<Resolve>,
    pub workspace_members: Vec<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Package {
    pub id: String,
    pub name: String,
    pub version: String,
    pub manifest_path: PathBuf,
    pub edition: String,
    pub targets: Vec<Target>,
    #[serde(default)]
    pub features: BTreeMap<String, Vec<String>>,
    #[serde(default)]
    pub dependencies: Vec<Dependency>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Target {
    pub name: String,
    pub kind: Vec<String>,
    pub src_path: PathBuf,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Dependency {
    /// The package name.
    pub name: String,
    pub rename: Option<String>,
    /// `null` for a normal dependency, `dev` or `build` otherwise.
    pub kind: Option<String>,
    #[serde(default)]
    pub optional: bool,
    #[serde(default = "yes")]
    pub uses_default_features: bool,
    #[serde(default)]
    pub features: Vec<String>,
}

fn yes() -> bool {
    true
}

#[derive(Debug, Clone, Deserialize)]
pub struct Resolve {
    pub nodes: Vec<Node>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Node {
    pub id: String,
    #[serde(default)]
    pub deps: Vec<NodeDep>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct NodeDep {
    /// The extern crate name (renamed, `-` as `_`).
    pub name: String,
    pub pkg: String,
    #[serde(default)]
    pub dep_kinds: Vec<DepKind>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct DepKind {
    pub kind: Option<String>,
}

impl Package {
    /// The library target.
    pub fn lib(&self) -> Option<&Target> {
        self.targets.iter().find(|t| {
            t.kind
                .iter()
                .any(|k| matches!(k.as_str(), "lib" | "rlib" | "proc-macro"))
        })
    }

    /// The crate name of the library target.
    pub fn crate_name(&self) -> String {
        self.lib()
            .map_or(self.name.as_str(), |t| t.name.as_str())
            .replace('-', "_")
    }

    pub fn is_proc_macro(&self) -> bool {
        self.lib()
            .is_some_and(|t| t.kind.iter().any(|k| k == "proc-macro"))
    }

    pub fn dir(&self) -> &Path {
        self.manifest_path.parent().unwrap_or(Path::new("."))
    }
}

/// Which patched Verus root a crate needs, by the features of `vstd`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VstdRoot {
    /// `std` (the default features): `.tools/verus-cov-patched`.
    Std,
    /// `alloc` without `std`: `build-nostd-root.sh --alloc`.
    Alloc,
    /// Neither: `build-nostd-root.sh`.
    NoStd,
}

/// The kind of crate a Verus crate of the plan is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CrateType {
    Lib,
    Bin,
}

impl CrateType {
    /// The `--crate-type` value.
    pub fn as_str(self) -> &'static str {
        match self {
            CrateType::Lib => "lib",
            CrateType::Bin => "bin",
        }
    }
}

/// One Verus crate of the plan, the target last.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VerusCrate {
    /// The package id (`cargo metadata`). A binary target and its package's
    /// library share it; the library comes first in the plan.
    pub id: String,
    pub package: String,
    pub version: String,
    /// The Cargo target's name (for a binary, `CARGO_BIN_NAME`).
    pub target_name: String,
    pub crate_type: CrateType,
    pub crate_name: String,
    pub dir: PathBuf,
    pub src_path: PathBuf,
    pub edition: String,
    /// `feature="…"` cfgs, sorted.
    pub features: Vec<String>,
    /// Its normal dependencies other than those Verus provides: (extern
    /// name, package id).
    pub deps: Vec<(String, String)>,
}

/// What `cargo verus-cov` runs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Plan {
    pub root: VstdRoot,
    /// The Verus dependencies in dependency order, then the target.
    pub crates: Vec<VerusCrate>,
    /// The ids of the Verus packages among them.
    pub verus_packages: BTreeSet<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PlanError {
    NoResolve,
    NoPackage(String),
    NotVerus(String),
    NoLibrary(String),
    /// The target package has no library and not exactly one binary.
    NoTarget(String),
    NoBinary {
        package: String,
        bin: String,
    },
    UnknownFeature {
        package: String,
        feature: String,
    },
    UnresolvedDependency {
        package: String,
        dependency: String,
    },
    Cycle(String),
}

impl fmt::Display for PlanError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            PlanError::NoResolve => write!(f, "cargo metadata gave no dependency resolution"),
            PlanError::NoPackage(p) => write!(f, "no package named {p} in the workspace"),
            PlanError::NotVerus(p) => {
                write!(
                    f,
                    "package {p} has no normal dependency on vstd: it is not a Verus crate"
                )
            }
            PlanError::NoLibrary(p) => write!(
                f,
                "package {p} has no library target; a Verus dependency must be a library"
            ),
            PlanError::NoTarget(p) => write!(
                f,
                "package {p} has no library target and not exactly one binary; name the \
                 binary with --bin"
            ),
            PlanError::NoBinary { package, bin } => {
                write!(f, "package {package} has no binary target named {bin}")
            }
            PlanError::UnknownFeature { package, feature } => {
                write!(f, "package {package} has no feature {feature}")
            }
            PlanError::UnresolvedDependency {
                package,
                dependency,
            } => write!(
                f,
                "dependency {dependency} of {package} is not in cargo metadata's resolution"
            ),
            PlanError::Cycle(p) => write!(f, "the Verus dependencies of {p} form a cycle"),
        }
    }
}

impl std::error::Error for PlanError {}

/// The plan for `package` with the requested features: on its library, or
/// on the binary `bin` (by default, on its only binary when it has no
/// library).
pub fn plan(
    meta: &Metadata,
    package: &str,
    requested: &[String],
    no_default_features: bool,
    bin: Option<&str>,
) -> Result<Plan, PlanError> {
    let resolve = meta.resolve.as_ref().ok_or(PlanError::NoResolve)?;
    let by_id: BTreeMap<&str, &Package> =
        meta.packages.iter().map(|p| (p.id.as_str(), p)).collect();
    let nodes: BTreeMap<&str, &Node> = resolve.nodes.iter().map(|n| (n.id.as_str(), n)).collect();
    let target = meta
        .packages
        .iter()
        .find(|p| p.name == package && meta.workspace_members.contains(&p.id))
        .ok_or_else(|| PlanError::NoPackage(package.to_string()))?;
    let is_bin = |t: &&Target| t.kind.iter().any(|k| k == "bin");
    let chosen: (CrateType, &Target) = match bin {
        Some(name) => target
            .targets
            .iter()
            .filter(is_bin)
            .find(|t| t.name == name)
            .map(|t| (CrateType::Bin, t))
            .ok_or_else(|| PlanError::NoBinary {
                package: package.to_string(),
                bin: name.to_string(),
            })?,
        None => match target.lib() {
            Some(lib) => (CrateType::Lib, lib),
            None => {
                let bins: Vec<&Target> = target.targets.iter().filter(is_bin).collect();
                match bins.as_slice() {
                    [only] => (CrateType::Bin, *only),
                    _ => return Err(PlanError::NoTarget(package.to_string())),
                }
            }
        },
    };

    // The resolved package of a normal dependency declaration of `p`.
    let resolved = |p: &Package, d: &Dependency| -> Result<String, PlanError> {
        let node = nodes
            .get(p.id.as_str())
            .ok_or_else(|| PlanError::NoPackage(p.name.clone()))?;
        node.deps
            .iter()
            .filter(|x| x.dep_kinds.is_empty() || x.dep_kinds.iter().any(|k| k.kind.is_none()))
            .find(|x| by_id.get(x.pkg.as_str()).is_some_and(|q| q.name == d.name))
            .map(|x| x.pkg.clone())
            .ok_or_else(|| PlanError::UnresolvedDependency {
                package: p.name.clone(),
                dependency: d.name.clone(),
            })
    };

    // Feature resolution over the normal-dependency graph.
    let mut features: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    let mut enabled_deps: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    let mut work: VecDeque<(String, Activation)> = VecDeque::new();
    work.push_back((target.id.clone(), Activation::Package));
    if !no_default_features {
        work.push_back((target.id.clone(), Activation::Feature("default".into())));
    }
    for f in requested {
        work.push_back((target.id.clone(), Activation::Feature(f.clone())));
    }
    let mut seen_packages = BTreeSet::new();
    while let Some((id, act)) = work.pop_front() {
        let p = by_id[id.as_str()];
        let normal = |d: &&Dependency| d.kind.is_none();
        match act {
            Activation::Package => {
                if !seen_packages.insert(id.clone()) {
                    continue;
                }
                features.entry(id.clone()).or_default();
                for d in p.dependencies.iter().filter(normal).filter(|d| !d.optional) {
                    work.push_back((id.clone(), Activation::Dep(d.name.clone())));
                }
            }
            Activation::Dep(name) => {
                if !enabled_deps
                    .entry(id.clone())
                    .or_default()
                    .insert(name.clone())
                {
                    continue;
                }
                for d in p
                    .dependencies
                    .iter()
                    .filter(normal)
                    .filter(|d| d.name == name)
                {
                    let q = resolved(p, d)?;
                    // A proc-macro is built for the host: resolver 2 keeps
                    // its graph's features apart from the target's, and
                    // it is passed as an ordinary artifact.
                    if by_id[q.as_str()].is_proc_macro() {
                        continue;
                    }
                    work.push_back((q.clone(), Activation::Package));
                    if d.uses_default_features {
                        work.push_back((q.clone(), Activation::Feature("default".into())));
                    }
                    for f in &d.features {
                        work.push_back((q.clone(), Activation::Feature(f.clone())));
                    }
                }
            }
            Activation::DepFeature { dep, feature } => {
                for d in p
                    .dependencies
                    .iter()
                    .filter(normal)
                    .filter(|d| d.name == dep)
                {
                    let q = resolved(p, d)?;
                    work.push_back((q, Activation::Feature(feature.clone())));
                }
            }
            Activation::Feature(f) => {
                let set = features.entry(id.clone()).or_default();
                if p.features.contains_key(&f) {
                    if !set.insert(f.clone()) {
                        continue;
                    }
                    for entry in &p.features[&f] {
                        work.extend(feature_entry(p, entry).into_iter().map(|a| (id.clone(), a)));
                    }
                } else if p.dependencies.iter().any(|d| d.optional && d.name == f) {
                    // The implicit feature of an optional dependency.
                    set.insert(f.clone());
                    work.push_back((id.clone(), Activation::Dep(f)));
                } else if f != "default" {
                    return Err(PlanError::UnknownFeature {
                        package: p.name.clone(),
                        feature: f,
                    });
                }
            }
        }
    }

    // The resolved normal dependencies of each activated package.
    let deps_of = |id: &str| -> Result<Vec<(String, String)>, PlanError> {
        let p = by_id[id];
        let enabled = enabled_deps.get(id).cloned().unwrap_or_default();
        let node = nodes[id];
        let mut out = Vec::new();
        for d in p
            .dependencies
            .iter()
            .filter(|d| d.kind.is_none() && enabled.contains(&d.name))
        {
            let q = resolved(p, d)?;
            let extern_name = node
                .deps
                .iter()
                .find(|x| x.pkg == q)
                .map(|x| x.name.clone())
                .unwrap_or_else(|| d.rename.clone().unwrap_or(d.name.clone()).replace('-', "_"));
            out.push((extern_name, q));
        }
        out.sort();
        out.dedup();
        Ok(out)
    };
    let is_verus = |id: &str| -> Result<bool, PlanError> {
        Ok(!VERUS_PROVIDED.contains(&by_id[id].name.as_str())
            && deps_of(id)?
                .iter()
                .any(|(_, q)| by_id[q.as_str()].name == "vstd"))
    };
    if !is_verus(&target.id)? {
        return Err(PlanError::NotVerus(target.name.clone()));
    }

    // vstd's features choose the root.
    let vstd = features
        .iter()
        .find(|(id, _)| by_id[id.as_str()].name == "vstd")
        .map(|(_, f)| f.clone())
        .unwrap_or_default();
    let root = if vstd.contains("std") {
        VstdRoot::Std
    } else if vstd.contains("alloc") {
        VstdRoot::Alloc
    } else {
        VstdRoot::NoStd
    };

    // The Verus packages, dependencies first (depth-first post-order).
    let mut order: Vec<String> = Vec::new();
    let mut state: BTreeMap<String, bool> = BTreeMap::new(); // false: in progress
    fn visit(
        id: &str,
        deps_of: &DepsOf<'_>,
        is_verus: &dyn Fn(&str) -> Result<bool, PlanError>,
        state: &mut BTreeMap<String, bool>,
        order: &mut Vec<String>,
    ) -> Result<(), PlanError> {
        match state.get(id) {
            Some(true) => return Ok(()),
            Some(false) => return Err(PlanError::Cycle(id.to_string())),
            None => {}
        }
        state.insert(id.to_string(), false);
        for (_, q) in deps_of(id)? {
            if is_verus(&q)? {
                visit(&q, deps_of, is_verus, state, order)?;
            }
        }
        state.insert(id.to_string(), true);
        order.push(id.to_string());
        Ok(())
    }
    visit(&target.id, &deps_of, &is_verus, &mut state, &mut order)?;

    let mut crates = Vec::new();
    for id in &order {
        let p = by_id[id.as_str()];
        let deps: Vec<(String, String)> = deps_of(id)?
            .into_iter()
            .filter(|(_, q)| !VERUS_PROVIDED.contains(&by_id[q.as_str()].name.as_str()))
            .collect();
        let entry = |t: &Target, crate_type, crate_name, deps| VerusCrate {
            id: id.clone(),
            package: p.name.clone(),
            version: p.version.clone(),
            target_name: t.name.clone(),
            crate_type,
            crate_name,
            dir: p.dir().to_owned(),
            src_path: t.src_path.clone(),
            edition: p.edition.clone(),
            features: features
                .get(id)
                .map(|s| s.iter().map(|f| format!("feature=\"{f}\"")).collect())
                .unwrap_or_default(),
            deps,
        };
        if *id != target.id || chosen.0 == CrateType::Lib {
            let lib = p
                .lib()
                .ok_or_else(|| PlanError::NoLibrary(p.name.clone()))?;
            crates.push(entry(lib, CrateType::Lib, p.crate_name(), deps));
            continue;
        }
        // A binary uses its package's library, which goes first.
        let mut bin_deps = deps.clone();
        if let Some(lib) = p.lib() {
            bin_deps.push((p.crate_name(), id.clone()));
            bin_deps.sort();
            crates.push(entry(lib, CrateType::Lib, p.crate_name(), deps));
        }
        let bin = chosen.1;
        crates.push(entry(
            bin,
            CrateType::Bin,
            bin.name.replace('-', "_"),
            bin_deps,
        ));
    }
    Ok(Plan {
        root,
        verus_packages: order.iter().cloned().collect(),
        crates,
    })
}

/// The resolved normal dependencies of a package: (extern name, id).
type DepsOf<'a> = dyn Fn(&str) -> Result<Vec<(String, String)>, PlanError> + 'a;

#[derive(Debug, Clone)]
enum Activation {
    Package,
    Dep(String),
    DepFeature { dep: String, feature: String },
    Feature(String),
}

/// The activations of one entry of a `[features]` table.
fn feature_entry(p: &Package, entry: &str) -> Vec<Activation> {
    if let Some(dep) = entry.strip_prefix("dep:") {
        return vec![Activation::Dep(dep.to_string())];
    }
    if let Some((dep, feature)) = entry.split_once('/') {
        let (dep, weak) = match dep.strip_suffix('?') {
            Some(d) => (d, true),
            None => (dep, false),
        };
        let dep = p
            .dependencies
            .iter()
            .find(|d| d.rename.as_deref() == Some(dep) || d.name == dep)
            .map_or(dep.to_string(), |d| d.name.clone());
        let mut out = vec![Activation::DepFeature {
            dep: dep.clone(),
            feature: feature.to_string(),
        }];
        if !weak {
            out.push(Activation::Dep(dep));
        }
        return out;
    }
    vec![Activation::Feature(entry.to_string())]
}

/// The `CARGO_PKG_*` and related variables Cargo sets when it compiles a
/// package, for `env!` in its source.
pub fn cargo_env(
    package: &str,
    crate_name: &str,
    version: &str,
    dir: &Path,
) -> Vec<(String, String)> {
    let core = version.split('+').next().unwrap_or(version);
    let (nums, pre) = core.split_once('-').unwrap_or((core, ""));
    let mut parts = nums.split('.');
    let mut next = || parts.next().unwrap_or("0").to_string();
    vec![
        ("CARGO_PKG_NAME".into(), package.into()),
        ("CARGO_PKG_VERSION".into(), version.into()),
        ("CARGO_PKG_VERSION_MAJOR".into(), next()),
        ("CARGO_PKG_VERSION_MINOR".into(), next()),
        ("CARGO_PKG_VERSION_PATCH".into(), next()),
        ("CARGO_PKG_VERSION_PRE".into(), pre.into()),
        ("CARGO_CRATE_NAME".into(), crate_name.into()),
        ("CARGO_MANIFEST_DIR".into(), dir.display().to_string()),
    ]
}

#[cfg(test)]
mod tests;
