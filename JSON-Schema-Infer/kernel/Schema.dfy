// Schemas of the Kernel_Fragment.
//
// A schema is `True`, `False`, or a `Node` holding one optional field per
// keyword the Kernel gives a meaning to. A `Root` is a schema document: its
// root schema and its `$defs` entries by name. A `$ref` is the name of one of
// those entries; no other form of reference exists here.
//
// The representation keeps what a schema document says, so that a conversion
// from a document and back loses nothing: every list-valued keyword is a
// sequence in document order, and `properties`, `patternProperties` and
// `dependentRequired` are sequences of pairs whose keys are distinct and in
// strictly increasing code-point order (the order `Json` objects use).
// Annotation keywords, `$schema`, the root `$id` and the `x-` keywords are
// carried in one map that no keyword's meaning reads.
//
// Well-formedness (`WellFormedSchema`, `WellFormedRoot`) holds the draft's own
// constraints on a schema document that the type does not already enforce:
// counting bounds are non-negative, combinator lists are non-empty, `type`
// names are JSON type names, and `type`, `required` and each
// `dependentRequired` list hold no name twice. A `type` list and `prefixItems`
// hold at least one member, as the draft's meta-schema requires. Whether
// references resolve and are guarded is a separate question.
//
// Every function that walks a sequence has a quantified body, which the lemmas
// are about, and a `by method` body with loops, which is what is compiled. The
// compiled code recurses only as deep as a schema is nested.

module Schema {

  import opened Json

  datatype Option<T> = None | Some(value: T)

  // ---------------------------------------------------------------------
  // Patterns
  // ---------------------------------------------------------------------

  // A regular expression as a schema holds it. An `Opaque` Pattern is known
  // only by its source text and is decided by the pattern oracle.
  //
  // Every function that takes a Pattern by case names each constructor and has
  // no wildcard case, so that each one is revisited when a constructor is added.
  datatype Pattern = Opaque(source: string)

  // The text that orders the entries of `patternProperties`.
  function PatternKey(p: Pattern): string
  {
    match p
    case Opaque(source) => source
  }

  // ---------------------------------------------------------------------
  // Schemas
  // ---------------------------------------------------------------------

  datatype Schema =
    | True
    | False
    | Node(keywords: Keywords)

  // The optional keywords that hold subschemas in a sequence. They are not
  // `Option<seq<...>>` because Dafny relates the size of a schema to the sizes
  // of the elements of a sequence only when a constructor holds the sequence
  // directly, and every recursive function over schemas terminates by that.

  // `prefixItems`, `anyOf`, `oneOf`, `allOf`: absent, or the list.
  datatype SchemaList = NoSchemas | Schemas(value: seq<Schema>)

  // `properties`: absent, or the subschema of each name.
  datatype PropertyList = NoProperties | Properties(value: seq<(string, Schema)>)

  // `patternProperties`: absent, or the subschema of each Pattern.
  datatype PatternList = NoPatterns | Patterns(value: seq<(Pattern, Schema)>)

  // One field per keyword, absent when `None`. Fields whose keyword is a
  // reserved word carry a trailing underscore. Numeric bounds are exact
  // (Number_Value); bounds that count things are integers, which
  // well-formedness requires to be non-negative.
  datatype Keywords = Keywords(
    type_: Option<seq<string>>,
    properties: PropertyList,
    required: Option<seq<string>>,
    additionalProperties: Option<Schema>,
    patternProperties: PatternList,
    propertyNames: Option<Schema>,
    items: Option<Schema>,
    prefixItems: SchemaList,
    contains: Option<Schema>,
    enum: Option<seq<Json>>,
    const_: Option<Json>,
    format: Option<string>,
    pattern: Option<Pattern>,
    minimum: Option<real>,
    maximum: Option<real>,
    exclusiveMinimum: Option<real>,
    exclusiveMaximum: Option<real>,
    minLength: Option<int>,
    maxLength: Option<int>,
    minItems: Option<int>,
    maxItems: Option<int>,
    minProperties: Option<int>,
    maxProperties: Option<int>,
    uniqueItems: Option<bool>,
    anyOf: SchemaList,
    oneOf: SchemaList,
    allOf: SchemaList,
    not: Option<Schema>,
    if_: Option<Schema>,
    then_: Option<Schema>,
    else_: Option<Schema>,
    dependentRequired: Option<seq<(string, seq<string>)>>,
    // `$ref`: the name of a `$defs` entry of the same document.
    ref: Option<string>,
    // Annotation keywords, `$schema`, the root `$id` and `x-` keywords, by
    // keyword name. Kept for the round trip; no keyword's meaning reads them.
    annotations: map<string, Json>
  )

