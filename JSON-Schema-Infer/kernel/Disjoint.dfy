// The disjointness check (Requirement 36.7) and theorem K6 (Requirement 37.6).
//
// `Disjoint(root, b1, b2)` answers yes only if no JSON value is accepted by
// both branches. It reads the branches' own keywords and nothing else: it
// follows no reference and looks into no subschema other than the
// `properties` entry of the one property it decides by.
//
// It answers yes in two cases, for some property that a branch lists under
// `required`.
//
//   Case 1. Both branches require the property, and their `properties`
//   entries for it constrain it to value sets that share no value. The value
//   set of a subschema is its `const` and its `enum`, intersected when both
//   appear and compared by the Kernel's equality (numbers by Number_Value);
//   a subschema with neither constrains nothing.
//
//   Case 2. One branch requires the property and the other cannot hold it:
//   its `properties` entry for it is `false`, or it does not list the name
//   under `properties`, no `patternProperties` Pattern of it matches the
//   name, and it declares `additionalProperties: false`.
//
// `required` speaks of objects only, so one of the two branches must accept
// objects only (`type` is `object`); otherwise a number would be accepted by
// both.
//
// It answers no for everything it cannot read: a branch that is `true`,
// `false` or holds a `$ref`, and a branch in which a Pattern the Kernel does
// not decide itself could govern the property, under `patternProperties` or
// as the `pattern` of `propertyNames`. `Decide` is the one place that says
// what the Kernel decides about a Pattern, by case on its constructor. At
// this milestone every Pattern is `Opaque` and `Decide` answers `Unknown`
// for it, so a branch with a `patternProperties` entry or such a `pattern`
// is disjoint from nothing. No other function here assumes that.
//
// Theorem K6: `DisjointSound` (a yes means no value is accepted by both) and
// `OneOfIsAnyOf` (over branches that are disjoint pair by pair, `oneOf` and
// `anyOf` accept the same values).
//
// Mutation register (verification/mutations.toml, K6). A code mutation, `Forbids` ignoring
// `patternProperties` in case 2 (an unlisted name under
// `additionalProperties: false` taken as forbidden without
// `MatchedByNoPattern`), makes `ForbidsSound` fail, on which `DisjointSound`
// rests. A statement mutation, dropping `requires Pairwise(root, bs)` from
// `OneOfIsAnyOf`, makes that lemma fail.

module Disjoint {

  import opened Json
  import opened Schema
  import opened Guard
  import Valid
  import W = Widen

  // ---------------------------------------------------------------------
  // What the Kernel decides about a Pattern
  // ---------------------------------------------------------------------

  // Whether the Pattern matches the name: yes, no, or not decided by the
  // Kernel itself.
  datatype Decided = Hit | Miss | Unknown

  // One case per constructor and no wildcard: a Pattern the Kernel decides
  // itself gets its case here.
  function Decide(p: Pattern, name: string): Decided
  {
    match p
    case Opaque(source) => Unknown
  }

  // What `Decide` answers holds under every pattern oracle.
  lemma DecideSound(p: Pattern, name: string, o: Valid.Oracles)
    ensures Decide(p, name).Hit? ==> Valid.Matches(o, p, name)
    ensures Decide(p, name).Miss? ==> !Valid.Matches(o, p, name)
  {
    match p
    case Opaque(source) =>
  }

  // The Kernel finds that no `patternProperties` Pattern of the schema object
  // matches the name.
  predicate MatchedByNoPattern(k: Keywords, name: string)
  {
    var entries := W.PatternEntries(k.patternProperties);
    forall i | 0 <= i < |entries| :: Decide(entries[i].0, name).Miss?
  }

  lemma MatchedByNoPatternSound(k: Keywords, name: string, o: Valid.Oracles)
    requires MatchedByNoPattern(k, name)
    ensures !Valid.MatchedByPatternProperties(k, name, o)
  {
    if k.patternProperties.Patterns? {
      forall p | 0 <= p < |k.patternProperties.value|
        ensures !Valid.Matches(o, k.patternProperties.value[p].0, name)
      {
        assert W.PatternEntries(k.patternProperties)[p] == k.patternProperties.value[p];
        DecideSound(k.patternProperties.value[p].0, name, o);
      }
    }
  }

