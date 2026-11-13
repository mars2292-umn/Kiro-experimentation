// The specification of the Kernel: what it means for a schema of the
// Kernel_Fragment to accept a JSON value under draft 2020-12 (Requirement
// 36.2). Everything here is ghost. The checker, the Widening check, the
// disjointness check, and every Certificate are statements about `Valid`.
//
// Three points make the definition usable.
//
// Oracles. Whether a string satisfies a Format, and whether it matches a
// Pattern the Kernel does not decide itself, are parameters. No lemma assumes
// anything about them, so every theorem holds whatever they answer.
//
// Termination. `Holds` recurses with `decreases Size(v), rank, s`. A subschema
// under `properties`, `items`, and the other guards is applied to a strictly
// smaller value. A subschema under `anyOf`, `not`, and the other keywords that
// look at the same value is a smaller schema. A reference moves to an entry of
// strictly lower rank, which is what `Guard` established. `rank` is the rank of
// the `$defs` entry being evaluated; the root schema, and every subschema
// reached through a guard, is evaluated at `RootRank`, above every entry.
//
// Type-specific keywords. A keyword applies only to values of its own JSON
// type and accepts all others: `minLength` says nothing about a number.

module Valid {
  import opened Json
  import opened Schema
  import opened Guard

  // The two decisions the Kernel takes from outside. `format(name, s)` says
  // whether the string `s` satisfies the Format `name`; `pattern(source, s)`
  // says whether `s` matches the Pattern written `source`.
  datatype Oracles = Oracles(format: (string, string) -> bool, pattern: (string, string) -> bool)

  // ---------------------------------------------------------------------
  // Keywords that look at the value itself and at no subschema
  // ---------------------------------------------------------------------

  // Whether `v` has the JSON type `name`. `integer` is every number with a
  // zero fractional part, so `1.0` is an integer; a name that is no type name
  // is the type of nothing.
  ghost predicate HasType(v: Json, name: string)
  {
    || (name == "null" && v.Null?)
    || (name == "boolean" && v.Bool?)
    || (name == "integer" && v.Num? && IsInteger(v.n))
    || (name == "number" && v.Num?)
    || (name == "string" && v.Str?)
    || (name == "array" && v.Arr?)
    || (name == "object" && v.Obj?)
  }

  // Whether the string `s` matches the Pattern `p`. One case per constructor
  // and no wildcard: a Pattern the Kernel decides itself gets its case here.
  ghost predicate Matches(o: Oracles, p: Pattern, s: string)
  {
    match p
    case Opaque(source) => o.pattern(source, s)
  }

  // Whether the object members hold the key `name`.
  ghost predicate HasKey(members: seq<(string, Json)>, name: string)
  {
    exists i :: 0 <= i < |members| && members[i].0 == name
  }

  // The keywords whose meaning needs no subschema.
  ghost predicate ValueKeywordsHold(k: Keywords, v: Json, o: Oracles)
  {
    // any type
    && (k.type_.Some? ==> exists i :: 0 <= i < |k.type_.value| && HasType(v, k.type_.value[i]))
    && (k.enum.Some? ==> exists i :: 0 <= i < |k.enum.value| && k.enum.value[i] == v)
    && (k.const_.Some? ==> k.const_.value == v)
    // strings; a length is a count of Unicode scalar values
    && (v.Str? ==>
          && (k.format.Some? ==> o.format(k.format.value, v.s))
          && (k.pattern.Some? ==> Matches(o, k.pattern.value, v.s))
          && (k.minLength.Some? ==> k.minLength.value <= |v.s|)
          && (k.maxLength.Some? ==> |v.s| <= k.maxLength.value))
    // numbers, compared by Number_Value
    && (v.Num? ==>
          && (k.minimum.Some? ==> k.minimum.value <= v.n)
          && (k.maximum.Some? ==> v.n <= k.maximum.value)
          && (k.exclusiveMinimum.Some? ==> k.exclusiveMinimum.value < v.n)
          && (k.exclusiveMaximum.Some? ==> v.n < k.exclusiveMaximum.value))
    // arrays
    && (v.Arr? ==>
          && (k.minItems.Some? ==> k.minItems.value <= |v.items|)
          && (k.maxItems.Some? ==> |v.items| <= k.maxItems.value)
          && (k.uniqueItems == Some(true) ==>
                forall i, j :: 0 <= i < j < |v.items| ==> v.items[i] != v.items[j]))
    // objects
    && (v.Obj? ==>
          && (k.minProperties.Some? ==> k.minProperties.value <= |v.members|)
          && (k.maxProperties.Some? ==> |v.members| <= k.maxProperties.value)
          && (k.required.Some? ==>
                forall i :: 0 <= i < |k.required.value| ==> HasKey(v.members, k.required.value[i]))
          && (k.dependentRequired.Some? ==>
                forall d, j ::
                  0 <= d < |k.dependentRequired.value| && 0 <= j < |k.dependentRequired.value[d].1|
                  && HasKey(v.members, k.dependentRequired.value[d].0)
                  ==> HasKey(v.members, k.dependentRequired.value[d].1[j])))
  }

