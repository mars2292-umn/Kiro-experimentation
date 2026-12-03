# Spike 6: Prelude boundary and precondition-only queries (OQ-3, OQ-14)

Task 2.6. Verus 0.2026.10.04.426d8b0 (commit `426d8b01e7ffb910a36c15e1f870ff985bb61eef`), Z3 4.16.0, macOS arm64.
Every claim is marked **observed** (from `run.sh` output in `evidence/` or `logs/`) or **read** (from the Verus source at 426d8b0; paths are relative to `$VERUS_SRC/source`).

## Reproducer

- `crate/lib.rs`: a one-file crate (`lib`) with three modules. Root module: structs and an enum (datatype axioms); open, closed, recursive (`decreases`), opaque (`#[verifier::opaque]`) and `uninterp` spec fns; two verified `broadcast proof fn`s in a `broadcast group`; two `#[verifier::external_body]` proof fns used as axioms (one plain, one `broadcast`); a `#[verifier::type_invariant]`; a trait with a requires clause and an impl that inherits it; `assume` in a body; a generic function with a trait bound; a `&mut` parameter; a proof fn with a `nat` parameter. There are 12 functions with contradictory requires (`contra_*`), each one contradictory for a different reason, and 8 with satisfiable requires. Module `m2` has a module-level `broadcast use`. Module `m3` uses `Vec`/`Seq` from vstd.
- `scripts/smtlog.py` parses a `--log smt` file into commands, sections and queries. `scripts/classify.py` classifies every assertion of every body query. `scripts/precond.py` builds and runs the Precondition_Check variants V1–V6, V4m and V5m, plus unsat cores.
- `queries/contra_spec.min.smt2` is a hand-built, standalone Precondition_Check. `queries/sat_spec.min.smt2` is its satisfiable twin.
- `run.sh` regenerates everything. It took 1 min 49 s from a clean `logs/` and wrote 52 KB of `evidence/`. Verus verifies the crate: `"verified": 24, "errors": 0` (`evidence/verus_result.json`).

## 1. How the SMT log is laid out

**Observed.** `--log smt --log-dir logs` writes one file per module ("bucket"): `logs/root.smt2`, `logs/m2.smt2`, `logs/m3.smt2`. Each file is the transcript of one incremental Z3 session:

1. Solver options.
2. `;; Prelude`, then `;; AIR prelude`, then the Verus prelude (97 asserts).
3. `;; MODULE '<name>'`.
4. The bucket context: `;; Fuel`, `;; Trait-Decls`, `;; Associated-Type-Decls`, `;; Datatypes`, `;; Trait-Bounds`, `;; Associated-Type-Impls`, and one `;; Function-Decl <fn>` per function.
5. Context ops interleaved with queries, in call-graph SCC order: `;; Function-Specs <fn>`, `;; Function-Axioms <fn>`, `;; Broadcast <fn>`, `;; Trait-Impl-Axiom`, and the queries `;; Spec-Termination <fn>` and `;; Function-Def <fn>`. Each query sits in `(push) … (check-sat) … (pop)`.

Section counts are in `evidence/sections_root.txt`.

**Read.**
- `rust_verify/src/verifier.rs:1244` emits `CommandBatch::new("Prelude", ctx.prelude(..))`, and `:1249` emits the MODULE comment.
- `air/src/context.rs:441` writes `AIR prelude`.
- `verifier.rs:1385–1416` emits the bucket batches, and `:1435` the Function-Decl batches.
- `rust_verify/src/commands.rs:466–474` maps `ContextOp::{SpecDefinition, ReqEns, Broadcast, TraitImpl}` and `QueryOp` to these titles.
- `commands.rs:211` creates ReqEns, `:237–241` creates Broadcast and SpecDefinition, and `:170` creates TraitImpl.
- The prelude depends only on `PreludeConfig { arch_word_bits, solver }` (`vir/src/prelude.rs:10–15`).

**Consequence (observed).** A function's Obligation_Query is everything asserted at top level before its `(push)`, plus the asserts inside the push. The module context is **not pruned per function**. In `evidence/queries.tsv` the counts of `hyp-callee-ensures` and `goal-callee-requires` grow from query to query (3 → 10 and 2 → 17 in `root`). So every query carries the `ens%`/`req%` definitions of every earlier function in the module, whether or not it calls them. Pruning happens per module: `m3` carries none of `root`'s datatypes.