  // No Pattern the Kernel does not decide could govern the property: every
  // `patternProperties` Pattern is decided for the name, and so is a
  // `pattern` of `propertyNames`.
  predicate Readable(k: Keywords, name: string)
  {
    var entries := W.PatternEntries(k.patternProperties);
    && (forall i | 0 <= i < |entries| :: !Decide(entries[i].0, name).Unknown?)
    && NamesReadable(k, name)
  }

  predicate NamesReadable(k: Keywords, name: string)
  {
    k.propertyNames.Some? && k.propertyNames.value.Node? && k.propertyNames.value.keywords.pattern.Some?
    ==> !Decide(k.propertyNames.value.keywords.pattern.value, name).Unknown?
  }

  // ---------------------------------------------------------------------
  // The value set of a subschema
  // ---------------------------------------------------------------------

  datatype Values = Anything | Only(values: seq<Json>)

  // What `const` and `enum` allow, intersected when both appear.
  function ValuesOf(s: Schema): Values
  {
    if !s.Node? then Anything
    else
      var k := s.keywords;
      if k.const_.Some? then
        (if k.enum.Some? && k.const_.value !in k.enum.value then Only([]) else Only([k.const_.value]))
      else if k.enum.Some? then Only(k.enum.value)
      else Anything
  }

  lemma ValuesOfSound(root: Root, ranks: map<string, nat>, rank: nat, s: Schema, v: Json, o: Valid.Oracles)
    requires Valid.Evaluable(root, ranks, rank, s)
    requires Valid.Holds(root, ranks, rank, s, v, o)
    requires ValuesOf(s).Only?
    ensures v in ValuesOf(s).values
  {
    var k := s.keywords;
    assert Valid.ValueKeywordsHold(k, v, o);
    if k.enum.Some? {
      var i :| 0 <= i < |k.enum.value| && k.enum.value[i] == v;
    }
  }

  // The two sequences share no value.
  predicate NoCommon(a: seq<Json>, b: seq<Json>)
  {
    forall i | 0 <= i < |a| :: a[i] !in b
  }

  // ---------------------------------------------------------------------
  // The two cases
  // ---------------------------------------------------------------------

  // A position of the entries that holds `name`, or none when no entry does.
  function Position(entries: seq<(string, Schema)>, name: string): Option<nat>
    ensures Position(entries, name).Some? ==>
              Position(entries, name).value < |entries| && entries[Position(entries, name).value].0 == name
    ensures Position(entries, name).None? ==> forall i | 0 <= i < |entries| :: entries[i].0 != name
  {
    if entries == [] then None
    else if entries[|entries| - 1].0 == name then Some(|entries| - 1)
    else
      var before := entries[..|entries| - 1];
      assert forall i | 0 <= i < |before| :: before[i] == entries[i];
      Position(before, name)
  } by method {
    var i := |entries|;
    assert entries[..i] == entries;
    while i > 0
      invariant 0 <= i <= |entries|
      invariant Position(entries, name) == Position(entries[..i], name)
    {
      assert entries[..i][..i - 1] == entries[..i - 1];
      if entries[i - 1].0 == name {
        return Some(i - 1);
      }
      i := i - 1;
    }
    return None;
  }

  // The branch lists the property under `required`.
  predicate Requires(k: Keywords, name: string)
  {
    k.required.Some? && name in k.required.value
  }

  // The branch accepts objects only.
  predicate ObjectsOnly(k: Keywords)
  {
    k.type_ == Some(["object"])
  }

  // Case 1 for the property: the `properties` entries of the two branches
  // constrain it to value sets that share no value.
  predicate ValuesApart(k1: Keywords, k2: Keywords, name: string)
  {
    var e1, e2 := W.Entries(k1.properties), W.Entries(k2.properties);
    var p1, p2 := Position(e1, name), Position(e2, name);
    && p1.Some? && p2.Some?
    && var s1, s2 := ValuesOf(e1[p1.value].1), ValuesOf(e2[p2.value].1);
       s1.Only? && s2.Only? && NoCommon(s1.values, s2.values)
  }