  // A schema document: the root schema and the `$defs` entries by name.
  datatype Root = Root(schema: Schema, defs: map<string, Schema>)

  // The schema object `{}`: every keyword absent. Other schemas are built from
  // it by updating fields, `Node(EmptyKeywords.(minLength := Some(1)))`.
  const EmptyKeywords: Keywords := Keywords(
    type_ := None,
    properties := NoProperties,
    required := None,
    additionalProperties := None,
    patternProperties := NoPatterns,
    propertyNames := None,
    items := None,
    prefixItems := NoSchemas,
    contains := None,
    enum := None,
    const_ := None,
    format := None,
    pattern := None,
    minimum := None,
    maximum := None,
    exclusiveMinimum := None,
    exclusiveMaximum := None,
    minLength := None,
    maxLength := None,
    minItems := None,
    maxItems := None,
    minProperties := None,
    maxProperties := None,
    uniqueItems := None,
    anyOf := NoSchemas,
    oneOf := NoSchemas,
    allOf := NoSchemas,
    not := None,
    if_ := None,
    then_ := None,
    else_ := None,
    dependentRequired := None,
    ref := None,
    annotations := map[]
  )

  // ---------------------------------------------------------------------
  // Lists of names
  // ---------------------------------------------------------------------

  // The seven JSON type names of draft 2020-12.
  const TypeNames: seq<string> :=
    ["null", "boolean", "object", "array", "number", "string", "integer"]

  predicate IsTypeName(name: string)
  {
    name in TypeNames
  }

  predicate AllTypeNames(names: seq<string>)
  {
    forall i | 0 <= i < |names| :: IsTypeName(names[i])
  } by method {
    for i := 0 to |names|
      invariant forall j | 0 <= j < i :: IsTypeName(names[j])
    {
      if !IsTypeName(names[i]) {
        return false;
      }
    }
    return true;
  }

  // No value occurs at two positions. Decided by a pairwise scan.
  predicate NoDuplicates<T(==)>(xs: seq<T>)
  {
    forall i, j | 0 <= i < j < |xs| :: xs[i] != xs[j]
  } by method {
    for j := 0 to |xs|
      invariant forall a, b | 0 <= a < b < j :: xs[a] != xs[b]
    {
      for i := 0 to j
        invariant forall a | 0 <= a < i :: xs[a] != xs[j]
      {
        if xs[i] == xs[j] {
          return false;
        }
      }
    }
    return true;
  }

  // Each string is smaller, in code-point order, than the next one.
  predicate Ascending(keys: seq<string>)
  {
    forall j | 0 <= j < |keys| - 1 :: StrLess(keys[j], keys[j + 1])
  } by method {
    var i := 1;
    while i < |keys|
      invariant 1 <= i
      invariant forall j | 0 <= j < i - 1 && j < |keys| - 1 :: StrLess(keys[j], keys[j + 1])
    {
      if !StrLess(keys[i - 1], keys[i]) {
        return false;
      }
      i := i + 1;
    }
    return true;
  }

  // Ascending strings are ordered between any two positions, not only neighbours.
  lemma AscendingIsSorted(keys: seq<string>, i: nat, j: nat)
    requires Ascending(keys)
    requires i < j < |keys|
    ensures StrLess(keys[i], keys[j])
    decreases j - i
  {
    if i + 1 < j {
      AscendingIsSorted(keys, i, j - 1);
      StrLessTransitive(keys[i], keys[j - 1], keys[j]);
    }
  }

