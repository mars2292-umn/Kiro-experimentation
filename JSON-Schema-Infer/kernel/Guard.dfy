// Guardedness: whether following the references of a schema document always
// ends.
//
// A reference is *guarded* when the path to it, from the top of the `$defs`
// entry it sits in (or from the top of the root schema), passes through at
// least one of `properties`, `patternProperties`, `additionalProperties`,
// `items`, `prefixItems` or `contains`: those keywords apply their subschema to
// a strictly smaller part of the value. Any other reference is *unguarded*: it
// sits directly in the entry, or under `anyOf`, `oneOf`, `allOf`, `not`, `if`,
// `then`, `else` or `propertyNames` only, and is applied to the same value.
//
// A root is Guarded when every reference names a `$defs` entry and the entries
// can be given ranks so that every unguarded reference inside an entry names
// an entry of strictly lower rank (`RanksOk`). That is the same as saying that
// the unguarded references form no cycle. The root schema ranks above every
// entry, so its own references only have to resolve.
//
// `Guard(root)` decides it: it returns such ranks, or `None` when there are
// none. The ranks it returns are the layers of the reference graph: an entry
// with no unguarded reference has rank 0, and any other entry has one more
// than the highest rank among the entries it references unguarded. They are a
// function of the root alone and all lie below `RootRank(root)`.
//
// `WithinRank` and `ChildrenWithinRank` are what a recursion over a schema and
// a value needs to terminate by `Size(v), rank, s`.
//
// The functions that walk a sequence of subschemas have a comprehension as
// their body, which the lemmas are about, and a `by method` body with a loop,
// which is what is compiled. The functions over the `$defs` entries use set
// and map comprehensions, which compile to one pass each, and `Layer` is
// tail-recursive, which compiles to a loop. The compiled code recurses only as
// deep as a schema is nested.

module Guard {

  import opened Json
  import opened Schema

  // ---------------------------------------------------------------------
  // The references of a schema
  // ---------------------------------------------------------------------

  // The names a schema references: all of them, at every depth, or with
  // `unguardedOnly` only those reached without passing through `properties`,
  // `patternProperties`, `additionalProperties`, `items`, `prefixItems` or
  // `contains`.
  function Refs(s: Schema, unguardedOnly: bool): set<string>
    decreases s, 1
  {
    match s
    case True => {}
    case False => {}
    case Node(k) =>
      // the reference of the schema object itself
      (if k.ref.Some? then {k.ref.value} else {})
      // keywords that apply their subschema to the same value
      + (if k.anyOf.Schemas? then RefsOfSchemas(s, k.anyOf.value, unguardedOnly) else {})
      + (if k.oneOf.Schemas? then RefsOfSchemas(s, k.oneOf.value, unguardedOnly) else {})
      + (if k.allOf.Schemas? then RefsOfSchemas(s, k.allOf.value, unguardedOnly) else {})
      + (if k.not.Some? then Refs(k.not.value, unguardedOnly) else {})
      + (if k.if_.Some? then Refs(k.if_.value, unguardedOnly) else {})
      + (if k.then_.Some? then Refs(k.then_.value, unguardedOnly) else {})
      + (if k.else_.Some? then Refs(k.else_.value, unguardedOnly) else {})
      + (if k.propertyNames.Some? then Refs(k.propertyNames.value, unguardedOnly) else {})
      // keywords that apply their subschema to a part of the value: the guards
      + (if unguardedOnly then {} else
           (if k.properties.Properties? then RefsOfEntries(s, k.properties.value, false) else {})
           + (if k.patternProperties.Patterns? then RefsOfEntries(s, k.patternProperties.value, false) else {})
           + (if k.additionalProperties.Some? then Refs(k.additionalProperties.value, false) else {})
           + (if k.items.Some? then Refs(k.items.value, false) else {})
           + (if k.prefixItems.Schemas? then RefsOfSchemas(s, k.prefixItems.value, false) else {})
           + (if k.contains.Some? then Refs(k.contains.value, false) else {}))
  }

  // The references of every schema of a list (`prefixItems`, a combinator
  // list). `owner` is the schema that holds the list; it is there for
  // termination only.
  function RefsOfSchemas(ghost owner: Schema, schemas: seq<Schema>, unguardedOnly: bool): set<string>
    requires forall i | 0 <= i < |schemas| :: schemas[i] < owner
    decreases owner, 0
  {
    set i, name | 0 <= i < |schemas| && name in Refs(schemas[i], unguardedOnly) :: name
  } by method {
    var found: set<string> := {};
    for n := 0 to |schemas|
      invariant forall name :: name in found <==> exists i :: 0 <= i < n && name in Refs(schemas[i], unguardedOnly)
    {
      var refs := Refs(schemas[n], unguardedOnly);
      found := found + refs;
    }
    return found;
  }

  // The references of every subschema of `properties` or `patternProperties`.
  function RefsOfEntries<K>(ghost owner: Schema, entries: seq<(K, Schema)>, unguardedOnly: bool): set<string>
    requires forall i | 0 <= i < |entries| :: entries[i].1 < owner
    decreases owner, 0
  {
    set i, name | 0 <= i < |entries| && name in Refs(entries[i].1, unguardedOnly) :: name
  } by method {
    var found: set<string> := {};
    for n := 0 to |entries|
      invariant forall name :: name in found <==> exists i :: 0 <= i < n && name in Refs(entries[i].1, unguardedOnly)
    {
      var refs := Refs(entries[n].1, unguardedOnly);
      found := found + refs;
    }
    return found;
  }

  // An unguarded reference is a reference.
  lemma UnguardedRefsAreRefs(s: Schema)
    ensures Refs(s, true) <= Refs(s, false)
    decreases s, 1
  {
    match s
    case True =>
    case False =>
    case Node(k) =>
      if k.anyOf.Schemas? { UnguardedRefsOfSchemasAreRefs(s, k.anyOf.value); }
      if k.oneOf.Schemas? { UnguardedRefsOfSchemasAreRefs(s, k.oneOf.value); }
      if k.allOf.Schemas? { UnguardedRefsOfSchemasAreRefs(s, k.allOf.value); }
      if k.not.Some? { UnguardedRefsAreRefs(k.not.value); }
      if k.if_.Some? { UnguardedRefsAreRefs(k.if_.value); }
      if k.then_.Some? { UnguardedRefsAreRefs(k.then_.value); }
      if k.else_.Some? { UnguardedRefsAreRefs(k.else_.value); }
      if k.propertyNames.Some? { UnguardedRefsAreRefs(k.propertyNames.value); }
  }

