# Spike 4: goal identification, kind classification, and result reporting

Task 2.4 of `.kiro/specs/verus-cov/tasks.md`; open questions OQ-10, OQ-11, OQ-17.
Pinned release: Verus 0.2026.10.04.426d8b0 (commit `426d8b01e7ffb910a36c15e1f870ff985bb61eef`),
Z3 4.16.0, macOS arm64 (`evidence/versions.txt`).

Every claim is marked **[O]** (observed in this reproducer) or **[S]** (read from the Verus
source at 426d8b0; paths are under `$VERUS_SRC/source/`). Design findings F5, F6, and F10 were
written from Verus `main`; where they do not hold at 426d8b0 this is stated in place and
collected in section 5.

## Reproducer

| File | What it is |
|---|---|
| `pass/lib.rs` | Crate that verifies: one `g_<kind>` function per goal kind (ensures, assert in proof and exec, loop invariant entry and preservation, loop with `invariant_except_break`/`ensures` and a break, local callee requires, local lemma requires, vstd `Vec::remove` requires, vstd lemma requires, add/sub/mul/signed sub, division, signed division, shift, Vec/slice/array index, Vec index assignment, slice range index, exec/proof/spec recursion with `decreases`, `assert ... by`, `assert forall ... by`, `assert ... by (nonlinear_arith) requires`), plus `g_mixed` (five goals of different kinds in one query) and `g_ensures_two_exits` (two ensures clauses, two exits). |
| `fail/lib.rs` | Crate that fails: one failing goal per kind (`f_<kind>`), `f_multi` (five failing goals of different kinds in one query), `f_partial` (two holding and two failing goals in one query), `f_ensures_two_exits` (one ensures clause failing at two exits), `f_rlimit` (`#[verifier::rlimit(0.0001)]`, exceeds its limit). |
| `usage/*.rs` | Runs that are not verification failures: rustc type error, borrow-check error next to a failing assert, Verus mode error, Verus trigger error next to a failing assert. Bad flags are passed to `pass/lib.rs`. |
| `per_goal.py` | Lists every `%%location_label%%N` of a logged query (the `;;` comment above its declaration and the head of the labeled goal expression) and replays the query in Z3 once as sent and once per goal with the other goal labels disabled. |
| `diags.py` | Prints one line per rustc JSON diagnostic (`--error-format=json`) or plain stderr line. |
| `run.sh` | Regenerates `logs/` (5.6 MB, git-ignored) and `evidence/` (80 KB). Takes about 10 seconds. |

All Verus runs use `--crate-type=lib --num-threads 1 --output-json --error-format=json`; the
logged runs add `--log smt --log air --log vir-sst`.

## 1. How Verus divides a function into Z3 checks (OQ-10)

### 1.1 One check-sat per query, one free Boolean label per goal

- **[O]** Each query in `root.smt2` is a `(push)` ... `(check-sat)` ... `(pop)` block headed by
  `;; Function-Def <fn>` (body query, also used for the separately checked loop body of a
  `while` loop with loop isolation, and for nonlinear spinoffs), `;; Spec-Termination <fn>`
  (spec-function `decreases`), or `;; Function-Recommends <fn>` (recommends re-check, see 1.4).
  `assert ... by (nonlinear_arith)` and `by (bit_vector)` go to separate files
  `root<crate>!<fn>._NN.smt2` whose first line says `;; query spun off because: nonlinear|bitvector`
  (`evidence/pass-goals.txt`, `evidence/fail-goals.txt`).
- **[O]** Every goal of a query is a fresh constant `%%location_label%%N`, numbered from 0 per
  query, declared after a comment that is the goal's message note, and used once as
  `(=> %%location_label%%N <goal>)` inside the single negated assertion. The labels are never
  asserted or assumed. `g_mixed` (`evidence/g_mixed.smt2.txt`):

  ```
   ;; precondition not satisfied
   (declare-const %%location_label%%0 Bool)
   ;; assertion failed
   (declare-const %%location_label%%1 Bool)
   ;; possible arithmetic underflow/overflow
   (declare-const %%location_label%%2 Bool)
   ;; precondition not satisfied
   (declare-const %%location_label%%3 Bool)
   ;; postcondition not satisfied
   (declare-const %%location_label%%4 Bool)
   (assert
    (not (and
      (=> %%location_label%%0 (req%vstd!std_specs.vec.vec_index. ... v! i!))
      (=> (ens%vstd!std_specs.vec.vec_index. ... v! i! tmp%1)
       ...
         (and (=> %%location_label%%1 tmp%2)
              (=> tmp%2 (and (=> %%location_label%%2 (uInv 8 (Add a! 1)))
                             (=> (uInv 8 (Add a! 1)) ...
  ```
