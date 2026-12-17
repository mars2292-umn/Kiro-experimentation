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
//                    document;
//   `NotNaive`       an argument of `Join` is not a Naive_Merge schema.
//
// Every entry point that takes a schema document checks it the same way
// (`Admit`: well-formed, then Guarded), whether or not the inner function
// needs both. A caller therefore learns of a bad document at the first call
// that receives it, and a document one entry point returns (`RemoveAt`,
// `Strip`) is checked again by the next entry point it is passed to.
//
// For each entry point one lemma states that, when the checks pass, the
// result is the inner function's result (`...IsInner`), and one lemma states
// what the answer then means in terms of `Valid`, by the Kernel's theorem for
// that function.
//
// This module uses no `expect`, no method, no `{:extern}`, and no partial
// operation: it indexes a sequence only within its length and divides nothing.
//
// Mutation register (task 52). A code mutation, `Check` answering without
// the Guardedness check, is refused by the verifier at the call of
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

  export
    provides J, S, G, V, C, N, W, K, I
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

  // The version of the Kernel's public surface. It changes when the meaning
  // of an entry point or the shape of a Kernel type changes.
  const Version: string := "0.1.0"

  datatype Error = NotWellFormed | NotGuarded | BadPointer | NotNaive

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

  lemma IncludesIsInner(root: S.Root, root': S.Root, depth: nat, comparisons: nat)
    requires S.WellFormedRoot(root) && G.Guarded(root)
    requires S.WellFormedRoot(root') && G.Guarded(root')
    ensures Includes(root, root', depth, comparisons) == Ok(I.Includes(depth, comparisons, root, root'))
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
  {
    assert G.RanksOk(Anything, map[]);
    assert G.Guarded(Anything);
    CheckDecides(Anything, J.Null, o);
    assert V.Valid(Anything, J.Null, o);
    W.WidensIsReflexive(Anything);
    assert W.KeywordCount(Anything) == 0;
    assert K.Strip(Anything) == Anything;
  }
}