  lemma UnguardedRefsOfSchemasAreRefs(owner: Schema, schemas: seq<Schema>)
    requires forall i | 0 <= i < |schemas| :: schemas[i] < owner
    ensures RefsOfSchemas(owner, schemas, true) <= RefsOfSchemas(owner, schemas, false)
    decreases owner, 0
  {
    forall i | 0 <= i < |schemas|
      ensures Refs(schemas[i], true) <= Refs(schemas[i], false)
    {
      UnguardedRefsAreRefs(schemas[i]);
    }
  }

  // The references of the subschemas under the keywords that keep the value
  // are references of the schema, of the same kind.
  lemma SameValueChildRefs(s: Schema, u: bool)
    requires s.Node?
    ensures var k := s.keywords;
            && (k.ref.Some? ==> k.ref.value in Refs(s, u))
            && (k.anyOf.Schemas? ==> forall i | 0 <= i < |k.anyOf.value| :: Refs(k.anyOf.value[i], u) <= Refs(s, u))
            && (k.oneOf.Schemas? ==> forall i | 0 <= i < |k.oneOf.value| :: Refs(k.oneOf.value[i], u) <= Refs(s, u))
            && (k.allOf.Schemas? ==> forall i | 0 <= i < |k.allOf.value| :: Refs(k.allOf.value[i], u) <= Refs(s, u))
            && (k.not.Some? ==> Refs(k.not.value, u) <= Refs(s, u))
            && (k.if_.Some? ==> Refs(k.if_.value, u) <= Refs(s, u))
            && (k.then_.Some? ==> Refs(k.then_.value, u) <= Refs(s, u))
            && (k.else_.Some? ==> Refs(k.else_.value, u) <= Refs(s, u))
            && (k.propertyNames.Some? ==> Refs(k.propertyNames.value, u) <= Refs(s, u))
  {
  }

  // The references of the subschemas under the guards are references of the
  // schema, though not unguarded ones.
  lemma PartChildRefs(s: Schema)
    requires s.Node?
    ensures var k := s.keywords;
            && (k.properties.Properties? ==>
                  forall i | 0 <= i < |k.properties.value| :: Refs(k.properties.value[i].1, false) <= Refs(s, false))
            && (k.patternProperties.Patterns? ==>
                  forall i | 0 <= i < |k.patternProperties.value| ::
                    Refs(k.patternProperties.value[i].1, false) <= Refs(s, false))
            && (k.additionalProperties.Some? ==> Refs(k.additionalProperties.value, false) <= Refs(s, false))
            && (k.items.Some? ==> Refs(k.items.value, false) <= Refs(s, false))
            && (k.prefixItems.Schemas? ==>
                  forall i | 0 <= i < |k.prefixItems.value| :: Refs(k.prefixItems.value[i], false) <= Refs(s, false))
            && (k.contains.Some? ==> Refs(k.contains.value, false) <= Refs(s, false))
  {
  }

  // ---------------------------------------------------------------------
  // The rank condition
  // ---------------------------------------------------------------------

  // Every reference, in the root schema and in every `$defs` entry, at every
  // depth, names a `$defs` entry.
  predicate Resolves(root: Root)
  {
    var names := root.defs.Keys;
    Refs(root.schema, false) <= names
    && forall e | e in root.defs :: Refs(root.defs[e], false) <= names
  }

  // `ranks` gives every `$defs` entry a rank, every reference resolves, and
  // every unguarded reference inside an entry names an entry of strictly lower
  // rank than that entry.
  ghost predicate RanksOk(root: Root, ranks: map<string, nat>)
  {
    && ranks.Keys == root.defs.Keys
    && Resolves(root)
    && forall e, f {:trigger f in Refs(root.defs[e], true)} | e in root.defs && f in Refs(root.defs[e], true) ::
         f in ranks && ranks[f] < ranks[e]
  }

  // Requirements glossary, "Guarded": every cycle of references passes through
  // a guard. Stated as: some assignment of ranks satisfies the rank condition.
  ghost predicate Guarded(root: Root)
  {
    exists ranks: map<string, nat> :: RanksOk(root, ranks)
  }

  // The rank of the root schema: above the rank `Guard` gives any entry.
  function RootRank(root: Root): nat
  {
    |root.defs|
  }

  // Every rank is below `bound`.
  ghost predicate RanksBelow(ranks: map<string, nat>, bound: nat)
  {
    forall e | e in ranks :: ranks[e] < bound
  }

  // ---------------------------------------------------------------------
  // Finite sets
  // ---------------------------------------------------------------------

  lemma SubsetIsNoLarger(a: set<string>, b: set<string>)
    requires a <= b
    ensures |a| <= |b|
    decreases |a|
  {
    if a != {} {
      var x :| x in a;
      SubsetIsNoLarger(a - {x}, b - {x});
      assert |a - {x}| == |a| - 1;
      assert |b - {x}| == |b| - 1;
    }
  }

  lemma RemovingSomeIsSmaller(a: set<string>, b: set<string>)
    requires b <= a && b != {}
    ensures |a - b| < |a|
  {
    var x :| x in b;
    SubsetIsNoLarger(a - b, a - {x});
    assert |a - {x}| == |a| - 1;
  }

  // A non-empty set of ranked names has a member of least rank.
  lemma LeastRankExists(names: set<string>, ranks: map<string, nat>, e: string)
    requires names <= ranks.Keys && e in names
    ensures exists m :: m in names && forall x | x in names :: ranks[m] <= ranks[x]
    decreases ranks[e]
  {
    if x :| x in names && ranks[x] < ranks[e] {
      LeastRankExists(names, ranks, x);
    } else {
      assert forall x | x in names :: ranks[e] <= ranks[x];
    }
  }