  // Ascending strings are distinct.
  lemma AscendingHasNoDuplicates(keys: seq<string>)
    requires Ascending(keys)
    ensures NoDuplicates(keys)
  {
    forall i, j | 0 <= i < j < |keys|
      ensures keys[i] != keys[j]
    {
      AscendingIsSorted(keys, i, j);
      StrLessIrreflexive(keys[i]);
    }
  }

  // ---------------------------------------------------------------------
  // Keys of the pair-valued keywords
  // ---------------------------------------------------------------------

  // These two build their result with a sequence comprehension, which compiles
  // to one pass over the entries, so they need no separate loop body.

  // The keys of `properties` or `dependentRequired`, in the order held.
  function Names<V>(entries: seq<(string, V)>): seq<string>
  {
    seq(|entries|, i requires 0 <= i < |entries| => entries[i].0)
  }

  // The keys of `patternProperties`, in the order held.
  function PatternKeys<V>(entries: seq<(Pattern, V)>): seq<string>
  {
    seq(|entries|, i requires 0 <= i < |entries| => PatternKey(entries[i].0))
  }

  // Each list of a `dependentRequired` entry names no key twice.
  predicate DependentListsUnique(entries: seq<(string, seq<string>)>)
  {
    forall i | 0 <= i < |entries| :: NoDuplicates(entries[i].1)
  } by method {
    for i := 0 to |entries|
      invariant forall j | 0 <= j < i :: NoDuplicates(entries[j].1)
    {
      if !NoDuplicates(entries[i].1) {
        return false;
      }
    }
    return true;
  }

  // ---------------------------------------------------------------------
  // JSON values held by a schema
  // ---------------------------------------------------------------------

  predicate AllValuesWellFormed(values: seq<Json>)
  {
    forall i | 0 <= i < |values| :: WellFormed(values[i])
  } by method {
    for i := 0 to |values|
      invariant forall j | 0 <= j < i :: WellFormed(values[j])
    {
      if !WellFormed(values[i]) {
        return false;
      }
    }
    return true;
  }

  // ---------------------------------------------------------------------
  // Well-formedness
  // ---------------------------------------------------------------------

  // A bound that counts things is absent or a non-negative integer.
  predicate CountOk(bound: Option<int>)
  {
    bound.None? || bound.value >= 0
  }

  // A combinator list is absent or non-empty.
  predicate BranchesOk(branches: SchemaList)
  {
    branches.NoSchemas? || |branches.value| > 0
  }

  // The rules on one schema object that do not look inside its subschemas.
  //
  // `enum` is not required to hold unique members, because the draft only
  // recommends it. The JSON values a schema holds must be well-formed, so that
  // comparing them with `==` is JSON equality.
  predicate KeywordsWellFormed(k: Keywords)
  {
    // bounds that count things
    && CountOk(k.minLength) && CountOk(k.maxLength)
    && CountOk(k.minItems) && CountOk(k.maxItems)
    && CountOk(k.minProperties) && CountOk(k.maxProperties)
    // combinator lists
    && BranchesOk(k.anyOf) && BranchesOk(k.oneOf) && BranchesOk(k.allOf)
    // lists with unique members
    && (k.type_.Some? ==> |k.type_.value| > 0 && AllTypeNames(k.type_.value) && NoDuplicates(k.type_.value))
    // a tuple prefix has at least one position
    && (k.prefixItems.Schemas? ==> |k.prefixItems.value| > 0)
    && (k.required.Some? ==> NoDuplicates(k.required.value))
    && (k.dependentRequired.Some? ==>
          Ascending(Names(k.dependentRequired.value))
          && DependentListsUnique(k.dependentRequired.value))
    // pairs with distinct keys in code-point order
    && (k.properties.Properties? ==> Ascending(Names(k.properties.value)))
    && (k.patternProperties.Patterns? ==> Ascending(PatternKeys(k.patternProperties.value)))
    // JSON values
    && (k.enum.Some? ==> AllValuesWellFormed(k.enum.value))
    && (k.const_.Some? ==> WellFormed(k.const_.value))
    && (forall name | name in k.annotations :: WellFormed(k.annotations[name]))
  }

