# Spike 7: source model extraction and trust constructs (OQ-5, OQ-15, OQ-16)

Task 2.7. Verus 0.2026.10.04.426d8b0 (commit `426d8b01e7ffb910a36c15e1f870ff985bb61eef`), Z3 4.16.0, macOS arm64. Every claim is marked **[observed]** (a run in this directory; the evidence file is named) or **[source]** (read in `$VERUS_SRC` at 426d8b0, path:line). `./run.sh` regenerates everything in `evidence/` in about 20 s; bulky output goes to `logs/`.

## What is here

| Path | What |
|---|---|
| `repro/src/` | the reproducer crate: 9 Source_Files plus one cfg'd-out file. Every construct carries an `S7-nn` tag. It covers modules in separate files, `dir/mod.rs` + `dir/inner.rs`, `#[path]`, `include!`, a cfg'd-out `mod`, nested fn items, closures, a local trait with specs and impls, impls of `Clone` (std trait, vstd spec) and `View` (vstd spec trait), and an `external_trait_specification` for a crate trait. It has `external`/`external_body` on fns, impl blocks, a module and a trait impl, and `assume`/`admit` in proof blocks, assert-by, loops, closures and nested fns. It has two `macro_rules!` that expand to assume/admit, and one inside `verus!` that uses `proof!`. It also has `axiom fn`, `broadcast axiom fn`, `uninterp spec fn`, `assume_specification`, `external_fn_specification`, `external_type_specification`, `assume_termination`, `exec_allows_no_decreases_clause`, `loop_isolation(false)`, `truncate`, `rlimit`, `spinoff_prover`, `opaque`, `accept_recursive_types`, `allow_in_spec`, `when_used_as_spec`, `returns`, `default_ensures`, `assume(externals_available_without_declaration)` and an `external_body` const. Finally it covers the attribute syntax (`#[verus_spec]`, `#[verus_verify(external_body)]`, `proof!`), Verus keywords used as identifiers in plain Rust, and a line with a tab and non-ASCII characters before an `assume` (S7-55). |
| `neg/` | ten one-file crates for the cases Verus rejects or that change attribute handling |
| `parser/` | the prototype `s7-parse`: source and a `Cargo.toml.in` template. `run.sh` builds it outside the repo (`S7_BUILD_DIR`, `S7_TARGET_DIR`) with the 1.98.1 toolchain and a path dependency on `$VERUS_SRC/dependencies/syn` |
| `compare.py` | checks the parser's model against Verus's own `--no-cheating` errors and `;; Function-Def` query comments |
| `z3_shim.sh` | a z3 stand-in that reports another version |
| `known_attributes.txt` | the full attribute list at 426d8b0 with a trust column (for task 14.1) |
| `evidence/` | the small files quoted below; `model.json` is the parser's full SourceModel of the reproducer |

## 1. Obtaining the SourceModel without rustc in the Verus_Cov process

### 1.1 A `verus_syn` parse of each Source_File works [observed]

The syn fork is `$VERUS_SRC/dependencies/syn`: crate `verus_syn`, version `0.0.0-2026-09-06-0133`, MIT/Apache-2.0. Its only dependencies are `proc-macro2` (with `span-locations`), `quote` and `unicode-ident`, and it builds offline on stable 1.98.1. Verus already ships a tool that does this: `source/tools/line_count` (the `line_count` binary in the release). It parses each file with `verus_syn::parse_file`, and for each `verus! { .. }` item macro it calls `verus_syn::rejoin_tokens` and then `verus_syn::parse2::<File>` [source: `tools/line_count/src/lib.rs:43,124-140`]. The prototype uses the same two calls.

For every function, `s7-parse` (`parser/src/main.rs`) lists:
- mode, own and inherited attributes, and clause counts;
- assume/admit sites with spans, and macro invocations it cannot see into;
- nested items;
- the Function_Class by Verus's rules, the Missing_Ensures_Flag, and whether the Verus arguments exclude it.

Output for the reproducer is in `evidence/parser_output.txt` (table) and `evidence/model.json` (JSON); it took 0.13 s. On a real Verus workspace on this machine (eight crates, read-only; the largest has 18 files and 913 functions) it took 0.01 to 0.23 s per crate with no parse failure.

Checked against Verus itself (`evidence/compare.txt`):

- **Trust sites.** There are 27 `--no-cheating` errors: 26 in one run, plus one that needs a second run (see 3.3). Every one maps to a parser site or class except the three assume/admit sites that come from `macro_rules!` expansions (1.3). Spans agree to the column, including in the attribute-syntax file, the `include!`d file, the `#[path]` module and the nested fn.
- **Verified set.** The exec/proof functions with a body that the parser classes Verified or Contains_Assume are exactly the functions Verus emits a `;; Function-Def` query for. That holds with no arguments (40 = 40) and for every argument set in section 4.