  // ---------------------------------------------------------------------
  // Layering a graph
  // ---------------------------------------------------------------------

  // The names each name must rank above.
  type Deps = map<string, set<string>>

  // The rank condition on a graph: every name is ranked, and ranks above each
  // name it depends on, which is itself a name of the graph.
  ghost predicate GraphRanksOk(deps: Deps, ranks: map<string, nat>)
  {
    && ranks.Keys == deps.Keys
    && forall e, f {:trigger f in deps[e]} | e in deps && f in deps[e] :: f in ranks && ranks[f] < ranks[e]
  }

  // The names not yet ranked whose dependencies are all ranked.
  function Ready(deps: Deps, remaining: set<string>, ranked: set<string>): set<string>
    requires remaining <= deps.Keys
  {
    set e | e in remaining && deps[e] <= ranked
  }

  // The same rank for each of the names.
  function Assign(names: set<string>, rank: nat): map<string, nat>
  {
    map e | e in names :: rank
  }

  // Ranks by rounds: round n gives rank n to every name that is ready, until
  // none is. If names remain then, there are no ranks at all (`LayerIsComplete`).
  function Layer(deps: Deps, done: map<string, nat>, remaining: set<string>, round: nat): Option<map<string, nat>>
    requires remaining <= deps.Keys
    decreases |remaining|
  {
    var ready := Ready(deps, remaining, done.Keys);
    if ready == {} then
      if remaining == {} then Some(done) else None
    else
      RemovingSomeIsSmaller(remaining, ready);
      Layer(deps, done + Assign(ready, round), remaining - ready, round + 1)
  }

  // What holds of the arguments of `Layer` in every round.
  opaque ghost predicate LayerInv(deps: Deps, done: map<string, nat>, remaining: set<string>, round: nat)
  {
    && done.Keys <= deps.Keys
    && remaining == deps.Keys - done.Keys
    && round + |remaining| <= |deps.Keys|
    && (forall e | e in done :: done[e] < round)
    && (forall e, f {:trigger f in deps[e]} | e in done && f in deps[e] :: f in done && done[f] < done[e])
  }

  lemma LayerInvHoldsAtStart(deps: Deps)
    ensures LayerInv(deps, map[], deps.Keys, 0)
  {
    reveal LayerInv();
  }

  lemma LayerInvIsKept(deps: Deps, done: map<string, nat>, remaining: set<string>, round: nat)
    requires LayerInv(deps, done, remaining, round)
    requires remaining <= deps.Keys
    requires Ready(deps, remaining, done.Keys) != {}
    ensures var ready := Ready(deps, remaining, done.Keys);
            LayerInv(deps, done + Assign(ready, round), remaining - ready, round + 1)
  {
    var ready := Ready(deps, remaining, done.Keys);
    AssignIsRound(done, ready, round);
    RoundKeepsLayerInv(deps, done, remaining, ready, round, done + Assign(ready, round));
  }

  // `next` is `done` with rank `round` given to each name of `ready`.
  ghost predicate IsRound(done: map<string, nat>, ready: set<string>, round: nat, next: map<string, nat>)
  {
    && next.Keys == done.Keys + ready
    && (forall e | e in ready :: next[e] == round)
    && (forall e | e in done && e !in ready :: next[e] == done[e])
  }

  lemma AssignIsRound(done: map<string, nat>, ready: set<string>, round: nat)
    ensures IsRound(done, ready, round, done + Assign(ready, round))
  {
  }

  // A round that ranks some remaining names whose dependencies are all ranked
  // keeps the invariant.
  lemma RoundKeepsLayerInv(deps: Deps, done: map<string, nat>, remaining: set<string>, ready: set<string>,
                           round: nat, next: map<string, nat>)
    requires LayerInv(deps, done, remaining, round)
    requires IsRound(done, ready, round, next)
    requires ready <= remaining && ready != {}
    requires forall e | e in ready :: e in deps && deps[e] <= done.Keys
    ensures LayerInv(deps, next, remaining - ready, round + 1)
  {
    assert done.Keys <= deps.Keys && remaining == deps.Keys - done.Keys by { reveal LayerInv(); }
    assert round + |remaining| <= |deps.Keys| by { reveal LayerInv(); }
    assert forall e | e in done :: done[e] < round by { reveal LayerInv(); }
    assert forall e, f {:trigger f in deps[e]} | e in done && f in deps[e] :: f in done && done[f] < done[e] by {
      reveal LayerInv();
    }
    RemovingSomeIsSmaller(remaining, ready);
    RoundKeepsNames(deps, done, remaining, ready, round, next);
    RoundKeepsRanks(deps, done, ready, round, next);
    assert LayerInv(deps, next, remaining - ready, round + 1) by { reveal LayerInv(); }
  }

  // After a round, the names not yet ranked are again the remaining ones.
  lemma RoundKeepsNames(deps: Deps, done: map<string, nat>, remaining: set<string>, ready: set<string>, round: nat,
                        next: map<string, nat>)
    requires IsRound(done, ready, round, next)
    requires done.Keys <= deps.Keys
    requires remaining == deps.Keys - done.Keys
    requires ready <= remaining
    ensures next.Keys <= deps.Keys && remaining - ready == deps.Keys - next.Keys
  {
  }

  // After a round, every ranked name ranks above each name it depends on.
  lemma RoundKeepsRanks(deps: Deps, done: map<string, nat>, ready: set<string>, round: nat,
                        next: map<string, nat>)
    requires IsRound(done, ready, round, next)
    requires done.Keys <= deps.Keys
    requires ready <= deps.Keys && ready !! done.Keys
    requires forall e | e in ready :: deps[e] <= done.Keys
    requires forall e | e in done :: done[e] < round
    requires forall e, f {:trigger f in deps[e]} | e in done && f in deps[e] :: f in done && done[f] < done[e]
    ensures forall e | e in next :: next[e] < round + 1
    ensures forall e, f {:trigger f in deps[e]} | e in next && f in deps[e] :: f in next && next[f] < next[e]
  {
    forall e | e in next
      ensures next[e] < round + 1
    {
      if e !in ready {
        assert e in done && next[e] == done[e];
      }
    }
    forall e, f | e in next && f in deps[e]
      ensures f in next && next[f] < next[e]
    {
      if e in ready {
        assert f in done && f !in ready;
        assert next[f] == done[f] && next[e] == round;
      } else {
        assert e in done;
        assert f in done && f !in ready;
        assert next[f] == done[f] && next[e] == done[e];
      }
    }
  }