  // The schema and every subschema in it, at every depth, satisfy
  // `KeywordsWellFormed`.
  predicate WellFormedSchema(s: Schema)
    decreases s, 1
  {
    match s
    case True => true
    case False => true
    case Node(k) =>
      && KeywordsWellFormed(k)
      && (k.properties.Properties? ==> EntriesWellFormed(s, k.properties.value))
      && (k.patternProperties.Patterns? ==> EntriesWellFormed(s, k.patternProperties.value))
      && (k.additionalProperties.Some? ==> WellFormedSchema(k.additionalProperties.value))
      && (k.propertyNames.Some? ==> WellFormedSchema(k.propertyNames.value))
      && (k.items.Some? ==> WellFormedSchema(k.items.value))
      && (k.prefixItems.Schemas? ==> AllWellFormed(s, k.prefixItems.value))
      && (k.contains.Some? ==> WellFormedSchema(k.contains.value))
      && (k.anyOf.Schemas? ==> AllWellFormed(s, k.anyOf.value))
      && (k.oneOf.Schemas? ==> AllWellFormed(s, k.oneOf.value))
      && (k.allOf.Schemas? ==> AllWellFormed(s, k.allOf.value))
      && (k.not.Some? ==> WellFormedSchema(k.not.value))
      && (k.if_.Some? ==> WellFormedSchema(k.if_.value))
      && (k.then_.Some? ==> WellFormedSchema(k.then_.value))
      && (k.else_.Some? ==> WellFormedSchema(k.else_.value))
  }

  // Every schema of a list (`prefixItems`, a combinator list) is well-formed.
  // `owner` is the schema that holds the list; it is there for termination only.
  predicate AllWellFormed(ghost owner: Schema, schemas: seq<Schema>)
    requires forall i | 0 <= i < |schemas| :: schemas[i] < owner
    decreases owner, 0
  {
    forall i | 0 <= i < |schemas| :: WellFormedSchema(schemas[i])
  } by method {
    for i := 0 to |schemas|
      invariant forall j | 0 <= j < i :: WellFormedSchema(schemas[j])
    {
      if !WellFormedSchema(schemas[i]) {
        return false;
      }
    }
    return true;
  }

  // Every subschema of `properties` or `patternProperties` is well-formed.
  predicate EntriesWellFormed<K>(ghost owner: Schema, entries: seq<(K, Schema)>)
    requires forall i | 0 <= i < |entries| :: entries[i].1 < owner
    decreases owner, 0
  {
    forall i | 0 <= i < |entries| :: WellFormedSchema(entries[i].1)
  } by method {
    for i := 0 to |entries|
      invariant forall j | 0 <= j < i :: WellFormedSchema(entries[j].1)
    {
      if !WellFormedSchema(entries[i].1) {
        return false;
      }
    }
    return true;
  }

  // The root schema and every `$defs` entry are well-formed.
  predicate WellFormedRoot(r: Root)
  {
    WellFormedSchema(r.schema)
    && forall name | name in r.defs :: WellFormedSchema(r.defs[name])
  }

  // The keys of well-formed `properties` are distinct, and so are the keys of
  // `patternProperties` and of `dependentRequired`.
  lemma WellFormedKeysAreDistinct(k: Keywords)
    requires KeywordsWellFormed(k)
    ensures k.properties.Properties? ==> NoDuplicates(Names(k.properties.value))
    ensures k.patternProperties.Patterns? ==> NoDuplicates(PatternKeys(k.patternProperties.value))
    ensures k.dependentRequired.Some? ==> NoDuplicates(Names(k.dependentRequired.value))
  {
    if k.properties.Properties? {
      AscendingHasNoDuplicates(Names(k.properties.value));
    }
    if k.patternProperties.Patterns? {
      AscendingHasNoDuplicates(PatternKeys(k.patternProperties.value));
    }
    if k.dependentRequired.Some? {
      AscendingHasNoDuplicates(Names(k.dependentRequired.value));
    }
  }

  // ---------------------------------------------------------------------
  // Examples: well-formed schemas
  // ---------------------------------------------------------------------