  // ---------------------------------------------------------------------
  // Which subschema governs a member of an object
  // ---------------------------------------------------------------------

  // Whether `properties` names the key.
  ghost predicate NamedByProperties(k: Keywords, key: string)
  {
    k.properties.Properties? && exists p :: 0 <= p < |k.properties.value| && k.properties.value[p].0 == key
  }

  // Whether a `patternProperties` Pattern matches the key.
  ghost predicate MatchedByPatternProperties(k: Keywords, key: string, o: Oracles)
  {
    k.patternProperties.Patterns?
    && exists p :: 0 <= p < |k.patternProperties.value| && Matches(o, k.patternProperties.value[p].0, key)
  }

  // `additionalProperties` governs exactly the members that `properties` does
  // not name and no `patternProperties` Pattern matches.
  ghost predicate IsAdditional(k: Keywords, key: string, o: Oracles)
  {
    !NamedByProperties(k, key) && !MatchedByPatternProperties(k, key, o)
  }

  // ---------------------------------------------------------------------
  // The meaning of a schema
  // ---------------------------------------------------------------------

  // What every use of `Holds` needs: a rank assignment that `Guard` could have
  // returned, and a schema whose references fit the rank it is evaluated at.
  ghost predicate Evaluable(root: Root, ranks: map<string, nat>, rank: nat, s: Schema)
  {
    RanksOk(root, ranks) && RanksBelow(ranks, RootRank(root)) && WithinRank(root, ranks, s, rank)
  }

  // Whether the schema `s`, evaluated at `rank` inside `root`, accepts `v`.
  ghost predicate Holds(root: Root, ranks: map<string, nat>, rank: nat, s: Schema, v: Json, o: Oracles)
    requires Evaluable(root, ranks, rank, s)
    decreases Size(v), rank, s
  {
    match s
    case True => true
    case False => false
    case Node(k) =>
      ChildrenWithinRank(root, ranks, s, rank);
      PartsAreSmaller(v);
      var top := RootRank(root);
      && ValueKeywordsHold(k, v, o)
      // --- a reference: the entry it names, at that entry's rank
      && (k.ref.Some? ==> Holds(root, ranks, ranks[k.ref.value], root.defs[k.ref.value], v, o))
      // --- keywords that apply a subschema to the same value
      && (k.allOf.Schemas? ==>
            forall i :: 0 <= i < |k.allOf.value| ==> Holds(root, ranks, rank, k.allOf.value[i], v, o))
      && (k.anyOf.Schemas? ==>
            exists i :: 0 <= i < |k.anyOf.value| && Holds(root, ranks, rank, k.anyOf.value[i], v, o))
      && (k.oneOf.Schemas? ==>
            exists i :: && 0 <= i < |k.oneOf.value|
                        && Holds(root, ranks, rank, k.oneOf.value[i], v, o)
                        && forall j :: 0 <= j < |k.oneOf.value| && j != i
                                       ==> !Holds(root, ranks, rank, k.oneOf.value[j], v, o))
      && (k.not.Some? ==> !Holds(root, ranks, rank, k.not.value, v, o))
      // `then` and `else` mean something only beside `if`
      && (k.if_.Some? ==>
            if Holds(root, ranks, rank, k.if_.value, v, o)
            then k.then_.Some? ==> Holds(root, ranks, rank, k.then_.value, v, o)
            else k.else_.Some? ==> Holds(root, ranks, rank, k.else_.value, v, o))
      // --- arrays: each subschema is applied to an element
      && (v.Arr? ==>
            && (k.prefixItems.Schemas? ==>
                  forall i :: 0 <= i < |k.prefixItems.value| && i < |v.items|
                              ==> Holds(root, ranks, top, k.prefixItems.value[i], v.items[i], o))
            // `items` governs the elements past the tuple prefix
            && (k.items.Some? ==>
                  forall i :: PrefixLength(k) <= i < |v.items|
                              ==> Holds(root, ranks, top, k.items.value, v.items[i], o))
            && (k.contains.Some? ==>
                  exists i :: 0 <= i < |v.items| && Holds(root, ranks, top, k.contains.value, v.items[i], o)))
      // --- objects: each subschema is applied to a member value, or to a key
      && (v.Obj? ==>
            && (k.properties.Properties? ==>
                  forall m, p :: 0 <= m < |v.members| && 0 <= p < |k.properties.value|
                                 && v.members[m].0 == k.properties.value[p].0
                                 ==> Holds(root, ranks, top, k.properties.value[p].1, v.members[m].1, o))
            && (k.patternProperties.Patterns? ==>
                  forall m, p :: 0 <= m < |v.members| && 0 <= p < |k.patternProperties.value|
                                 && Matches(o, k.patternProperties.value[p].0, v.members[m].0)
                                 ==> Holds(root, ranks, top, k.patternProperties.value[p].1, v.members[m].1, o))
            && (k.additionalProperties.Some? ==>
                  forall m :: 0 <= m < |v.members| && IsAdditional(k, v.members[m].0, o)
                              ==> Holds(root, ranks, top, k.additionalProperties.value, v.members[m].1, o))
            // `propertyNames` sees each key as a string value
            && (k.propertyNames.Some? ==>
                  forall m :: 0 <= m < |v.members|
                              ==> (KeyIsSmaller(v, m);
                                   Holds(root, ranks, rank, k.propertyNames.value, Str(v.members[m].0), o))))
  }