  // Case 2 for the property: the branch cannot hold it.
  predicate Forbids(k: Keywords, name: string)
  {
    var entries := W.Entries(k.properties);
    var p := Position(entries, name);
    if p.Some? then entries[p.value].1.False? && Readable(k, name)
    else MatchedByNoPattern(k, name) && NamesReadable(k, name) && k.additionalProperties == Some(False)
  }

  // The first branch requires the property, and the second requires it with
  // other values (case 1) or cannot hold it (case 2).
  predicate ApartAt(k1: Keywords, k2: Keywords, name: string)
  {
    && Requires(k1, name) && Readable(k1, name)
    && (|| (Requires(k2, name) && Readable(k2, name) && ValuesApart(k1, k2, name))
        || Forbids(k2, name))
  }

  // Some property the first branch requires sets the two apart.
  predicate ApartBy(k1: Keywords, k2: Keywords)
  {
    k1.required.Some? && exists i | 0 <= i < |k1.required.value| :: ApartAt(k1, k2, k1.required.value[i])
  }

  // Kernel function `Disjoint` (Requirement 36.7). `root` is the document
  // the two branches belong to; nothing of it is read, because no reference
  // is followed.
  predicate Disjoint(root: Root, b1: Schema, b2: Schema)
  {
    && b1.Node? && b2.Node?
    && b1.keywords.ref.None? && b2.keywords.ref.None?
    && (ObjectsOnly(b1.keywords) || ObjectsOnly(b2.keywords))
    && (ApartBy(b1.keywords, b2.keywords) || ApartBy(b2.keywords, b1.keywords))
  }

  // ---------------------------------------------------------------------
  // K6: a yes means no value is accepted by both
  // ---------------------------------------------------------------------

  // A branch that accepts objects only accepts an object.
  lemma ObjectsOnlyAcceptsObjects(root: Root, ranks: map<string, nat>, rank: nat, b: Schema, v: Json,
                                  o: Valid.Oracles)
    requires b.Node? && ObjectsOnly(b.keywords)
    requires Valid.Evaluable(root, ranks, rank, b)
    requires Valid.Holds(root, ranks, rank, b, v, o)
    ensures v.Obj?
  {
    var k := b.keywords;
    assert Valid.ValueKeywordsHold(k, v, o);
    var i :| 0 <= i < |k.type_.value| && Valid.HasType(v, k.type_.value[i]);
  }

  // An object a branch accepts holds a member for a property the branch
  // requires.
  lemma RequiredIsHeld(root: Root, ranks: map<string, nat>, rank: nat, b: Schema, name: string, v: Json,
                       o: Valid.Oracles) returns (m: nat)
    requires b.Node? && Requires(b.keywords, name) && v.Obj?
    requires Valid.Evaluable(root, ranks, rank, b)
    requires Valid.Holds(root, ranks, rank, b, v, o)
    ensures m < |v.members| && v.members[m].0 == name
  {
    var k := b.keywords;
    assert Valid.ValueKeywordsHold(k, v, o);
    var r :| 0 <= r < |k.required.value| && k.required.value[r] == name;
    assert Valid.HasKey(v.members, k.required.value[r]);
    m :| 0 <= m < |v.members| && v.members[m].0 == name;
  }