  lemma ExampleBooleanSchemasAreWellFormed()
    ensures WellFormedSchema(True) && WellFormedSchema(False)
  {
  }

  lemma ExampleEmptySchemaIsWellFormed()
    ensures KeywordsWellFormed(EmptyKeywords)
    ensures WellFormedSchema(Node(EmptyKeywords))
    ensures WellFormedRoot(Root(Node(EmptyKeywords), map[]))
  {
  }

  // `EmptyKeywords` holds no keyword: written out again by position, so a field
  // given a value by mistake in either place is caught.
  lemma ExampleEmptyKeywordsHoldNothing()
    ensures EmptyKeywords == Keywords(
                               None, NoProperties, None, None, NoPatterns, None, None, NoSchemas, None,
                               None, None, None, None,
                               None, None, None, None,
                               None, None, None, None, None, None,
                               None, NoSchemas, NoSchemas, NoSchemas,
                               None, None, None, None, None, None, map[])
  {
  }

  // The seven type names, each by name, and nothing else.
  lemma ExampleTypeNames()
    ensures |TypeNames| == 7
    ensures IsTypeName("null") && IsTypeName("boolean") && IsTypeName("object") && IsTypeName("array")
    ensures IsTypeName("number") && IsTypeName("string") && IsTypeName("integer")
    ensures !IsTypeName("float") && !IsTypeName("Integer") && !IsTypeName("") && !IsTypeName("any")
    ensures WellFormedSchema(Node(EmptyKeywords.(type_ := Some(
                                                   ["integer", "string", "number", "array", "object", "boolean", "null"]))))
  {
    assert TypeNames[0] == "null" && TypeNames[1] == "boolean" && TypeNames[2] == "object";
    assert TypeNames[3] == "array" && TypeNames[4] == "number" && TypeNames[5] == "string";
    assert TypeNames[6] == "integer";
  }

  // A list that is present and empty is well-formed, except a combinator
  // list, a `type` list, and `prefixItems`, which the meta-schema requires to
  // hold a member. An empty `properties` is not the same schema as an absent one.
  lemma ExampleEmptyListsAreWellFormed()
    ensures !WellFormedSchema(Node(EmptyKeywords.(type_ := Some([]))))
    ensures WellFormedSchema(Node(EmptyKeywords.(required := Some([]))))
    ensures WellFormedSchema(Node(EmptyKeywords.(enum := Some([]))))
    ensures !WellFormedSchema(Node(EmptyKeywords.(prefixItems := Schemas([]))))
    ensures WellFormedSchema(Node(EmptyKeywords.(prefixItems := Schemas([True]))))
    ensures WellFormedSchema(Node(EmptyKeywords.(properties := Properties([]))))
    ensures WellFormedSchema(Node(EmptyKeywords.(patternProperties := Patterns([]))))
    ensures WellFormedSchema(Node(EmptyKeywords.(dependentRequired := Some([]))))
    ensures EmptyKeywords.(properties := Properties([])) != EmptyKeywords
  {
  }

  // Keys are ordered by Unicode scalar value, not by UTF-16 code unit, and
  // `enum` may repeat a value.
  lemma ExampleAstralKeysAndRepeatedEnumValues()
    ensures WellFormedSchema(Node(EmptyKeywords.(
                                    properties := Properties([("\U{FF5E}", True), ("\U{1F600}", True)]))))
    ensures !WellFormedSchema(Node(EmptyKeywords.(
                                     properties := Properties([("\U{1F600}", True), ("\U{FF5E}", True)]))))
    ensures WellFormedSchema(Node(EmptyKeywords.(enum := Some([Num(1.0), Num(2.0 / 2.0)]))))
  {
    ExampleCodePointOrder();
    StrLessAsymmetric("\U{FF5E}", "\U{1F600}");
    var ordered := [("\U{FF5E}", True), ("\U{1F600}", True)];
    assert Names(ordered)[0] == "\U{FF5E}" && Names(ordered)[1] == "\U{1F600}";
    var reversed := [("\U{1F600}", True), ("\U{FF5E}", True)];
    assert Names(reversed)[0] == "\U{1F600}" && Names(reversed)[1] == "\U{FF5E}";
  }