  // When every name is ranked, the ranks satisfy the rank condition and are
  // below the number of names.
  lemma LayerInvAtTheEnd(deps: Deps, done: map<string, nat>, round: nat)
    requires LayerInv(deps, done, {}, round)
    ensures GraphRanksOk(deps, done)
    ensures RanksBelow(done, |deps.Keys|)
  {
    reveal LayerInv();
    assert done.Keys == deps.Keys;
  }

  // When no name is ready and some remain, no ranks satisfy the rank
  // condition: a remaining name of least rank in `given` has all its
  // dependencies at lower ranks, so none of them remains, so it was ready.
  lemma StuckHasNoRanks(deps: Deps, done: map<string, nat>, remaining: set<string>, round: nat,
                        given: map<string, nat>)
    requires LayerInv(deps, done, remaining, round)
    requires remaining <= deps.Keys
    requires Ready(deps, remaining, done.Keys) == {}
    requires GraphRanksOk(deps, given)
    ensures remaining == {}
  {
    reveal LayerInv();
    if remaining != {} {
      var e :| e in remaining;
      LeastRankExists(remaining, given, e);
      var m :| m in remaining && forall x | x in remaining :: given[m] <= given[x];
      forall f | f in deps[m]
        ensures f in done.Keys
      {
        assert f in given && given[f] < given[m];
        assert f !in remaining;
      }
      assert m in Ready(deps, remaining, done.Keys);
    }
  }

  // Soundness of the layering: the ranks returned satisfy the rank condition
  // and are below the number of names.
  lemma LayerIsSound(deps: Deps, done: map<string, nat>, remaining: set<string>, round: nat)
    requires LayerInv(deps, done, remaining, round)
    requires remaining <= deps.Keys
    requires Layer(deps, done, remaining, round).Some?
    ensures GraphRanksOk(deps, Layer(deps, done, remaining, round).value)
    ensures RanksBelow(Layer(deps, done, remaining, round).value, |deps.Keys|)
    decreases |remaining|
  {
    var ready := Ready(deps, remaining, done.Keys);
    if ready == {} {
      assert remaining == {};
      LayerInvAtTheEnd(deps, done, round);
    } else {
      LayerInvIsKept(deps, done, remaining, round);
      RemovingSomeIsSmaller(remaining, ready);
      LayerIsSound(deps, done + Assign(ready, round), remaining - ready, round + 1);
    }
  }

  // Completeness of the layering: if any ranks satisfy the rank condition, the
  // layering returns ranks.
  lemma LayerIsComplete(deps: Deps, done: map<string, nat>, remaining: set<string>, round: nat,
                        given: map<string, nat>)
    requires LayerInv(deps, done, remaining, round)
    requires remaining <= deps.Keys
    requires GraphRanksOk(deps, given)
    ensures Layer(deps, done, remaining, round).Some?
    decreases |remaining|
  {
    var ready := Ready(deps, remaining, done.Keys);
    if ready == {} {
      StuckHasNoRanks(deps, done, remaining, round, given);
    } else {
      LayerInvIsKept(deps, done, remaining, round);
      RemovingSomeIsSmaller(remaining, ready);
      LayerIsComplete(deps, done + Assign(ready, round), remaining - ready, round + 1, given);
    }
  }

  // ---------------------------------------------------------------------
  // Guard
  // ---------------------------------------------------------------------

  // The unguarded references of each `$defs` entry.
  function UnguardedDeps(root: Root): Deps
  {
    map e | e in root.defs :: Refs(root.defs[e], true)
  }

  // The computation of `Guard`, without its theorem.
  function GuardRanks(root: Root): Option<map<string, nat>>
  {
    if !Resolves(root) then None
    else
      var deps := UnguardedDeps(root);
      Layer(deps, map[], deps.Keys, 0)
  }

  // The rank condition of a root is the rank condition of its graph of
  // unguarded references, once every reference resolves.
  lemma RanksOkIsGraphRanksOk(root: Root, ranks: map<string, nat>)
    ensures RanksOk(root, ranks) <==> Resolves(root) && GraphRanksOk(UnguardedDeps(root), ranks)
  {
    var deps := UnguardedDeps(root);
    assert deps.Keys == root.defs.Keys;
    assert forall e | e in root.defs :: deps[e] == Refs(root.defs[e], true);
  }

  lemma GuardRanksIsSound(root: Root)
    requires GuardRanks(root).Some?
    ensures RanksOk(root, GuardRanks(root).value)
    ensures RanksBelow(GuardRanks(root).value, RootRank(root))
  {
    var deps := UnguardedDeps(root);
    assert deps.Keys == root.defs.Keys;
    LayerInvHoldsAtStart(deps);
    LayerIsSound(deps, map[], deps.Keys, 0);
    RanksOkIsGraphRanksOk(root, GuardRanks(root).value);
  }

  lemma GuardRanksIsComplete(root: Root)
    requires GuardRanks(root).None?
    ensures !Guarded(root)
  {
    forall given: map<string, nat> | RanksOk(root, given)
      ensures false
    {
      var deps := UnguardedDeps(root);
      RanksOkIsGraphRanksOk(root, given);
      LayerInvHoldsAtStart(deps);
      LayerIsComplete(deps, map[], deps.Keys, 0, given);
    }
  }

