//! [`plan`] on a hand-written `cargo metadata`.

use super::*;
use serde_json::{Value, json};

fn pkg(name: &str, deps: Value, features: Value) -> Value {
    json!({
        "id": format!("path+file:///w/{name}#0.1.0"),
        "name": name,
        "version": "0.1.0-beta.2",
        "manifest_path": format!("/w/{name}/Cargo.toml"),
        "edition": "2021",
        "targets": [{"name": name, "kind": ["lib"], "src_path": format!("/w/{name}/src/lib.rs")}],
        "features": features,
        "dependencies": deps,
    })
}

fn dep(name: &str, extra: Value) -> Value {
    let mut d = json!({"name": name, "rename": null, "kind": null, "optional": false,
                       "uses_default_features": true, "features": []});
    for (k, v) in extra.as_object().unwrap() {
        d[k] = v.clone();
    }
    d
}

fn id(name: &str) -> String {
    format!("path+file:///w/{name}#0.1.0")
}

fn node(name: &str, deps: &[&str]) -> Value {
    json!({"id": id(name), "deps": deps.iter().map(|d| json!({
        "name": d.replace('-', "_"), "pkg": id(d), "dep_kinds": [{"kind": null}]
    })).collect::<Vec<_>>()})
}

/// `top` (Verus) depends on `mid` (Verus), `plain` and an optional `extra`;
/// `mid` takes vstd with its default features unless `top` asks otherwise;
/// `lean` takes vstd without defaults; `allocy` with `alloc` only.
fn metadata() -> Metadata {
    serde_json::from_value(metadata_value()).unwrap()
}

fn metadata_value() -> Value {
    json!({
        "workspace_members": [id("top"), id("mid"), id("plain"), id("lean"), id("allocy")],
        "packages": [
            pkg("top", json!([
                dep("mid", json!({})),
                dep("plain", json!({})),
                dep("extra", json!({"optional": true})),
                dep("vstd", json!({"uses_default_features": false})),
                dep("verus_builtin", json!({})),
                dep("devonly", json!({"kind": "dev"})),
            ]), json!({"default": ["fast"], "fast": ["mid/quick"], "json": ["dep:extra"]})),
            pkg("mid", json!([dep("vstd", json!({}))]), json!({"quick": []})),
            pkg("plain", json!([]), json!({})),
            pkg("extra", json!([]), json!({})),
            pkg("devonly", json!([]), json!({})),
            pkg("verus_builtin", json!([]), json!({})),
            pkg("vstd", json!([]), json!({"default": ["std"], "std": ["alloc"], "alloc": []})),
            pkg("lean", json!([dep("vstd", json!({"uses_default_features": false}))]), json!({})),
            pkg("allocy", json!([dep("vstd", json!({"uses_default_features": false, "features": ["alloc"]}))]), json!({})),
        ],
        "resolve": {"nodes": [
            node("top", &["mid", "plain", "extra", "vstd", "verus_builtin", "devonly"]),
            node("mid", &["vstd"]),
            node("plain", &[]), node("extra", &[]), node("devonly", &[]),
            node("verus_builtin", &[]), node("vstd", &[]),
            node("lean", &["vstd"]), node("allocy", &["vstd"]),
        ]}
    })
}

fn names(p: &Plan) -> Vec<&str> {
    p.crates.iter().map(|c| c.package.as_str()).collect()
}

#[test]
fn dependencies_first_with_resolved_features() {
    let p = plan(&metadata(), "top", &[], false, None).unwrap();
    assert_eq!(names(&p), ["mid", "top"]);
    // mid takes vstd's defaults, so the graph's vstd has std.
    assert_eq!(p.root, VstdRoot::Std);
    let top = &p.crates[1];
    assert_eq!(top.features, ["feature=\"default\"", "feature=\"fast\""]);
    assert_eq!(p.crates[0].features, ["feature=\"quick\""]);
    // vstd and verus_builtin come from Verus; the dev and the disabled
    // optional dependency are not passed.
    assert_eq!(
        top.deps,
        [
            ("mid".to_string(), id("mid")),
            ("plain".to_string(), id("plain"))
        ]
    );
    assert_eq!(top.src_path, PathBuf::from("/w/top/src/lib.rs"));
    assert_eq!(top.version, "0.1.0-beta.2");
    assert!(p.verus_packages.contains(&id("mid")) && !p.verus_packages.contains(&id("plain")));
}

#[test]
fn features_enable_optional_dependencies_and_defaults_can_be_dropped() {
    let p = plan(&metadata(), "top", &["json".into()], true, None).unwrap();
    let top = p.crates.last().unwrap();
    assert_eq!(top.features, ["feature=\"json\""]);
    assert!(top.deps.iter().any(|(n, _)| n == "extra"));
    // Without `fast`, mid gets no `quick`.
    assert!(p.crates[0].features.is_empty());
}

#[test]
fn vstd_features_choose_the_root() {
    assert_eq!(
        plan(&metadata(), "lean", &[], false, None).unwrap().root,
        VstdRoot::NoStd
    );
    assert_eq!(
        plan(&metadata(), "allocy", &[], false, None).unwrap().root,
        VstdRoot::Alloc
    );
}