- **[S]** `air/src/block_to_assert.rs:9-22`: `assume Q` becomes `Q ==> P`, `assert Q` becomes
  `LabeledAssertion(assert_id, message, filter, Q) /\ P`; F5's description of this is correct.
  `air/src/smt_verify.rs:44-61` (`label_asserts`) replaces each `LabeledAssertion` by
  `(=> %%location_label%%<n> Q)` with `n` = number of goals seen so far in the query, records an
  `AssertionInfo { assert_id, error, label, filter }`, and `smt_verify.rs:538-548` writes the note
  of each goal's message as the `;;` comment and asserts the negation of the whole formula.
- **[O]** Counts: the passing crate has 55 goal labels in 34 queries (`evidence/pass-goals.txt`);
  `--output-json` reports `"verified": 34`, the number of queries, not goals or functions
  (`evidence/pass-result.txt`; **[S]** `rust_verify/src/verifier.rs:847-850`).
- **[O]** `%%global_location_label%%N` constants occur in the prelude and module part, guarding each
  requires clause inside the definition of `req%<callee>` (`evidence/vec_index-requires.smt2.txt`).
  They are not goals; Verus reads them from the model only to name the failed requires clause
  (**[S]** `smt_verify.rs:465-478`). `%%switch_label%%` and break labels (block_to_assert.rs:31-75)
  are not goals either.

### 1.2 Per-goal Obligation_Query: disable the other goal labels

- **[S]** Verus never checks one goal alone. After a failed check it reads the model, takes the
  first label whose value is `true`, reports it, and adds `(assert (not <label>))` before the next
  `check-sat` (`smt_verify.rs:449-461`); in "only check earlier" mode it disables every label after
  the first disabled one (`smt_verify.rs:153-176, 211-213`). There is no `confirm_label` routine at
  426d8b0 (F5 names one). The primitive F5 relies on, a disabled goal label, is Verus's own.
- **[O]** `per_goal.py` replays a logged query once per goal with every other goal label disabled,
  both as `(assert (not L_j))` inside a push/pop and as `(check-sat-assuming (L_i (not L_j) ...))`.
  The two forms give the same result for every goal, and the per-goal results separate holding
  from failing goals in one query (`evidence/fail-per-goal.txt`):

  ```
  query: Function-Def lib::f_partial (occurrence 0); 4 goal label(s)
    %%location_label%%0  comment='assertion failed'  goal=tmp%1
    %%location_label%%1  comment='possible arithmetic underflow/overflow'  goal=uInv 8 (Add ...)
    %%location_label%%2  comment='precondition not satisfied'  goal=req%lib!local_callee. y@
    %%location_label%%3  comment='postcondition not satisfied'  goal== r! (Add ...)
    unknown  as sent (all labels free)
    unknown  only %%location_label%%0 (others asserted false)
    unsat    only %%location_label%%1 (others asserted false)
    unknown  only %%location_label%%2 (others asserted false)
    unsat    only %%location_label%%3 (others asserted false)
  ```
  For `g_mixed` (all goals hold) every variant is `unsat` (`evidence/pass-g_mixed-per-goal.txt`).
  Failing goals give `unknown`, not `sat`: Z3 answers `unknown` (incomplete quantifiers) and Verus
  treats that as a failure (**[S]** `smt_verify.rs:306-308, 330`; the log shows
  `(get-info :reason-unknown)` after each `check-sat`, `evidence/f_multi-recheck.smt2.txt`).
- **[O]** A disabled goal still leaves its *assumed copy* in the query: Verus follows each assert,
  overflow check, and bounds check with an `assume` of the same expression (`(=> tmp%2 ...)` and
  `(=> (uInv 8 (Add a! 1)) ...)` above; **[S]** `vir/src/ast_to_sst.rs:2295-2297, 4044-4052,
  4410-4417`). So the Obligation_Query of a later goal has earlier goals as Hypotheses. This is the
  semantics of the Normal_Verus_Run and needs no change, but the Labeler (Spike 1) must attribute
  those assumes to the Source_Element of the earlier goal.
- **[O]** Some goals are trivially `true`: `assert ... by (nonlinear_arith)` and `by (bit_vector)`
  without a `requires` leave a `requires not satisfied` goal whose expression is `true` in the outer
  query (`evidence/fail-goals.txt`, `f_assert_nonlinear`, `f_assert_bv`).

### 1.3 Goal identity: there is no AssertIdKind; SST ids are not one-per-goal