  // The number of positions the tuple prefix governs.
  ghost function PrefixLength(k: Keywords): nat
  {
    if k.prefixItems.Schemas? then |k.prefixItems.value| else 0
  }

  // A key, taken as a string value, is smaller than the object that holds it.
  lemma KeyIsSmaller(v: Json, m: nat)
    requires v.Obj? && m < |v.members|
    ensures Size(Str(v.members[m].0)) < Size(v)
  {
    MemberIsSmaller(v, m);
    SizeIsPositive(v.members[m].1);
  }

  // Whether the schema document `root` accepts `v`: the root schema, evaluated
  // at the rank above every entry, with the ranks `Guard` computes. Defined for
  // every Guarded root and every finite value.
  ghost predicate Valid(root: Root, v: Json, o: Oracles)
    requires Guarded(root)
  {
    RootIsWithinRank(root, Ranks(root));
    Holds(root, Ranks(root), RootRank(root), root.schema, v, o)
  }

  // Whether the `$defs` entry `name` of `root` accepts `v`.
  ghost predicate ValidEntry(root: Root, name: string, v: Json, o: Oracles)
    requires Guarded(root) && name in root.defs
  {
    EntryIsWithinRank(root, Ranks(root), name);
    Holds(root, Ranks(root), Ranks(root)[name], root.defs[name], v, o)
  }

  // ---------------------------------------------------------------------
  // Examples: each pins one point of the definition and fails if it changes
  // ---------------------------------------------------------------------

  // A schema document without `$defs`, for the examples.
  ghost function Alone(s: Schema): Root
  {
    Root(s, map[])
  }

  // A schema without references can be evaluated on its own at rank 0.
  lemma NoReferencesIsEvaluable(s: Schema)
    requires Refs(s, false) == {}
    ensures Evaluable(Alone(s), map[], 0, s)
    ensures Guarded(Alone(s))
  {
    UnguardedRefsAreRefs(s);
    assert RanksOk(Alone(s), map[]);
  }

  // Whether a reference-free schema accepts a value, for the examples.
  ghost predicate Accepts(s: Schema, v: Json, o: Oracles)
    requires Refs(s, false) == {}
  {
    NoReferencesIsEvaluable(s);
    Holds(Alone(s), map[], 0, s, v, o)
  }