  // The decision of Guardedness (Requirement 8 criterion 9, Requirement 36
  // criterion 2). `Some(ranks)`: a rank for every `$defs` entry that satisfies
  // the rank condition, each below `RootRank(root)`. `None`: no assignment of
  // ranks satisfies it, because a reference names a missing entry or the
  // unguarded references form a cycle.
  function Guard(root: Root): Option<map<string, nat>>
    ensures Guard(root).Some? ==>
              RanksOk(root, Guard(root).value) && RanksBelow(Guard(root).value, RootRank(root))
    ensures Guard(root).None? ==> !Guarded(root)
  {
    var result := GuardRanks(root);
    if result.Some? then
      GuardRanksIsSound(root);
      result
    else
      GuardRanksIsComplete(root);
      result
  }

  // `Guard` returns ranks exactly for the Guarded roots.
  lemma GuardDecidesGuarded(root: Root)
    ensures Guard(root).Some? <==> Guarded(root)
  {
  }

  // The ranks of a Guarded root: those `Guard` returns.
  function Ranks(root: Root): map<string, nat>
    requires Guarded(root)
    ensures RanksOk(root, Ranks(root)) && RanksBelow(Ranks(root), RootRank(root))
  {
    Guard(root).value
  }

  // ---------------------------------------------------------------------
  // Ranks as a termination measure
  // ---------------------------------------------------------------------

  // Under the rank condition, an unguarded reference inside entry `e` names an
  // entry of strictly lower rank, and any reference names an entry.
  lemma UnguardedReferenceDescends(root: Root, ranks: map<string, nat>, e: string, f: string)
    requires RanksOk(root, ranks)
    requires e in root.defs && f in Refs(root.defs[e], true)
    ensures f in root.defs && ranks[f] < ranks[e]
  {
  }

  lemma ReferenceResolves(root: Root, ranks: map<string, nat>, e: string, f: string)
    requires RanksOk(root, ranks)
    requires f in Refs(root.schema, false) || (e in root.defs && f in Refs(root.defs[e], false))
    ensures f in root.defs
  {
  }

  // What a recursion that is at schema `s` with rank `rank` relies on: every
  // reference in `s` names an entry, and every unguarded reference in `s`
  // names an entry of rank below `rank`.
  ghost predicate WithinRank(root: Root, ranks: map<string, nat>, s: Schema, rank: nat)
  {
    && Refs(s, false) <= root.defs.Keys
    && forall f | f in Refs(s, true) :: f in ranks && ranks[f] < rank
  }

  // The root schema is within the root's rank.
  lemma RootIsWithinRank(root: Root, ranks: map<string, nat>)
    requires RanksOk(root, ranks) && RanksBelow(ranks, RootRank(root))
    ensures WithinRank(root, ranks, root.schema, RootRank(root))
  {
    UnguardedRefsAreRefs(root.schema);
  }

  // A `$defs` entry is within its own rank.
  lemma EntryIsWithinRank(root: Root, ranks: map<string, nat>, e: string)
    requires RanksOk(root, ranks)
    requires e in root.defs
    ensures WithinRank(root, ranks, root.defs[e], ranks[e])
  {
  }

  // The subschemas of `s` that are applied to the same value as `s` (for
  // `propertyNames`, to a key) are within `rank`.
  ghost predicate SameValueChildrenWithinRank(root: Root, ranks: map<string, nat>, s: Schema, rank: nat)
    requires s.Node?
  {
    var k := s.keywords;
    && (k.anyOf.Schemas? ==>
          forall i | 0 <= i < |k.anyOf.value| :: WithinRank(root, ranks, k.anyOf.value[i], rank))
    && (k.oneOf.Schemas? ==>
          forall i | 0 <= i < |k.oneOf.value| :: WithinRank(root, ranks, k.oneOf.value[i], rank))
    && (k.allOf.Schemas? ==>
          forall i | 0 <= i < |k.allOf.value| :: WithinRank(root, ranks, k.allOf.value[i], rank))
    && (k.not.Some? ==> WithinRank(root, ranks, k.not.value, rank))
    && (k.if_.Some? ==> WithinRank(root, ranks, k.if_.value, rank))
    && (k.then_.Some? ==> WithinRank(root, ranks, k.then_.value, rank))
    && (k.else_.Some? ==> WithinRank(root, ranks, k.else_.value, rank))
    && (k.propertyNames.Some? ==> WithinRank(root, ranks, k.propertyNames.value, rank))
  }

  // The subschemas of `s` under the guards, which are applied to a part of
  // the value, are within `rank`.
  ghost predicate PartChildrenWithinRank(root: Root, ranks: map<string, nat>, s: Schema, rank: nat)
    requires s.Node?
  {
    var k := s.keywords;
    && (k.properties.Properties? ==>
          forall i | 0 <= i < |k.properties.value| :: WithinRank(root, ranks, k.properties.value[i].1, rank))
    && (k.patternProperties.Patterns? ==>
          forall i | 0 <= i < |k.patternProperties.value| ::
            WithinRank(root, ranks, k.patternProperties.value[i].1, rank))
    && (k.additionalProperties.Some? ==> WithinRank(root, ranks, k.additionalProperties.value, rank))
    && (k.items.Some? ==> WithinRank(root, ranks, k.items.value, rank))
    && (k.prefixItems.Schemas? ==>
          forall i | 0 <= i < |k.prefixItems.value| :: WithinRank(root, ranks, k.prefixItems.value[i], rank))
    && (k.contains.Some? ==> WithinRank(root, ranks, k.contains.value, rank))
  }

  // One step of the recursion from a schema object that is within `rank`.
  //
  // - `$ref`: the entry exists, its rank is lower than `rank`, and it is within
  //   its own rank. The recursion moves to it with the same value.
  // - A subschema under `anyOf`, `oneOf`, `allOf`, `not`, `if`, `then`, `else`
  //   or `propertyNames` is within the same `rank`. The recursion moves to it
  //   with the same value (or, for `propertyNames`, a key) and a smaller schema.
  // - A subschema under a guard is within the rank of the root. The recursion
  //   moves to it with a strictly smaller value.
  lemma ChildrenWithinRank(root: Root, ranks: map<string, nat>, s: Schema, rank: nat)
    requires RanksOk(root, ranks) && RanksBelow(ranks, RootRank(root))
    requires WithinRank(root, ranks, s, rank)
    requires s.Node?
    ensures s.keywords.ref.Some? ==>
              var f := s.keywords.ref.value;
              f in root.defs && ranks[f] < rank && WithinRank(root, ranks, root.defs[f], ranks[f])
    ensures SameValueChildrenWithinRank(root, ranks, s, rank)
    ensures PartChildrenWithinRank(root, ranks, s, RootRank(root))
  {
    if s.keywords.ref.Some? {
      ReferenceIsWithinRank(root, ranks, s, rank);
    }
    SameValueChildrenAreWithinRank(root, ranks, s, rank);
    PartChildrenAreWithinRank(root, ranks, s, rank);
  }