/// A proc-macro dependency's own graph does not reach the target's
/// features: `lean` takes vstd without `std`, and its proc-macro `mac`
/// depends on `mid`, which takes vstd with `std`. The root stays the no-std
/// one, `mid` is not exported, and `mac` is an ordinary dependency.
#[test]
fn a_proc_macro_graph_does_not_unify_features() {
    let mut v = serde_json::to_value(metadata_value()).unwrap();
    let mut mac = pkg("mac", json!([dep("mid", json!({}))]), json!({}));
    mac["targets"][0]["kind"] = json!(["proc-macro"]);
    v["packages"].as_array_mut().unwrap().push(mac);
    for p in v["packages"].as_array_mut().unwrap() {
        if p["name"] == "lean" {
            p["dependencies"]
                .as_array_mut()
                .unwrap()
                .push(dep("mac", json!({})));
        }
    }
    for n in v["resolve"]["nodes"].as_array_mut().unwrap() {
        if n["id"] == id("lean") {
            *n = node("lean", &["vstd", "mac"]);
        }
    }
    v["resolve"]["nodes"]
        .as_array_mut()
        .unwrap()
        .push(node("mac", &["mid"]));
    let m: Metadata = serde_json::from_value(v).unwrap();
    let p = plan(&m, "lean", &[], false, None).unwrap();
    assert_eq!(p.root, VstdRoot::NoStd);
    assert_eq!(names(&p), ["lean"]);
    assert!(
        p.crates[0]
            .deps
            .iter()
            .any(|(n, q)| n == "mac" && *q == id("mac"))
    );
}

#[test]
fn refusals() {
    let m = metadata();
    assert_eq!(
        plan(&m, "plain", &[], false, None),
        Err(PlanError::NotVerus("plain".into()))
    );
    assert_eq!(
        plan(&m, "nope", &[], false, None),
        Err(PlanError::NoPackage("nope".into()))
    );
    // A package outside the workspace members is not a target.
    assert_eq!(
        plan(&m, "extra", &[], false, None),
        Err(PlanError::NoPackage("extra".into()))
    );
    assert_eq!(
        plan(&m, "top", &["turbo".into()], false, None),
        Err(PlanError::UnknownFeature {
            package: "top".into(),
            feature: "turbo".into()
        })
    );
    let mut m = metadata();
    m.resolve = None;
    assert_eq!(plan(&m, "top", &[], false, None), Err(PlanError::NoResolve));
}

#[test]
fn cargo_variables() {
    let env: BTreeMap<String, String> =
        cargo_env("top", "top", "1.2.3-rc.1+meta", Path::new("/w/top"))
            .into_iter()
            .collect();
    assert_eq!(env["CARGO_PKG_VERSION_MAJOR"], "1");
    assert_eq!(env["CARGO_PKG_VERSION_MINOR"], "2");
    assert_eq!(env["CARGO_PKG_VERSION_PATCH"], "3");
    assert_eq!(env["CARGO_PKG_VERSION_PRE"], "rc.1");
    assert_eq!(env["CARGO_MANIFEST_DIR"], "/w/top");
}

/// A binary target: named with `--bin`, or the only binary of a package
/// without a library; it gets its package's library, exported first.
#[test]
fn binary_targets() {
    let mut v = metadata_value();
    let bin = |name: &str, pkg: &str| json!({"name": name, "kind": ["bin"], "src_path": format!("/w/{pkg}/src/bin/{name}.rs")});
    // `mid` gets a binary next to its library; `lean` loses its library
    // and gets one binary.
    let packages = v["packages"].as_array_mut().unwrap();
    for p in packages.iter_mut() {
        match p["name"].as_str().unwrap() {
            "mid" => p["targets"]
                .as_array_mut()
                .unwrap()
                .push(bin("mid-tool", "mid")),
            "lean" => p["targets"] = json!([bin("lean-cli", "lean")]),
            _ => {}
        }
    }
    let m: Metadata = serde_json::from_value(v).unwrap();

    let p = plan(&m, "mid", &[], false, Some("mid-tool")).unwrap();
    let kinds: Vec<(&str, CrateType)> = p
        .crates
        .iter()
        .map(|c| (c.crate_name.as_str(), c.crate_type))
        .collect();
    assert_eq!(
        kinds,
        [("mid", CrateType::Lib), ("mid_tool", CrateType::Bin)]
    );
    let tool = p.crates.last().unwrap();
    assert_eq!(tool.target_name, "mid-tool");
    assert_eq!(tool.src_path, Path::new("/w/mid/src/bin/mid-tool.rs"));
    assert!(tool.deps.contains(&("mid".to_string(), id("mid"))));
    // Without --bin a package with a library is run on its library.
    let p = plan(&m, "mid", &[], false, None).unwrap();
    assert_eq!(p.crates.last().unwrap().crate_type, CrateType::Lib);

    let p = plan(&m, "lean", &[], false, None).unwrap();
    let only = p.crates.last().unwrap();
    assert_eq!(
        (only.crate_name.as_str(), only.crate_type),
        ("lean_cli", CrateType::Bin)
    );
    assert!(only.deps.iter().all(|(_, q)| *q != id("lean")));

    assert_eq!(
        plan(&m, "mid", &[], false, Some("nope")),
        Err(PlanError::NoBinary {
            package: "mid".into(),
            bin: "nope".into()
        })
    );
}

/// A package with neither a library nor exactly one binary needs --bin.
#[test]
fn a_package_without_a_library_needs_one_binary() {
    let mut v = metadata_value();
    for p in v["packages"].as_array_mut().unwrap() {
        if p["name"] == "lean" {
            p["targets"] = json!([
                {"name": "a", "kind": ["bin"], "src_path": "/w/lean/src/bin/a.rs"},
                {"name": "b", "kind": ["bin"], "src_path": "/w/lean/src/bin/b.rs"},
            ]);
        }
    }
    let m: Metadata = serde_json::from_value(v).unwrap();
    assert_eq!(
        plan(&m, "lean", &[], false, None),
        Err(PlanError::NoTarget("lean".into()))
    );
    assert!(plan(&m, "lean", &[], false, Some("b")).is_ok());
}