  // Case 2: a branch that forbids a property accepts no object that holds it.
  lemma ForbidsSound(root: Root, ranks: map<string, nat>, rank: nat, b: Schema, name: string, v: Json, m: nat,
                     o: Valid.Oracles)
    requires b.Node? && Forbids(b.keywords, name)
    requires v.Obj? && m < |v.members| && v.members[m].0 == name
    requires Valid.Evaluable(root, ranks, rank, b)
    ensures !Valid.Holds(root, ranks, rank, b, v, o)
  {
    var k := b.keywords;
    var entries := W.Entries(k.properties);
    var p := Position(entries, name);
    if Valid.Holds(root, ranks, rank, b, v, o) {
      ChildrenWithinRank(root, ranks, b, rank);
      var top := RootRank(root);
      if p.Some? {
        assert k.properties.value[p.value].0 == v.members[m].0;
        assert Valid.Holds(root, ranks, top, k.properties.value[p.value].1, v.members[m].1, o);
        assert false;
      } else {
        assert !Valid.NamedByProperties(k, name);
        MatchedByNoPatternSound(k, name, o);
        assert Valid.IsAdditional(k, v.members[m].0, o);
        assert Valid.Holds(root, ranks, top, k.additionalProperties.value, v.members[m].1, o);
        assert false;
      }
    }
  }

  // Case 1: two branches whose value sets for a property are apart accept no
  // common object that holds it.
  lemma ValuesApartSound(root: Root, ranks: map<string, nat>, rank: nat, b1: Schema, b2: Schema, name: string,
                         v: Json, m: nat, o: Valid.Oracles)
    requires b1.Node? && b2.Node? && ValuesApart(b1.keywords, b2.keywords, name)
    requires v.Obj? && m < |v.members| && v.members[m].0 == name
    requires Valid.Evaluable(root, ranks, rank, b1) && Valid.Evaluable(root, ranks, rank, b2)
    ensures !(Valid.Holds(root, ranks, rank, b1, v, o) && Valid.Holds(root, ranks, rank, b2, v, o))
  {
    var k1, k2 := b1.keywords, b2.keywords;
    var e1, e2 := W.Entries(k1.properties), W.Entries(k2.properties);
    var p1, p2 := Position(e1, name).value, Position(e2, name).value;
    if Valid.Holds(root, ranks, rank, b1, v, o) && Valid.Holds(root, ranks, rank, b2, v, o) {
      ChildrenWithinRank(root, ranks, b1, rank);
      ChildrenWithinRank(root, ranks, b2, rank);
      var top := RootRank(root);
      var w := v.members[m].1;
      assert k1.properties.value[p1].0 == v.members[m].0;
      assert Valid.Holds(root, ranks, top, k1.properties.value[p1].1, w, o);
      assert k2.properties.value[p2].0 == v.members[m].0;
      assert Valid.Holds(root, ranks, top, k2.properties.value[p2].1, w, o);
      ValuesOfSound(root, ranks, top, e1[p1].1, w, o);
      ValuesOfSound(root, ranks, top, e2[p2].1, w, o);
      var s1, s2 := ValuesOf(e1[p1].1).values, ValuesOf(e2[p2].1).values;
      var a :| 0 <= a < |s1| && s1[a] == w;
      assert s1[a] !in s2;
      assert false;
    }
  }

  lemma ApartAtSound(root: Root, ranks: map<string, nat>, rank: nat, b1: Schema, b2: Schema, name: string,
                     v: Json, o: Valid.Oracles)
    requires b1.Node? && b2.Node? && ApartAt(b1.keywords, b2.keywords, name) && v.Obj?
    requires Valid.Evaluable(root, ranks, rank, b1) && Valid.Evaluable(root, ranks, rank, b2)
    ensures !(Valid.Holds(root, ranks, rank, b1, v, o) && Valid.Holds(root, ranks, rank, b2, v, o))
  {
    if Valid.Holds(root, ranks, rank, b1, v, o) && Valid.Holds(root, ranks, rank, b2, v, o) {
      var m := RequiredIsHeld(root, ranks, rank, b1, name, v, o);
      if Forbids(b2.keywords, name) {
        ForbidsSound(root, ranks, rank, b2, name, v, m, o);
      } else {
        ValuesApartSound(root, ranks, rank, b1, b2, name, v, m, o);
      }
    }
  }

