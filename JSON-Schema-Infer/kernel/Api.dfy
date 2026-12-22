// The Kernel's public surface: the functions the adapter may call, and
// nothing else.
//
// Every function here is total on its declared type. None has a `requires`
// clause: an entry point first decides what the inner function relies on
// (well-formedness of the values and schema documents it is given, and
// Guardedness of the documents) and returns a declared error value when a
// check fails. So the compiled code is safe to call with any value of the
// compiled types, and raises no exception the source does not declare.
//
// The error values are
//   `NotWellFormed`  a JSON value or a schema document is not well-formed;
//   `NotGuarded`     a reference names a missing `$defs` entry, or the
//                    unguarded references of a document form a cycle;
//   `BadPointer`     a pointer does not name a Removable_Keyword of the
//                    document or, for `Disjoint`, `Fold` and `Unfold`, a
//                    subschema of it;
//   `NotNaive`       an argument of `Join` is not a Naive_Merge schema;
//   `Refused`        a constructor of `Build` was given a candidate that an
//                    observed quantity violates or that is no candidate, or
//                    subschemas that do not cover the observed values; `Fold`
//                    was given a name taken by another entry, `Unfold` a
//                    subschema that is not only a `$ref`, or the document
//                    either would return is not Guarded.
//
// Every entry point that takes a schema document checks it the same way
// (`Admit`: well-formed, then Guarded), whether or not the inner function
// needs both. A caller therefore learns of a bad document at the first call
// that receives it, and a document one entry point returns (`RemoveAt`,
// `Strip`, `Canon`, `Fold`, `Unfold`) is checked again by the next entry
// point it is passed to.
//
// `Fold` and `Unfold` are here for tests, as the constructors of `Build` are.
//
// The constructors of `Build` (`EnumOf` to `NamesOver`) are here for tests:
// production code does not call them. They take no schema document, so they
// check only that the observed values are well-formed.
//
// For each entry point one lemma states that, when the checks pass, the
// result is the inner function's result (`...IsInner`), and one lemma states
// what the answer then means in terms of `Valid`, by the Kernel's theorem for
// that function.
//
// This module uses no `expect`, no method, no `{:extern}`, and no partial
// operation: it indexes a sequence only within its length and divides nothing.
//
// Mutations of this module, for a check by hand; the entries of the mutation
// register (verification/mutations.toml) are those of the theorems, in the
// modules that hold them. A code mutation, `Check` answering without the
// Guardedness check, is refused by the verifier at the call of
// `Check.Check`, whose precondition is `Guarded(root)`. A statement
// mutation, `WidensIsSound` without `Widens(root, root') == Ok(true)`, makes
// that lemma fail.

module Api {

  import J = Json
  import S = Schema
  import G = Guard
  import V = Valid
  import C = Check
  import N = Naive
  import W = Widen
  import K = Canon
  import I = Include
  import B = Build
  import D = Disjoint

  export
    provides J, S, G, V, C, N, W, K, I, B, D
    reveals Error, Result
    provides Version
    provides WellFormedValue, WellFormedRoot, WellFormedKeywords
    provides Guard, UnguardedRefs, Check, CheckAll, NaiveOf, Join
    provides Widens, KeywordCount, RemoveAt, IsMonotone, Strip
    provides WellFormedValueIsInner, WellFormedRootIsInner, WellFormedKeywordsIsInner, WellFormedRootHasWellFormedKeywords
    provides GuardIsInner, GuardDecides, UnguardedRefsIsInner
    provides CheckIsInner, CheckDecides, CheckAllIsCheck, CheckAllDecides
    provides NaiveOfIsInner, NaiveOfIsSound, JoinIsInner, JoinIsSound
    provides WidensIsInner, WidensIsSound
    provides KeywordCountIsInner, RemoveAtIsInner, IsMonotoneIsInner, RemovalIsProgress
    provides StripIsInner, StripIsNeutral
    provides Includes, IncludesIsInner, IncludesIsSound, CounterexampleRefutes
    provides Disjoint, DisjointIsInner, DisjointIsSound
    provides EnumOf, BoundOk, RequiredOf, ClosedOver, TupleOver, UniqueOk, NamesOver
    provides EnumOfIsInner, BoundOkIsInner, RequiredOfIsInner, ClosedOverIsInner, TupleOverIsInner
    provides UniqueOkIsInner, NamesOverIsInner, EnumOfIsSound, BoundOkIsSound, RequiredOfIsSound, UniqueOkIsSound
    provides Canon, Fold, Unfold, CanonIsInner, FoldIsInner, UnfoldIsInner
    provides CanonIsFaithful, FoldIsSound, UnfoldIsSound

  // The version of the Kernel's public surface. It changes when the meaning
  // of an entry point or the shape of a Kernel type changes.
  const Version: string := "0.3.0"

  datatype Error = NotWellFormed | NotGuarded | BadPointer | NotNaive | Refused

  datatype Result<T> = Ok(value: T) | Err(error: Error)

  // ---------------------------------------------------------------------
  // The checks every entry point makes first
  // ---------------------------------------------------------------------