  // {"type": ["object", "null"], "properties": {"age": {"type": ["integer"],
  //  "minimum": 0}, "name": {"minLength": 1}}, "required": ["name", "age"],
  //  "dependentRequired": {"age": ["name"]}, "maxProperties": 2,
  //  "patternProperties": {"^x-": true}, "additionalProperties": false,
  //  "anyOf": [true], "enum": [null, {"a": 1, "b": 2}], "title": "person"}
  ghost function ExamplePerson(): Schema
  {
    var age := Node(EmptyKeywords.(type_ := Some(["integer"]), minimum := Some(0.0)));
    var name := Node(EmptyKeywords.(minLength := Some(1)));
    Node(EmptyKeywords.(
      type_ := Some(["object", "null"]),
      properties := Properties([("age", age), ("name", name)]),
      required := Some(["name", "age"]),
      dependentRequired := Some([("age", ["name"])]),
      maxProperties := Some(2),
      patternProperties := Patterns([(Opaque("^x-"), True)]),
      additionalProperties := Some(False),
      anyOf := Schemas([True]),
      enum := Some([Null, Obj([("a", Num(1.0)), ("b", Num(2.0))])]),
      annotations := map["title" := Str("person")]
    ))
  }

  lemma ExamplePersonIsWellFormed()
    ensures WellFormedSchema(ExamplePerson())
    ensures WellFormedRoot(Root(Node(EmptyKeywords.(ref := Some("person"))),
                                map["person" := ExamplePerson()]))
  {
    var s := ExamplePerson();
    var k := s.keywords;
    assert IsTypeName("integer") by { assert TypeNames[6] == "integer"; }
    assert IsTypeName("object") by { assert TypeNames[2] == "object"; }
    assert IsTypeName("null") by { assert TypeNames[0] == "null"; }
    assert StrLess("age", "name");
    assert Names(k.properties.value) == ["age", "name"];
    assert Names(k.dependentRequired.value) == ["age"];
    assert PatternKeys(k.patternProperties.value) == ["^x-"];
    assert StrLess("a", "b");
    assert WellFormed(k.enum.value[1]);
    assert KeywordsWellFormed(k);
    assert WellFormedSchema(k.properties.value[0].1);
    assert WellFormedSchema(k.properties.value[1].1);
    assert WellFormedSchema(s);
  }

  // ---------------------------------------------------------------------
  // Examples: each rule violated once
  // ---------------------------------------------------------------------

  // A bound that counts things is negative, for each of the six.
  lemma ExampleNegativeCountIsRejected()
    ensures !WellFormedSchema(Node(EmptyKeywords.(minLength := Some(-1))))
    ensures !WellFormedSchema(Node(EmptyKeywords.(maxLength := Some(-1))))
    ensures !WellFormedSchema(Node(EmptyKeywords.(minItems := Some(-1))))
    ensures !WellFormedSchema(Node(EmptyKeywords.(maxItems := Some(-1))))
    ensures !WellFormedSchema(Node(EmptyKeywords.(minProperties := Some(-1))))
    ensures !WellFormedSchema(Node(EmptyKeywords.(maxProperties := Some(-1))))
    ensures WellFormedSchema(Node(EmptyKeywords.(minLength := Some(0))))
  {
  }

  // A numeric bound may be negative: it does not count anything.
  lemma ExampleNegativeNumericBoundIsAccepted()
    ensures WellFormedSchema(Node(EmptyKeywords.(minimum := Some(-1.5))))
  {
  }

  lemma ExampleEmptyCombinatorListIsRejected()
    ensures !WellFormedSchema(Node(EmptyKeywords.(anyOf := Schemas([]))))
    ensures !WellFormedSchema(Node(EmptyKeywords.(oneOf := Schemas([]))))
    ensures !WellFormedSchema(Node(EmptyKeywords.(allOf := Schemas([]))))
  {
  }

  lemma ExampleUnknownTypeNameIsRejected()
    ensures !WellFormedSchema(Node(EmptyKeywords.(type_ := Some(["string", "float"]))))
  {
    var names := ["string", "float"];
    assert !IsTypeName(names[1]);
  }