  // Theorem K6, first part: no value is accepted by both of two branches the
  // check finds disjoint, whatever the oracles answer.
  lemma DisjointSound(root: Root, ranks: map<string, nat>, rank: nat, b1: Schema, b2: Schema, v: Json,
                      o: Valid.Oracles)
    requires Valid.Evaluable(root, ranks, rank, b1) && Valid.Evaluable(root, ranks, rank, b2)
    requires Disjoint(root, b1, b2)
    ensures !(Valid.Holds(root, ranks, rank, b1, v, o) && Valid.Holds(root, ranks, rank, b2, v, o))
  {
    if Valid.Holds(root, ranks, rank, b1, v, o) && Valid.Holds(root, ranks, rank, b2, v, o) {
      if ObjectsOnly(b1.keywords) {
        ObjectsOnlyAcceptsObjects(root, ranks, rank, b1, v, o);
      } else {
        ObjectsOnlyAcceptsObjects(root, ranks, rank, b2, v, o);
      }
      var k1, k2 := b1.keywords, b2.keywords;
      if ApartBy(k1, k2) {
        var i :| 0 <= i < |k1.required.value| && ApartAt(k1, k2, k1.required.value[i]);
        ApartAtSound(root, ranks, rank, b1, b2, k1.required.value[i], v, o);
      } else {
        var i :| 0 <= i < |k2.required.value| && ApartAt(k2, k1, k2.required.value[i]);
        ApartAtSound(root, ranks, rank, b2, b1, k2.required.value[i], v, o);
      }
    }
  }

  // ---------------------------------------------------------------------
  // K6: `oneOf` and `anyOf` over disjoint branches
  // ---------------------------------------------------------------------

  // The check accepts every pair of the branches.
  predicate Pairwise(root: Root, bs: seq<Schema>)
  {
    forall i, j | 0 <= i < j < |bs| :: Disjoint(root, bs[i], bs[j])
  }

  // `Disjoint` does not depend on the order of its two branches.
  lemma DisjointIsSymmetric(root: Root, b1: Schema, b2: Schema)
    ensures Disjoint(root, b1, b2) == Disjoint(root, b2, b1)
  {
  }

  // No value is accepted by two branches of a pairwise disjoint list.
  lemma AtMostOneBranch(root: Root, ranks: map<string, nat>, rank: nat, bs: seq<Schema>, i: nat, j: nat, v: Json,
                        o: Valid.Oracles)
    requires i < |bs| && j < |bs| && i != j
    requires Valid.Evaluable(root, ranks, rank, bs[i]) && Valid.Evaluable(root, ranks, rank, bs[j])
    requires Pairwise(root, bs)
    ensures !(Valid.Holds(root, ranks, rank, bs[i], v, o) && Valid.Holds(root, ranks, rank, bs[j], v, o))
  {
    if i < j {
      DisjointSound(root, ranks, rank, bs[i], bs[j], v, o);
    } else {
      DisjointSound(root, ranks, rank, bs[j], bs[i], v, o);
    }
  }