  lemma ReferenceIsWithinRank(root: Root, ranks: map<string, nat>, s: Schema, rank: nat)
    requires RanksOk(root, ranks)
    requires WithinRank(root, ranks, s, rank)
    requires s.Node? && s.keywords.ref.Some?
    ensures var f := s.keywords.ref.value;
            f in root.defs && ranks[f] < rank && WithinRank(root, ranks, root.defs[f], ranks[f])
  {
    var f := s.keywords.ref.value;
    assert f in Refs(s, true);
    EntryIsWithinRank(root, ranks, f);
  }

  lemma SameValueChildrenAreWithinRank(root: Root, ranks: map<string, nat>, s: Schema, rank: nat)
    requires WithinRank(root, ranks, s, rank)
    requires s.Node?
    ensures SameValueChildrenWithinRank(root, ranks, s, rank)
  {
    SameValueChildRefs(s, false);
    SameValueChildRefs(s, true);
  }

  lemma PartChildrenAreWithinRank(root: Root, ranks: map<string, nat>, s: Schema, rank: nat)
    requires ranks.Keys == root.defs.Keys && RanksBelow(ranks, RootRank(root))
    requires WithinRank(root, ranks, s, rank)
    requires s.Node?
    ensures PartChildrenWithinRank(root, ranks, s, RootRank(root))
  {
    var k := s.keywords;
    var top := RootRank(root);
    PartChildRefs(s);
    if k.properties.Properties? {
      forall i | 0 <= i < |k.properties.value|
        ensures WithinRank(root, ranks, k.properties.value[i].1, top)
      {
        ResolvingIsWithinRootRank(root, ranks, k.properties.value[i].1);
      }
    }
    if k.patternProperties.Patterns? {
      forall i | 0 <= i < |k.patternProperties.value|
        ensures WithinRank(root, ranks, k.patternProperties.value[i].1, top)
      {
        ResolvingIsWithinRootRank(root, ranks, k.patternProperties.value[i].1);
      }
    }
    if k.additionalProperties.Some? {
      ResolvingIsWithinRootRank(root, ranks, k.additionalProperties.value);
    }
    if k.items.Some? {
      ResolvingIsWithinRootRank(root, ranks, k.items.value);
    }
    if k.prefixItems.Schemas? {
      forall i | 0 <= i < |k.prefixItems.value|
        ensures WithinRank(root, ranks, k.prefixItems.value[i], top)
      {
        ResolvingIsWithinRootRank(root, ranks, k.prefixItems.value[i]);
      }
    }
    if k.contains.Some? {
      ResolvingIsWithinRootRank(root, ranks, k.contains.value);
    }
  }

  // A schema whose references all resolve is within the rank of the root.
  lemma ResolvingIsWithinRootRank(root: Root, ranks: map<string, nat>, s: Schema)
    requires ranks.Keys == root.defs.Keys && RanksBelow(ranks, RootRank(root))
    requires Refs(s, false) <= root.defs.Keys
    ensures WithinRank(root, ranks, s, RootRank(root))
  {
    UnguardedRefsAreRefs(s);
  }

  // ---------------------------------------------------------------------
  // Examples
  // ---------------------------------------------------------------------

  // {"$ref": "#/$defs/<name>"}
  ghost function RefTo(name: string): Schema
  {
    Node(EmptyKeywords.(ref := Some(name)))
  }

  lemma RefsOfRefTo(name: string, u: bool)
    ensures Refs(RefTo(name), u) == {name}
  {
  }

  // A linked list: {"$ref": "#/$defs/node", "$defs": {"node": {"properties":
  // {"next": {"$ref": "#/$defs/node"}}}}}. The cycle passes through
  // `properties`, so the root is Guarded, and the entry has rank 0.
  ghost function ExampleList(): Root
  {
    Root(RefTo("node"),
         map["node" := Node(EmptyKeywords.(properties := Properties([("next", RefTo("node"))])))])
  }

  lemma ExampleListIsGuarded()
    ensures Guarded(ExampleList())
    ensures Guard(ExampleList()).Some?
    ensures RanksOk(ExampleList(), map["node" := 0])
  {
    var root := ExampleList();
    var node := root.defs["node"];
    RefsOfRefTo("node", false);
    assert node.keywords.properties.value[0].1 == RefTo("node");
    assert Refs(node, true) == {};
    assert Refs(node, false) <= {"node"};
    assert root.defs.Keys == {"node"};
    assert RanksOk(root, map["node" := 0]);
  }

  // Each guard guards: an entry that references itself under any one of the six
  // is Guarded.
  lemma ExampleEveryGuardGuards()
    ensures var self := RefTo("a");
            && Guarded(Root(True, map["a" := Node(EmptyKeywords.(properties := Properties([("p", self)])))]))
            && Guarded(Root(True, map["a" := Node(EmptyKeywords.(patternProperties := Patterns([(Opaque("p"), self)])))]))
            && Guarded(Root(True, map["a" := Node(EmptyKeywords.(additionalProperties := Some(self)))]))
            && Guarded(Root(True, map["a" := Node(EmptyKeywords.(items := Some(self)))]))
            && Guarded(Root(True, map["a" := Node(EmptyKeywords.(prefixItems := Schemas([self])))]))
            && Guarded(Root(True, map["a" := Node(EmptyKeywords.(contains := Some(self)))]))
  {
    var self := RefTo("a");
    RefsOfRefTo("a", false);
    var s1 := Node(EmptyKeywords.(properties := Properties([("p", self)])));
    assert s1.keywords.properties.value[0].1 == self;
    GuardedSelfReferenceIsGuarded(s1);
    var s2 := Node(EmptyKeywords.(patternProperties := Patterns([(Opaque("p"), self)])));
    assert s2.keywords.patternProperties.value[0].1 == self;
    GuardedSelfReferenceIsGuarded(s2);
    GuardedSelfReferenceIsGuarded(Node(EmptyKeywords.(additionalProperties := Some(self))));
    GuardedSelfReferenceIsGuarded(Node(EmptyKeywords.(items := Some(self))));
    var s5 := Node(EmptyKeywords.(prefixItems := Schemas([self])));
    assert s5.keywords.prefixItems.value[0] == self;
    GuardedSelfReferenceIsGuarded(s5);
    GuardedSelfReferenceIsGuarded(Node(EmptyKeywords.(contains := Some(self))));
  }