  lemma ExampleBooleanSchemas(v: Json, o: Oracles)
    ensures Accepts(True, v, o)
    ensures !Accepts(False, v, o)
    ensures Accepts(Node(EmptyKeywords), v, o)
  {
  }

  // `integer` is a zero fractional part, whatever way the number was written;
  // `number` is every number; a boolean is neither.
  lemma ExampleIntegerIsAZeroFractionalPart(o: Oracles)
    ensures Accepts(Node(EmptyKeywords.(type_ := Some(["integer"]))), Num(1.0), o)
    ensures !Accepts(Node(EmptyKeywords.(type_ := Some(["integer"]))), Num(1.5), o)
    ensures Accepts(Node(EmptyKeywords.(type_ := Some(["string", "number"]))), Num(1.5), o)
    ensures !Accepts(Node(EmptyKeywords.(type_ := Some(["integer", "number"]))), Bool(true), o)
  {
    var integer := Node(EmptyKeywords.(type_ := Some(["integer"])));
    assert HasType(Num(1.0), integer.keywords.type_.value[0]);
    var either := Node(EmptyKeywords.(type_ := Some(["string", "number"])));
    assert HasType(Num(1.5), either.keywords.type_.value[1]);
  }

  // A keyword says nothing about a value of another type.
  lemma ExampleKeywordsApplyToTheirOwnType(o: Oracles)
    ensures Accepts(Node(EmptyKeywords.(minLength := Some(3))), Num(1.0), o)
    ensures !Accepts(Node(EmptyKeywords.(minLength := Some(3))), Str("ab"), o)
    ensures Accepts(Node(EmptyKeywords.(minLength := Some(3))), Str("abc"), o)
    ensures Accepts(Node(EmptyKeywords.(maximum := Some(2.0))), Str("abc"), o)
    ensures !Accepts(Node(EmptyKeywords.(maximum := Some(2.0))), Num(2.5), o)
    ensures Accepts(Node(EmptyKeywords.(exclusiveMinimum := Some(2.0))), Num(2.5), o)
    ensures !Accepts(Node(EmptyKeywords.(exclusiveMinimum := Some(2.0))), Num(2.0), o)
  {
  }

  // A string's length is its number of Unicode scalar values: one astral
  // character is one, not the two code units UTF-16 would count.
  lemma ExampleLengthCountsScalarValues(o: Oracles)
    ensures Accepts(Node(EmptyKeywords.(maxLength := Some(1))), Str("\U{1F600}"), o)
    ensures !Accepts(Node(EmptyKeywords.(minLength := Some(2))), Str("\U{1F600}"), o)
  {
  }

  // `enum`, `const` and `uniqueItems` compare numbers by value.
  lemma ExampleEqualityIsByNumberValue(o: Oracles)
    ensures Accepts(Node(EmptyKeywords.(const_ := Some(Num(1.0)))), Num(2.0 / 2.0), o)
    ensures !Accepts(Node(EmptyKeywords.(const_ := Some(Num(1.0)))), Bool(true), o)
    ensures Accepts(Node(EmptyKeywords.(enum := Some([Str("a"), Num(0.0)]))), Num(-0.0), o)
    ensures !Accepts(Node(EmptyKeywords.(enum := Some([]))), Null, o)
    ensures !Accepts(Node(EmptyKeywords.(uniqueItems := Some(true))), Arr([Num(1.0), Str("x"), Num(2.0 / 2.0)]), o)
    ensures Accepts(Node(EmptyKeywords.(uniqueItems := Some(true))), Arr([Num(1.0), Str("1")]), o)
    ensures Accepts(Node(EmptyKeywords.(uniqueItems := Some(false))), Arr([Null, Null]), o)
  {
    var listed := Node(EmptyKeywords.(enum := Some([Str("a"), Num(0.0)])));
    assert listed.keywords.enum.value[1] == Num(-0.0);
    var repeated := Arr([Num(1.0), Str("x"), Num(2.0 / 2.0)]);
    assert repeated.items[0] == repeated.items[2];
  }

  // `format` and an opaque `pattern` are whatever the oracles say, and only
  // for strings.
  lemma ExampleOraclesDecideFormatsAndOpaquePatterns(o: Oracles, s: string)
    ensures Accepts(Node(EmptyKeywords.(format := Some("email"))), Str(s), o) <==> o.format("email", s)
    ensures Accepts(Node(EmptyKeywords.(pattern := Some(Opaque("^a")))), Str(s), o) <==> o.pattern("^a", s)
    ensures Accepts(Node(EmptyKeywords.(format := Some("email"))), Num(1.0), o)
  {
  }