  // Theorem K6, second part: a schema object that holds a pairwise disjoint
  // list of branches under `oneOf` accepts the values it accepts with the
  // list under `anyOf` instead, whatever its other keywords are.
  lemma {:fuel Valid.Holds, 0} {:fuel Valid.KeywordHolds, 0} OneOfIsAnyOf(
    root: Root, ranks: map<string, nat>, rank: nat, k: Keywords, bs: seq<Schema>, v: Json, o: Valid.Oracles)
    requires k.oneOf.NoSchemas? && k.anyOf.NoSchemas?
    requires Valid.Evaluable(root, ranks, rank, Node(k.(oneOf := Schemas(bs))))
    requires Valid.Evaluable(root, ranks, rank, Node(k.(anyOf := Schemas(bs))))
    requires Pairwise(root, bs)
    ensures Valid.Holds(root, ranks, rank, Node(k.(oneOf := Schemas(bs))), v, o)
            <==> Valid.Holds(root, ranks, rank, Node(k.(anyOf := Schemas(bs))), v, o)
  {
    var one, any := Node(k.(oneOf := Schemas(bs))), Node(k.(anyOf := Schemas(bs)));
    Valid.HoldsByKeyword(root, ranks, rank, one, v, o);
    Valid.HoldsByKeyword(root, ranks, rank, any, v, o);
    ListKeywordsAgree(root, ranks, rank, k, bs, v, o);
    forall kw: Valid.Keyword | kw != Valid.KOneOf && kw != Valid.KAnyOf
      ensures Valid.KeywordHolds(root, ranks, rank, one, kw, v, o) == Valid.KeywordHolds(root, ranks, rank, any, kw, v, o)
    {
      OtherKeywordsAgree(root, ranks, rank, k, bs, kw, v, o);
    }
    if Valid.Holds(root, ranks, rank, one, v, o) {
      forall kw: Valid.Keyword
        ensures Valid.KeywordHolds(root, ranks, rank, any, kw, v, o)
      {
        assert Valid.KeywordHolds(root, ranks, rank, one, kw, v, o);
        assert Valid.KeywordHolds(root, ranks, rank, one, Valid.KOneOf, v, o);
      }
    }
    if Valid.Holds(root, ranks, rank, any, v, o) {
      forall kw: Valid.Keyword
        ensures Valid.KeywordHolds(root, ranks, rank, one, kw, v, o)
      {
        assert Valid.KeywordHolds(root, ranks, rank, any, kw, v, o);
        assert Valid.KeywordHolds(root, ranks, rank, any, Valid.KAnyOf, v, o);
      }
    }
  }

  // The two keywords themselves: the one that holds no list says nothing,
  // and `oneOf` says of the list what `anyOf` says of it.
  lemma ListKeywordsAgree(root: Root, ranks: map<string, nat>, rank: nat, k: Keywords, bs: seq<Schema>, v: Json,
                          o: Valid.Oracles)
    requires k.oneOf.NoSchemas? && k.anyOf.NoSchemas?
    requires Valid.Evaluable(root, ranks, rank, Node(k.(oneOf := Schemas(bs))))
    requires Valid.Evaluable(root, ranks, rank, Node(k.(anyOf := Schemas(bs))))
    requires Pairwise(root, bs)
    ensures Valid.KeywordHolds(root, ranks, rank, Node(k.(oneOf := Schemas(bs))), Valid.KAnyOf, v, o)
    ensures Valid.KeywordHolds(root, ranks, rank, Node(k.(anyOf := Schemas(bs))), Valid.KOneOf, v, o)
    ensures Valid.KeywordHolds(root, ranks, rank, Node(k.(oneOf := Schemas(bs))), Valid.KOneOf, v, o)
            == Valid.KeywordHolds(root, ranks, rank, Node(k.(anyOf := Schemas(bs))), Valid.KAnyOf, v, o)
  {
    var one := Node(k.(oneOf := Schemas(bs)));
    ChildrenWithinRank(root, ranks, one, rank);
    forall i | 0 <= i < |bs|
      ensures Valid.Evaluable(root, ranks, rank, bs[i])
    {
      assert one.keywords.oneOf.value[i] == bs[i];
    }
    BranchListsAgree(root, ranks, rank, bs, v, o);
  }

  // What `oneOf` and `anyOf` say of a pairwise disjoint list: exactly one
  // branch accepts the value exactly when some branch does.
  lemma BranchListsAgree(root: Root, ranks: map<string, nat>, rank: nat, bs: seq<Schema>, v: Json,
                         o: Valid.Oracles)
    requires forall i | 0 <= i < |bs| :: Valid.Evaluable(root, ranks, rank, bs[i])
    requires Pairwise(root, bs)
    ensures (exists i :: && 0 <= i < |bs|
                         && Valid.Holds(root, ranks, rank, bs[i], v, o)
                         && forall j :: 0 <= j < |bs| && j != i ==> !Valid.Holds(root, ranks, rank, bs[j], v, o))
            <==> (exists i :: 0 <= i < |bs| && Valid.Holds(root, ranks, rank, bs[i], v, o))
  {
    if i :| 0 <= i < |bs| && Valid.Holds(root, ranks, rank, bs[i], v, o) {
      forall j | 0 <= j < |bs| && j != i
        ensures !Valid.Holds(root, ranks, rank, bs[j], v, o)
      {
        AtMostOneBranch(root, ranks, rank, bs, i, j, v, o);
      }
    }
  }