  // Every object in the value has distinct keys in code-point order.
  predicate WellFormedValue(v: J.Json)
  {
    J.WellFormed(v)
  }

  // The schema document satisfies the draft's own constraints on a schema.
  predicate WellFormedRoot(root: S.Root)
  {
    S.WellFormedRoot(root)
  }

  // One schema object satisfies those constraints, its subschemas aside. The
  // adapter asks this of each schema object it builds, so that it can name
  // the place of a malformed keyword; `WellFormedRoot` decides the document.
  predicate WellFormedKeywords(k: S.Keywords)
  {
    S.KeywordsWellFormed(k)
  }

  // The error a schema document is refused with, or none.
  function Admit(root: S.Root): S.Option<Error>
    ensures Admit(root).None? <==> S.WellFormedRoot(root) && G.Guarded(root)
    ensures Admit(root) == S.Some(NotWellFormed) <==> !S.WellFormedRoot(root)
  {
    G.GuardDecidesGuarded(root);
    if !S.WellFormedRoot(root) then S.Some(NotWellFormed)
    else if G.Guard(root).None? then S.Some(NotGuarded)
    else S.None
  }

  // ---------------------------------------------------------------------
  // Guard
  // ---------------------------------------------------------------------

  // The rank of each `$defs` entry of a well-formed, Guarded document.
  function Guard(root: S.Root): Result<map<string, nat>>
  {
    if !S.WellFormedRoot(root) then Err(NotWellFormed)
    else
      var ranks := G.Guard(root);
      if ranks.None? then Err(NotGuarded) else Ok(ranks.value)
  }

  // The entries the `$defs` entry `name` refers to outside every guard, and
  // nothing when the document has no such entry. The adapter reads it to
  // name a reference on a cycle when `Guard` answers `NotGuarded`.
  function UnguardedRefs(root: S.Root, name: string): set<string>
  {
    if name in root.defs then G.Refs(root.defs[name], true) else {}
  }

  // ---------------------------------------------------------------------
  // Check
  // ---------------------------------------------------------------------

  // Whether the document accepts the value, and if not, one keyword the
  // value fails and where.
  function Check(root: S.Root, v: J.Json, o: V.Oracles): Result<C.Verdict>
  {
    var refused := Admit(root);
    if refused.Some? then Err(refused.value)
    else if !J.WellFormed(v) then Err(NotWellFormed)
    else Ok(C.Check(root, v, o))
  }

  // `Check` for each value of a sequence. The document is admitted once, and
  // a value that is not well-formed gives its own error.
  function CheckAll(root: S.Root, vs: seq<J.Json>, o: V.Oracles): Result<seq<Result<C.Verdict>>>
  {
    var refused := Admit(root);
    if refused.Some? then Err(refused.value)
    else Ok(seq(|vs|, i requires 0 <= i < |vs| =>
      if !J.WellFormed(vs[i]) then Err(NotWellFormed) else Ok(C.Check(root, vs[i], o))))
  }

  // ---------------------------------------------------------------------
  // Naive_Merge
  // ---------------------------------------------------------------------

  // The Naive_Merge schema of one value.
  function NaiveOf(v: J.Json): Result<S.Schema>
  {
    if !J.WellFormed(v) then Err(NotWellFormed) else Ok(N.NaiveOf(v))
  }

  // The join of two Naive_Merge schemas.
  function Join(a: S.Schema, b: S.Schema): Result<S.Schema>
  {
    if !N.IsNaive(a) || !N.IsNaive(b) then Err(NotNaive) else Ok(N.Join(a, b))
  }

  // ---------------------------------------------------------------------
  // Widening and removal
  // ---------------------------------------------------------------------