- **[S]** At 426d8b0 there is no `AssertIdKind`. `AssertId` is `Arc<Vec<u64>>`
  (`air/src/ast.rs:228`), optional on `StmX::Assert`, `StmX::Call`, `StmX::Return`
  (`vir/src/sst.rs:227, 233, 255-260`) and on AIR asserts, drawn from a per-function-body counter
  (`ast_to_sst.rs:513-517`), and used only by `--expand-errors` (`vir/src/expand_errors.rs`). It is
  not printed in the SMT or AIR logs; the SST log prints it (`evidence/g_mixed.sst-asserts.txt`:
  `Stm Call ... vec_index ... :assert_id (0)`, `Stm Assert (1) None`, `Stm Assert (2) (Message ...
  "possible arithmetic underflow/overflow"`, `Stm Return :assert_id (4)`).
- **[S]/[O]** The AssertId is `None` for loop invariants at entry, end of body, and loop exits, for
  loop `decreases`, for recursion termination, and for bit_vector ensures
  (`vir/src/sst_to_air.rs:2464, 2487, 2878, 2891, 2933`; `vir/src/recursion.rs:398`;
  `vir/src/bitvector_to_air.rs:111`).
- **[S]/[O]** One `StmX::Return` with k ensures clauses becomes k AIR asserts that share one
  AssertId (`sst_to_air.rs:2198-2242`); each return site repeats them. `g_ensures_two_exits` (two
  clauses, two exits) has four `postcondition not satisfied` labels (`evidence/pass-goals.txt`).
- **[O]** The SST log holds two copies of a body (normal and spec-precondition checking) numbered
  independently (`evidence/g_mixed.sst-asserts.txt`, second copy restarts at 0).
- Consequence: the only key that names exactly one goal is **(query, label index)**, where a query
  is identified by function, query kind (body, loop body, spec termination, spinoff file), and
  occurrence. In a patched Verus the `AssertionInfo` built in `label_asserts` carries everything
  per goal: label, AssertId, the full `Message` (note, primary and secondary spans), and the
  `filter`, which for a call is the callee (section 2.2).

### 1.4 Queries whose goals are not verification conditions

- **[O]** After a failure Verus re-runs each failed function as `Function-Recommends` queries
  (`evidence/fail-goals.txt`; none in the passing run). **[S]** Their diagnostics are at level note
  or warning, never error (`rust_verify/src/verifier.rs:1500-1507`); they also run for
  `spec(checked)`/`check_recommends` functions in a passing run (`verifier.rs:1788-1836`). Same for
  `--expand-errors` queries (level note). Their goals ("recommendation not met: ...") can fail
  without failing verification.

## 2. Goal kinds (OQ-11)

### 2.1 Signals per goal

"Note" is the `;;` comment above the label in `--log smt`, the first string of the message in
`--log air`, and the `message` of the error diagnostic; "goal head" is the labeled expression in
the SMT; "span" is the primary span of the error diagnostic in the failing variant
(`evidence/fail-result.txt`). Every row is **[O]** unless marked.