  // A keyword other than the two says the same of the value whichever of the
  // two holds the list.
  lemma OtherKeywordsAgree(root: Root, ranks: map<string, nat>, rank: nat, k: Keywords, bs: seq<Schema>,
                           kw: Valid.Keyword, v: Json, o: Valid.Oracles)
    requires k.oneOf.NoSchemas? && k.anyOf.NoSchemas?
    requires Valid.Evaluable(root, ranks, rank, Node(k.(oneOf := Schemas(bs))))
    requires Valid.Evaluable(root, ranks, rank, Node(k.(anyOf := Schemas(bs))))
    requires kw != Valid.KOneOf && kw != Valid.KAnyOf
    ensures Valid.KeywordHolds(root, ranks, rank, Node(k.(oneOf := Schemas(bs))), kw, v, o)
            == Valid.KeywordHolds(root, ranks, rank, Node(k.(anyOf := Schemas(bs))), kw, v, o)
  {
  }

  // ---------------------------------------------------------------------
  // The subschema a pointer names
  // ---------------------------------------------------------------------

  // The subschema of `s` the pointer leads to: through a keyword that holds
  // one subschema, a list and a position, `properties` and a name, or
  // `patternProperties` and a Pattern.
  function Below(s: Schema, p: Pointer): Option<Schema>
    decreases |p|
  {
    if p == [] then Some(s)
    else if !s.Node? then None
    else
      var slot := W.SlotOf(s.keywords, p[0], p[1..]);
      if slot.None? then None else Below(W.Child(s.keywords, slot.value.0), slot.value.1)
  }

  // The subschema of the document the pointer names. A pointer into an entry
  // starts with `$defs` and the entry's name.
  function At(root: Root, p: Pointer): Option<Schema>
  {
    if |p| >= 2 && p[0] == "$defs" then
      (if p[1] in root.defs then Below(root.defs[p[1]], p[2..]) else None)
    else Below(root.schema, p)
  }

  // ---------------------------------------------------------------------
  // Examples
  // ---------------------------------------------------------------------

  // {"type": "object", "properties": {"kind": {"const": <tag>}}, "required": ["kind"]}
  ghost function Tagged(tag: Json): Schema
  {
    Node(EmptyKeywords.(
      type_ := Some(["object"]),
      properties := Properties([("kind", Node(EmptyKeywords.(const_ := Some(tag))))]),
      required := Some(["kind"])))
  }

  // {"type": "object", "properties": {<name>: true}, "required": [<name>],
  //  "additionalProperties": false}
  ghost function ClosedWith(name: string): Schema
  {
    Node(EmptyKeywords.(
      type_ := Some(["object"]),
      properties := Properties([(name, True)]),
      required := Some([name]),
      additionalProperties := Some(False)))
  }

  ghost const NoRoot: Root := Root(True, map[])

  // Case 1, and numbers compared by value: `1` and `1.0` are one value.
  lemma ExampleCaseOne()
    ensures Disjoint(NoRoot, Tagged(Str("a")), Tagged(Str("b")))
    ensures !Disjoint(NoRoot, Tagged(Num(1.0)), Tagged(Num(2.0 / 2.0)))
  {
    var a, b := Tagged(Str("a")), Tagged(Str("b"));
    assert Position(a.keywords.properties.value, "kind") == Some(0);
    assert Position(b.keywords.properties.value, "kind") == Some(0);
    assert ApartAt(a.keywords, b.keywords, a.keywords.required.value[0]);
    var one, same := Tagged(Num(1.0)), Tagged(Num(2.0 / 2.0));
    assert Position(one.keywords.properties.value, "kind") == Some(0);
    assert Position(same.keywords.properties.value, "kind") == Some(0);
    assert ValuesOf(one.keywords.properties.value[0].1) == Only([Num(1.0)]);
    assert ValuesOf(same.keywords.properties.value[0].1) == Only([Num(1.0)]);
    assert [Num(1.0)][0] in [Num(1.0)];
    assert !NoCommon([Num(1.0)], [Num(1.0)]);
    assert !ValuesApart(one.keywords, same.keywords, "kind");
    assert !ValuesApart(same.keywords, one.keywords, "kind");
    assert !Forbids(one.keywords, "kind") && !Forbids(same.keywords, "kind");
  }