  // `required` and `dependentRequired` look at keys only.
  lemma ExampleRequiredKeys(o: Oracles)
    ensures Accepts(Node(EmptyKeywords.(required := Some(["a"]))), Obj([("a", Null), ("b", Null)]), o)
    ensures !Accepts(Node(EmptyKeywords.(required := Some(["a", "c"]))), Obj([("a", Null), ("b", Null)]), o)
    ensures Accepts(Node(EmptyKeywords.(required := Some(["a"]))), Arr([]), o)
    ensures !Accepts(Node(EmptyKeywords.(dependentRequired := Some([("a", ["z"])]))), Obj([("a", Null)]), o)
    ensures Accepts(Node(EmptyKeywords.(dependentRequired := Some([("a", ["z"])]))), Obj([("b", Null)]), o)
  {
    var both := Obj([("a", Null), ("b", Null)]);
    assert both.members[0].0 == "a";
    var needs := Node(EmptyKeywords.(required := Some(["a", "c"])));
    assert needs.keywords.required.value[1] == "c";
    assert !HasKey(both.members, "c");
    var dependent := Node(EmptyKeywords.(dependentRequired := Some([("a", ["z"])])));
    var only := Obj([("a", Null)]);
    assert only.members[0].0 == "a";
    assert dependent.keywords.dependentRequired.value[0].1[0] == "z";
    assert !HasKey(only.members, "z");
    assert !HasKey([("b", Null)], "a");
  }

  // Shorthands for the examples that follow.
  ghost function OfType(name: string): Schema
  {
    Node(EmptyKeywords.(type_ := Some([name])))
  }

  lemma OfTypeAccepts(name: string, v: Json, o: Oracles)
    ensures Refs(OfType(name), false) == {}
    ensures Accepts(OfType(name), v, o) <==> HasType(v, name)
  {
    assert OfType(name).keywords.type_.value[0] == name;
  }

  // `properties` constrains the members it names and no others; the member's
  // subschema is applied to the member's value.
  lemma ExampleProperties(o: Oracles)
    ensures var s := Node(EmptyKeywords.(properties := Properties([("a", OfType("string"))])));
            && Refs(s, false) == {}
            && Accepts(s, Obj([("a", Str("x")), ("b", Num(1.0))]), o)
            && !Accepts(s, Obj([("a", Num(1.0))]), o)
            && Accepts(s, Obj([]), o)
            && Accepts(s, Str("not an object"), o)
  {
    var s := Node(EmptyKeywords.(properties := Properties([("a", OfType("string"))])));
    assert s.keywords.properties.value[0] == ("a", OfType("string"));
    OfTypeAccepts("string", Str("x"), o);
    OfTypeAccepts("string", Num(1.0), o);
    NoReferencesIsEvaluable(s);
    var bad := Obj([("a", Num(1.0))]);
    assert bad.members[0].0 == s.keywords.properties.value[0].0;
  }

  // `additionalProperties` governs exactly the members that `properties` does
  // not name and no `patternProperties` Pattern matches.
  lemma ExampleAdditionalProperties(o: Oracles)
    requires o.pattern("^x-", "x-note") && !o.pattern("^x-", "a") && !o.pattern("^x-", "extra")
    ensures var s := Node(EmptyKeywords.(
                            properties := Properties([("a", True)]),
                            patternProperties := Patterns([(Opaque("^x-"), True)]),
                            additionalProperties := Some(False)));
            && Refs(s, false) == {}
            && Accepts(s, Obj([("a", Null), ("x-note", Null)]), o)
            && !Accepts(s, Obj([("a", Null), ("extra", Null)]), o)
  {
    var s := Node(EmptyKeywords.(
                    properties := Properties([("a", True)]),
                    patternProperties := Patterns([(Opaque("^x-"), True)]),
                    additionalProperties := Some(False)));
    var k := s.keywords;
    NoReferencesIsEvaluable(s);
    assert k.properties.value[0].0 == "a";
    assert k.patternProperties.value[0].0 == Opaque("^x-");
    assert NamedByProperties(k, "a");
    assert MatchedByPatternProperties(k, "x-note", o);
    var good := Obj([("a", Null), ("x-note", Null)]);
    assert forall m :: 0 <= m < |good.members| ==> !IsAdditional(k, good.members[m].0, o);
    var bad := Obj([("a", Null), ("extra", Null)]);
    assert bad.members[1].0 == "extra";
    assert !NamedByProperties(k, "extra");
    assert !MatchedByPatternProperties(k, "extra", o);
    assert IsAdditional(k, bad.members[1].0, o);
  }