| Goal | Note | Goal head (SMT) | AssertId | Origin (SST/source) | Diagnostic primary span | Proposed kind |
|---|---|---|---|---|---|---|
| ensures clause, per clause per exit | `postcondition not satisfied` | the clause, e.g. `= r! x!` | Some, shared by all clauses of one return | `StmX::Return`, sst_to_air.rs:2198-2242 | the ensures clause; secondary `at the end of the function body` / `at this exit` | postcondition |
| `assert(e)`, `assert(e) by {..}`, `assert forall .. by`, ensures of `assert .. by (nonlinear_arith)` | `assertion failed` | `tmp%N` or the expression | Some | `StmX::Assert(_, None, _)`, default note sst_to_air.rs:2125-2133 | the asserted expression (inside the parentheses) | assertion |
| `requires` of `assert .. by (nonlinear_arith/bit_vector)` | `requires not satisfied` | the clause, or `true` when absent | Some | ast_to_sst.rs:2455-2470, 2541-2552 | the clause (not failed here) | assertion |
| `assert(e) by (bit_vector)` | `bitvector assertion not satisfied` | bv expression | None | bitvector_to_air.rs:109-111, single-check query | the `assert` keyword only (`fail/lib.rs:152:5-152:11`) | assertion |
| loop invariant at entry | `invariant not satisfied before loop` | the clause | None | sst_to_air.rs:2929-2933 | the invariant clause | loop_invariant |
| loop invariant after body | `invariant not satisfied at end of loop body` | the clause | None | sst_to_air.rs:2874-2878 | the invariant clause | loop_invariant |
| loop `ensures` / invariant at break or continue | `loop invariant not satisfied` | the clause (`= i@0 n!` in `g_loop_break`) | None | sst_to_air.rs:2449-2464 | not failed here | loop_invariant |
| requires of a local exec fn | `precondition not satisfied` | `req%lib!local_callee. 3` | Some | `StmX::Call`, sst_to_air.rs:1940-1958 | the call; secondary `failed precondition` at the callee clause | callee_precondition |
| requires of a local proof lemma | same | `req%lib!local_lemma. 5` | Some | same | the call | callee_precondition |
| requires of a std fn specified in vstd (`Vec::remove`, `Option::unwrap`) | same | `req%alloc!vec.impl&%1.remove. ...` | Some | same | the call; secondary in `std_specs/vec.rs:225`, `std_specs/option.rs:162` | callee_precondition |
| requires of a vstd lemma | same | `req%vstd!arithmetic.div_mod.lemma_fundamental_div_mod. x! 7` | Some | same | the call; secondary `arithmetic/div_mod.rs:521` | callee_precondition |
| `v[i]` and `v[i] = x` on `Vec` with `usize` | same | `req%vstd!std_specs.vec.vec_index.` / `vec_index_mut.` | Some | call to vstd `vec_index`/`vec_index_mut` inserted by rust_verify (rust_to_vir_expr.rs:3407-3413; vstd std_specs/vec.rs:53-58, 66-68) | the index expression `v[i]`; secondary `std_specs/vec.rs:55` | **bounds** (rule B1) |
| `s[1..3]` and other `Index`-trait indexing | same | `(=> (not ...) (req%core!ops.index.Index.index. ...))` | Some | call to `core::ops::Index::index` (rust_to_vir_expr.rs:3384-3460) | not failed here | **bounds** (rule B2, recommendation) |
| slice / array index with `usize` | `precondition not met: index in bounds for this access` | `and (<= ...) (< ...)` | Some | `PlaceX::Index` with `BoundsCheck::Error` (rust_to_vir_expr.rs:3368-3382; place_preconditions.rs:73-85; ast_to_sst.rs:4396-4417) | the index expression | bounds |
| `+ - *` on fixed-width ints, unsigned or signed | `possible arithmetic underflow/overflow` | `uInv 8 (Add ...)`, `uInv 8 (Sub ...)`, `uInv 8 (Mul ...)`, `iInv 8 (Sub ...)` | Some | `HasType` range check, ast_to_sst.rs:3938-3948 | the arithmetic expression | arithmetic_overflow |
| signed `/` and `%` at `(MIN, -1)` | `possible overflow case for signed division: ...` (`remainder` for `%`) | `or (not ...) (not ...)` | Some | ast_to_sst.rs:3951-3987 | the expression | arithmetic_overflow |
| `<<`, `>>` | `possible bit shift underflow/overflow` | `and (<= 0 s) (< s 32)` | Some | ast_to_sst.rs:4007-4025 | the expression | arithmetic_overflow (recommendation) |
| `/`, `%` by zero | `possible division by zero` | `not (= b 0)` | Some | ast_to_sst.rs:3989-4000 | the expression | **no matching kind**: unclassified unless the user extends the kinds (Decision 1) |
| recursive call (exec, proof) | `could not prove termination` | `check_decrease_height ...` | None | recursion.rs:397-398 | the recursive call | termination |
| spec fn recursion | same, in a `Spec-Termination` query | same | None | sst_to_air_func.rs:288-301 | the recursive call | termination |
| loop `decreases` | `decreases not satisfied at end of loop` | `check_decrease_height ...` | None | sst_to_air.rs:2890-2891 | the `while` header (`while i < n`) | termination |
| rlimit exceeded | none (query level) | n/a | n/a | verifier.rs:862-882 | the function name and signature | not a goal (section 3.3) |

Notes read from source and not exercised **[S]**, with the proposed kind:

| Note (or note family) | Source | Proposed kind |
|---|---|---|
| `decreases not satisfied at continue` | sst_to_air.rs:2486 | termination |
| `unable to show termination via \`decreases_by\` lemma` | sst_to_air.rs:2215-2225 | termination |
| `unable to prove post-condition of closure` | ast_to_sst.rs:4665-4674 | postcondition |
| `constructed value may fail to meet its declared type invariant`, `value may fail to meet its declared type invariant after mutation ...` / `after assignment` | ast_to_sst.rs:4775-4787 | unclassified (user decision: these check a user-written `#[verifier::type_invariant]`) |
| `requirement not met: to access this field, the union must be in the correct variant` | place_preconditions.rs:112-114 | unclassified |
| `Cannot show invariant holds at end of block` (open_invariant, not a loop) | ast_to_sst.rs:2935-2941 | unclassified |
| `cannot show this call will not unwind ...` (no_unwind) | sst_to_air.rs:1996-2014 | unclassified |
| atomic update and invariant-mask notes (`cannot show the atomic update was committed`, `possible invariant collision`, `cannot show invariant namespace is in the mask ...`, ...) | sst_to_air.rs:1835-1848, ast_to_sst.rs:1300-1309, 3095-3104, 3340-3347; inv_masks.rs | unclassified |
| `recommendation not met...` | ast_to_sst.rs:1945-1958, 2188-2198; sst_to_air.rs:1951 | not an obligation (Function-Recommends queries, section 1.4) |
| `split assertion failure` etc. (def.rs:306-308) | `--expand-errors` only | not an obligation |
| `EnsuresSafeApiCheck` messages (`-V check-api-safety`) | safe_api.rs | unclassified |