  lemma ExampleRepeatedTypeNameIsRejected()
    ensures !WellFormedSchema(Node(EmptyKeywords.(type_ := Some(["string", "string"]))))
  {
    var names := ["string", "string"];
    assert names[0] == names[1];
  }

  lemma ExampleRepeatedRequiredNameIsRejected()
    ensures !WellFormedSchema(Node(EmptyKeywords.(required := Some(["a", "b", "a"]))))
  {
    var names := ["a", "b", "a"];
    assert names[0] == names[2];
  }

  // In the first entry, and in a later one.
  lemma ExampleRepeatedDependentNameIsRejected()
    ensures !WellFormedSchema(Node(EmptyKeywords.(dependentRequired := Some([("a", ["b", "b"])]))))
    ensures !WellFormedSchema(Node(EmptyKeywords.(dependentRequired := Some([("a", ["b"]), ("c", ["d", "e", "d"])]))))
  {
    var entries := [("a", ["b", "b"])];
    assert entries[0].1[0] == entries[0].1[1];
    assert !NoDuplicates(entries[0].1);
    var later := [("a", ["b"]), ("c", ["d", "e", "d"])];
    assert later[1].1[0] == later[1].1[2];
    assert !NoDuplicates(later[1].1);
  }

  // The keys of `dependentRequired` are out of order, or one occurs twice.
  lemma ExampleUnorderedDependentKeysAreRejected()
    ensures !WellFormedSchema(Node(EmptyKeywords.(dependentRequired := Some([("b", []), ("a", [])]))))
    ensures !WellFormedSchema(Node(EmptyKeywords.(dependentRequired := Some([("a", []), ("a", [])]))))
  {
    var unordered: seq<(string, seq<string>)> := [("b", []), ("a", [])];
    assert Names(unordered)[0] == "b" && Names(unordered)[1] == "a";
    assert !StrLess("b", "a");
    var repeated: seq<(string, seq<string>)> := [("a", []), ("a", [])];
    assert Names(repeated)[0] == "a" && Names(repeated)[1] == "a";
    assert !StrLess("a", "a");
  }

  // The keys of `properties` are out of order (at the start, or further on), or
  // one occurs twice.
  lemma ExampleUnorderedPropertiesAreRejected()
    ensures !WellFormedSchema(Node(EmptyKeywords.(properties := Properties([("b", True), ("a", True)]))))
    ensures !WellFormedSchema(Node(EmptyKeywords.(properties := Properties([("a", True), ("a", False)]))))
    ensures !WellFormedSchema(Node(EmptyKeywords.(
                                     properties := Properties([("a", True), ("c", True), ("b", True)]))))
  {
    var later := [("a", True), ("c", True), ("b", True)];
    assert Names(later)[1] == "c" && Names(later)[2] == "b";
    assert !StrLess("c", "b");
    var unordered := [("b", True), ("a", True)];
    assert Names(unordered)[0] == "b" && Names(unordered)[1] == "a";
    assert !StrLess("b", "a");
    var repeated := [("a", True), ("a", False)];
    assert Names(repeated)[0] == "a" && Names(repeated)[1] == "a";
    assert !StrLess("a", "a");
  }

  // The Patterns of `patternProperties` are out of order, or one occurs twice.
  lemma ExampleUnorderedPatternPropertiesAreRejected()
    ensures !WellFormedSchema(Node(EmptyKeywords.(
                                     patternProperties := Patterns([(Opaque("b"), True), (Opaque("a"), True)]))))
    ensures !WellFormedSchema(Node(EmptyKeywords.(
                                     patternProperties := Patterns([(Opaque("a"), True), (Opaque("a"), False)]))))
  {
    var unordered := [(Opaque("b"), True), (Opaque("a"), True)];
    assert PatternKeys(unordered)[0] == "b" && PatternKeys(unordered)[1] == "a";
    assert !StrLess("b", "a");
    var repeated := [(Opaque("a"), True), (Opaque("a"), False)];
    assert PatternKeys(repeated)[0] == "a" && PatternKeys(repeated)[1] == "a";
    assert !StrLess("a", "a");
  }