  // Whether the check finds `root'` to be a Widening of `root`.
  function Widens(root: S.Root, root': S.Root): Result<bool>
  {
    var refused, refused' := Admit(root), Admit(root');
    if refused.Some? then Err(refused.value)
    else if refused'.Some? then Err(refused'.value)
    else Ok(W.Widens(root, root'))
  }

  // The number of Removable_Keywords in the document.
  function KeywordCount(root: S.Root): Result<nat>
  {
    var refused := Admit(root);
    if refused.Some? then Err(refused.value) else Ok(W.KeywordCount(root))
  }

  // The document without the Removable_Keyword the pointer names.
  function RemoveAt(root: S.Root, p: J.Pointer): Result<S.Root>
  {
    var refused := Admit(root);
    if refused.Some? then Err(refused.value)
    else
      var removal := W.RemoveAt(root, p);
      if removal.NotRemovable? then Err(BadPointer) else Ok(removal.root)
  }

  // Whether the Removable_Keyword the pointer names is at a
  // Monotone_Position: under no `not`, `if` or `oneOf` branch, and in no
  // `$defs` entry that such a place refers to.
  function IsMonotone(root: S.Root, p: J.Pointer): Result<bool>
  {
    var refused := Admit(root);
    if refused.Some? then Err(refused.value)
    else if W.RemoveAt(root, p).NotRemovable? then Err(BadPointer)
    else Ok(W.IsMonotone(root, p))
  }

  // ---------------------------------------------------------------------
  // Strip
  // ---------------------------------------------------------------------

  // The document with no annotation anywhere.
  function Strip(root: S.Root): Result<S.Root>
  {
    var refused := Admit(root);
    if refused.Some? then Err(refused.value) else Ok(K.Strip(root))
  }

  // ---------------------------------------------------------------------
  // The canonical form, and references
  // ---------------------------------------------------------------------

  // The document in canonical form: `required`, `enum`, `type` and each list
  // of `dependentRequired` sorted with duplicates removed, and no `$schema`
  // or `x-provenance` in an annotation field.
  function Canon(root: S.Root): Result<S.Root>
  {
    var refused := Admit(root);
    if refused.Some? then Err(refused.value) else Ok(K.Canon(root))
  }

  // What `Fold` and `Unfold` of `Canon.dfy` return, as a result: a pointer
  // that names no subschema is `BadPointer`, every other refusal `Refused`.
  function Refolded(r: K.Refolding): Result<S.Root>
  {
    if r.Refolded? then Ok(r.root) else if r.NoSuchPlace? then Err(BadPointer) else Err(Refused)
  }

  // The document with a `$ref` to the entry `name` in place of the subschema
  // the pointer names; the entry is that subschema.
  function Fold(root: S.Root, p: J.Pointer, name: string): Result<S.Root>
  {
    var refused := Admit(root);
    if refused.Some? then Err(refused.value) else Refolded(K.Fold(root, p, name))
  }

  // The document with the entry a `$ref` names in place of the `$ref` the
  // pointer names.
  function Unfold(root: S.Root, p: J.Pointer): Result<S.Root>
  {
    var refused := Admit(root);
    if refused.Some? then Err(refused.value) else Refolded(K.Unfold(root, p))
  }

  // ---------------------------------------------------------------------
  // Inclusion
  // ---------------------------------------------------------------------

  // Whether the check shows that `root'` accepts every value `root` accepts.
  // `depth` bounds a chain of questions and `comparisons` their number; a
  // `false` says only that the check did not show it within the two.
  function Includes(root: S.Root, root': S.Root, depth: nat, comparisons: nat): Result<bool>
  {
    var refused, refused' := Admit(root), Admit(root');
    if refused.Some? then Err(refused.value)
    else if refused'.Some? then Err(refused'.value)
    else Ok(I.Includes(depth, comparisons, root, root'))
  }

  // ---------------------------------------------------------------------
  // Disjointness
  // ---------------------------------------------------------------------

  // Whether the check finds that no value is accepted by both of the two
  // subschemas the pointers name. A `false` says only that the check did not
  // find it.
  function Disjoint(root: S.Root, p1: J.Pointer, p2: J.Pointer): Result<bool>
  {
    var refused := Admit(root);
    if refused.Some? then Err(refused.value)
    else
      var b1, b2 := D.At(root, p1), D.At(root, p2);
      if b1.None? || b2.None? then Err(BadPointer)
      else Ok(&& G.Refs(b1.value, false) <= root.defs.Keys
              && G.Refs(b2.value, false) <= root.defs.Keys
              && D.Disjoint(root, b1.value, b2.value))
  }

  // ---------------------------------------------------------------------
  // The reference constructors of the closing Constraints
  // ---------------------------------------------------------------------

  // The schema object of a constructor's answer.
  function Constraint(outcome: B.Outcome): Result<S.Schema>
  {
    if outcome.Violated? then Err(Refused) else Ok(S.Node(outcome.keywords))
  }

  // `const` for one distinct value, otherwise `enum` of the distinct values.
  function EnumOf(vs: seq<J.Json>): Result<S.Schema>
  {
    if !S.AllValuesWellFormed(vs) then Err(NotWellFormed) else Ok(S.Node(B.EnumOf(vs)))
  }

  // The candidate for the bound keyword `name`, when no observed quantity
  // violates it.
  function BoundOk(name: string, candidate: real, vs: seq<J.Json>): Result<S.Schema>
  {
    if !S.AllValuesWellFormed(vs) then Err(NotWellFormed)
    else
      var bound := B.BoundNamed(name, candidate);
      if bound.None? then Err(Refused) else Constraint(B.BoundOk(bound.value, vs))
  }

  // `required`: the keys present in every observed object.
  function RequiredOf(vs: seq<J.Json>): Result<S.Schema>
  {
    if !S.AllValuesWellFormed(vs) then Err(NotWellFormed) else Ok(S.Node(B.RequiredOf(vs)))
  }

  // `additionalProperties: false` beside `properties` that list every
  // observed key.
  function ClosedOver(vs: seq<J.Json>, properties: seq<(string, S.Schema)>): Result<S.Schema>
  {
    if !S.AllValuesWellFormed(vs) then Err(NotWellFormed) else Constraint(B.ClosedOver(vs, properties))
  }

  // `prefixItems` with `items: false`, one position per index up to the
  // longest observed array.
  function TupleOver(vs: seq<J.Json>, positions: seq<S.Schema>): Result<S.Schema>
  {
    if !S.AllValuesWellFormed(vs) then Err(NotWellFormed) else Constraint(B.TupleOver(vs, positions))
  }

  // `uniqueItems`, when no observed array holds two equal elements.
  function UniqueOk(vs: seq<J.Json>): Result<S.Schema>
  {
    if !S.AllValuesWellFormed(vs) then Err(NotWellFormed) else Constraint(B.UniqueOk(vs))
  }

  // `propertyNames`, `minProperties` and `maxProperties` from the observed
  // key sets.
  function NamesOver(vs: seq<J.Json>, names: S.Schema): Result<S.Schema>
  {
    if !S.AllValuesWellFormed(vs) then Err(NotWellFormed) else Ok(S.Node(B.NamesOver(vs, names)))
  }

  // =====================================================================
  // Each entry point is the inner function when the checks pass
  // =====================================================================

  lemma WellFormedValueIsInner(v: J.Json)
    ensures WellFormedValue(v) == J.WellFormed(v)
  {
  }

  lemma WellFormedRootIsInner(root: S.Root)
    ensures WellFormedRoot(root) == S.WellFormedRoot(root)
  {
  }

  lemma WellFormedKeywordsIsInner(k: S.Keywords)
    ensures WellFormedKeywords(k) == S.KeywordsWellFormed(k)
  {
  }

  // A well-formed document has a well-formed root schema object.
  lemma WellFormedRootHasWellFormedKeywords(root: S.Root)
    requires WellFormedRoot(root) && root.schema.Node?
    ensures WellFormedKeywords(root.schema.keywords)
  {
  }

  lemma GuardIsInner(root: S.Root)
    requires S.WellFormedRoot(root) && G.Guarded(root)
    ensures Guard(root) == Ok(G.Ranks(root))
  {
    G.GuardDecidesGuarded(root);
  }

  // `Guard` answers with ranks exactly for the well-formed, Guarded
  // documents, and each error has one cause.
  lemma GuardDecides(root: S.Root)
    ensures Guard(root).Ok? <==> S.WellFormedRoot(root) && G.Guarded(root)
    ensures Guard(root) == Err(NotWellFormed) <==> !S.WellFormedRoot(root)
    ensures Guard(root) == Err(NotGuarded) <==> S.WellFormedRoot(root) && !G.Guarded(root)
    ensures Guard(root).Ok? ==> G.RanksOk(root, Guard(root).value)
  {
    G.GuardDecidesGuarded(root);
  }

  lemma UnguardedRefsIsInner(root: S.Root, name: string)
    requires name in root.defs
    ensures UnguardedRefs(root, name) == G.Refs(root.defs[name], true)
  {
  }

  lemma CheckIsInner(root: S.Root, v: J.Json, o: V.Oracles)
    requires S.WellFormedRoot(root) && G.Guarded(root) && J.WellFormed(v)
    ensures Check(root, v, o) == Ok(C.Check(root, v, o))
  {
  }

  // `CheckAll` refuses a document exactly when `Check` does, with the same
  // error, and otherwise answers for each value what `Check` answers.
  lemma CheckAllIsCheck(root: S.Root, vs: seq<J.Json>, o: V.Oracles)
    ensures CheckAll(root, vs, o).Ok? <==> S.WellFormedRoot(root) && G.Guarded(root)
    ensures CheckAll(root, vs, o).Err? ==>
      forall v: J.Json :: Check(root, v, o) == Err(CheckAll(root, vs, o).error)
    ensures CheckAll(root, vs, o).Ok? ==>
      && |CheckAll(root, vs, o).value| == |vs|
      && forall i :: 0 <= i < |vs| ==> CheckAll(root, vs, o).value[i] == Check(root, vs[i], o)
  {
  }

  lemma NaiveOfIsInner(v: J.Json)
    requires J.WellFormed(v)
    ensures NaiveOf(v) == Ok(N.NaiveOf(v))
  {
  }

  lemma JoinIsInner(a: S.Schema, b: S.Schema)
    requires N.IsNaive(a) && N.IsNaive(b)
    ensures Join(a, b) == Ok(N.Join(a, b))
  {
  }

  lemma WidensIsInner(root: S.Root, root': S.Root)
    requires S.WellFormedRoot(root) && G.Guarded(root)
    requires S.WellFormedRoot(root') && G.Guarded(root')
    ensures Widens(root, root') == Ok(W.Widens(root, root'))
  {
  }

  lemma KeywordCountIsInner(root: S.Root)
    requires S.WellFormedRoot(root) && G.Guarded(root)
    ensures KeywordCount(root) == Ok(W.KeywordCount(root))
  {
  }

  lemma RemoveAtIsInner(root: S.Root, p: J.Pointer)
    requires S.WellFormedRoot(root) && G.Guarded(root)
    ensures W.RemoveAt(root, p).Removed? ==> RemoveAt(root, p) == Ok(W.RemoveAt(root, p).root)
    ensures W.RemoveAt(root, p).NotRemovable? ==> RemoveAt(root, p) == Err(BadPointer)
  {
  }

  lemma IsMonotoneIsInner(root: S.Root, p: J.Pointer)
    requires S.WellFormedRoot(root) && G.Guarded(root)
    ensures W.RemoveAt(root, p).Removed? ==> IsMonotone(root, p) == Ok(W.IsMonotone(root, p))
    ensures W.RemoveAt(root, p).NotRemovable? ==> IsMonotone(root, p) == Err(BadPointer)
  {
  }

  lemma StripIsInner(root: S.Root)
    requires S.WellFormedRoot(root) && G.Guarded(root)
    ensures Strip(root) == Ok(K.Strip(root))
  {
  }

  lemma CanonIsInner(root: S.Root)
    requires S.WellFormedRoot(root) && G.Guarded(root)
    ensures Canon(root) == Ok(K.Canon(root))
  {
  }

  lemma FoldIsInner(root: S.Root, p: J.Pointer, name: string)
    requires S.WellFormedRoot(root) && G.Guarded(root)
    ensures var r := K.Fold(root, p, name);
            && (r.Refolded? ==> Fold(root, p, name) == Ok(r.root))
            && (r.NoSuchPlace? ==> Fold(root, p, name) == Err(BadPointer))
            && (!r.Refolded? && !r.NoSuchPlace? ==> Fold(root, p, name) == Err(Refused))
  {
  }

  lemma UnfoldIsInner(root: S.Root, p: J.Pointer)
    requires S.WellFormedRoot(root) && G.Guarded(root)
    ensures var r := K.Unfold(root, p);
            && (r.Refolded? ==> Unfold(root, p) == Ok(r.root))
            && (r.NoSuchPlace? ==> Unfold(root, p) == Err(BadPointer))
            && (!r.Refolded? && !r.NoSuchPlace? ==> Unfold(root, p) == Err(Refused))
  {
  }

  lemma IncludesIsInner(root: S.Root, root': S.Root, depth: nat, comparisons: nat)
    requires S.WellFormedRoot(root) && G.Guarded(root)
    requires S.WellFormedRoot(root') && G.Guarded(root')
    ensures Includes(root, root', depth, comparisons) == Ok(I.Includes(depth, comparisons, root, root'))
  {
  }

  lemma DisjointIsInner(root: S.Root, p1: J.Pointer, p2: J.Pointer)
    requires S.WellFormedRoot(root) && G.Guarded(root)
    ensures D.At(root, p1).None? || D.At(root, p2).None? ==> Disjoint(root, p1, p2) == Err(BadPointer)
    ensures Disjoint(root, p1, p2) == Ok(true) ==>
              D.At(root, p1).Some? && D.At(root, p2).Some?
              && D.Disjoint(root, D.At(root, p1).value, D.At(root, p2).value)
  {
  }

  lemma EnumOfIsInner(vs: seq<J.Json>)
    requires S.AllValuesWellFormed(vs)
    ensures EnumOf(vs) == Ok(S.Node(B.EnumOf(vs)))
  {
  }

  lemma BoundOkIsInner(name: string, candidate: real, vs: seq<J.Json>)
    requires S.AllValuesWellFormed(vs)
    ensures BoundOk(name, candidate, vs).Ok? <==>
              B.BoundNamed(name, candidate).Some? && B.BoundOk(B.BoundNamed(name, candidate).value, vs).Built?
    ensures BoundOk(name, candidate, vs).Ok? ==>
              BoundOk(name, candidate, vs).value
              == S.Node(B.BoundOk(B.BoundNamed(name, candidate).value, vs).keywords)
    ensures BoundOk(name, candidate, vs).Err? ==> BoundOk(name, candidate, vs) == Err(Refused)
  {
  }

  lemma RequiredOfIsInner(vs: seq<J.Json>)
    requires S.AllValuesWellFormed(vs)
    ensures RequiredOf(vs) == Ok(S.Node(B.RequiredOf(vs)))
  {
  }

  lemma ClosedOverIsInner(vs: seq<J.Json>, properties: seq<(string, S.Schema)>)
    requires S.AllValuesWellFormed(vs)
    ensures B.ClosedOver(vs, properties).Built? ==>
              ClosedOver(vs, properties) == Ok(S.Node(B.ClosedOver(vs, properties).keywords))
    ensures B.ClosedOver(vs, properties).Violated? ==> ClosedOver(vs, properties) == Err(Refused)
  {
  }

  lemma TupleOverIsInner(vs: seq<J.Json>, positions: seq<S.Schema>)
    requires S.AllValuesWellFormed(vs)
    ensures B.TupleOver(vs, positions).Built? ==>
              TupleOver(vs, positions) == Ok(S.Node(B.TupleOver(vs, positions).keywords))
    ensures B.TupleOver(vs, positions).Violated? ==> TupleOver(vs, positions) == Err(Refused)
  {
  }

  lemma UniqueOkIsInner(vs: seq<J.Json>)
    requires S.AllValuesWellFormed(vs)
    ensures B.UniqueOk(vs).Built? ==> UniqueOk(vs) == Ok(S.Node(B.UniqueOk(vs).keywords))
    ensures B.UniqueOk(vs).Violated? ==> UniqueOk(vs) == Err(Refused)
  {
  }

  lemma NamesOverIsInner(vs: seq<J.Json>, names: S.Schema)
    requires S.AllValuesWellFormed(vs)
    ensures NamesOver(vs, names) == Ok(S.Node(B.NamesOver(vs, names)))
  {
  }

  // =====================================================================
  // What an answer means
  // =====================================================================

  // K1 at the surface: `Check` answers `Accept` exactly for the values the
  // document accepts, and never an error for a document and value that pass
  // the checks.
  lemma CheckDecides(root: S.Root, v: J.Json, o: V.Oracles)
    requires S.WellFormedRoot(root) && G.Guarded(root) && J.WellFormed(v)
    ensures Check(root, v, o).Ok?
    ensures Check(root, v, o) == Ok(C.Accept) <==> V.Valid(root, v, o)
  {
    C.CheckCorrect(root, v, o);
  }

  // K1 for a sequence: each answer is `Accept` exactly when the document
  // accepts that value.
  lemma CheckAllDecides(root: S.Root, vs: seq<J.Json>, o: V.Oracles)
    requires CheckAll(root, vs, o).Ok?
    requires forall i :: 0 <= i < |vs| ==> J.WellFormed(vs[i])
    ensures |CheckAll(root, vs, o).value| == |vs|
    ensures forall i :: 0 <= i < |vs| ==>
      (CheckAll(root, vs, o).value[i] == Ok(C.Accept) <==> V.Valid(root, vs[i], o))
  {
    CheckAllIsCheck(root, vs, o);
    forall i | 0 <= i < |vs|
      ensures CheckAll(root, vs, o).value[i] == Ok(C.Accept) <==> V.Valid(root, vs[i], o)
    {
      CheckDecides(root, vs[i], o);
    }
  }

  // K2 at the surface: the schema of a value is a Naive_Merge schema whose
  // document is well-formed and Guarded and accepts the value.
  lemma NaiveOfIsSound(v: J.Json, o: V.Oracles)
    requires NaiveOf(v).Ok?
    ensures N.IsNaive(NaiveOf(v).value)
    ensures S.WellFormedRoot(N.NaiveRoot(NaiveOf(v).value)) && G.Guarded(N.NaiveRoot(NaiveOf(v).value))
    ensures V.Valid(N.NaiveRoot(NaiveOf(v).value), v, o)
  {
    N.NaiveOfIsNaive(v);
    N.NaiveRootIsGuarded(N.NaiveOf(v));
    N.NaiveOfAccepts(v, o);
  }

  // The join of two Naive_Merge schemas is one, so its document passes the
  // checks of every other entry point.
  lemma JoinIsSound(a: S.Schema, b: S.Schema)
    requires Join(a, b).Ok?
    ensures N.IsNaive(Join(a, b).value)
    ensures S.WellFormedRoot(N.NaiveRoot(Join(a, b).value)) && G.Guarded(N.NaiveRoot(Join(a, b).value))
  {
    N.JoinIsNaive(a, b);
    N.NaiveRootIsGuarded(N.Join(a, b));
  }

  // K3 at the surface: a yes means every value the old document accepts,
  // the new one accepts.
  lemma WidensIsSound(root: S.Root, root': S.Root, v: J.Json, o: V.Oracles)
    requires Widens(root, root') == Ok(true)
    requires V.Valid(root, v, o)
    ensures V.Valid(root', v, o)
  {
    W.WidensSound(root, root', v, o);
  }

  // K4 at the surface: removing a keyword at a Monotone_Position gives a
  // document the inner check finds to be a Widening, with fewer keywords.
  lemma RemovalIsProgress(root: S.Root, p: J.Pointer)
    requires RemoveAt(root, p).Ok? && IsMonotone(root, p) == Ok(true)
    ensures W.Widens(root, RemoveAt(root, p).value)
    ensures W.KeywordCount(RemoveAt(root, p).value) < W.KeywordCount(root)
  {
    G.GuardDecidesGuarded(root);
    W.RemovalProgress(root, p);
  }

  // K8 at the surface: the stripped document passes the checks and accepts
  // the same values.
  lemma StripIsNeutral(root: S.Root, v: J.Json, o: V.Oracles)
    requires Strip(root).Ok?
    ensures S.WellFormedRoot(Strip(root).value) && G.Guarded(Strip(root).value)
    ensures V.Valid(root, v, o) <==> V.Valid(Strip(root).value, v, o)
  {
    K.StripKeepsWellFormed(root);
    K.AnnotationsNeutral(root, v, o);
  }

  // K7 at the surface: the canonical form passes the checks, is its own
  // canonical form, accepts the same values, and is the canonical form of
  // another document exactly when the two are equal under Requirement 2
  // criterion 7.
  lemma CanonIsFaithful(root: S.Root, other: S.Root, v: J.Json, o: V.Oracles)
    requires Canon(root).Ok?
    ensures S.WellFormedRoot(Canon(root).value) && G.Guarded(Canon(root).value)
    ensures Canon(Canon(root).value) == Canon(root)
    ensures V.Valid(root, v, o) <==> V.Valid(Canon(root).value, v, o)
    ensures Canon(other).Ok? ==> (Canon(root) == Canon(other) <==> K.Same(root, other))
  {
    K.CanonKeepsWellFormed(root);
    K.CanonFaithful(root, other, v, o);
  }

  // K9 at the surface: the document `Fold` returns is Guarded and accepts the
  // same values, and so does the document `Unfold` returns.
  lemma FoldIsSound(root: S.Root, p: J.Pointer, name: string, v: J.Json, o: V.Oracles)
    requires Fold(root, p, name).Ok?
    ensures G.Guarded(root) && G.Guarded(Fold(root, p, name).value)
    ensures V.Valid(root, v, o) <==> V.Valid(Fold(root, p, name).value, v, o)
  {
    K.FoldAccepts(root, p, name, v, o);
  }

  lemma UnfoldIsSound(root: S.Root, p: J.Pointer, v: J.Json, o: V.Oracles)
    requires Unfold(root, p).Ok?
    ensures G.Guarded(root) && G.Guarded(Unfold(root, p).value)
    ensures V.Valid(root, v, o) <==> V.Valid(Unfold(root, p).value, v, o)
  {
    K.UnfoldAccepts(root, p, v, o);
  }

  // K11 at the surface: a yes, under any limits, means every value the first
  // document accepts, the second accepts.
  lemma IncludesIsSound(root: S.Root, root': S.Root, depth: nat, comparisons: nat, v: J.Json, o: V.Oracles)
    requires Includes(root, root', depth, comparisons) == Ok(true)
    requires V.Valid(root, v, o)
    ensures V.Valid(root', v, o)
  {
    I.IncludesSound(depth, comparisons, root, root', v, o);
  }

  // A value `Check` accepts for the first document and refuses for the second
  // shows that the first is not included in the second.
  lemma CounterexampleRefutes(root: S.Root, root': S.Root, v: J.Json, o: V.Oracles)
    requires Check(root, v, o) == Ok(C.Accept)
    requires Check(root', v, o).Ok? && Check(root', v, o) != Ok(C.Accept)
    ensures V.Valid(root, v, o) && !V.Valid(root', v, o)
    ensures forall depth, comparisons: nat :: Includes(root, root', depth, comparisons) == Ok(false)
  {
    I.CounterexampleRefutes(root, root', v, o);
  }

  // K6 at the surface: a yes means no value is accepted by both of the
  // subschemas the pointers name, whatever the oracles answer.
  lemma DisjointIsSound(root: S.Root, p1: J.Pointer, p2: J.Pointer, v: J.Json, o: V.Oracles)
    requires Disjoint(root, p1, p2) == Ok(true)
    ensures G.Guarded(root) && D.At(root, p1).Some? && D.At(root, p2).Some?
    ensures V.Evaluable(root, G.Ranks(root), G.RootRank(root), D.At(root, p1).value)
    ensures V.Evaluable(root, G.Ranks(root), G.RootRank(root), D.At(root, p2).value)
    ensures !(&& V.Holds(root, G.Ranks(root), G.RootRank(root), D.At(root, p1).value, v, o)
              && V.Holds(root, G.Ranks(root), G.RootRank(root), D.At(root, p2).value, v, o))
  {
    var ranks, top := G.Ranks(root), G.RootRank(root);
    var b1, b2 := D.At(root, p1).value, D.At(root, p2).value;
    G.ResolvingIsWithinRootRank(root, ranks, b1);
    G.ResolvingIsWithinRootRank(root, ranks, b2);
    D.DisjointSound(root, ranks, top, b1, b2, v, o);
  }

  // K5 at the surface, for the constructors that take no subschema: the
  // Constraint accepts every observed value.
  lemma EnumOfIsSound(vs: seq<J.Json>, i: nat, o: V.Oracles)
    requires EnumOf(vs).Ok? && i < |vs|
    ensures G.Refs(EnumOf(vs).value, false) == {}
    ensures V.Accepts(EnumOf(vs).value, vs[i], o)
  {
    B.EnumOfSound(vs, i, o);
  }

  lemma BoundOkIsSound(name: string, candidate: real, vs: seq<J.Json>, i: nat, o: V.Oracles)
    requires BoundOk(name, candidate, vs).Ok? && i < |vs|
    ensures G.Refs(BoundOk(name, candidate, vs).value, false) == {}
    ensures V.Accepts(BoundOk(name, candidate, vs).value, vs[i], o)
  {
    B.BoundOkSound(B.BoundNamed(name, candidate).value, vs, i, o);
  }

  lemma RequiredOfIsSound(vs: seq<J.Json>, i: nat, o: V.Oracles)
    requires RequiredOf(vs).Ok? && i < |vs|
    ensures G.Refs(RequiredOf(vs).value, false) == {}
    ensures V.Accepts(RequiredOf(vs).value, vs[i], o)
  {
    B.RequiredOfSound(vs, i, o);
  }

  lemma UniqueOkIsSound(vs: seq<J.Json>, i: nat, o: V.Oracles)
    requires UniqueOk(vs).Ok? && i < |vs|
    ensures G.Refs(UniqueOk(vs).value, false) == {}
    ensures V.Accepts(UniqueOk(vs).value, vs[i], o)
  {
    B.UniqueOkSound(vs, i, o);
  }

  // ---------------------------------------------------------------------
  // Examples
  // ---------------------------------------------------------------------

  ghost const Anything: S.Root := S.Root(S.True, map[])

  // A document whose only entry refers to itself outside every guard.
  ghost const Loop: S.Root :=
    S.Root(S.True, map["a" := S.Node(S.EmptyKeywords.(ref := S.Some("a")))])

  // A document with a negative `minLength`.
  ghost const Negative: S.Root :=
    S.Root(S.Node(S.EmptyKeywords.(minLength := S.Some(-1))), map[])

  // An object with its keys out of order.
  ghost const Unsorted: J.Json := J.Obj([("b", J.Null), ("a", J.Null)])

  lemma ExampleErrors(o: V.Oracles)
    ensures Guard(Anything) == Ok(map[])
    ensures Guard(Negative) == Err(NotWellFormed)
    ensures Guard(Loop) == Err(NotGuarded)
    ensures Check(Negative, J.Null, o) == Err(NotWellFormed)
    ensures Check(Loop, J.Null, o) == Err(NotGuarded)
    ensures Check(Anything, Unsorted, o) == Err(NotWellFormed)
    ensures NaiveOf(Unsorted) == Err(NotWellFormed)
    ensures Join(S.True, S.True) == Err(NotNaive)
    ensures RemoveAt(Anything, ["minLength"]) == Err(BadPointer)
    ensures IsMonotone(Anything, ["minLength"]) == Err(BadPointer)
    ensures Widens(Anything, Loop) == Err(NotGuarded)
    ensures Includes(Loop, Anything, 1, 1) == Err(NotGuarded)
    ensures Strip(Negative) == Err(NotWellFormed)
    ensures KeywordCount(Loop) == Err(NotGuarded)
    ensures Disjoint(Loop, [], []) == Err(NotGuarded)
    ensures Disjoint(Anything, ["anyOf", "0"], []) == Err(BadPointer)
    ensures Canon(Negative) == Err(NotWellFormed)
    ensures Fold(Loop, [], "a") == Err(NotGuarded)
    ensures Fold(Anything, ["anyOf", "0"], "a") == Err(BadPointer)
    ensures Unfold(Anything, []) == Err(Refused)
  {
    assert G.RanksOk(Anything, map[]);
    assert G.Guarded(Anything);
    GuardDecides(Anything);
    assert !S.KeywordsWellFormed(Negative.schema.keywords);
    assert !J.KeysIncreasing(Unsorted.members) by {
      assert !J.StrLess("b", "a");
    }
    LoopIsNotGuarded();
    GuardDecides(Loop);
    assert S.WellFormedSchema(Loop.defs["a"]);
  }

  // The constructors: a value that is not well-formed, a candidate an
  // observed quantity violates, a keyword that is no bound, and an array
  // that holds a value twice.
  lemma ExampleRefusals()
    ensures EnumOf([Unsorted]) == Err(NotWellFormed)
    ensures BoundOk("maximum", 1.0, [J.Num(2.0)]) == Err(Refused)
    ensures BoundOk("multipleOf", 1.0, []) == Err(Refused)
    ensures UniqueOk([J.Arr([J.Null, J.Null])]) == Err(Refused)
  {
    assert !J.KeysIncreasing(Unsorted.members) by {
      assert !J.StrLess("b", "a");
    }
    var unsorted := [Unsorted];
    assert !J.WellFormed(unsorted[0]);
    var over := [J.Num(2.0)];
    assert J.WellFormed(over[0]);
    assert !B.Meets(B.Maximum(1.0), over[0]);
    var twice := [J.Arr([J.Null, J.Null])];
    assert J.WellFormed(twice[0]);
    assert twice[0].items[0] == twice[0].items[1];
    assert !S.NoDuplicates(twice[0].items);
    assert !B.AllUnique(twice);
  }

  lemma LoopIsNotGuarded()
    ensures !G.Guarded(Loop)
  {
    if G.Guarded(Loop) {
      var ranks: map<string, nat> :| G.RanksOk(Loop, ranks);
      assert "a" in G.Refs(Loop.defs["a"], true);
      assert ranks["a"] < ranks["a"];
    }
  }

  lemma ExampleAnswers(o: V.Oracles)
    ensures Check(Anything, J.Null, o) == Ok(C.Accept)
    ensures Widens(Anything, Anything) == Ok(true)
    ensures Includes(Anything, Anything, 0, 0) == Ok(true)
    ensures KeywordCount(Anything) == Ok(0)
    ensures Strip(Anything) == Ok(Anything)
    ensures Canon(Anything) == Ok(Anything)
  {
    assert G.RanksOk(Anything, map[]);
    assert G.Guarded(Anything);
    CheckDecides(Anything, J.Null, o);
    assert V.Valid(Anything, J.Null, o);
    W.WidensIsReflexive(Anything);
    assert W.KeywordCount(Anything) == 0;
    assert K.Strip(Anything) == Anything;
    assert K.Canon(Anything) == Anything;
  }
}