### 2.2 Are bounds checks distinguishable from library preconditions?

- **[O]** Two different encodings. Slice and array indexing with `usize` is a built-in check with
  its own note (`precondition not met: index in bounds for this access`). `Vec` indexing with
  `usize`, read or write, is a callee precondition of the vstd functions `vec_index` and
  `vec_index_mut` (`requires i < vec.view().len()`): note `precondition not satisfied`, exactly like
  any library call. Other indexing (ranges, other containers) is a callee precondition of
  `core::ops::Index::index` (the `index_req` of vstd's `IndexSpec`).
- They are distinguishable only by the callee: the goal head `req%<callee>` in the SMT text, the
  `filter` field of the AIR assert (`(vstd!std_specs.vec.vec_index.)`; `evidence/air-callee-requires.txt`
  shows the same field for other calls), or `StmX::Call.fun` in SST. The note and the AssertId do
  not distinguish them.
- **[O]** Library preconditions that state a bound but are not indexing (`Vec::remove(i)`,
  `Vec::insert`, `Vec::set`) are ordinary callee preconditions, and the callee is the std function
  itself (`req%alloc!vec.impl&%1.remove.`), not a vstd function: vstd attaches the spec with
  `assume_specification`.
- **[O]** A callee precondition is one goal per call: one `req%<callee>(args)` application covers all
  requires clauses of the callee; which clause failed is recovered from the global labels of the
  `req%` definition and shown as the secondary `failed precondition` span.

### 2.3 Overflow versus underflow versus other arithmetic

- **[S]/[O]** Overflow and underflow are one goal: a range check `uInv w (op ...)` /
  `iInv w (op ...)` with one note for both directions (ast_to_sst.rs:3938-3948). The direction is not
  recorded. It can be inferred where only one direction is possible (unsigned `Add`/`Mul`: overflow
  only; unsigned `Sub`: underflow only; signed: both), from the operator and the `uInv`/`iInv` head.
  The glossary already puts underflow under arithmetic_overflow, so no split is needed.
- Division by zero, signed-division overflow, and shift range have their own notes (table above).

## 3. Result reporting (OQ-17)

### 3.1 Exit code and `--output-json` per kind of run

`evidence/usage-variants.txt`, `evidence/pass-result.txt`, `evidence/fail-result.txt` **[O]**:

| Run | Exit | stdout JSON | `verification-results` | stderr |
|---|---|---|---|---|
| verifies | 0 | yes | `encountered-error: false, encountered-vir-error: false, success: true, verified: 34, errors: 0` | empty |
| verification failures | 1 | yes | `encountered-error: true, encountered-vir-error: false, success: false, verified: 6, errors: 28` | error diagnostics, one per reported goal, plus notes |
| unrecognized flag (`--no-such-flag`, passed on to rustc) | 1 | yes | `encountered-error: true, ..., errors: 0` | plain text `error: Unrecognized option: 'no-such-flag'` (not JSON) |
| unrecognized `-V` option | 255 | no | n/a | plain text `Error: unexpected extended option -V no-such-option` |
| malformed rustc argument (`--cfg`) | 1 | yes | `errors: 0` | JSON diagnostic, no span |
| missing input file | 1 | no | n/a | plain text with ANSI colour codes |
| rustc type error | 1 | yes | `errors: 0` | JSON diagnostic with `code: E0308` |
| borrow-check error next to a failing assert | 1 | yes | `verified: 0, errors: 0` | `E0382` only; the failing assert is not checked |
| Verus mode error | 1 | yes | `encountered-vir-error: true`, no `verified`/`errors` fields | JSON diagnostic, `code: null` |
| Verus trigger error next to a failing assert | 1 | yes | `encountered-vir-error: true` | trigger error only |

- **[S]** Exit status is 1 whenever rustc's session has an error, including verification errors
  (`rust_verify/src/main.rs:557-561`), and -1 (255) for Verus option errors
  (`rust_verify/src/config.rs:240-242`). A Rust panic (internal error, solver version mismatch,
  `smt_verify.rs:195`) exits with 101 (Rust default, not observed).
- **[S]** `errors` counts queries whose first check failed or exceeded the rlimit, not goals or
  diagnostics (`verifier.rs:862-866, 884-888, 909-913`): the failing run has 28 queries with errors
  and 31 error diagnostics. `success` is present only when the entire crate is verified
  (`main.rs:531-535`); with `--verify-function` it is absent (`evidence/multiple-errors.txt`).
- **[S]** Verification is skipped when rustc, mode checking, or lifetime checking reported an
  error (`verifier.rs:3249, 3303-3313`; driver.rs:89-111). VIR errors raised during or after
  verification set `encountered-vir-error` (`verifier.rs:3364-3374`), which also drops the
  `verified`/`errors` fields.
- **[O]** `--output-json` contains no per-failure data. `func-details` has one entry per function
  (vstd included) with `obligation_proof_notes`/`failed_proof_notes`, which hold only proof-note
  labels; both are empty in every run here.

### 3.2 Per-failure data comes from `--error-format=json`, not `--output-json`

- **[O]** Verus passes `--error-format=json` to rustc, and its verification errors are then rustc
  JSON diagnostics on stderr, one per line, with level, message (the goal's note), and spans with
  `is_primary`, `label`, byte offsets, lines, and columns (1-based, end exclusive), and a
  `rendered` text. Example (`evidence/fail-result.txt`):

  ```
  D error code=None | postcondition not satisfied | primary=['fail/lib.rs:19:9-19:14'] | secondary=["fail/lib.rs:22:9-22:17 'at this exit'"]
  D error code=None | precondition not satisfied | primary=['fail/lib.rs:107:5-107:9'] | secondary=["std_specs/vec.rs:55:9-55:29 'failed precondition'"]
  D error code=None | function body check: Resource limit (rlimit) exceeded; consider rerunning with --profile for more details | primary=['fail/lib.rs:184:7-184:44']
  D error code=None | aborting due to 31 previous errors | primary=[]
  ```
- **[O]** Secondary spans into vstd use vstd-relative paths (`std_specs/vec.rs`), not Source_Files.
- **[O]** Some stderr lines are not JSON even with the flag (unrecognized flag, missing file), and
  the human-readable form without the flag is in `evidence/fail-stderr-human.txt`.

### 3.3 Does each reported error correspond to exactly one goal?

- **[S]/[O]** Within one query, yes for goal-level errors: each reported error is the first label
  that is true in the model, and that label is then disabled (smt_verify.rs:449-461), so no goal is
  reported twice and each error names one label.
- **[O]** Not every failing goal is reported. With the default `--multiple-errors 2`, `f_multi`
  (five failing goals) reports two errors plus the note `function body check: not all errors may
  have been reported; rerun with a higher value for --multiple-errors ...`; with `0`, one error;
  with `10`, all five, each once (`evidence/multiple-errors.txt`). `--expand-errors` adds a note
  `diagnostics via expansion ...`, not errors.
- **[O]** One source construct can give several errors that are different goals: an ensures clause
  failing at two exits gives two errors with the same primary span and different secondary spans
  (`f_ensures_two_exits`, `evidence/fail-result.txt`).
- **[O]** Query-level errors name no goal: rlimit exceeded (`<desc>: Resource limit (rlimit)
  exceeded; ...` at the function's name span; `f_rlimit`'s query has three goals, all `unknown` at
  that limit, `evidence/fail-per-goal.txt`). **[S]** Also query-level: a bit_vector spinoff with
  several ensures (single-check query, `smt_verify.rs:367-371`, reported as the query description),
  and a failed check whose model is unavailable (`smt_verify.rs:437-441`, reported as
  `context.desc` at the function span, `verifier.rs:884-899`). `<desc>` is `function body check`,
  `while loop`, `assert_nonlinear_by`, or a bit_vector description (sst_to_air.rs:2276-2310,
  2914-2921, 3121-3128, 3294-3301).

## 4. Bearing on the requirements

- **Req 6.1** ("each goal that Verus checks with Z3 ... counting each goal separately"): the goal
  labels give this directly, but Function-Recommends and expand-errors queries also check goals
  with Z3 that are not verification conditions (1.4); trivially `true` goals exist (1.2). The text
  needs an exclusion for recommends queries.
- **Req 6.3, 6.5, D-6**: a `Vec` index goal *is* a callee precondition of a vstd function and also
  the indexing expression of 6.8's bounds kind. Read literally, 6.5 then makes it unclassified
  (matched to more than one kind). The classifier needs a precedence (bounds before
  callee_precondition for the index functions), and 6.5 or D-6 should say so. Bound-like library
  preconditions that are not indexing (`Vec::remove`) stay Spec under 6.3.
- **Req 6.5** turns every division into an Unclassified_Obligation with an Unsupported_Feature
  Diagnostic unless the kinds are extended: one Diagnostic per `/` or `%` in the crate.
- **Req 6.8, D-12**: Verus's primary spans match 6.8 for every kind: ensures clause, call
  expression, index expression, arithmetic expression, recursive call, loop header. Exception: for
  assertion the span is the asserted expression (or the `assert` keyword for bit_vector), not the
  whole statement. The callee's requires clause is only a secondary span, and one goal covers all
  of the callee's requires clauses (2.2), which supports D-12's current choice (call expression);
  the alternative would need per-clause goals that the query does not have. For termination the
  decreases clause appears in no span; the recursive call or loop header is what Verus reports.
- **Req 2.3** ("lists each Failed_Obligation once" with its Goal_Element span and Verus's message):
  holds for goal-level errors (3.3). It cannot hold as written for an rlimit failure: that error
  covers every goal of the query and has the function's span, not a Goal_Element. Under the
  default `--multiple-errors 2` the list is also incomplete, which Verus says in a note.
- **Req 1.5, 2.1**: distinguishing a verification failure from other errors needs both
  `--output-json` (exit code alone is 1 for both) and the stderr diagnostics, see Decision 3.
  `--error-format=json` is an added Verus argument (D-9).

## 5. Where design.md does not hold at 426d8b0

- **F5**: correct about one check-sat per query and one location label per goal. Wrong that Verus
  has a `confirm_label` routine or ever enables exactly one label; it disables labels one at a time
  as it finds errors (1.2).
- **F6**: wrong at this commit. There is no `AssertIdKind` and no `vir/src/vir_observer.rs`
  (nor `air/src/air_observer.rs`, `air/src/query_result_observer.rs`,
  `rust_verify/src/observers.rs`, which also affects F7). AssertIds are untyped, absent for loop
  invariants, decreases, and termination, and shared by the ensures clauses of one return (1.3).
  The `AxiomInfoFilter` of an assert names the *callee* for a call and is empty otherwise; it does
  not name the function being verified. Kinds come from the message note, refined by the callee.
- **F10**: `--output-json` emits only per-run counts (per query) and timing, nothing per failure;
  per-failure spans and messages come from rustc's `--error-format=json` on stderr (3.2).
- **Fallback approach (design, "SMT-text capture")**: the SMT log carries only the note of each
  goal and the AIR log only the note and label texts, with no spans; the SST log has spans and
  AssertIds but in a different numbering than the labels (1.3). Goal_Element spans of goals that
  hold are therefore not recoverable from the logs without re-deriving Verus's traversal; the
  fallback would mark them unmapped. The kind (note + callee) is recoverable from the SMT text.

## 6. Unknowns

- Whether `--error-format=json` behaves the same under `cargo verus` (only direct `verus` runs were
  tested), and how diagnostics inside user macro expansions fill the `expansion` field (Spike 1/7).
- Exit code and output of a Verus panic (101 expected from Rust, not observed).
- Whether rustc's later EXEC pass can report non-verification errors in the same run as
  verification errors (driver.rs:89-111 says the EXEC pass runs after verification); not
  reproduced; Decision 3 treats it as a Verus error.
- Order of diagnostics with `--num-threads` > 1 (all runs here used one thread).
- The note tables in 2.1 cover the sites found by searching `vir/src` for assertion constructors;
  notes from other crates (e.g. `state_machines_macros` output) were not reviewed.

## Decision

### 1. Classifier rules (goal to Obligation_Kind)

Apply to each goal label of each query, in this order; first match wins. The rules are disjoint,
so Req 6.5's "more than one kind" arises only for notes not in the table. The note is
`Message.note` in the patched Verus, or the `;;` comment above the label in `--log smt`; the callee
is the AIR `filter` / `StmX::Call.fun` in the patched Verus, or the `req%<callee>.` head of the goal
expression in the SMT text.

0. Query is `Function-Recommends` or an `--expand-errors` query: not a Proof_Obligation
   (recommendation; Req 6.1 needs the exclusion stated).
1. Note `precondition not satisfied` and callee in {`vstd::std_specs::vec::vec_index`,
   `vstd::std_specs::vec::vec_index_mut`} (SMT: `req%vstd!std_specs.vec.vec_index.`,
   `req%vstd!std_specs.vec.vec_index_mut.`): **bounds** (B1).
2. Note `precondition not satisfied` and callee `core::ops::index::Index::index` or
   `core::ops::index::IndexMut::index_mut` (SMT: `req%core!ops.index.Index.index.` ...):
   **bounds** (B2; recommendation, since a user can also call `Index::index` directly).
3. Note `precondition not satisfied`, any other callee: **callee_precondition**, whether the callee
   is local, vstd, or std with a vstd spec.
4. Note `precondition not met: index in bounds for this access`: **bounds**.
5. Note `possible arithmetic underflow/overflow`, `possible overflow case for signed ...`, or
   `possible bit shift underflow/overflow`: **arithmetic_overflow** (the bit-shift mapping is a
   recommendation).
6. Note `possible division by zero`: **unclassified** under the current kind list. Recommendation:
   the user adds a Safety kind `division_by_zero` (or folds it into arithmetic_overflow); otherwise
   every division gives an Unsupported_Feature Diagnostic.
7. Note `postcondition not satisfied` or `unable to prove post-condition of closure`:
   **postcondition**.
8. Note `assertion failed`, `requires not satisfied`, or `bitvector assertion not satisfied`:
   **assertion**.
9. Note `invariant not satisfied before loop`, `invariant not satisfied at end of loop body`, or
   `loop invariant not satisfied`: **loop_invariant**.
10. Note `could not prove termination`, `decreases not satisfied at end of loop`,
    `decreases not satisfied at continue`, or `unable to show termination via \`decreases_by\` lemma`:
    **termination**.
11. Anything else (type invariant, union variant, open_invariant, no_unwind, atomic update and
    invariant-mask notes, unknown notes): **unclassified**, with the Req 6.5 Diagnostic.

The note strings are per Verus version: keep the table in `pinned.rs` next to the version and test
it with this reproducer's two crates. Overflow and underflow are one goal and both are
arithmetic_overflow; the direction is not needed.

### 2. Per-goal Obligation_Query

A goal is (query, `%%location_label%%N`); its owning function is the function of the query
(`;; Function-Def <fn>`, `CommandContext.fun`), which is the caller for callee_precondition. The
Obligation_Query of goal N is the query as Verus sent it with every other goal label of that query
disabled, by `(assert (not %%location_label%%M))` for each M ≠ N inside the Check's push/pop
(observed equal to passing the negations to `check-sat-assuming`). Leave `%%location_label%%N`
free (or assert it) and pass only the hypothesis Labels of Spike 1 as assumptions, so the goal
labels never enter an Unsat_Core. Do not touch `%%global_location_label%%`, switch, or break
labels. The assumed copies of earlier goals stay as Hypotheses of the earlier goal's
Source_Element. Each query must be split this way, including single-goal queries, spinoff files,
and `Spec-Termination` queries.

### 3. Result classification (verified / verification failure / Verus error)

Run Verus with `--output-json --error-format=json` added (D-9: record both as Verus_Cov-added
arguments). Then, in order:

1. Verus could not be started: Verus_Error (Req 1.12).
2. **Verified** if exit code is 0, stdout parses as the `--output-json` object, and
   `verification-results` has `encountered-error: false`, `encountered-vir-error: false`,
   `errors: 0` (and `success: true` when present).
3. **Verification failure** if exit code is 1, stdout parses, `encountered-vir-error` is false,
   `errors` is present and at least 1, every stderr line is a JSON diagnostic, and every diagnostic
   of level `error` either is the summary `aborting due to N previous error(s)` or has `code: null`
   and a message that is a goal note of the Decision 1 table or matches
   `^.+: Resource limit \(rlimit\) exceeded`. Each other error diagnostic is one Failed_Obligation:
   its primary span is the Goal_Element span (Req 17 rules apply), its `message` the unchanged
   error text. An rlimit diagnostic is a Failed_Obligation for the whole query, with the function's
   span (recommendation; Req 2.3 needs wording for it). Notes `... not all errors may have been
   reported ...` become Diagnostics in the verification_failed report (recommendation).
4. Anything else is a **Verus error**: exit code 255 or 101, no or unparsable JSON, `errors: 0`
   with `encountered-error: true`, `encountered-vir-error: true`, a non-JSON stderr line, or an
   error diagnostic with a rustc code or an unknown message. For Req 1.5, print each JSON line's
   `rendered` text and every non-JSON line unchanged.

Recommendation, not adopted here: do not raise `--multiple-errors` on the user's behalf; the
verification_failed report then lists the failures Verus reported, which Req 2.3 accepts by the
definition of Failed_Obligation, and carries Verus's note when the list may be incomplete.