  lemma GuardedSelfReferenceIsGuarded(s: Schema)
    requires Refs(s, true) == {} && Refs(s, false) <= {"a"}
    ensures Guarded(Root(True, map["a" := s]))
  {
    var root := Root(True, map["a" := s]);
    assert root.defs.Keys == {"a"};
    assert RanksOk(root, map["a" := 0]);
  }

  // A guard anywhere on the path is enough: {"items": {"not": {"$ref": a}}}.
  // And a guard beside the path is not: {"not": {"$ref": a}, "items": true}.
  lemma ExampleGuardOnThePath()
    ensures Guarded(Root(True, map["a" := Node(EmptyKeywords.(
                                                 items := Some(Node(EmptyKeywords.(not := Some(RefTo("a"))))))) ]))
    ensures !Guarded(Root(True, map["a" := Node(EmptyKeywords.(not := Some(RefTo("a")), items := Some(True)))]))
  {
    RefsOfRefTo("a", false);
    RefsOfRefTo("a", true);
    var inner := Node(EmptyKeywords.(not := Some(RefTo("a"))));
    assert Refs(inner, false) == {"a"};
    var good := Node(EmptyKeywords.(items := Some(inner)));
    assert Refs(good, true) == {};
    assert RanksOk(Root(True, map["a" := good]), map["a" := 0]);
    var bad := Node(EmptyKeywords.(not := Some(RefTo("a")), items := Some(True)));
    var root := Root(True, map["a" := bad]);
    assert "a" in Refs(bad, true);
    forall ranks: map<string, nat> | RanksOk(root, ranks)
      ensures false
    {
      assert "a" in root.defs && "a" in Refs(root.defs["a"], true);
    }
  }

  // An entry that references itself directly is not Guarded.
  lemma ExampleDirectSelfReferenceIsNotGuarded()
    ensures !Guarded(Root(True, map["a" := RefTo("a")]))
    ensures Guard(Root(True, map["a" := RefTo("a")])).None?
  {
    var root := Root(True, map["a" := RefTo("a")]);
    RefsOfRefTo("a", true);
    forall ranks: map<string, nat> | RanksOk(root, ranks)
      ensures false
    {
      assert "a" in root.defs && "a" in Refs(root.defs["a"], true);
    }
  }

  // None of the keywords that keep the value guards: an entry that references
  // itself under any one of them is not Guarded.
  lemma ExampleSameValueKeywordsDoNotGuard()
    ensures var self := RefTo("a");
            && !Guarded(Root(True, map["a" := Node(EmptyKeywords.(anyOf := Schemas([True, self])))]))
            && !Guarded(Root(True, map["a" := Node(EmptyKeywords.(oneOf := Schemas([self])))]))
            && !Guarded(Root(True, map["a" := Node(EmptyKeywords.(allOf := Schemas([self, True])))]))
            && !Guarded(Root(True, map["a" := Node(EmptyKeywords.(not := Some(self)))]))
            && !Guarded(Root(True, map["a" := Node(EmptyKeywords.(if_ := Some(self)))]))
            && !Guarded(Root(True, map["a" := Node(EmptyKeywords.(then_ := Some(self)))]))
            && !Guarded(Root(True, map["a" := Node(EmptyKeywords.(else_ := Some(self)))]))
            && !Guarded(Root(True, map["a" := Node(EmptyKeywords.(propertyNames := Some(self)))]))
  {
    var self := RefTo("a");
    RefsOfRefTo("a", true);
    var s1 := Node(EmptyKeywords.(anyOf := Schemas([True, self])));
    assert s1.keywords.anyOf.value[1] == self;
    SelfReferenceIsNotGuarded(s1);
    var s2 := Node(EmptyKeywords.(oneOf := Schemas([self])));
    assert s2.keywords.oneOf.value[0] == self;
    SelfReferenceIsNotGuarded(s2);
    var s3 := Node(EmptyKeywords.(allOf := Schemas([self, True])));
    assert s3.keywords.allOf.value[0] == self;
    SelfReferenceIsNotGuarded(s3);
    SelfReferenceIsNotGuarded(Node(EmptyKeywords.(not := Some(self))));
    SelfReferenceIsNotGuarded(Node(EmptyKeywords.(if_ := Some(self))));
    SelfReferenceIsNotGuarded(Node(EmptyKeywords.(then_ := Some(self))));
    SelfReferenceIsNotGuarded(Node(EmptyKeywords.(else_ := Some(self))));
    SelfReferenceIsNotGuarded(Node(EmptyKeywords.(propertyNames := Some(self))));
  }

  lemma SelfReferenceIsNotGuarded(s: Schema)
    requires "a" in Refs(s, true)
    ensures !Guarded(Root(True, map["a" := s]))
  {
    var root := Root(True, map["a" := s]);
    forall ranks: map<string, nat> | RanksOk(root, ranks)
      ensures false
    {
      assert "a" in root.defs && "a" in Refs(root.defs["a"], true);
    }
  }