  // Case 2, and what undoes it: an open branch, and a Pattern the Kernel
  // does not decide.
  lemma ExampleCaseTwo()
    ensures Disjoint(NoRoot, ClosedWith("a"), ClosedWith("b"))
    ensures !Disjoint(NoRoot,
                      Node(ClosedWith("a").keywords.(additionalProperties := None)),
                      Node(ClosedWith("b").keywords.(additionalProperties := None)))
    ensures !Disjoint(NoRoot,
                      ClosedWith("a"),
                      Node(ClosedWith("b").keywords.(patternProperties := Patterns([(Opaque("^x-"), True)]))))
  {
    var a, b := ClosedWith("a"), ClosedWith("b");
    assert Position(b.keywords.properties.value, "a") == None by {
      assert b.keywords.properties.value[..0] == [];
    }
    assert Forbids(b.keywords, "a");
    assert ApartAt(a.keywords, b.keywords, a.keywords.required.value[0]);

    var openA := a.keywords.(additionalProperties := None);
    var openB := b.keywords.(additionalProperties := None);
    assert Position(openB.properties.value, "a") == None by {
      assert openB.properties.value[..0] == [];
    }
    assert Position(openA.properties.value, "b") == None by {
      assert openA.properties.value[..0] == [];
    }
    assert !ApartAt(openA, openB, "a") && !ApartAt(openB, openA, "b");

    var patterned := b.keywords.(patternProperties := Patterns([(Opaque("^x-"), True)]));
    var entries := W.PatternEntries(patterned.patternProperties);
    assert Decide(entries[0].0, "a").Unknown? && Decide(entries[0].0, "b").Unknown?;
    assert !MatchedByNoPattern(patterned, "a");
    assert !Readable(patterned, "b");
    assert Position(patterned.properties.value, "a") == None by {
      assert patterned.properties.value[..0] == [];
    }
    assert !ApartAt(a.keywords, patterned, "a") && !ApartAt(patterned, a.keywords, "b");
  }

  // A reference and a boolean schema are disjoint from nothing.
  lemma ExampleUnreadableBranches(b: Schema)
    ensures !Disjoint(NoRoot, RefTo("a"), b) && !Disjoint(NoRoot, b, RefTo("a"))
    ensures !Disjoint(NoRoot, True, b) && !Disjoint(NoRoot, False, b)
  {
  }

  // A pointer names a branch of a list, and a subschema of an entry.
  lemma ExampleAt()
    ensures At(Root(Node(EmptyKeywords.(anyOf := Schemas([True, False]))), map[]), ["anyOf", "1"]) == Some(False)
    ensures At(Root(True, map["a" := Node(EmptyKeywords.(not := Some(False)))]), ["$defs", "a", "not"]) == Some(False)
    ensures At(Root(True, map[]), ["anyOf", "0"]) == None
  {
    var k := EmptyKeywords.(anyOf := Schemas([True, False]));
    assert NatToDecimal(1) == "1";
    assert W.IndexOf("1", 2) == Some(1);
    assert W.SlotOf(k, "anyOf", ["1"]) == Some((W.SAnyOf(1), []));
    assert ["anyOf", "1"][1..] == ["1"];
    var entry := EmptyKeywords.(not := Some(False));
    assert ["$defs", "a", "not"][2..] == ["not"];
    assert ["not"][1..] == [];
    assert W.SlotOf(entry, "not", []) == Some((W.SNot, []));
  }
}