  // `prefixItems` governs positions, `items` the elements past the prefix, and
  // `contains` needs one accepted element. A short array is not rejected by
  // the prefix.
  lemma ExampleArrays(o: Oracles)
    ensures var tuple := Node(EmptyKeywords.(prefixItems := Schemas([OfType("string")]), items := Some(False)));
            && Refs(tuple, false) == {}
            && Accepts(tuple, Arr([Str("x")]), o)
            && Accepts(tuple, Arr([]), o)
            && !Accepts(tuple, Arr([Num(1.0)]), o)
            && !Accepts(tuple, Arr([Str("x"), Str("y")]), o)
    ensures var some := Node(EmptyKeywords.(contains := Some(OfType("null"))));
            && Refs(some, false) == {}
            && Accepts(some, Arr([Num(1.0), Null]), o)
            && !Accepts(some, Arr([]), o)
            && !Accepts(some, Arr([Num(1.0)]), o)
            && Accepts(some, Null, o)
  {
    var tuple := Node(EmptyKeywords.(prefixItems := Schemas([OfType("string")]), items := Some(False)));
    NoReferencesIsEvaluable(tuple);
    assert tuple.keywords.prefixItems.value[0] == OfType("string");
    OfTypeAccepts("string", Str("x"), o);
    OfTypeAccepts("string", Num(1.0), o);
    var wrong := Arr([Num(1.0)]);
    assert wrong.items[0] == Num(1.0);
    var long := Arr([Str("x"), Str("y")]);
    assert PrefixLength(tuple.keywords) == 1 && long.items[1] == Str("y");
    assert tuple.keywords.items.value == False;
    assert !Holds(Alone(tuple), map[], RootRank(Alone(tuple)), False, long.items[1], o);

    var some := Node(EmptyKeywords.(contains := Some(OfType("null"))));
    NoReferencesIsEvaluable(some);
    OfTypeAccepts("null", Null, o);
    OfTypeAccepts("null", Num(1.0), o);
    var has := Arr([Num(1.0), Null]);
    assert has.items[1] == Null;
  }

  // The two branches the combinator examples share: an integer, a number.
  ghost function ExampleBranches(): SchemaList
  {
    Schemas([OfType("integer"), OfType("number")])
  }

  lemma ExampleBranchesAccept(o: Oracles)
    ensures ExampleBranches().value[0] == OfType("integer") && ExampleBranches().value[1] == OfType("number")
    ensures Accepts(OfType("integer"), Num(1.0), o) && !Accepts(OfType("integer"), Num(1.5), o)
    ensures !Accepts(OfType("integer"), Null, o)
    ensures Accepts(OfType("number"), Num(1.0), o) && Accepts(OfType("number"), Num(1.5), o)
    ensures !Accepts(OfType("number"), Null, o)
  {
    OfTypeAccepts("integer", Num(1.0), o);
    OfTypeAccepts("integer", Num(1.5), o);
    OfTypeAccepts("integer", Null, o);
    OfTypeAccepts("number", Num(1.0), o);
    OfTypeAccepts("number", Num(1.5), o);
    OfTypeAccepts("number", Null, o);
  }

  // `anyOf` needs at least one accepted branch.
  lemma ExampleAnyOf(o: Oracles)
    ensures var s := Node(EmptyKeywords.(anyOf := ExampleBranches()));
            Refs(s, false) == {} && Accepts(s, Num(1.0), o) && Accepts(s, Num(1.5), o) && !Accepts(s, Null, o)
  {
    ExampleBranchesAccept(o);
    NoReferencesIsEvaluable(Node(EmptyKeywords.(anyOf := ExampleBranches())));
  }