**Spans.** proc-macro2 columns are 0-based character counts, and the prototype adds 1. They agree with rustc and Verus, which also count Unicode scalar values and count a tab as one column [observed, `evidence/column_unit.txt`]. The `assume` after `<TAB>proof { /* 中é */ ` is at column 19 in the rustc diagnostic, in the VIR log and in the parser; in UTF-8 bytes it would be 22. This settles the unit Verus uses (relevant to D-5), but not the extent of a span. Verus's VIR span of the assume statement is `19:19-19:25` (the keyword), while the parser's is `19:19-19:33` (the whole call). Spike 1 decides which extent the Labeler uses.

### 1.2 Two problems with parsing everything with `verus_syn` [observed]

1. **Plain Rust that `verus_syn` cannot parse.**
   - Outside `verus!`, rustc accepts `ghost`, `tracked`, `exec` and `assume` as identifiers, but the Verus grammar does not, so the whole file fails to parse.
   - `evidence/keyword_identifiers.txt` tests 24 keywords: these four fail; `spec`, `proof`, `requires`, `ensures`, `open`, `is`, `has` and the rest are fine.
   - The prototype falls back to upstream `syn` 2 for the file structure and re-parses each item with `verus_syn` (`repro/src/plain_keywords.rs`; diagnostic kind `parse_fallback`).
   - Code inside `verus!` and in `#[verus_spec]` items must parse with `verus_syn` anyway, because the Verus macros parse it with the same fork.
2. **`#[cfg]` on items.**
   - rustc strips cfg'd-out items before Verus sees them. A syntax walk must evaluate cfg predicates itself, so it needs the exact cfg set: `--cfg` arguments, `feature="..."`, `target_*`, `test`, `verus_keep_ghost`.
   - The prototype evaluates `not`/`all`/`any`, plain names and `key="value"` against the `--cfg` values it is given, and treats `verus_keep_ghost` as set.
   - On the reproducer this matches rustc (`cfg_off.rs`, the `s7_hide_undeclared` item).
   - On the real workspace it skipped 168 items in one crate on `target_arch` and feature predicates it could not know. Whether those skips are right is **unknown** without the real cfg set.

### 1.3 Macro expansions are invisible to a syntax-only Trust_Mapper [observed]

`verus!` does not process `macro_rules!` bodies. A `proof { assume_($e); }` body inside `verus!` does not compile (rustc: "expected struct, variant or union type, found macro `proof`"); the working form is `proof! { assume($e); }` (`repro/src/lib.rs` S7-09).

After expansion, Verus does see the assumes:
- `--no-cheating` reports them at `src/lib.rs:24:9`, `:31:9` and `:42:18`. These are the sites **inside the macro definitions**, not the invocations (`evidence/no_cheating.txt`).
- The VIR log places the expanded `AssertAssume :is_assume true` in the calling function `lib::user_macro_assume`, with span `src/lib.rs:24:9: 24:20 (#69)`, a non-root syntax context (`evidence/vir_macro_assume.txt`).

The parser sees only `my_assume!(x == x)` and emits a Requirement 3.14 diagnostic for each of the three (`evidence/parser_output.txt`). So these three functions are Verified by syntax but Contains_Assume by Verus.

What a syntax mapper can still do:
- `proof!`, `proof_with!` and `proof_decl!` apply the Verus syntax to their input. The prototype parses their tokens as a block and searches them; that is how it finds the assume in the attribute-syntax function S7-51.
- For a `macro_rules!` defined in the crate, it can scan the definition's tokens for `assume`, `assume_`, `admit` and similar. The prototype records these mentions (`macro_rules` in `model.json`). This is a hint, not proof of absence: a macro can build the call from other macros or `$crate` paths.
- Every other macro invocation in a non-external function needs an allow-list (std and vstd macros known not to expand to assume/admit, such as `vec!`, `println!`, `seq!`, `calc!`); otherwise it triggers Requirement 3.14. On the real workspace no non-external function invoked a macro outside the allow-list; all 14 uninspected invocations (`asm!`, `json!`, `cfg!`) were in External or External_Body functions. Code that uses its own macros in verified functions would get one diagnostic per use, and each such function would join the Trusted_Base.

**What Requirement 3.14 therefore implies:** with a syntax-only mapper, every function that invokes a macro outside the allow-list enters the Trusted_Base with an Unsupported_Feature Diagnostic. The "code produced by macro expansion" part of Requirement 3.5 cannot be met, so for syntax-only mapping 3.5 and 3.14 contradict each other. Section 7 proposes a change.