### Inside a body query (observed, `evidence/smt_contra_nat.txt`, `evidence/air_excerpts.txt`)

In AIR, a body query is `(check-valid <decls> (axiom …)* (block …))`. In SMT, each AIR `axiom` becomes its own `(assert …)` inside the push, and the `block` becomes one `(assert (not <wp>))` after the `%%location_label%%N` declarations. **Read** (`vir/src/sst_to_air.rs`, `body_stm_to_air`) gives the fixed order of those local axioms:

| order | source | example | line |
|---|---|---|---|
| 1 | `set_fuel` | `fuel_defaults` (or a `forall` with qid `…_nondefault_fuel` when the function hides fns) | 3152, 3040 |
| 2 | type-parameter bounds | `(sized T&.)`, `(tr_bound%lib!Measure. T&. T&)` | 3174 |
| 3 | `typ_invariant` per parameter | `(uInv 64 x!)`, `(has_type (Poly%lib!Shape. s!) TYPE%lib!Shape.)`, `(has_type v! (MUTREF $ (UINT 64)))`, `(<= 0 n!)` for `nat` | 3220, 527–590 |
| 4 | one `mk_unnamed_axiom` per requires clause, including those inherited from the trait method declaration | `(> x! 10)` | 3227–3230; inheritance at `vir/src/ast_to_sst_func.rs:887–895` |

No comment, name or label separates groups 2–4 in either log. Some parameters get no type constraint at all: `int`, `bool`, and datatypes without field invariants (`Point` has none). **Observed:** in `contra_nat` the `nat` type constraint `(<= 0 n!)` and the user requires `0 <= i`, printed as `(<= 0 i!)`, have the same form. Only position separates them: the requires are the **last R** pre-goal asserts, where R is the number of requires clauses (written or inherited). `classify.py` checks this rule against the `req%` definition. For every function with its own `req%`, the last R asserts equal the guarded conjuncts of `req%<fn>` once qids and SSA suffixes are normalized (`requires_vs_req%` = `match` for all 19 functions in `evidence/queries.tsv`). Trait impls have no `req%` of their own, so for them R must come from the source model (Spike 7).

**Read:** the function's main body query is pushed last (`sst_to_air.rs:3292–3294`), after its loop and `assert … by` sub-queries (`:2275`, `:2913`). **Observed:** `sat_fn` has a loop query at `root.smt2` push line 3006 and its main query after it. Neither the loop query nor any query other than the main one contains the requires.

## 2. Classification of assertion families

Classes:
- **Prelude-fixed**: the prelude section plus the per-query fuel switch.
- **Prelude-dep**: generated from vstd, core or alloc items. These are not Source_Elements, because those crates are not Source_Files.
- **Generated**: generated from Target_Crate items that are not Source_Elements, such as types, impls and groups.
- **Spec-def**: the definition of a Target_Crate spec fn. This is the subject of OQ-3.
- **Hyp(…)**: a Hypothesis attributable to a Source_Element of the named kind.
- **Goal-def**: the definition of a goal predicate.