  // `oneOf` needs exactly one: 1.0 is an integer and a number, so it is rejected.
  lemma ExampleOneOf(o: Oracles)
    ensures var s := Node(EmptyKeywords.(oneOf := ExampleBranches()));
            Refs(s, false) == {} && !Accepts(s, Num(1.0), o) && Accepts(s, Num(1.5), o) && !Accepts(s, Null, o)
  {
    ExampleBranchesAccept(o);
    NoReferencesIsEvaluable(Node(EmptyKeywords.(oneOf := ExampleBranches())));
  }

  // `allOf` needs every branch.
  lemma ExampleAllOf(o: Oracles)
    ensures var s := Node(EmptyKeywords.(allOf := ExampleBranches()));
            Refs(s, false) == {} && Accepts(s, Num(1.0), o) && !Accepts(s, Num(1.5), o)
  {
    ExampleBranchesAccept(o);
    NoReferencesIsEvaluable(Node(EmptyKeywords.(allOf := ExampleBranches())));
  }

  // `not` accepts exactly what its subschema rejects.
  lemma ExampleNot(o: Oracles)
    ensures var s := Node(EmptyKeywords.(not := Some(OfType("number"))));
            Refs(s, false) == {} && Accepts(s, Null, o) && !Accepts(s, Num(1.5), o)
  {
    ExampleBranchesAccept(o);
    NoReferencesIsEvaluable(Node(EmptyKeywords.(not := Some(OfType("number")))));
  }

  // `then` and `else` follow `if`, and mean nothing without it.
  lemma ExampleConditionals(o: Oracles)
    ensures var s := Node(EmptyKeywords.(if_ := Some(OfType("number")), then_ := Some(OfType("integer")), else_ := Some(OfType("string"))));
            && Refs(s, false) == {}
            && Accepts(s, Num(1.0), o)
            && !Accepts(s, Num(1.5), o)
            && Accepts(s, Str("x"), o)
            && !Accepts(s, Null, o)
    ensures var alone := Node(EmptyKeywords.(then_ := Some(False), else_ := Some(False)));
            Refs(alone, false) == {} && Accepts(alone, Null, o)
  {
    OfTypeAccepts("number", Num(1.0), o);
    OfTypeAccepts("number", Num(1.5), o);
    OfTypeAccepts("number", Str("x"), o);
    OfTypeAccepts("number", Null, o);
    OfTypeAccepts("integer", Num(1.0), o);
    OfTypeAccepts("integer", Num(1.5), o);
    OfTypeAccepts("string", Str("x"), o);
    OfTypeAccepts("string", Null, o);
    var s := Node(EmptyKeywords.(if_ := Some(OfType("number")), then_ := Some(OfType("integer")), else_ := Some(OfType("string"))));
    NoReferencesIsEvaluable(s);
    NoReferencesIsEvaluable(Node(EmptyKeywords.(then_ := Some(False), else_ := Some(False))));
  }

  // `propertyNames` applies its subschema to each key, as a string.
  lemma ExamplePropertyNames(o: Oracles)
    ensures var s := Node(EmptyKeywords.(propertyNames := Some(Node(EmptyKeywords.(maxLength := Some(2))))));
            && Refs(s, false) == {}
            && Accepts(s, Obj([("ab", Null)]), o)
            && !Accepts(s, Obj([("ab", Null), ("abc", Null)]), o)
  {
    var s := Node(EmptyKeywords.(propertyNames := Some(Node(EmptyKeywords.(maxLength := Some(2))))));
    NoReferencesIsEvaluable(s);
    var bad := Obj([("ab", Null), ("abc", Null)]);
    assert bad.members[1].0 == "abc";
  }

  // A reference means the entry it names, and a recursive entry is applied at
  // every depth: a linked list two cells long is accepted, a `next` of the
  // wrong type two cells down is rejected, and a member with another name is
  // not constrained.
  ghost function ExampleTypedList(): Root
  {
    Root(RefTo("node"),
         map["node" := Node(EmptyKeywords.(
                              type_ := Some(["object", "null"]),
                              properties := Properties([("next", RefTo("node"))])))])
  }

  lemma ExampleTypedListIsGuarded()
    ensures Guarded(ExampleTypedList())
  {
    var root := ExampleTypedList();
    var node := root.defs["node"];
    RefsOfRefTo("node", false);
    assert node.keywords.properties.value[0].1 == RefTo("node");
    assert Refs(node, true) == {};
    assert Refs(node, false) <= {"node"};
    assert root.defs.Keys == {"node"};
    assert RanksOk(root, map["node" := 0]);
  }