  // A JSON value held by `enum`, `const` or an annotation has an object whose
  // keys are out of order.
  lemma ExampleMalformedValueIsRejected()
    ensures !WellFormedSchema(Node(EmptyKeywords.(enum := Some([Null, Obj([("b", Null), ("a", Null)])]))))
    ensures !WellFormedSchema(Node(EmptyKeywords.(const_ := Some(Obj([("b", Null), ("a", Null)])))))
    ensures !WellFormedSchema(Node(EmptyKeywords.(
                                     annotations := map["default" := Obj([("b", Null), ("a", Null)])])))
  {
    var bad := Obj([("b", Null), ("a", Null)]);
    assert !StrLess("b", "a");
    assert !WellFormed(bad);
    var values := [Null, bad];
    assert values[1] == bad;
    var notes := map["default" := bad];
    assert "default" in notes && notes["default"] == bad;
  }

  // A violation at any depth makes the whole schema ill-formed: under each
  // keyword that holds a subschema.
  lemma ExampleMalformedSubschemaIsRejected()
    ensures var bad := Node(EmptyKeywords.(minItems := Some(-1)));
            && !WellFormedSchema(Node(EmptyKeywords.(properties := Properties([("a", True), ("b", bad)]))))
            && !WellFormedSchema(Node(EmptyKeywords.(patternProperties := Patterns([(Opaque("a"), bad)]))))
            && !WellFormedSchema(Node(EmptyKeywords.(additionalProperties := Some(bad))))
            && !WellFormedSchema(Node(EmptyKeywords.(propertyNames := Some(bad))))
            && !WellFormedSchema(Node(EmptyKeywords.(items := Some(bad))))
            && !WellFormedSchema(Node(EmptyKeywords.(prefixItems := Schemas([True, bad]))))
            && !WellFormedSchema(Node(EmptyKeywords.(contains := Some(bad))))
            && !WellFormedSchema(Node(EmptyKeywords.(anyOf := Schemas([bad]))))
            && !WellFormedSchema(Node(EmptyKeywords.(oneOf := Schemas([bad, True]))))
            && !WellFormedSchema(Node(EmptyKeywords.(allOf := Schemas([True, bad]))))
            && !WellFormedSchema(Node(EmptyKeywords.(not := Some(bad))))
            && !WellFormedSchema(Node(EmptyKeywords.(if_ := Some(bad))))
            && !WellFormedSchema(Node(EmptyKeywords.(then_ := Some(bad))))
            && !WellFormedSchema(Node(EmptyKeywords.(else_ := Some(bad))))
            && !WellFormedSchema(Node(EmptyKeywords.(not := Some(Node(EmptyKeywords.(items := Some(bad)))))))
  {
    var bad := Node(EmptyKeywords.(minItems := Some(-1)));
    assert !WellFormedSchema(bad);
    var props := [("a", True), ("b", bad)];
    assert props[1].1 == bad;
    var patterns := [(Opaque("a"), bad)];
    assert patterns[0].1 == bad;
    var prefix := [True, bad];
    assert prefix[1] == bad;
    var any := [bad];
    assert any[0] == bad;
    var one := [bad, True];
    assert one[0] == bad;
    var all := [True, bad];
    assert all[1] == bad;
  }

  // An ill-formed root schema or `$defs` entry makes the document ill-formed.
  lemma ExampleMalformedRootIsRejected()
    ensures !WellFormedRoot(Root(Node(EmptyKeywords.(oneOf := Schemas([]))), map[]))
    ensures !WellFormedRoot(Root(True, map["a" := True, "b" := Node(EmptyKeywords.(oneOf := Schemas([])))]))
  {
    var defs := map["a" := True, "b" := Node(EmptyKeywords.(oneOf := Schemas([])))];
    assert "b" in defs && !WellFormedSchema(defs["b"]);
  }

  // A reference is a name; well-formedness does not ask whether it resolves.
  lemma ExampleDanglingReferenceIsWellFormed()
    ensures WellFormedRoot(Root(Node(EmptyKeywords.(ref := Some("missing"))), map[]))
  {
  }
}