| family | example | SMT marker | AIR-level origin (read) | class |
|---|---|---|---|---|
| Verus prelude | `prelude_fuel_defaults`, `prelude_mul`, `uInv` bounds | inside `;; Prelude` / `;; AIR prelude` before `;; MODULE`; qids `prelude_*` | `vir/src/prelude.rs`, verifier.rs:1244 | Prelude-fixed |
| fuel switch (per query) | `(assert fuel_defaults)` | first assert inside push; or qid `*_nondefault_fuel` | sst_to_air.rs:3152 | Prelude-fixed |
| fuel ids distinct | `(distinct fuel%vstd!… fuel%lib!…)` | `;; Fuel`, `(distinct fuel%` | `vir/src/context.rs:905–927` | Prelude-dep (generated) |
| broadcast group membership | `(=> (fuel_bool_default fuel%lib!group_sum.) (and …))` | `;; Fuel`, `(=> (fuel_bool_default fuel%<crate>!` | `sst_to_air_func.rs:186–223` | Generated (crate) / Prelude-dep (vstd) |
| vstd default group | `(fuel_bool_default fuel%vstd!group_vstd_default.)` | `;; Fuel`, bare `fuel_bool_default` of a `vstd!` id | `sst_to_air_func.rs:195–199` | Prelude-dep |
| module-level `broadcast use` | `m2`: `(fuel_bool_default fuel%lib!group_sum.)` (`evidence/broadcast_use.txt`) | `;; Fuel`, bare `fuel_bool_default` of a `<crate>!` id | `module_reveal_axioms`, `sst_to_air_func.rs:164–184` | Generated (a switch; the lemma's content is in the Broadcast row) |
| datatype axioms | box/unbox, constructor, accessor, field invariant, `has_type_always` | `;; Datatypes`; qid `internal_<path>_{box_axiom,unbox_axiom,constructor,accessor,invariant,has_type_always}_definition` (`vir/src/def.rs:234–248`); owner from the path prefix | `datatype_to_air.rs` | Generated / Prelude-dep |
| trait, assoc-type and opaque-type axioms | `internal_lib__Measure_trait_type_bounds_definition` | `;; Trait-Bounds`, `;; Associated-Type-*`, `;; Opaque-Type-Constructors` | `traits.rs:1020`, `assoc_types_to_air.rs` | Generated / Prelude-dep |
| trait impl axioms | `(tr_bound%lib!Measure. $ TYPE%lib!Small.)` | `;; Trait-Impl-Axiom` (no function name); owner from the `TYPE%`/`tr_bound%` names or qid | `traits.rs:1303` | Generated / Prelude-dep |
| enum `->` accessor fns | `lib::Shape::arrow_w`: its req%, definition, result type | `;; Function-{Specs,Axioms} <crate>::<Enum>::arrow_*` | `builtin_macros/src/enum_synthesize.rs:159,216` | Generated |
| spec fn result type | `internal_lib!area.?_pre_post_definition` | qid ending `_pre_post_definition` | `sst_to_air_func.rs:796ff` | Generated / Prelude-dep |
| spec fn reveal switch | `(fuel_bool_default fuel%lib!area.)` (absent for opaque `opq`) | `;; Function-Axioms <fn>`, bare `fuel_bool_default` | `func_axioms_to_air` | Spec-def / Prelude-dep |
| spec fn definition | `internal_lib!area.?_definition`; `sum_to` `_fuel_to_zero`/`_fuel_to_body`; `Small::size`; `Even::inv` | `;; Function-Axioms <fn>`, qid `internal_<fn>…_definition` | ContextOp::SpecDefinition (`commands.rs:240`) | **Spec-def** (OQ-3) / Prelude-dep |
| `ens%` definition | `ens%lib!sat_fn.` = `(and (uInv 64 r!) (> r! 10))` | `;; Function-Specs <fn>`, `(= (ens%` | ContextOp::ReqEns, `sst_to_air_func.rs:610` | **Hyp(callee ensures)** per conjunct. The leading return-type conjunct is generated and stays unguarded. vstd → Prelude-dep |
| `req%` definition | `req%lib!contra_arith.` = `(and (=> %%global_location_label%%8 (> x! 10)) …)` | `;; Function-Specs <fn>`, `(= (req%`; conjuncts guarded by `%%global_location_label%%N` | ContextOp::ReqEns | **Goal-def**: used only under goal labels (observed: the only use outside definitions is `call_measure`'s precondition goal). For spec fns it encodes `recommends` |
| broadcast axiom | `user_lib__lemma_sum_to_mono_0` = `(=> (fuel_bool fuel%…) (forall … (=> req ens)))`; `user_lib__axiom_g_mono_0` (external_body) | `;; Broadcast <fn>`, qid `user_<fn>_<n>` (`vir/src/def.rs:912–917`) | ContextOp::Broadcast | **Hyp(lemma ensures)**, on the consequent conjuncts only. vstd → Prelude-dep |
| type-parameter bounds, parameter type constraints | `(sized T&.)`, `(uInv 8 b!)`, `(<= 0 n!)` | pre-goal asserts inside push, before the last R | sst_to_air.rs:3174, 3220 | Prelude-like (no Source_Element) |
| requires of the function | `(> x! 10)` | last R pre-goal asserts inside push | sst_to_air.rs:3227 | **Hyp(requires clause i)**, in clause order |
| negated goal | `(assert (not (and (=> %%location_label%%0 …) …)))` | last assert in push | `air/src/block_to_assert.rs` | goal; it contains the body Hypotheses (Spike 1) |

**Observed:** `classify.py` assigns every assertion of all 23 body queries to a family. The `unknown` column is 0 everywhere (`evidence/queries.tsv`), and the families with counts are in `evidence/families.tsv`.

What makes the classification mechanical at the SMT level: the section title of the enclosing batch, the owning function or fuel id in that title or in the assertion, the `internal_`/`user_`/`prelude_` qid prefixes, and the position inside the push. No marker separates the type constraints from the requires; position does.

### Type invariants, axioms, `admit`/`assume`, broadcast use in bodies (observed)

- `#[verifier::type_invariant]` does **not** enter `has_type`. `typ_invariant` adds `has_type` only for datatypes with field invariants (read: `sst_to_air.rs:555–565`). The invariant reaches a query only through the proof statement `use_type_invariant(e)`, as `(assume (= tmp%2 (lib!impl&%1.inv.? …))) (assume tmp%2)`. Its definition is an ordinary Spec-def.
- A body `broadcast use group_sum;` becomes `(assume (fuel_bool fuel%lib!group_sum.))`. It is a proof-statement Hypothesis. In an empty-bodied function it vanishes from the SMT, because wp drops assumes after the last assert.
- `reveal(opq)` is the same kind of fuel assume.
- A call to the external_body axiom `axiom_secret_pos(p.y)` becomes `(assume (ens%lib!axiom_secret_pos. tmp%1))` in the body, plus the `ens%` definition in the context.
- `assume(t > 0)` becomes `(assume (> t@ 0))`.

## 3. How many assertions would be Unattributed_Hypotheses (D-15)

`evidence/queries.tsv`, observed, per body query:

| module | asserts per query | strict rule: only `;; Prelude` + fuel switch is Prelude | family rule, spec fn definitions left uncertain | recommended family rule |
|---|---|---|---|---|
| root (19 queries) | 216–242 | 110–114 (≈ 48 %) | 16 | 0 |
| m2 (2) | 149–150 | 46 | 5 | 0 |
| m3 (2, vstd Vec/Seq) | 213–215 | 111 | 0 | 0 |

The module context is shared by every query of the module. So under the D-15 default, **every** query of a module has Unattributed_Hypotheses whenever any family is left uncertain. Requirement 10.2 then turns every Not_Covered status into Assumed_Necessary for the whole module. The default is sound, but it only works if the Labeler's Prelude rule covers the families above. It is not a fallback that degrades gracefully.

vstd's share stays small after pruning: 37–110 assertions per query here. A crate that uses more of vstd will have more.

## 4. Precondition_Check queries (OQ-14)

Construction (`scripts/precond.py`, observed). Take the function's **main** body query: the last `Function-Def <fn>` push block. Keep every declaration of the module context and the query's local declarations, minus the `%%location_label%%` ones. Keep the pre-goal asserts. Drop the negated goal and append `(set-option :rlimit 30000000) (check-sat)`.

The variants differ in which top-level assertions they keep:

| variant | contents |
|---|---|
| V1 | requires + type constraints, no Prelude axioms |
| V2 | V1 + Prelude section + `fuel_defaults`. This is Requirement 14.1 with the strict Prelude. |
| V3 | V2 + all generated background (including dependency definitions, ensures and broadcasts) |
| V4 | V3 + Target_Crate spec fn definitions. This is the recommended Prelude. |
| V5 | V4 + Target_Crate `ens%`/`req%`/broadcast axioms, i.e. the whole module context |
| V6 | V5 without `fuel_defaults` |
| V4m, V5m | V4 and V5 with `smt.mbqi true`, 20 s cap |

`evidence/precondition_results.tsv` (`unknown(q)` = Z3 reason "incomplete quantifiers"):

| function | why contradictory | V1 | V2 | V3 | V4 | V5 | V6 |
|---|---|---|---|---|---|---|---|
| contra_arith | `x > 10, x < 5` | unsat | unsat | unsat | unsat | unsat | unsat |
| contra_type | `b: u8`, `b > 300` | sat | unsat | unsat | unsat | unsat | unsat |
| contra_nat | `n: nat`, `n < 0` | unsat | unsat | unsat | unsat | unsat | unsat |
| contra_generic | trait spec fn, `> 5` and `< 3` | unsat | unsat | unsat | unsat | unsat | unsat |
| contra_forall | quantified requires | unknown(q) | unsat | unsat | unsat | unsat | unsat |
| contra_mut | `*old(v)` bounds | unsat | unsat | unsat | unsat | unsat | unsat |
| m3::contra_vec | vstd Vec axioms | sat | unknown(q) | **unsat** | unsat | unsat | unknown(q) |
| contra_spec | `area` definition + Shape axioms | sat | unknown(q) | unknown(q) | **unsat** | unsat | unknown(q) |
| m2::contra_broadcast_mod | lemma enabled by module-level `broadcast use` | sat | unknown(q) | unknown(q) | unknown(q) | **unsat** | unknown(q) |
| contra_broadcast, contra_axiom, contra_typeinv, contra_opaque | need a body statement (`broadcast use`, `use_type_invariant`, `reveal`) | sat | unknown | unknown | unknown | unknown | unknown |
| all 8 satisfiable functions | — | sat | unknown | unknown | unknown | unknown | unknown |

Findings, all observed:

1. **The query runs.** It is Verus's own body query with the negated goal removed. For a function with an empty body and no ensures, Verus's query is literally this plus `(assert (not true))`.
2. **"Requires + type constraints + Prelude" is not enough.** With the strict Prelude (V2), Z3 detects 6 of the 12 contradictory functions. It also needs:
   - all declarations;
   - the per-query `fuel_defaults` assert, which sits inside the query and not in the Prelude section. Without it (V6), the spec fn definitions are switched off;
   - the type-parameter bounds (`sized`, `tr_bound%…`);
   - the dependency (vstd) background, for contra_vec;
   - the Target_Crate's spec fn definitions and datatype axioms, for contra_spec. Its core is the Datatypes axioms, `area`'s definition and reveal switch, the fuel switch, the type constraint and 3/3 requires. The hand-built `queries/contra_spec.min.smt2` answers `unsat`;
   - broadcast axioms that a module-level `broadcast use` enables, for contra_broadcast_mod.
3. **Adding the inert definitions changes nothing.** The `ens%`/`req%` definitions added in V5 changed no result. No variant gave a false unsat.
4. **Contradictions that need a body statement are invisible by construction.**
5. **`sat` is practically unreachable.** None of the satisfiable functions returned `sat` in V2–V5, with or without MBQI (MBQI gives `unknown(arith)` or a timeout, and ignored the rlimit for minutes). `sat` appears only in V1, which has no Prelude axioms and proves nothing (contra_type is `sat` in V1 and `unsat` in V2). `queries/sat_spec.min.smt2` answers `unknown`. Requirement 14.5 will almost never apply; 14.4 handles `unknown` without a warning.
6. **D-21 is cheap.** The unsat core over named asserts gives the conflicting requires. For contra_nat it holds 1 of the 2 requires, plus the nat type constraint.

## 5. Deciding the boundary at the AIR level (read; for Spike 1 and task 22.6)

- Prelude batch (verifier.rs:1244) and bucket batches (`:1385–1416`, including `module_reveal_axioms` in Fuel): Prelude. `Function-Decl` holds declarations only.
- Context ops carry `Some(function)` (`commands.rs:211, 240`), so owner crate and function are exact, with no name parsing:
  - `SpecDefinition` → Spec-def.
  - `TraitImpl` → Prelude.
  - `ReqEns` → guard the `ens%` conjuncts with the ensures-clause Labels. Never guard `req%`.
  - `Broadcast` → guard the consequent `ens` conjuncts only. Never guard the `req` antecedent: disabling it would strengthen the axiom.
- Query locals (`sst_to_air.rs:3152–3230`): fuel → Prelude. Trait bounds and `typ_invariant` → type constraints. `reqs[i]` → requires clause i, with `reqs[i].span` for the span.
- Labels for context assertions must be module-global constants, enabled per query with `check-sat-assuming`.
- Spinoff queries rebuild the context from the stored `bucket_context` (`verifier.rs:1278–1310`). They are logged to a separately suffixed file (`:1115–1129`). This was read, not run.

## 6. Where design.md or the requirements are wrong for this commit

- **F5** says "hypotheses enter as `assume` statements". The function's own requires, its parameter type constraints, its type-parameter bounds and the fuel switch are query-level AIR `axiom`s. They become separate SMT asserts, not antecedents inside the wp formula. Only body Hypotheses are `assume`s.
- **F8** stands, and one point should be added: the requires asserts carry no comment or name either. Their order is the only marker.
- **F9** says Verus "prunes per module/function". In the logged queries pruning is per module only. Each function's query contains the context ops of every earlier function in its module. This matters for Spike 5, and for Requirement 5.2: an ensures clause gets a Label, and an `Unused` status, in every later query of its module.
- **F1:** each module is logged to `<module>.smt2`. Verus deletes the existing files in `--log-dir` before writing (verifier.rs:617, 643, 2991; observed).
- **Glossary "Prelude"** plus **Requirement 5.4/5.8**: `req%` definitions are neither Prelude, nor the negated goal, nor a Hypothesis. If they are labeled, disabling the Label weakens the callee-precondition goal and gives false Redundant results. They must stay unguarded and must not count as Unattributed_Hypotheses.
- **Requirement 14.1** as written misses spec fn, datatype, vstd and module-broadcast contradictions. It also omits the fuel switch and the type-parameter bounds.
- **Requirement 14.5** almost never applies.

## 7. Unknowns

- Not run: spinoff, `integer_ring`, `nonlinear_arith` and `bit_vector` functions. The bit_vector query is prelude-free (verifier.rs:1226). A Precondition_Check for them may have to be `not_checked`.
- Not run: expand-errors, recommends and profile reruns. Their titles are known from `commands.rs:476–487`.
- Requires inherited from a trait in another crate: R must come from Spike 7's source model.
- Whether a `requires true` or constant-folded clause can disappear in AIR, which would break the "last R" rule.
- Hidden fuel (`hide`): read, not run.
- Function-level `broadcast use` forms other than the statement and module-level forms tried.
- These are toy-crate numbers. A larger vstd footprint grows the dependency share.

## Decision

1. **Prelude classification rule (recommendation; keeps the D-15 default).** An assertion is Prelude if it comes from any of:
   - the Prelude batch;
   - the bucket batches (Fuel, Trait-Decls, Associated-Type-*, Datatypes, Trait-Bounds, Opaque-Type-Constructors);
   - Trait-Impl-Axiom;
   - any context op owned by another crate;
   - Verus-synthesized `arrow_*` fns;
   - `_pre_post_definition` axioms;
   - Target_Crate spec fn definitions and reveal switches (item 2);
   - the per-query fuel switch;
   - type-parameter bounds and parameter type constraints.

   `req%` definitions are goal definitions: unguarded, and not Hypotheses. These are Hypotheses with a Source_Element:
   - the last R pre-goal asserts → requires clause i;
   - `ens%` conjuncts after the return-type conjunct → the callee's ensures clause j;
   - Broadcast consequent conjuncts → the lemma's ensures clause j;
   - body assumes → statements (Spike 1).

   Anything else is uncertain → Hypothesis. Implement it at the AIR sites in §5; in the SMT-text fallback, use the section, qid and position markers of §2. Estimate on this crate: 0 Unattributed_Hypotheses per query with this rule. With spec fn definitions left uncertain: 5–16 per query in every module that has a Target_Crate spec fn. With a strict Prelude: 46–114 per query.
2. **OQ-3 (recommendation; the user decides).**
   - User spec fn definitions, including type-invariant fns: Prelude. The alternative is a new element kind `spec_definition`, which costs one Label per spec fn per query and changes Requirement 5.9.
   - Broadcast lemmas, verified or external_body: a Hypothesis of the lemma's ensures clauses, on the consequent only.
   - Body `broadcast use`: a proof statement.
   - Module-level `broadcast use` and groups: Prelude switches.
   - User axioms (external_body): ensures Source_Elements, Trust_Class Trusted.
   - `admit`/`assume`: proof statements.
   - Datatype axioms: Prelude.
   - No new element kind is needed unless the user picks the alternative.
3. **Precondition_Check construction (task 11.3).** Take the function's main body query (the last `Function-Def <fn>`, i.e. the last query `body_stm_to_air` pushes), with its whole active context and its local declarations and axioms. Drop the negated goal, then `check-sat` in push/pop under the largest rlimit. Label the requires asserts to get the D-21 core. Record Z3's `:reason-unknown`. Proposed Requirement 14.1 wording: *"…each Precondition_Check SHALL contain exactly the assertions of the function's main body Obligation_Query other than the negated goal: the Prelude and the module background that Verus asserts for that query (including spec function definitions and broadcast axioms enabled for the module), the fuel setting, the type-parameter bounds and parameter type constraints, and every requires clause of that function."* Also tell the user that `satisfiable` (Requirement 14.5) will almost never be reported: `unknown` with reason "incomplete quantifiers" is the normal "no contradiction found" outcome. Contradictions that need body statements are out of reach by construction.