### 1.4 Source_File discovery [observed]

Two methods, both tried:

- **Syntactic** (the prototype). It follows:
  - `mod x;`, resolved to `x.rs` or `x/mod.rs` relative to a mod-rs file's directory, or to `foo/` for a non-mod-rs `foo.rs`;
  - `#[path]`;
  - inline modules, which add a directory level;
  - `include!("...")` with a literal argument;
  - and it evaluates `#[cfg]`.

  This matches rustc on the reproducer. But it depends on cfg (1.2), cannot follow `include!(concat!(..))` or modules declared by macros, and the `#[path]` rules for nested inline modules are subtle.
- **rustc dep-info from the Verus run itself.** Adding `--emit=dep-info=PATH` (or `--emit=dep-info --out-dir DIR`, where the directory must already exist) makes Verus write rustc's dependency file alongside verification.
  - It lists exactly the files rustc read: all nine Source_Files, including the `#[path]` and `include!` targets, and not `cfg_off.rs` (`evidence/main_run.txt`).
  - The SMT log of the run is byte-identical with and without `--emit=dep-info` (`evidence/main_run.txt`: "identical"). It also works with `--no-verify`.
  - Caveats: paths are relative to Verus's working directory. Dep-info also lists non-code files read by `include_str!`/`include_bytes!` (observed in a scratch crate: `src/data.txt` appears), so the Source_Files are the dep-info `.rs` entries that the syntax walk reaches. And `--emit` is an argument Verus_Cov adds (D-9).

### 1.5 The Verus build as the source of the model [observed + source]

What the build offers, from cheapest to most complete:

| Source | Contents | Gaps |
|---|---|---|
| `--output-json` `func-details` | function names in the processed buckets: 92 entries for the reproducer, 67 of this crate plus vstd/core functions the crate uses. No spans, no classes | not a list of verified functions (it includes external_body fns, axioms and `assume_specification` targets); modules are missing under `--verify-*` |
| `--log smt`: `;; Function-Def <name>` comments | the functions whose bodies get a query | names only; spec fns never appear |
| `--no-cheating`, which works with `--no-verify` (same 26 errors, 0.3 s here) | every assume/admit after macro expansion; every external_body, axiom, uninterp, `assume_specification`, `external_fn_specification`, external-trait-spec method, external_body const and `assume_termination` site, with spans | human-readable error text; stops after the first `externals_available_without_declaration` error (3.3); does not report external_body datatypes or `external_type_specification`; says nothing about non-trust structure |
| `--log vir`, with `--no-verify` | every Verus-aware function with mode, `FunctionAttrs` (`is_external_body`, `exec_assume_termination`, ...), requires/ensures, statements with spans, and macro-expanded code with syntax-context marks | an internal S-expression format, not an interface; no External functions (66 functions of this crate are in the log; plain functions are absent); the invocation site of an expansion is not printed |
| a patched Verus (Spike 1's primary driver) | anything rustc and VIR know: the item list with Verus's own External / VerusAware / external_body decision (`rust_verify/src/external.rs` `get_crate_items`), assume sites after expansion with `source_callsite()` spans, imported trait method specs | needs the patch; still no Source_Elements for External functions unless the patch walks HIR for them |

Requirement 5.1 needs Source_Elements of External functions too. Without extra patch work, only the syntax view has them. D-24 also needs the model on verification_failed runs and in the fallback driver. So the Decision recommends the syntax model as the base, dep-info for the file set, and the build's view of assume/admit sites to close the macro gap.

## 2. Verus attributes at 426d8b0 [source]

`rust_verify/src/attributes.rs` `parse_attrs` (line 440) is the single place where attributes are recognized. Its prefixes are:
- `verifier::name[(args)]`: 71 user-facing names;
- `verus::internal(name)`: 40 names, generated by the macros;
- `verus::trusted`;
- `rustc_*`: an allow-list `RUSTC_ATTRS_OK_TO_IGNORE`; any other `rustc_*` attribute is an error.

The syntax macros consume these before rust_verify sees them: `#[trigger]`, `#[via_fn]`, the quantifier inner attributes `#![trigger ..]`, `#![auto]` and `#![all_triggers]`, and the attribute macros `#[verus_spec(..)]` and `#[verus_verify(..)]`. The full list, with source lines and a trust column, is `known_attributes.txt`.

Observed facts about attribute handling (`evidence/negative_cases.txt`):

- An unknown `verifier::` attribute is a Verus **error** ("unrecognized verifier attribute", `attributes.rs:776`), both on an item (n3) and on a statement (n9). Unknown `verus::` attributes are also errors (`attributes.rs:929,935`).
- Old-style `#[verifier(external_body)]` works inside `verus!` (n5: the body is not verified), because the macro rewrites it to `verifier::external_body` (`builtin_macros/src/syntax.rs:4524`). Outside `verus!`, rustc rejects it (n4).
- `#[verifier::external_body]` on a module (n1), an impl block (n2) or a trait (n7) is an error. Only functions, consts and datatypes may carry it (`external.rs:605`, `may_have_external_body`).
- `#[verifier::external]` on one item of a trait impl is an error (n6); on a whole trait impl it is accepted (n8).
- `external_body` on a single trait-impl method is accepted (repro S7-43), although the comment at `external.rs:136` says it is forbidden.
- `#[verus::trusted]` is accepted and has no effect on verification (n10: a correct body verifies). It is a `line_count` marker.

## 3. Trust constructs (OQ-15)

### 3.1 Verus's own list: `--no-cheating` [observed + source]

`--no-cheating` ("Do not allow assume, admit, verifier::external_body, and assume_specification") rejects exactly:
- `AssertAssume { is_assume }`, which covers assume and admit (`vir/src/well_formed.rs:598`);
- every function with `is_external_body` or a proxy: external_body, axiom, uninterp, `assume_specification`, `external_fn_specification`, external-trait-spec methods and external_body consts (`well_formed.rs:1566`);
- `assume_termination` (`well_formed.rs:1220`);
- calls through `externals_available_without_declaration` (`well_formed.rs:464`).

That makes it a free oracle for the Trust_Mapper's tests.

### 3.2 Table: construct -> Function_Class and Trust_Class

"Req" is the requirement text at the time of the spike. "Recommended" marks this spike's proposal where the requirements do not cover the case.

| Construct (tag) | What Verus does | Function_Class | Trust_Class of its Source_Elements | `--no-cheating` |
|---|---|---|---|---|
| `#[verifier::external]` on a fn, inside or outside `verus!` (S7-32, S7-45) | ignores the fn [source: `external.rs`] | External (Req 3.3) | Not_Verified (3.9) | not reported |
| `external` on a module, inherent impl, trait or whole trait impl (S7-49, S7-50, n8) | ignores every nested item; this cannot be undone inside (`external.rs:24-26`) | External | Not_Verified, including the assume in S7-50 | not reported |
| **a plain fn outside `verus!` with no opt-in attribute** (S7-01) | external by default (`external.rs:7`, `VerifState::Default`). The opt-in attributes are `verify`, `external_body`, `external_fn_specification`, `external_type_specification`, `external_trait_specification`, the mode attributes and `verus_macro` (`external.rs:227`). The deprecated `--no-external-by-default` flips the default | External (**Req 3.3 says "marked external"; it must also cover this default**) | Not_Verified | not reported |
| `#[verifier::verify]` outside `verus!` (S7-41) | verified | by body | | |
| `#[verifier::external_body]` on a fn, inherent method or trait-impl method (S7-31, S7-43, S7-44); `#[verus_verify(external_body)]` (S7-51) | header used, body ignored; items nested inside become external (`external.rs:372`) | External_Body (3.4) | requires/ensures Trusted (3.13); body Not_Verified (3.9), including the assume in S7-31 | reported |
| `axiom fn` / `broadcast axiom fn` (S7-12, S7-13) | `verus!` adds `external_body` (`syntax.rs:1363`) | External_Body (**the source has no external_body marking; Req 3.4 should name the keyword**) | ensures Trusted | reported |
| an external_body proof fn used as an axiom (S7-14) | as external_body | External_Body | ensures Trusted | reported |
| `uninterp spec fn` (S7-10) | `verus!` adds `external_body` (`syntax.rs:1370`); nothing is assumed, the fn is just uninterpreted | **Recommended: Verified** (fn without body, Req 3.6). Note that Verus counts it as cheating | none | **reported** |
| `assume_specification[path](..)` (S7-35) | trusted requires/ensures for another fn | **Recommended: External_Body, counted as a function** (Req 3.1 counts only fn items) | requires/ensures Trusted | reported |
| `#[verifier::external_fn_specification] fn` (S7-36) | old form of the above; the body is a proxy call | External_Body | requires/ensures Trusted | reported |
| methods of an `#[verifier::external_trait_specification]` trait (S7-48) | trusted specs for a foreign trait's methods | External_Body | requires/ensures Trusted | reported |
| `#[verifier::external_type_specification]`, external_body struct or enum (S7-33, S7-37) | a trusted type model, or an opaque type | not a function. **Recommended: list them in the Trusted_Base_Section as trusted types** | | not reported |
| external_body const (S7-53) | the value is not checked | not a function. **Recommended: a Trusted_Base item** | | reported |
| `assume(e)` / `admit()` in proof blocks, assert-by, loop bodies, closures or `proof!` (S7-15 to S7-19, S7-51, S7-55) | assumed | Contains_Assume (3.5) | the statement is Trusted (3.8) | reported, one per site |
| assume in a nested fn item (S7-20) | belongs to the nested fn; Verus verifies the nested fn as its own function (`Function-Def lib::outer_with_nested::nested_helper`) | nested fn: Contains_Assume; outer fn: unaffected (3.5) | | reported |
| assume produced by a `macro_rules!` (S7-21 to S7-23) | assumed; the span is at the macro definition | by syntax: Verified + Unsupported_Feature (3.14); with build data: Contains_Assume | Trusted. The site is in the macro definition, which is in a Source_File, so 17.4's `direct` mark applies | reported at the definition |
| `#[verifier::assume_termination]` (S7-30) | termination of an exec fn is assumed | **Recommended: Contains_Assume, with the attribute as a Trusted element** (Req 3 does not cover it) | | reported |
| `#[verifier::assume(externals_available_without_declaration)]` (S7-52) | calls to external fns with no Verus declaration are allowed; Verus calls this unsound (`attributes.rs:394`) | **Recommended: Contains_Assume, with each such call as a Trusted element.** This needs the callee resolved; syntax can only flag the function | | reported per call, and it aborts the run (3.3) |
| `#[verifier::exec_allows_no_decreases_clause]` (S7-27) | exec loops and recursion may diverge: partial correctness, as for any exec fn without decreases | Verified | Checked | not reported |
| `truncate`, `rlimit`, `spinoff_prover`, `loop_isolation(false)`, `opaque`, `accept_recursive_types`, `allow_in_spec`, `returns`, `nonlinear`, `bit_vector`, ... | still checked | no effect | Checked | not reported |
| `#[verifier::when_used_as_spec(f)]` (S7-39) | calls in spec code mean `f`. Verus checks modes and visibility only (`well_formed.rs:1940-1995`), not that the exec fn computes `f` | no effect on the class; an **auditor note** (a spec-meaning alias) | | not reported |
| `-V allow-inline-air` with `inline_air_stmt` | "POTENTIALLY UNSOUND" (`config.rs:431`) | argument level: a candidate for the Requirement 20.2 deny-list | | |
| `--no-lifetime` ("Do not run lifetime checking on proofs"), `--no-erasure-check`, `-V ignore-unexpected-smt`, `--no-external-by-default` | disable checks, or change the external default | argument level: deny-list candidates. If `--no-external-by-default` is allowed, the Trust_Mapper must read it | | |

### 3.3 `externals_available_without_declaration` aborts `--no-cheating` [observed]

With S7-52 present, `--no-cheating` reports only "call via externals_available_without_declaration not allowed" and stops ("aborting due to 1 previous error"). The other 26 errors appear only when that item is cfg'd out with `--cfg s7_hide_undeclared` (`evidence/no_cheating.txt`). As a test oracle, `--no-cheating` therefore needs a rerun when that error appears.

### 3.4 Postcondition forms and trait specs (Requirement 4) [source + observed]

`verus_syn::SignatureSpec` (`dependencies/syn/src/verus.rs:296`) has `prover`, `atomic_spec`, `requires`, `recommends`, `ensures`, `default_ensures`, `returns`, `decreases`, `invariants` (opens_invariants), `unwind` and `with`. Loops also carry `ensures` (`ExprWhile.ensures`, `expr.rs:745`), and closures carry `requires` and `ensures`.

- `returns e` is a postcondition (`result == e`) and must count for the Missing_Ensures_Flag. S7-24 and S7-38 verify with `returns` only.
- `default_ensures` (S7-42) holds only for a type that keeps the trait's default body (`docs/guide/src/traits.md:122-150`). It should count for the default body only, not for implementations that override it.
- A trait method's `ensures` is inherited by every impl: S7-02 `Sq::size` verifies with no clause of its own. An impl may add its own `ensures` where the trait has none (S7-46 `Sq::clone`).
- Specs for traits declared outside the crate come from `#[verifier::external_trait_specification]` traits. Their associated type `ExternalTraitSpecificationFor: path::Trait` names the real trait.
  - vstd has 45 of them in `vstd/std_specs/*.rs`. For example, `ExClone::clone` has no ensures (`clone.rs:7-10`), while `ExPartialEq::eq` has `ensures Self::obeys_eq_spec() ==> r == self.eq_spec(other)` (`cmp.rs:11-20`). vstd also has `assume_specification`s for specific impls.
  - A crate can declare its own (S7-48).
  - The release ships vstd as `vstd.vir` and `libvstd.rlib`, not as source, so a syntax mapper cannot read vstd's trait specs. `trait_spec_unknown` (Req 4.2) is therefore the right syntax answer for `impl Clone for Tri` (S7-46), and the prototype gives it.
  - For a crate-local `external_trait_specification`, Req 4's "declaration in the Target_Crate source" must be read as "the trait or its external_trait_specification". The prototype links them by the last path segment and gives `Tri::get` no flag.
- The prototype links impls to traits by the last path segment only, so two traits with the same name in different modules would be confused. Real resolution needs `use` handling or build data.

## 4. Exclusion by the Verus arguments (Requirement 3.11)

### 4.1 Arguments that exclude functions [source]

From `rust_verify/src/user_filter.rs`:
- `--verify-module M` (repeatable) selects M and its descendants. `--verify-only-module M` selects M only. `--verify-root` selects the root module only (`from_args`, line 35).
- `--verify-function PAT` is allowed only with exactly one `--verify-only-module` or `--verify-root`, and never with `--verify-module` (`config.rs:671-691`).
  - PAT is matched against the module-relative name (`Type::method`, `outer::nested`): exactly, or with `*` at either end.
  - Without `*` and with no exact match, a unique substring match is used; several substring matches are an error (`get_matches`, line 174).
  - The other functions of the module are skipped per query (`verifier.rs:1069`).
- `--no-verify`: nothing is verified.
- `#[verifier::external]` and the external default are not exclusion; they give Function_Class External.

### 4.2 Computing the ExclusionSet [observed]

The prototype re-implements these rules (`Filter` and `match_functions` in `parser/src/main.rs`). `compare.py exclusion` checks its kept set against the `;; Function-Def` comments of `--log smt` for the same arguments (`evidence/compare.txt`, `evidence/exclusion_runs.txt`):

| Arguments | parser | Verus Function-Def |
|---|---|---|
| none | 40 | 40, equal |
| `--verify-root` | 24 | 24, equal |
| `--verify-module dir` | 4 | 4, equal |
| `--verify-only-module dir` | 1 | 1, equal |
| `--verify-root --verify-function loop_assume` | 1 | 1, equal |
| `--verify-root --verify-function '*assume*'` | 6 | 6, equal |
| `--verify-only-module modfile --verify-function size` | pattern error | Verus exits 1: "more than one match found" (4 candidates) |

In the last row the prototype records the pattern error as a diagnostic but still keeps the module's 8 functions, while Verus aborts; a real implementation should treat this case as a Verus argument error.

`--output-json` does not list verified functions: `func-details` contains every function of the processed buckets (see 1.5). Its summary is also unreliable for filtered runs [observed + source]:
- with `--verify-module`, `--verify-root` or `--verify-function`, the `success` key is absent (`main.rs:529-533`);
- with `--verify-only-module`, it reports `"is-verifying-entire-crate": true` and `success`, because `driver.rs:35-39` ignores `verify_only_module`;
- with `--no-verify`, it reports `success: true, verified: 0, is-verifying-entire-crate: true`.

Spike 4 and task 22.1 must not read "entire crate" from that field.

Spec functions never get a `Function-Def` query, so for them the argument rule is the only source. Whether a spec fn's termination or recommends checks run under `--verify-function` for other functions was not tested.

## 5. Versions (OQ-16, Requirement 20)

### 5.1 Verus rejects an unexpected Z3 version, but late [observed + source]

Verus sends `(get-info :version)` to the solver together with the first query and compares the reply with `Z3_VERSION = "4.16.0"` (`cargo-verus-toolchains/src/external_deps.rs:2`, `verifier.rs:1360-1368`, `air/src/smt_verify.rs:177-199`). With `z3_shim.sh` reporting 4.15.9 (`evidence/z3_version_check.txt`):

- a crate with a query: Verus panics ("The verifier expects z3 version \"4.16.0\", found version \"4.15.9\"") and exits 134 (SIGABRT), with **empty stdout even with `--output-json`**;
- with `-V no-solver-version-check`: it verifies normally (exit 0);
- with `--no-verify`, and for a crate with only a spec fn (no query): exit 0, with no check at all;
- with z3 missing (`VERUS_Z3_PATH=/nonexistent/z3`): exit 128, "could not execute z3 process".

So the CLI must check the Z3 version itself before running Verus (Req 20.5), the same way Verus does: send `(get-info :version)` to the z3 that Verus will use and compare the `(:version "...")` reply. The release's z3 replies `(:version "4.16.0")`; `z3 --version` prints `Z3 version 4.16.0 - 64 bit`.

Verus finds z3 in this order:
1. `VERUS_Z3_PATH`, if set;
2. otherwise `z3` next to the `verus` executable (the launcher sets `VERUS_Z3_PATH` to it, `verus/src/main.rs:210-224`);
3. otherwise `z3` on `PATH` (`air/src/smt_process.rs:23-31`).

Verus_Cov must resolve z3 the same way, pass the same `VERUS_Z3_PATH` to Verus, and use the same binary for its own Checks. `-V no-solver-version-check` should go on the deny-list (D-22), or at least be recorded, because it lets Verus run with a z3 the version lists do not cover.

### 5.2 Verus version detection [observed]

`verus --version --output-json` prints `{"verus": {"version": "0.2026.10.04.426d8b0", "commit": "426d8b01...", "toolchain": ..., "platform": ..., "profile": "release"}}` (`evidence/versions.txt`). `version` and `commit` are the fields to match. The same block appears in every `--output-json` result (key `verus`), so a run can confirm the version it actually used.

### 5.3 Stability across releases: unknown

`$VERUS_SRC` is a shallow clone (one commit), so the history could not be read. Within 426d8b0 there are signs of churn:
- commented-out `TODO(main_new)` code in `attributes.rs:100-151` (the old `#[verifier(..)]` path moved into the macro);
- a stale comment in `external.rs:136`;
- a deprecation warning saying that uninterpreted spec fns without `uninterp` "will become a hard error".

The attribute list, the `SignatureSpec` fields and the `verus_syn` grammar are all tied to the Verus commit. So the Trust_Mapper's `verus_syn` dependency must be pinned to the same commit as the supported Verus, and each new Verus version needs the known-attribute list regenerated. That list is mechanical to extract from `parse_attrs`.

## 6. Unknowns

- Whether the syntactic cfg evaluation is correct on real crates (1.2). It needs the real cfg set, which a `cargo verus` run passes to rustc and Verus_Cov does not see unless it reads it from the command line.
- `cargo verus` was not tried: whether its dep-info (cargo writes one per crate under `target/`) is usable directly, and how Verus_Cov would learn the crate root and cfg set from it.
- The patched-build route for macro-expanded assume sites (`source_callsite()` spans, function attribution) was read from the VIR log, not implemented. It belongs to Spike 1 / task 22.6.
- Name resolution for trait linkage beyond the last path segment.
- Whether spec-fn checks (termination, recommends) belong to the ExclusionSet under `--verify-function`.
- Compatibility with other Verus releases (5.3).
- Item-level macros (`struct_with_invariants!`, `tokenized_state_machine!`, user item macros) define functions the syntax model cannot see. The prototype emits a diagnostic for them, but none were in the reproducer.

## 7. Where the spec is wrong or incomplete for this commit

1. **Req 3.3** ("marked external"): Verus treats every item outside `verus!` without an opt-in attribute as external. Add this default, `external_derive` and `--no-external-by-default`.
2. **Req 3.4** ("marked external_body ... on an enclosing module, impl block, or trait"): Verus rejects external_body on modules, impl blocks and traits, so that clause is vacuous. The criterion should instead name the forms that act as external_body without the attribute: the `axiom` keyword, `assume_specification`, `external_fn_specification`, methods of `external_trait_specification` traits, and `#[verus_verify(external_body)]`. Items nested in an external_body function are External.
3. **Req 3.1**: `assume_specification` declarations are not fn items but carry trusted specs. External_body consts and datatypes and `external_type_specification` are trusted but are not functions. Decide where they go (recommendation in 3.2).
4. **Req 3.5 vs 3.14** ("code produced by macro expansion"): a syntax-only mapper cannot inspect expansions (1.3). Either:
   - (a) drop "and code produced by macro expansion" from 3.5 and rely on 3.14 plus a documented macro allow-list; or
   - (b) widen Req 3.2 from "source syntax and attributes" to "source syntax, attributes, and Verus's front-end output (before any solver query)", so the build's post-expansion assume/admit sites can be used.

   Both keep 3.2's purpose (no dependence on Checks or verification results). Recommendation: (b).
5. **Req 3.12**: at the pinned version, every unknown `verifier::`/`verus::` attribute is already a Verus error, so the criterion only fires when the known list lags Verus, that is, on an unsupported version. Keep it as a guard; the list must be regenerated for each Verus version.
6. **Trust constructs that Req 3 does not mention**: `assume_termination`, `assume(externals_available_without_declaration)`, `uninterp` (Verus counts it as cheating) and `when_used_as_spec` (an auditor note). See table 3.2.
7. **Req 4**: `returns` counts as a postcondition; `default_ensures` counts only for the default body; "trait method declaration in the Target_Crate source" should include a crate-local `external_trait_specification`.
8. **D-18**: the current choice matches Verus and stands. Nested fn items are verified as separate functions, each with its own `Function-Def` query; closures are part of the enclosing function's query and have no `Function-Def` of their own.
9. **D-17 / Req 17.4**: an assume produced by a crate `macro_rules!` has its Verus span in the macro definition, which is in a Source_File. So 17.4's "direct" mark applies to the definition site, as D-17 currently chooses.
10. **D-5**: Verus and rustc count columns in Unicode scalar values, with a tab as one column (1.1). Choosing that unit avoids converting Verus's spans.
11. **Req 20.5/20.6**: Verus's own check is late and lazy (5.1), so the CLI's check before any Check is necessary, and the version must be read from the same z3 that Verus resolves.

## Decision

**SourceModel extraction method.** Recommended for task 22.4:
1. **Source_File set.** Take it from rustc dep-info of the normal Verus run, by adding `--emit=dep-info=<path>` to the Verus arguments. This is an added argument; record it under D-9. Keep the `.rs` entries that the syntax walk reaches, and diagnose the others.
2. **Parsing.** Parse each Source_File in the Verus_Cov process:
   - Use `verus_syn` pinned to the supported Verus commit.
   - When the Verus grammar rejects plain Rust (`ghost`, `tracked`, `exec` or `assume` as identifiers), use upstream `syn` for the file structure.
   - Use `verus_syn::rejoin_tokens` + `parse2` for `verus!` bodies, `proof!` bodies and `#[verus_spec]` attributes.
   - Evaluate `#[cfg]` with the cfg set from the Verus arguments plus `verus_keep_ghost`. An item whose cfg cannot be decided gets a Diagnostic.
   - Classify External and External_Body by the rules of `rust_verify/src/external.rs`, as listed in table 3.2.
3. **Macro-expansion gap.** Close it with the build's view of trust sites:
   - In the primary driver, the patched Verus reports each function's assume/admit sites after expansion, from VIR `AssertAssume { is_assume }`, with the `source_callsite` of the span.
   - In the fallback driver, run `verus <args> --no-verify --no-cheating` once more, and rerun once if the externals_available_without_declaration error appears.
   - A function whose build-side sites include one the syntax walk did not find becomes Contains_Assume, and its 3.14 diagnostic is dropped.

   This step needs the user's choice (b) in section 7, item 4. With choice (a), the mapper stays syntax-only, keeps a documented macro allow-list, and step 3 is used only as a test oracle.

**Known-attribute list.** `known_attributes.txt`:
- 71 `verifier::` attributes plus `verus::trusted` (from `attributes.rs` `parse_attrs`);
- 40 `verus::internal(..)` attributes;
- 6 macro-level attributes (`trigger`, `via_fn`, `verus_spec`, `verus_verify`, `auto`, `all_triggers`);

each with its trust effect. Old-style `#[verifier(x)]` is the same attribute as `verifier::x`.

**Exclusion detection method.** Compute the ExclusionSet from the Verus arguments with the rules of `user_filter.rs`, as the prototype does: `--verify-module`, `--verify-only-module`, `--verify-root`, `--verify-function` (exact, wildcard and unique-substring matching) and `--no-verify`. It matched Verus on all six argument sets.
- Do not use `--output-json` for this: `func-details` is not the verified set, and `success` and `is-verifying-entire-crate` are unreliable for filtered runs.
- Where the run has `--log smt` (fallback driver), check the computed set against the `;; Function-Def` comments and record any difference as a Diagnostic.
- The primary driver can report Verus's own `includes_function` result in the sidecar instead.

**Supported version lists.** Recommended:
- **Verus:** exactly `0.2026.10.04.426d8b0` (commit `426d8b01e7ffb910a36c15e1f870ff985bb61eef`), detected with `verus --version --output-json`.
- **Z3:** exactly `4.16.0`, the only version this Verus accepts. Detect it by sending `(get-info :version)` to the z3 that Verus will use (`VERUS_Z3_PATH`, else `z3` beside `verus`, else `PATH`).
- Verus does reject other Z3 versions, but only at its first query, by panicking without JSON output, and not at all with `-V no-solver-version-check` or when there is no query. So the CLI checks before starting Verus.
- `-V no-solver-version-check` goes on the D-22 deny-list, along with `-V allow-inline-air`, `--no-lifetime` and `--no-erasure-check`. `--no-external-by-default` is either denied or honoured by the Trust_Mapper.
- Adding a version means regenerating `known_attributes.txt` and re-running this spike's reproducer.