  // Two entries that reference each other through `anyOf` are not Guarded.
  lemma ExampleMutualReferenceThroughAnyOfIsNotGuarded()
    ensures !Guarded(Root(RefTo("a"), map[
                            "a" := Node(EmptyKeywords.(anyOf := Schemas([RefTo("b"), True]))),
                            "b" := Node(EmptyKeywords.(anyOf := Schemas([RefTo("a")])))]))
  {
    var a := Node(EmptyKeywords.(anyOf := Schemas([RefTo("b"), True])));
    var b := Node(EmptyKeywords.(anyOf := Schemas([RefTo("a")])));
    var root := Root(RefTo("a"), map["a" := a, "b" := b]);
    RefsOfRefTo("a", true);
    RefsOfRefTo("b", true);
    assert a.keywords.anyOf.value[0] == RefTo("b");
    assert b.keywords.anyOf.value[0] == RefTo("a");
    assert "b" in Refs(a, true);
    assert "a" in Refs(b, true);
    forall ranks: map<string, nat> | RanksOk(root, ranks)
      ensures false
    {
      assert "a" in root.defs && "b" in Refs(root.defs["a"], true);
      assert "b" in root.defs && "a" in Refs(root.defs["b"], true);
    }
  }

  // The same two entries with one of the references under `items` are Guarded.
  lemma ExampleMutualReferenceThroughItemsIsGuarded()
    ensures Guarded(Root(RefTo("a"), map[
                           "a" := Node(EmptyKeywords.(anyOf := Schemas([RefTo("b"), True]))),
                           "b" := Node(EmptyKeywords.(items := Some(RefTo("a"))))]))
  {
    var a := Node(EmptyKeywords.(anyOf := Schemas([RefTo("b"), True])));
    var b := Node(EmptyKeywords.(items := Some(RefTo("a"))));
    var root := Root(RefTo("a"), map["a" := a, "b" := b]);
    RefsOfRefTo("a", false);
    RefsOfRefTo("b", false);
    RefsOfRefTo("b", true);
    assert a.keywords.anyOf.value[0] == RefTo("b");
    assert a.keywords.anyOf.value[1] == True;
    assert Refs(a, false) <= {"b"};
    assert Refs(a, true) <= {"b"};
    assert Refs(b, false) == {"a"};
    assert Refs(b, true) == {};
    assert root.defs.Keys == {"a", "b"};
    assert RanksOk(root, map["a" := 1, "b" := 0]);
  }

  // A reference to a missing entry is not Guarded: in the root schema, directly
  // in an entry, and under a guard in an entry.
  lemma ExampleDanglingReferenceIsNotGuarded()
    ensures !Guarded(Root(RefTo("missing"), map[]))
    ensures !Guarded(Root(True, map["a" := RefTo("missing")]))
    ensures !Guarded(Root(True, map["a" := Node(EmptyKeywords.(items := Some(RefTo("missing"))))]))
    ensures Guard(Root(RefTo("missing"), map[])).None?
  {
    RefsOfRefTo("missing", false);
    assert !Resolves(Root(RefTo("missing"), map[]));
    var direct := Root(True, map["a" := RefTo("missing")]);
    assert "a" in direct.defs && "missing" in Refs(direct.defs["a"], false);
    assert !Resolves(direct);
    var under := Root(True, map["a" := Node(EmptyKeywords.(items := Some(RefTo("missing"))))]);
    assert "a" in under.defs && "missing" in Refs(under.defs["a"], false);
    assert !Resolves(under);
  }

  // An entry that references another one directly ranks above it.
  ghost function ExampleChain(): Root
  {
    Root(RefTo("a"), map["a" := RefTo("b"), "b" := True])
  }

  lemma ExampleDirectReferenceRanksHigher()
    ensures Guarded(ExampleChain())
    ensures Guard(ExampleChain()).Some?
    ensures Guard(ExampleChain()).value["b"] < Guard(ExampleChain()).value["a"] < RootRank(ExampleChain())
    ensures !RanksOk(ExampleChain(), map["a" := 0, "b" := 0])
    ensures !RanksOk(ExampleChain(), map["a" := 0, "b" := 1])
  {
    var root := ExampleChain();
    RefsOfRefTo("a", false);
    RefsOfRefTo("b", false);
    RefsOfRefTo("b", true);
    assert root.defs.Keys == {"a", "b"};
    assert Refs(root.defs["a"], true) == {"b"};
    assert Refs(root.defs["b"], true) == {};
    assert RanksOk(root, map["a" := 1, "b" := 0]);
    assert "a" in root.defs && "b" in Refs(root.defs["a"], true);
    var ranks := Guard(root).value;
    assert RanksOk(root, ranks);
    assert RanksBelow(ranks, RootRank(root));
  }

  // The ranks `Guard` returns are the layers: here exactly b = 0 and a = 1.
  lemma ExampleGuardRanksAreLayers()
    ensures Guard(ExampleChain()) == Some(map["a" := 1, "b" := 0])
  {
    var root := ExampleChain();
    RefsOfRefTo("a", false);
    RefsOfRefTo("b", false);
    RefsOfRefTo("b", true);
    assert root.defs.Keys == {"a", "b"};
    assert Refs(root.defs["a"], true) == {"b"};
    assert Refs(root.defs["b"], true) == {};
    assert Resolves(root);
    var deps := UnguardedDeps(root);
    assert deps.Keys == {"a", "b"} && deps["a"] == {"b"} && deps["b"] == {};
    var none: map<string, nat> := map[];
    var r0 := Ready(deps, {"a", "b"}, none.Keys);
    assert "b" in r0 && "a" !in r0;
    assert r0 == {"b"};
    var d1: map<string, nat> := none + Assign(r0, 0);
    assert d1 == map["b" := 0];
    assert {"a", "b"} - r0 == {"a"};
    var r1 := Ready(deps, {"a"}, d1.Keys);
    assert "a" in r1;
    assert r1 == {"a"};
    var d2: map<string, nat> := d1 + Assign(r1, 1);
    assert d2 == map["a" := 1, "b" := 0];
    assert {"a"} - r1 == {};
    var r2 := Ready(deps, {}, d2.Keys);
    assert r2 == {};
    assert Layer(deps, d2, {}, 2) == Some(d2);
    assert Layer(deps, d1, {"a"}, 1) == Some(d2);
    assert Layer(deps, none, {"a", "b"}, 0) == Some(d2);
  }
}