  // Whether the list entry accepts `v`.
  ghost predicate ListAccepts(v: Json, o: Oracles)
  {
    ExampleTypedListIsGuarded();
    ValidEntry(ExampleTypedList(), "node", v, o)
  }

  // A schema object that is only a reference means the entry it names.
  lemma ReferenceMeansEntry(root: Root, ranks: map<string, nat>, rank: nat, name: string, v: Json, o: Oracles)
    requires Evaluable(root, ranks, rank, RefTo(name))
    ensures name in root.defs && Evaluable(root, ranks, ranks[name], root.defs[name])
    ensures Holds(root, ranks, rank, RefTo(name), v, o) <==> Holds(root, ranks, ranks[name], root.defs[name], v, o)
  {
    ChildrenWithinRank(root, ranks, RefTo(name), rank);
  }

  // The keywords of the list entry that need no subschema: its `type`.
  lemma ListTypeHolds(v: Json, o: Oracles)
    ensures ValueKeywordsHold(ExampleTypedList().defs["node"].keywords, v, o) <==> (v.Obj? || v.Null?)
  {
    var k := ExampleTypedList().defs["node"].keywords;
    assert k.type_.value[0] == "object" && k.type_.value[1] == "null" && |k.type_.value| == 2;
    if v.Obj? { assert HasType(v, k.type_.value[0]); }
    if v.Null? { assert HasType(v, k.type_.value[1]); }
  }

  // The entry, unfolded once: an object or null, and in an object every
  // member named `next` is again accepted by the entry.
  lemma ListUnfolds(v: Json, o: Oracles)
    ensures ListAccepts(v, o) <==>
              && (v.Obj? || v.Null?)
              && (v.Obj? ==> forall m :: 0 <= m < |v.members| && v.members[m].0 == "next"
                                         ==> ListAccepts(v.members[m].1, o))
  {
    ExampleTypedListIsGuarded();
    var root := ExampleTypedList();
    var ranks := Ranks(root);
    var node := root.defs["node"];
    var k := node.keywords;
    var top := RootRank(root);
    EntryIsWithinRank(root, ranks, "node");
    ChildrenWithinRank(root, ranks, node, ranks["node"]);
    PartsAreSmaller(v);
    ListTypeHolds(v, o);
    assert |k.properties.value| == 1 && k.properties.value[0] == ("next", RefTo("node"));
    // what the entry says about the members, in terms of the reference
    assert Holds(root, ranks, ranks["node"], node, v, o) <==>
             && (v.Obj? || v.Null?)
             && (v.Obj? ==> forall m :: 0 <= m < |v.members| && v.members[m].0 == "next"
                                        ==> Holds(root, ranks, top, RefTo("node"), v.members[m].1, o));
    // and the reference means the entry
    if v.Obj? {
      forall m | 0 <= m < |v.members|
        ensures Holds(root, ranks, top, RefTo("node"), v.members[m].1, o) <==> ListAccepts(v.members[m].1, o)
      {
        ReferenceMeansEntry(root, ranks, top, "node", v.members[m].1, o);
      }
    }
  }

  lemma ExampleRecursiveReference(o: Oracles)
    ensures ListAccepts(Null, o)
    ensures ListAccepts(Obj([("next", Obj([("next", Null)]))]), o)
    ensures !ListAccepts(Obj([("next", Obj([("next", Num(1.0))]))]), o)
    ensures !ListAccepts(Str("x"), o)
    ensures ListAccepts(Obj([("other", Num(1.0))]), o)
  {
    ListUnfolds(Null, o);
    var inner := Obj([("next", Null)]);
    ListUnfolds(inner, o);
    var outer := Obj([("next", inner)]);
    ListUnfolds(outer, o);
    ListUnfolds(Num(1.0), o);
    var badInner := Obj([("next", Num(1.0))]);
    ListUnfolds(badInner, o);
    assert badInner.members[0] == ("next", Num(1.0));
    var badOuter := Obj([("next", badInner)]);
    ListUnfolds(badOuter, o);
    assert badOuter.members[0] == ("next", badInner);
    ListUnfolds(Str("x"), o);
    ListUnfolds(Obj([("other", Num(1.0))]), o);
  }
}
