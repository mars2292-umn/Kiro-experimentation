// Annotations in the Kernel: `Strip`, which removes them, and theorem K8,
// which says they never change what a schema accepts (Requirements 37.8,
// 26.11, and the last clause of 3.9).
//
// An annotation here is everything the `annotations` field of a schema object
// holds: the annotation keywords, `$schema`, the root `$id`, and `x-` keywords.
// `Strip` empties that field in the root schema, in every `$defs` entry, and in
// every subschema at every depth, and changes nothing else.
//
// The canonical form of a schema document: `Canon`, the total order on Kernel
// values it sorts by, and theorem K7, which says that `Canon` is idempotent,
// keeps what a document accepts, and gives two documents one form exactly
// when they are equal under Requirement 2 criterion 7 (Requirements 36.8,
// 37.7, 2.3, 2.7).
//
// References: `Fold`, which puts a `$ref` to a `$defs` entry in place of a
// subschema identical to the entry, `Unfold`, which puts the entry in place
// of a `$ref`, and theorem K9, which says that neither changes what a
// document accepts and that `anyOf` over a list accepts what any schema of
// the list accepts (Requirements 37.9, 8.2, 8.4, 18.8).

module Canon {
  import opened Json
  import opened Schema
  import opened Guard
  import opened Valid
  import W = Widen
  import D = Disjoint

  // ---------------------------------------------------------------------
  // Strip
  // ---------------------------------------------------------------------

  // The schema with no annotation at any depth and every other keyword as it
  // was.
  function StripSchema(s: Schema): Schema
    decreases s, 1
  {
    match s
    case True => True
    case False => False
    case Node(k) =>
      Node(k.(
        annotations := map[],
        properties := if k.properties.Properties? then Properties(StripEntries(s, k.properties.value))
                      else NoProperties,
        patternProperties := if k.patternProperties.Patterns?
                             then Patterns(StripEntries(s, k.patternProperties.value))
                             else NoPatterns,
        additionalProperties := if k.additionalProperties.Some? then Some(StripSchema(k.additionalProperties.value)) else None,
        propertyNames := if k.propertyNames.Some? then Some(StripSchema(k.propertyNames.value)) else None,
        items := if k.items.Some? then Some(StripSchema(k.items.value)) else None,
        contains := if k.contains.Some? then Some(StripSchema(k.contains.value)) else None,
        not := if k.not.Some? then Some(StripSchema(k.not.value)) else None,
        if_ := if k.if_.Some? then Some(StripSchema(k.if_.value)) else None,
        then_ := if k.then_.Some? then Some(StripSchema(k.then_.value)) else None,
        else_ := if k.else_.Some? then Some(StripSchema(k.else_.value)) else None,
        prefixItems := if k.prefixItems.Schemas? then Schemas(StripAll(s, k.prefixItems.value)) else NoSchemas,
        anyOf := if k.anyOf.Schemas? then Schemas(StripAll(s, k.anyOf.value)) else NoSchemas,
        oneOf := if k.oneOf.Schemas? then Schemas(StripAll(s, k.oneOf.value)) else NoSchemas,
        allOf := if k.allOf.Schemas? then Schemas(StripAll(s, k.allOf.value)) else NoSchemas
      ))
  }

  // Each schema of a list (`prefixItems`, a combinator list), stripped.
  // `owner` is the schema that holds the list; it is there for termination
  // only.
  opaque function StripAll(ghost owner: Schema, schemas: seq<Schema>): (stripped: seq<Schema>)
    requires forall i | 0 <= i < |schemas| :: schemas[i] < owner
    ensures |stripped| == |schemas|
    decreases owner, 0
  {
    seq(|schemas|, i requires 0 <= i < |schemas| => StripSchema(schemas[i]))
  }

  // Each subschema of `properties` or `patternProperties`, stripped, under the
  // key it had.
  opaque function StripEntries<K>(ghost owner: Schema, entries: seq<(K, Schema)>): (stripped: seq<(K, Schema)>)
    requires forall i | 0 <= i < |entries| :: entries[i].1 < owner
    ensures |stripped| == |entries|
    decreases owner, 0
  {
    seq(|entries|, i requires 0 <= i < |entries| => (entries[i].0, StripSchema(entries[i].1)))
  }

  lemma StrippedAt(owner: Schema, schemas: seq<Schema>, i: nat)
    requires forall j | 0 <= j < |schemas| :: schemas[j] < owner
    requires i < |schemas|
    ensures StripAll(owner, schemas)[i] == StripSchema(schemas[i])
  {
    reveal StripAll();
  }

  lemma StrippedEntryAt<K>(owner: Schema, entries: seq<(K, Schema)>, i: nat)
    requires forall j | 0 <= j < |entries| :: entries[j].1 < owner
    requires i < |entries|
    ensures StripEntries(owner, entries)[i] == (entries[i].0, StripSchema(entries[i].1))
  {
    reveal StripEntries();
  }

  // The members of the lists of a schema object are parts of it. The
  // statement of `StrippedNode` calls this, so that the check that its own
  // text is well formed (`StripAll` and `StripEntries` need this of their
  // lists) is handed the fact and does not search for it.
  lemma MembersAreParts(s: Schema)
    requires s.Node?
    ensures var k := s.keywords;
            && (k.prefixItems.Schemas? ==> forall i | 0 <= i < |k.prefixItems.value| :: k.prefixItems.value[i] < s)
            && (k.anyOf.Schemas? ==> forall i | 0 <= i < |k.anyOf.value| :: k.anyOf.value[i] < s)
            && (k.oneOf.Schemas? ==> forall i | 0 <= i < |k.oneOf.value| :: k.oneOf.value[i] < s)
            && (k.allOf.Schemas? ==> forall i | 0 <= i < |k.allOf.value| :: k.allOf.value[i] < s)
            && (k.properties.Properties? ==> forall i | 0 <= i < |k.properties.value| :: k.properties.value[i].1 < s)
            && (k.patternProperties.Patterns? ==>
                  forall i | 0 <= i < |k.patternProperties.value| :: k.patternProperties.value[i].1 < s)
  {
  }

  // What `StripSchema` does to a schema object, field by field: the lemmas
  // below use this in place of unfolding the definition.
  lemma StrippedNode(s: Schema)
    requires s.Node?
    ensures StripSchema(s).Node?
    ensures (MembersAreParts(s);
            var k := s.keywords;
            var k' := StripSchema(s).keywords;
            && k'.annotations == map[]
            && k'.type_ == k.type_ && k'.required == k.required && k'.enum == k.enum
            && k'.const_ == k.const_ && k'.format == k.format && k'.pattern == k.pattern
            && k'.minimum == k.minimum && k'.maximum == k.maximum && k'.exclusiveMinimum == k.exclusiveMinimum
            && k'.exclusiveMaximum == k.exclusiveMaximum && k'.minLength == k.minLength && k'.maxLength == k.maxLength
            && k'.minItems == k.minItems && k'.maxItems == k.maxItems && k'.minProperties == k.minProperties
            && k'.maxProperties == k.maxProperties && k'.uniqueItems == k.uniqueItems && k'.dependentRequired == k.dependentRequired
            && k'.ref == k.ref
            && k'.additionalProperties == (if k.additionalProperties.Some? then Some(StripSchema(k.additionalProperties.value)) else None)
            && k'.propertyNames == (if k.propertyNames.Some? then Some(StripSchema(k.propertyNames.value)) else None)
            && k'.items == (if k.items.Some? then Some(StripSchema(k.items.value)) else None)
            && k'.contains == (if k.contains.Some? then Some(StripSchema(k.contains.value)) else None)
            && k'.not == (if k.not.Some? then Some(StripSchema(k.not.value)) else None)
            && k'.if_ == (if k.if_.Some? then Some(StripSchema(k.if_.value)) else None)
            && k'.then_ == (if k.then_.Some? then Some(StripSchema(k.then_.value)) else None)
            && k'.else_ == (if k.else_.Some? then Some(StripSchema(k.else_.value)) else None)
            && k'.prefixItems == (if k.prefixItems.Schemas? then Schemas(StripAll(s, k.prefixItems.value)) else NoSchemas)
            && k'.anyOf == (if k.anyOf.Schemas? then Schemas(StripAll(s, k.anyOf.value)) else NoSchemas)
            && k'.oneOf == (if k.oneOf.Schemas? then Schemas(StripAll(s, k.oneOf.value)) else NoSchemas)
            && k'.allOf == (if k.allOf.Schemas? then Schemas(StripAll(s, k.allOf.value)) else NoSchemas)
            && k'.properties == (if k.properties.Properties? then Properties(StripEntries(s, k.properties.value))
                               else NoProperties)
            && k'.patternProperties == (if k.patternProperties.Patterns?
                                      then Patterns(StripEntries(s, k.patternProperties.value))
                                      else NoPatterns))
  {
  }

  lemma StrippedLeaf()
    ensures StripSchema(True) == True && StripSchema(False) == False
  {
  }

  // The schema document with no annotation anywhere.
  function Strip(root: Root): Root
  {
    Root(StripSchema(root.schema), map name | name in root.defs :: StripSchema(root.defs[name]))
  }

  // ---------------------------------------------------------------------
  // Strip removes annotations once and for all
  // ---------------------------------------------------------------------

  lemma {:fuel StripSchema, 0, 1} StripAllIsIdempotent(owner: Schema, schemas: seq<Schema>, owner': Schema)
    requires forall i | 0 <= i < |schemas| :: schemas[i] < owner
    requires forall i | 0 <= i < |schemas| :: StripAll(owner, schemas)[i] < owner'
    requires forall i | 0 <= i < |schemas| :: StripSchema(StripSchema(schemas[i])) == StripSchema(schemas[i])
    ensures StripAll(owner', StripAll(owner, schemas)) == StripAll(owner, schemas)
  {
    var once := StripAll(owner, schemas);
    var twice := StripAll(owner', once);
    forall i | 0 <= i < |schemas|
      ensures twice[i] == once[i]
    {
      StrippedAt(owner, schemas, i);
      StrippedAt(owner', once, i);
    }
  }

  lemma {:fuel StripSchema, 0, 1} StripEntriesIsIdempotent<K>(owner: Schema, entries: seq<(K, Schema)>,
                                                               owner': Schema)
    requires forall i | 0 <= i < |entries| :: entries[i].1 < owner
    requires forall i | 0 <= i < |entries| :: StripEntries(owner, entries)[i].1 < owner'
    requires forall i | 0 <= i < |entries| :: StripSchema(StripSchema(entries[i].1)) == StripSchema(entries[i].1)
    ensures StripEntries(owner', StripEntries(owner, entries)) == StripEntries(owner, entries)
  {
    var once := StripEntries(owner, entries);
    var twice := StripEntries(owner', once);
    forall i | 0 <= i < |entries|
      ensures twice[i] == once[i]
    {
      StrippedEntryAt(owner, entries, i);
      StrippedEntryAt(owner', once, i);
    }
  }

  lemma {:fuel StripSchema, 0, 1} StripSchemaIsIdempotent(s: Schema)
    ensures StripSchema(StripSchema(s)) == StripSchema(s)
    decreases s
  {
    StrippedLeaf();
    if s.Node? {
      var k := s.keywords;
      var t := StripSchema(s);
      StrippedNode(s);
      StrippedNode(t);
      if k.additionalProperties.Some? {
        StripSchemaIsIdempotent(k.additionalProperties.value);
      }
      assert {:split_here} true;
      if k.propertyNames.Some? {
        StripSchemaIsIdempotent(k.propertyNames.value);
      }
      assert {:split_here} true;
      if k.items.Some? {
        StripSchemaIsIdempotent(k.items.value);
      }
      assert {:split_here} true;
      if k.contains.Some? {
        StripSchemaIsIdempotent(k.contains.value);
      }
      assert {:split_here} true;
      if k.not.Some? {
        StripSchemaIsIdempotent(k.not.value);
      }
      assert {:split_here} true;
      if k.if_.Some? {
        StripSchemaIsIdempotent(k.if_.value);
      }
      assert {:split_here} true;
      if k.then_.Some? {
        StripSchemaIsIdempotent(k.then_.value);
      }
      assert {:split_here} true;
      if k.else_.Some? {
        StripSchemaIsIdempotent(k.else_.value);
      }
      assert {:split_here} true;
      if k.prefixItems.Schemas? {
        forall i | 0 <= i < |k.prefixItems.value|
          ensures StripSchema(StripSchema(k.prefixItems.value[i])) == StripSchema(k.prefixItems.value[i])
        {
          StripSchemaIsIdempotent(k.prefixItems.value[i]);
        }
        StripAllIsIdempotent(s, k.prefixItems.value, t);
      }
      assert {:split_here} true;
      if k.anyOf.Schemas? {
        forall i | 0 <= i < |k.anyOf.value|
          ensures StripSchema(StripSchema(k.anyOf.value[i])) == StripSchema(k.anyOf.value[i])
        {
          StripSchemaIsIdempotent(k.anyOf.value[i]);
        }
        StripAllIsIdempotent(s, k.anyOf.value, t);
      }
      assert {:split_here} true;
      if k.oneOf.Schemas? {
        forall i | 0 <= i < |k.oneOf.value|
          ensures StripSchema(StripSchema(k.oneOf.value[i])) == StripSchema(k.oneOf.value[i])
        {
          StripSchemaIsIdempotent(k.oneOf.value[i]);
        }
        StripAllIsIdempotent(s, k.oneOf.value, t);
      }
      assert {:split_here} true;
      if k.allOf.Schemas? {
        forall i | 0 <= i < |k.allOf.value|
          ensures StripSchema(StripSchema(k.allOf.value[i])) == StripSchema(k.allOf.value[i])
        {
          StripSchemaIsIdempotent(k.allOf.value[i]);
        }
        StripAllIsIdempotent(s, k.allOf.value, t);
      }
      assert {:split_here} true;
      if k.properties.Properties? {
        forall i | 0 <= i < |k.properties.value|
          ensures StripSchema(StripSchema(k.properties.value[i].1)) == StripSchema(k.properties.value[i].1)
        {
          StripSchemaIsIdempotent(k.properties.value[i].1);
        }
        StripEntriesIsIdempotent(s, k.properties.value, t);
      }
      assert {:split_here} true;
      if k.patternProperties.Patterns? {
        forall i | 0 <= i < |k.patternProperties.value|
          ensures StripSchema(StripSchema(k.patternProperties.value[i].1)) == StripSchema(k.patternProperties.value[i].1)
        {
          StripSchemaIsIdempotent(k.patternProperties.value[i].1);
        }
        StripEntriesIsIdempotent(s, k.patternProperties.value, t);
      }
      assert {:split_here} true;
      // Field by field, the keywords of the schema stripped twice are those of
      // the schema stripped once.
      var once := t.keywords;
      var twice := StripSchema(t).keywords;
      assert twice.annotations == once.annotations && twice.type_ == once.type_;
      assert twice.required == once.required && twice.enum == once.enum;
      assert twice.const_ == once.const_ && twice.format == once.format;
      assert twice.pattern == once.pattern && twice.minimum == once.minimum;
      assert {:split_here} true;
      assert twice.maximum == once.maximum && twice.exclusiveMinimum == once.exclusiveMinimum;
      assert twice.exclusiveMaximum == once.exclusiveMaximum && twice.minLength == once.minLength;
      assert twice.maxLength == once.maxLength && twice.minItems == once.minItems;
      assert twice.maxItems == once.maxItems && twice.minProperties == once.minProperties;
      assert {:split_here} true;
      assert twice.maxProperties == once.maxProperties && twice.uniqueItems == once.uniqueItems;
      assert twice.dependentRequired == once.dependentRequired && twice.ref == once.ref;
      assert twice.additionalProperties == once.additionalProperties && twice.propertyNames == once.propertyNames;
      assert twice.items == once.items && twice.contains == once.contains;
      assert {:split_here} true;
      assert twice.not == once.not && twice.if_ == once.if_;
      assert twice.then_ == once.then_ && twice.else_ == once.else_;
      assert twice.prefixItems == once.prefixItems && twice.anyOf == once.anyOf;
      assert twice.oneOf == once.oneOf && twice.allOf == once.allOf;
      assert {:split_here} true;
      assert twice.properties == once.properties && twice.patternProperties == once.patternProperties;
      assert {:split_here} true;
      assert twice == once;
      assert StripSchema(t) == t;
    }
  }

  lemma StripIsIdempotent(root: Root)
    ensures Strip(Strip(root)) == Strip(root)
  {
    StripSchemaIsIdempotent(root.schema);
    forall name | name in root.defs
      ensures Strip(Strip(root)).defs[name] == Strip(root).defs[name]
    {
      StripSchemaIsIdempotent(root.defs[name]);
    }
    assert Strip(Strip(root)).defs == Strip(root).defs;
  }

  // ---------------------------------------------------------------------
  // Strip keeps the references, and so the result of Guard
  // ---------------------------------------------------------------------

  // A stripped list references what the list referenced, when each of its
  // schemas does.
  lemma {:fuel StripSchema, 0, 1} {:fuel Refs, 0, 1} StripAllKeepsRefs(owner: Schema, schemas: seq<Schema>,
                                                                        owner': Schema, u: bool)
    requires forall i | 0 <= i < |schemas| :: schemas[i] < owner
    requires forall i | 0 <= i < |schemas| :: StripAll(owner, schemas)[i] < owner'
    requires forall i | 0 <= i < |schemas| :: Refs(StripSchema(schemas[i]), u) == Refs(schemas[i], u)
    ensures RefsOfSchemas(owner', StripAll(owner, schemas), u) == RefsOfSchemas(owner, schemas, u)
  {
    var stripped := StripAll(owner, schemas);
    forall i | 0 <= i < |schemas|
      ensures Refs(stripped[i], u) == Refs(schemas[i], u)
    {
      StrippedAt(owner, schemas, i);
    }
    var a := RefsOfSchemas(owner', stripped, u);
    var b := RefsOfSchemas(owner, schemas, u);
    forall name
      ensures name in a <==> name in b
    {
      if name in a {
        var i :| 0 <= i < |stripped| && name in Refs(stripped[i], u);
        assert name in Refs(schemas[i], u);
      }
      if name in b {
        var i :| 0 <= i < |schemas| && name in Refs(schemas[i], u);
        assert name in Refs(stripped[i], u);
      }
    }
  }

  lemma {:fuel StripSchema, 0, 1} {:fuel Refs, 0, 1} StripEntriesKeepsRefs<K>(
    owner: Schema, entries: seq<(K, Schema)>, owner': Schema, u: bool)
    requires forall i | 0 <= i < |entries| :: entries[i].1 < owner
    requires forall i | 0 <= i < |entries| :: StripEntries(owner, entries)[i].1 < owner'
    requires forall i | 0 <= i < |entries| :: Refs(StripSchema(entries[i].1), u) == Refs(entries[i].1, u)
    ensures RefsOfEntries(owner', StripEntries(owner, entries), u) == RefsOfEntries(owner, entries, u)
  {
    var stripped := StripEntries(owner, entries);
    forall i | 0 <= i < |entries|
      ensures Refs(stripped[i].1, u) == Refs(entries[i].1, u)
    {
      StrippedEntryAt(owner, entries, i);
    }
    var a := RefsOfEntries(owner', stripped, u);
    var b := RefsOfEntries(owner, entries, u);
    forall name
      ensures name in a <==> name in b
    {
      if name in a {
        var i :| 0 <= i < |stripped| && name in Refs(stripped[i].1, u);
        assert name in Refs(entries[i].1, u);
      }
      if name in b {
        var i :| 0 <= i < |entries| && name in Refs(entries[i].1, u);
        assert name in Refs(stripped[i].1, u);
      }
    }
  }

  // The references of the two schema objects agree part by part, as `Refs`
  // adds them up.
  ghost predicate SameRefParts(s: Schema, t: Schema, u: bool)
    requires s.Node? && t.Node?
  {
    && (if t.keywords.ref.Some? then {t.keywords.ref.value} else {}) == (if s.keywords.ref.Some? then {s.keywords.ref.value} else {})
    && (if t.keywords.anyOf.Schemas? then RefsOfSchemas(t, t.keywords.anyOf.value, u) else {})
        == (if s.keywords.anyOf.Schemas? then RefsOfSchemas(s, s.keywords.anyOf.value, u) else {})
    && (if t.keywords.oneOf.Schemas? then RefsOfSchemas(t, t.keywords.oneOf.value, u) else {})
        == (if s.keywords.oneOf.Schemas? then RefsOfSchemas(s, s.keywords.oneOf.value, u) else {})
    && (if t.keywords.allOf.Schemas? then RefsOfSchemas(t, t.keywords.allOf.value, u) else {})
        == (if s.keywords.allOf.Schemas? then RefsOfSchemas(s, s.keywords.allOf.value, u) else {})
    && (if t.keywords.not.Some? then Refs(t.keywords.not.value, u) else {})
        == (if s.keywords.not.Some? then Refs(s.keywords.not.value, u) else {})
    && (if t.keywords.if_.Some? then Refs(t.keywords.if_.value, u) else {})
        == (if s.keywords.if_.Some? then Refs(s.keywords.if_.value, u) else {})
    && (if t.keywords.then_.Some? then Refs(t.keywords.then_.value, u) else {})
        == (if s.keywords.then_.Some? then Refs(s.keywords.then_.value, u) else {})
    && (if t.keywords.else_.Some? then Refs(t.keywords.else_.value, u) else {})
        == (if s.keywords.else_.Some? then Refs(s.keywords.else_.value, u) else {})
    && (if t.keywords.propertyNames.Some? then Refs(t.keywords.propertyNames.value, u) else {})
        == (if s.keywords.propertyNames.Some? then Refs(s.keywords.propertyNames.value, u) else {})
    && (!u ==>
          && (if t.keywords.properties.Properties? then RefsOfEntries(t, t.keywords.properties.value, false) else {})
              == (if s.keywords.properties.Properties? then RefsOfEntries(s, s.keywords.properties.value, false) else {})
          && (if t.keywords.patternProperties.Patterns? then RefsOfEntries(t, t.keywords.patternProperties.value, false) else {})
              == (if s.keywords.patternProperties.Patterns? then RefsOfEntries(s, s.keywords.patternProperties.value, false) else {})
          && (if t.keywords.additionalProperties.Some? then Refs(t.keywords.additionalProperties.value, false) else {})
              == (if s.keywords.additionalProperties.Some? then Refs(s.keywords.additionalProperties.value, false) else {})
          && (if t.keywords.items.Some? then Refs(t.keywords.items.value, false) else {})
              == (if s.keywords.items.Some? then Refs(s.keywords.items.value, false) else {})
          && (if t.keywords.prefixItems.Schemas? then RefsOfSchemas(t, t.keywords.prefixItems.value, false) else {})
              == (if s.keywords.prefixItems.Schemas? then RefsOfSchemas(s, s.keywords.prefixItems.value, false) else {})
          && (if t.keywords.contains.Some? then Refs(t.keywords.contains.value, false) else {})
              == (if s.keywords.contains.Some? then Refs(s.keywords.contains.value, false) else {}))
  }

  lemma RefsFromParts(s: Schema, t: Schema, u: bool)
    requires s.Node? && t.Node? && SameRefParts(s, t, u)
    ensures Refs(t, u) == Refs(s, u)
  {
    RefsWithinParts(s, t, u);
    RefsWithinParts(t, s, u);
  }

  lemma RefsWithinParts(s: Schema, t: Schema, u: bool)
    requires s.Node? && t.Node? && (SameRefParts(s, t, u) || SameRefParts(t, s, u))
    ensures Refs(t, u) <= Refs(s, u)
  {
  }

  // A stripped schema references what the schema referenced, guarded or not.
  lemma {:fuel StripSchema, 0, 1} StripKeepsRefs(s: Schema, u: bool)
    ensures Refs(StripSchema(s), u) == Refs(s, u)
    decreases s
  {
    StrippedLeaf();
    if s.Node? {
      var k := s.keywords;
      var t := StripSchema(s);
      StrippedNode(s);
      MembersAreParts(s);
      if k.not.Some? {
        StripKeepsRefs(k.not.value, u);
      }
      assert {:split_here} true;
      if k.if_.Some? {
        StripKeepsRefs(k.if_.value, u);
      }
      assert {:split_here} true;
      if k.then_.Some? {
        StripKeepsRefs(k.then_.value, u);
      }
      assert {:split_here} true;
      if k.else_.Some? {
        StripKeepsRefs(k.else_.value, u);
      }
      assert {:split_here} true;
      if k.propertyNames.Some? {
        StripKeepsRefs(k.propertyNames.value, u);
      }
      assert {:split_here} true;
      if k.anyOf.Schemas? {
        forall i | 0 <= i < |k.anyOf.value|
          ensures Refs(StripSchema(k.anyOf.value[i]), u) == Refs(k.anyOf.value[i], u)
        {
          StripKeepsRefs(k.anyOf.value[i], u);
        }
        StripAllKeepsRefs(s, k.anyOf.value, t, u);
      }
      assert {:split_here} true;
      if k.oneOf.Schemas? {
        forall i | 0 <= i < |k.oneOf.value|
          ensures Refs(StripSchema(k.oneOf.value[i]), u) == Refs(k.oneOf.value[i], u)
        {
          StripKeepsRefs(k.oneOf.value[i], u);
        }
        StripAllKeepsRefs(s, k.oneOf.value, t, u);
      }
      assert {:split_here} true;
      if k.allOf.Schemas? {
        forall i | 0 <= i < |k.allOf.value|
          ensures Refs(StripSchema(k.allOf.value[i]), u) == Refs(k.allOf.value[i], u)
        {
          StripKeepsRefs(k.allOf.value[i], u);
        }
        StripAllKeepsRefs(s, k.allOf.value, t, u);
      }
      assert {:split_here} true;
      if !u {
        if k.additionalProperties.Some? {
          StripKeepsRefs(k.additionalProperties.value, false);
        }
        if k.items.Some? {
          StripKeepsRefs(k.items.value, false);
        }
        if k.contains.Some? {
          StripKeepsRefs(k.contains.value, false);
        }
        if k.prefixItems.Schemas? {
          forall i | 0 <= i < |k.prefixItems.value|
            ensures Refs(StripSchema(k.prefixItems.value[i]), false) == Refs(k.prefixItems.value[i], false)
          {
            StripKeepsRefs(k.prefixItems.value[i], false);
          }
          StripAllKeepsRefs(s, k.prefixItems.value, t, false);
        }
        if k.properties.Properties? {
          forall i | 0 <= i < |k.properties.value|
            ensures Refs(StripSchema(k.properties.value[i].1), false) == Refs(k.properties.value[i].1, false)
          {
            StripKeepsRefs(k.properties.value[i].1, false);
          }
          StripEntriesKeepsRefs(s, k.properties.value, t, false);
        }
        if k.patternProperties.Patterns? {
          forall i | 0 <= i < |k.patternProperties.value|
            ensures Refs(StripSchema(k.patternProperties.value[i].1), false) == Refs(k.patternProperties.value[i].1, false)
          {
            StripKeepsRefs(k.patternProperties.value[i].1, false);
          }
          StripEntriesKeepsRefs(s, k.patternProperties.value, t, false);
        }
      }
      assert {:split_here} true;
      assert SameRefParts(s, t, u);
      RefsFromParts(s, t, u);
    }
  }

  // A stripped document has the same entries, with the same references.
  lemma StripKeepsDefs(root: Root)
    ensures Strip(root).defs.Keys == root.defs.Keys
    ensures RootRank(Strip(root)) == RootRank(root)
    ensures forall u :: Refs(Strip(root).schema, u) == Refs(root.schema, u)
    ensures forall e, u | e in root.defs :: Refs(Strip(root).defs[e], u) == Refs(root.defs[e], u)
  {
    forall u
      ensures Refs(Strip(root).schema, u) == Refs(root.schema, u)
    {
      StripKeepsRefs(root.schema, u);
    }
    forall e, u | e in root.defs
      ensures Refs(Strip(root).defs[e], u) == Refs(root.defs[e], u)
    {
      StripKeepsRefs(root.defs[e], u);
    }
    assert Strip(root).defs.Keys == root.defs.Keys;
    assert |Strip(root).defs| == |Strip(root).defs.Keys| && |root.defs| == |root.defs.Keys|;
  }

  // `Guard` returns for the stripped document what it returns for the
  // document: the same ranks, or none.
  lemma StripKeepsGuard(root: Root)
    ensures Guard.Guard(Strip(root)) == Guard.Guard(root)
    ensures Guarded(Strip(root)) <==> Guarded(root)
  {
    StripKeepsDefs(root);
    assert Resolves(Strip(root)) <==> Resolves(root);
    assert UnguardedDeps(Strip(root)) == UnguardedDeps(root);
    GuardDecidesGuarded(root);
    GuardDecidesGuarded(Strip(root));
  }

  // ---------------------------------------------------------------------
  // Strip keeps well-formedness
  // ---------------------------------------------------------------------

  lemma {:fuel StripSchema, 0, 1} {:fuel WellFormedSchema, 0, 1} StripAllKeepsWellFormed(
    owner: Schema, schemas: seq<Schema>, owner': Schema)
    requires forall i | 0 <= i < |schemas| :: schemas[i] < owner
    requires forall i | 0 <= i < |schemas| :: StripAll(owner, schemas)[i] < owner'
    requires forall i | 0 <= i < |schemas| :: WellFormedSchema(StripSchema(schemas[i]))
    ensures AllWellFormed(owner', StripAll(owner, schemas))
  {
    forall i | 0 <= i < |schemas|
      ensures WellFormedSchema(StripAll(owner, schemas)[i])
    {
      StrippedAt(owner, schemas, i);
    }
  }

  lemma {:fuel StripSchema, 0, 1} {:fuel WellFormedSchema, 0, 1} StripEntriesKeepsWellFormed<K>(
    owner: Schema, entries: seq<(K, Schema)>, owner': Schema)
    requires forall i | 0 <= i < |entries| :: entries[i].1 < owner
    requires forall i | 0 <= i < |entries| :: StripEntries(owner, entries)[i].1 < owner'
    requires forall i | 0 <= i < |entries| :: WellFormedSchema(StripSchema(entries[i].1))
    ensures EntriesWellFormed(owner', StripEntries(owner, entries))
  {
    forall i | 0 <= i < |entries|
      ensures WellFormedSchema(StripEntries(owner, entries)[i].1)
    {
      StrippedEntryAt(owner, entries, i);
    }
  }

  // Stripping keeps the keys of `properties` and of `patternProperties`.
  lemma {:fuel StripSchema, 0, 1} StripEntriesKeepsNames(owner: Schema, entries: seq<(string, Schema)>)
    requires forall i | 0 <= i < |entries| :: entries[i].1 < owner
    ensures Names(StripEntries(owner, entries)) == Names(entries)
  {
    forall i | 0 <= i < |entries|
      ensures StripEntries(owner, entries)[i].0 == entries[i].0
    {
      StrippedEntryAt(owner, entries, i);
    }
  }

  lemma {:fuel StripSchema, 0, 1} StripEntriesKeepsPatternKeys(owner: Schema, entries: seq<(Pattern, Schema)>)
    requires forall i | 0 <= i < |entries| :: entries[i].1 < owner
    ensures PatternKeys(StripEntries(owner, entries)) == PatternKeys(entries)
  {
    forall i | 0 <= i < |entries|
      ensures StripEntries(owner, entries)[i].0 == entries[i].0
    {
      StrippedEntryAt(owner, entries, i);
    }
  }

  lemma {:fuel StripSchema, 0, 1} StripKeepsWellFormedSchema(s: Schema)
    requires WellFormedSchema(s)
    ensures WellFormedSchema(StripSchema(s))
    decreases s
  {
    StrippedLeaf();
    if s.Node? {
      var k := s.keywords;
      var t := StripSchema(s);
      StrippedNode(s);
      if k.additionalProperties.Some? {
        StripKeepsWellFormedSchema(k.additionalProperties.value);
      }
      assert {:split_here} true;
      if k.propertyNames.Some? {
        StripKeepsWellFormedSchema(k.propertyNames.value);
      }
      assert {:split_here} true;
      if k.items.Some? {
        StripKeepsWellFormedSchema(k.items.value);
      }
      assert {:split_here} true;
      if k.contains.Some? {
        StripKeepsWellFormedSchema(k.contains.value);
      }
      assert {:split_here} true;
      if k.not.Some? {
        StripKeepsWellFormedSchema(k.not.value);
      }
      assert {:split_here} true;
      if k.if_.Some? {
        StripKeepsWellFormedSchema(k.if_.value);
      }
      assert {:split_here} true;
      if k.then_.Some? {
        StripKeepsWellFormedSchema(k.then_.value);
      }
      assert {:split_here} true;
      if k.else_.Some? {
        StripKeepsWellFormedSchema(k.else_.value);
      }
      assert {:split_here} true;
      if k.prefixItems.Schemas? {
        forall i | 0 <= i < |k.prefixItems.value|
          ensures WellFormedSchema(StripSchema(k.prefixItems.value[i]))
        {
          StripKeepsWellFormedSchema(k.prefixItems.value[i]);
        }
        StripAllKeepsWellFormed(s, k.prefixItems.value, t);
      }
      assert {:split_here} true;
      if k.anyOf.Schemas? {
        forall i | 0 <= i < |k.anyOf.value|
          ensures WellFormedSchema(StripSchema(k.anyOf.value[i]))
        {
          StripKeepsWellFormedSchema(k.anyOf.value[i]);
        }
        StripAllKeepsWellFormed(s, k.anyOf.value, t);
      }
      assert {:split_here} true;
      if k.oneOf.Schemas? {
        forall i | 0 <= i < |k.oneOf.value|
          ensures WellFormedSchema(StripSchema(k.oneOf.value[i]))
        {
          StripKeepsWellFormedSchema(k.oneOf.value[i]);
        }
        StripAllKeepsWellFormed(s, k.oneOf.value, t);
      }
      assert {:split_here} true;
      if k.allOf.Schemas? {
        forall i | 0 <= i < |k.allOf.value|
          ensures WellFormedSchema(StripSchema(k.allOf.value[i]))
        {
          StripKeepsWellFormedSchema(k.allOf.value[i]);
        }
        StripAllKeepsWellFormed(s, k.allOf.value, t);
      }
      assert {:split_here} true;
      if k.properties.Properties? {
        forall i | 0 <= i < |k.properties.value|
          ensures WellFormedSchema(StripSchema(k.properties.value[i].1))
        {
          StripKeepsWellFormedSchema(k.properties.value[i].1);
        }
        StripEntriesKeepsWellFormed(s, k.properties.value, t);
        StripEntriesKeepsNames(s, k.properties.value);
      }
      assert {:split_here} true;
      if k.patternProperties.Patterns? {
        forall i | 0 <= i < |k.patternProperties.value|
          ensures WellFormedSchema(StripSchema(k.patternProperties.value[i].1))
        {
          StripKeepsWellFormedSchema(k.patternProperties.value[i].1);
        }
        StripEntriesKeepsWellFormed(s, k.patternProperties.value, t);
        StripEntriesKeepsPatternKeys(s, k.patternProperties.value);
      }
      assert {:split_here} true;
      assert KeywordsWellFormed(t.keywords);
      assert {:split_here} true;
      assert WellFormedSchema(t);
    }
  }

  lemma StripKeepsWellFormed(root: Root)
    requires WellFormedRoot(root)
    ensures WellFormedRoot(Strip(root))
  {
    StripKeepsWellFormedSchema(root.schema);
    forall name | name in root.defs
      ensures WellFormedSchema(Strip(root).defs[name])
    {
      StripKeepsWellFormedSchema(root.defs[name]);
    }
  }

  // ---------------------------------------------------------------------
  // Theorem K8: annotations are neutral
  // ---------------------------------------------------------------------

  // What the document's ranks say of a schema, they say of the stripped
  // schema inside the stripped document.
  lemma StripKeepsEvaluable(root: Root, ranks: map<string, nat>, rank: nat, s: Schema)
    requires Evaluable(root, ranks, rank, s)
    ensures Evaluable(Strip(root), ranks, rank, StripSchema(s))
  {
    StripKeepsDefs(root);
    StripKeepsRefs(s, false);
    StripKeepsRefs(s, true);
  }

  // The schema and the stripped schema give the same answer on `v`.
  ghost predicate SameAnswer(root: Root, ranks: map<string, nat>, rank: nat, s: Schema, v: Json, o: Oracles)
    requires Evaluable(root, ranks, rank, s)
  {
    StripKeepsEvaluable(root, ranks, rank, s);
    Holds(root, ranks, rank, s, v, o) <==> Holds(Strip(root), ranks, rank, StripSchema(s), v, o)
  }

  // The keyword `kw` says the same of `v` before and after stripping.
  ghost predicate SameKeyword(root: Root, ranks: map<string, nat>, rank: nat, s: Schema, v: Json, o: Oracles, kw: Keyword)
    requires Evaluable(root, ranks, rank, s) && s.Node?
  {
    StripKeepsEvaluable(root, ranks, rank, s);
    KeywordHolds(root, ranks, rank, s, kw, v, o)
    <==> KeywordHolds(Strip(root), ranks, rank, StripSchema(s), kw, v, o)
  }

  // By induction on the measure of `Holds`: `Holds` never reads the stripped
  // field, and every subschema it does read is the stripped subschema. One
  // lemma per keyword.
  lemma {:fuel KeywordHolds, 0} HoldsStripped(root: Root, ranks: map<string, nat>, rank: nat, s: Schema, v: Json, o: Oracles)
    requires Evaluable(root, ranks, rank, s)
    ensures SameAnswer(root, ranks, rank, s, v, o)
    decreases Size(v), rank, s, 10
  {
    StripKeepsEvaluable(root, ranks, rank, s);
    if s.Node? {
      StrippedNode(s);
      forall kw: Keyword
        ensures SameKeyword(root, ranks, rank, s, v, o, kw)
      {
        KeywordStripped(root, ranks, rank, s, v, o, kw);
        assert SameKeyword(root, ranks, rank, s, v, o, kw);
      }
      var root' := Strip(root);
      var s' := StripSchema(s);
      assert Evaluable(root', ranks, rank, s') && s'.Node?;
      if Holds(root, ranks, rank, s, v, o) {
        HoldsGivesEveryKeyword(root, ranks, rank, s, v, o);
        forall kw: Keyword
          ensures KeywordHolds(root', ranks, rank, s', kw, v, o)
        {
          assert SameKeyword(root, ranks, rank, s, v, o, kw);
          assert KeywordHolds(root, ranks, rank, s, kw, v, o);
        }
        EveryKeywordGivesHolds(root', ranks, rank, s', v, o);
      }
      if Holds(root', ranks, rank, s', v, o) {
        HoldsGivesEveryKeyword(root', ranks, rank, s', v, o);
        forall kw: Keyword
          ensures KeywordHolds(root, ranks, rank, s, kw, v, o)
        {
          assert SameKeyword(root, ranks, rank, s, v, o, kw);
          assert KeywordHolds(root', ranks, rank, s', kw, v, o);
        }
        EveryKeywordGivesHolds(root, ranks, rank, s, v, o);
      }
    } else {
      StrippedLeaf();
    }
  }

  lemma {:fuel Holds, 0} {:fuel KeywordHolds, 0} KeywordStripped(root: Root, ranks: map<string, nat>, rank: nat, s: Schema, v: Json, o: Oracles, kw: Keyword)
    requires Evaluable(root, ranks, rank, s) && s.Node?
    ensures SameKeyword(root, ranks, rank, s, v, o, kw)
    decreases Size(v), rank, s, 9
  {
    match kw {
      case KRef => RefStripped(root, ranks, rank, s, v, o);
      case KAllOf => AllOfStripped(root, ranks, rank, s, v, o);
      case KAnyOf => AnyOfStripped(root, ranks, rank, s, v, o);
      case KOneOf => OneOfStripped(root, ranks, rank, s, v, o);
      case KNot => NotStripped(root, ranks, rank, s, v, o);
      case KIf => IfStripped(root, ranks, rank, s, v, o);
      case KThen => ThenStripped(root, ranks, rank, s, v, o);
      case KElse => ElseStripped(root, ranks, rank, s, v, o);
      case KPrefixItems => PrefixItemsStripped(root, ranks, rank, s, v, o);
      case KItems => ItemsStripped(root, ranks, rank, s, v, o);
      case KContains => ContainsStripped(root, ranks, rank, s, v, o);
      case KProperties => PropertiesStripped(root, ranks, rank, s, v, o);
      case KPatternProperties => PatternPropertiesStripped(root, ranks, rank, s, v, o);
      case KAdditionalProperties => AdditionalPropertiesStripped(root, ranks, rank, s, v, o);
      case KPropertyNames => PropertyNamesStripped(root, ranks, rank, s, v, o);
      case KType | KEnum | KConst | KFormat | KPattern | KMinLength | KMaxLength
         | KMinimum | KMaximum | KExclusiveMinimum | KExclusiveMaximum
         | KMinItems | KMaxItems | KUniqueItems
         | KMinProperties | KMaxProperties | KRequired | KDependentRequired =>
        ValueKeywordStripped(root, ranks, rank, s, v, o, kw);
    }
  }

  // The keywords that need no subschema.
  ghost predicate NeedsNoSubschema(kw: Keyword)
  {
    match kw
    case KRef | KAllOf | KAnyOf | KOneOf | KNot | KIf | KThen | KElse
       | KPrefixItems | KItems | KContains
       | KProperties | KPatternProperties | KAdditionalProperties | KPropertyNames => false
    case _ => true
  }

  // A keyword that needs no subschema is in a field `StripSchema` leaves as it
  // is.
  lemma {:fuel Holds, 0} {:fuel StripSchema, 0, 1} {:fuel Refs, 0}
  ValueKeywordStripped(root: Root, ranks: map<string, nat>, rank: nat, s: Schema, v: Json, o: Oracles, kw: Keyword)
    requires Evaluable(root, ranks, rank, s) && s.Node? && NeedsNoSubschema(kw)
    ensures SameKeyword(root, ranks, rank, s, v, o, kw)
  {
    StrippedNode(s);
    StripKeepsEvaluable(root, ranks, rank, s);
    var k := s.keywords;
    var k' := StripSchema(s).keywords;
    assert ValueKeywordHolds(k', kw, v, o) <==> ValueKeywordHolds(k, kw, v, o);
    assert KeywordHolds(root, ranks, rank, s, kw, v, o) == ValueKeywordHolds(k, kw, v, o);
    assert KeywordHolds(Strip(root), ranks, rank, StripSchema(s), kw, v, o) == ValueKeywordHolds(k', kw, v, o);
  }

  lemma {:fuel Holds, 0} {:fuel StripSchema, 0, 1} {:fuel Refs, 0}
  RefStripped(root: Root, ranks: map<string, nat>, rank: nat, s: Schema, v: Json, o: Oracles)
    requires Evaluable(root, ranks, rank, s) && s.Node?
    ensures SameKeyword(root, ranks, rank, s, v, o, KRef)
    decreases Size(v), rank, s, 8
  {
    var root' := Strip(root);
    var s' := StripSchema(s);
    StrippedNode(s);
    var k := s.keywords;
    var k' := s'.keywords;
    var top := RootRank(root);
    StripKeepsEvaluable(root, ranks, rank, s);
    StripKeepsDefs(root);
    ChildrenWithinRank(root, ranks, s, rank);
    ChildrenWithinRank(root', ranks, s', rank);
    PartsAreSmaller(v);
    if k.ref.Some? {
      HoldsStripped(root, ranks, ranks[k.ref.value], root.defs[k.ref.value], v, o);
    }
  }

  lemma {:fuel Holds, 0} {:fuel StripSchema, 0, 1} {:fuel Refs, 0}
  AllOfStripped(root: Root, ranks: map<string, nat>, rank: nat, s: Schema, v: Json, o: Oracles)
    requires Evaluable(root, ranks, rank, s) && s.Node?
    ensures SameKeyword(root, ranks, rank, s, v, o, KAllOf)
    decreases Size(v), rank, s, 8
  {
    var root' := Strip(root);
    var s' := StripSchema(s);
    StrippedNode(s);
    var k := s.keywords;
    var k' := s'.keywords;
    var top := RootRank(root);
    StripKeepsEvaluable(root, ranks, rank, s);
    StripKeepsDefs(root);
    ChildrenWithinRank(root, ranks, s, rank);
    ChildrenWithinRank(root', ranks, s', rank);
    PartsAreSmaller(v);
    if k.allOf.Schemas? {
      forall i | 0 <= i < |k.allOf.value|
        ensures k'.allOf.value[i] == StripSchema(k.allOf.value[i])
        ensures SameAnswer(root, ranks, rank, k.allOf.value[i], v, o)
      {
        StrippedAt(s, k.allOf.value, i);
        HoldsStripped(root, ranks, rank, k.allOf.value[i], v, o);
      }
    }
  }

  lemma {:fuel Holds, 0} {:fuel StripSchema, 0, 1} {:fuel Refs, 0}
  AnyOfStripped(root: Root, ranks: map<string, nat>, rank: nat, s: Schema, v: Json, o: Oracles)
    requires Evaluable(root, ranks, rank, s) && s.Node?
    ensures SameKeyword(root, ranks, rank, s, v, o, KAnyOf)
    decreases Size(v), rank, s, 8
  {
    var root' := Strip(root);
    var s' := StripSchema(s);
    StrippedNode(s);
    MembersAreParts(s);
    var k := s.keywords;
    var k' := s'.keywords;
    var top := RootRank(root);
    StripKeepsEvaluable(root, ranks, rank, s);
    StripKeepsDefs(root);
    ChildrenWithinRank(root, ranks, s, rank);
    ChildrenWithinRank(root', ranks, s', rank);
    PartsAreSmaller(v);
    if k.anyOf.Schemas? {
      assert k'.anyOf == Schemas(StripAll(s, k.anyOf.value));
      assert k'.anyOf.Schemas? && |k'.anyOf.value| == |k.anyOf.value|;
      assert {:split_here} true;
      forall i | 0 <= i < |k.anyOf.value|
        ensures k'.anyOf.value[i] == StripSchema(k.anyOf.value[i])
        ensures SameAnswer(root, ranks, rank, k.anyOf.value[i], v, o)
      {
        StrippedAt(s, k.anyOf.value, i);
        assert Evaluable(root, ranks, rank, k.anyOf.value[i]);
        HoldsStripped(root, ranks, rank, k.anyOf.value[i], v, o);
      }
      // The branch that holds on one side is the witness on the other.
      assert {:split_here} true;
      if KeywordHolds(root, ranks, rank, s, KAnyOf, v, o) {
        var i :| 0 <= i < |k.anyOf.value| && Holds(root, ranks, rank, k.anyOf.value[i], v, o);
        assert SameAnswer(root, ranks, rank, k.anyOf.value[i], v, o);
        assert Holds(root', ranks, rank, k'.anyOf.value[i], v, o);
        assert KeywordHolds(root', ranks, rank, s', KAnyOf, v, o);
      }
      assert {:split_here} true;
      if KeywordHolds(root', ranks, rank, s', KAnyOf, v, o) {
        var i :| 0 <= i < |k'.anyOf.value| && Holds(root', ranks, rank, k'.anyOf.value[i], v, o);
        assert SameAnswer(root, ranks, rank, k.anyOf.value[i], v, o);
        assert Holds(root, ranks, rank, k.anyOf.value[i], v, o);
        assert KeywordHolds(root, ranks, rank, s, KAnyOf, v, o);
      }
    }
  }

  lemma {:fuel Holds, 0} {:fuel StripSchema, 0, 1} {:fuel Refs, 0}
  OneOfStripped(root: Root, ranks: map<string, nat>, rank: nat, s: Schema, v: Json, o: Oracles)
    requires Evaluable(root, ranks, rank, s) && s.Node?
    ensures SameKeyword(root, ranks, rank, s, v, o, KOneOf)
    decreases Size(v), rank, s, 8
  {
    var root' := Strip(root);
    var s' := StripSchema(s);
    StrippedNode(s);
    var k := s.keywords;
    var k' := s'.keywords;
    var top := RootRank(root);
    StripKeepsEvaluable(root, ranks, rank, s);
    StripKeepsDefs(root);
    ChildrenWithinRank(root, ranks, s, rank);
    ChildrenWithinRank(root', ranks, s', rank);
    PartsAreSmaller(v);
    if k.oneOf.Schemas? {
      forall i | 0 <= i < |k.oneOf.value|
        ensures k'.oneOf.value[i] == StripSchema(k.oneOf.value[i])
        ensures SameAnswer(root, ranks, rank, k.oneOf.value[i], v, o)
      {
        StrippedAt(s, k.oneOf.value, i);
        HoldsStripped(root, ranks, rank, k.oneOf.value[i], v, o);
      }
    }
  }

  lemma {:fuel Holds, 0} {:fuel StripSchema, 0, 1} {:fuel Refs, 0}
  NotStripped(root: Root, ranks: map<string, nat>, rank: nat, s: Schema, v: Json, o: Oracles)
    requires Evaluable(root, ranks, rank, s) && s.Node?
    ensures SameKeyword(root, ranks, rank, s, v, o, KNot)
    decreases Size(v), rank, s, 8
  {
    var root' := Strip(root);
    var s' := StripSchema(s);
    StrippedNode(s);
    var k := s.keywords;
    var k' := s'.keywords;
    var top := RootRank(root);
    StripKeepsEvaluable(root, ranks, rank, s);
    StripKeepsDefs(root);
    ChildrenWithinRank(root, ranks, s, rank);
    ChildrenWithinRank(root', ranks, s', rank);
    PartsAreSmaller(v);
    if k.not.Some? {
      HoldsStripped(root, ranks, rank, k.not.value, v, o);
    }
  }

  lemma {:fuel Holds, 0} {:fuel StripSchema, 0, 1} {:fuel Refs, 0}
  IfStripped(root: Root, ranks: map<string, nat>, rank: nat, s: Schema, v: Json, o: Oracles)
    requires Evaluable(root, ranks, rank, s) && s.Node?
    ensures SameKeyword(root, ranks, rank, s, v, o, KIf)
    decreases Size(v), rank, s, 8
  {
    var root' := Strip(root);
    var s' := StripSchema(s);
    StrippedNode(s);
    var k := s.keywords;
    var k' := s'.keywords;
    var top := RootRank(root);
    StripKeepsEvaluable(root, ranks, rank, s);
    StripKeepsDefs(root);
    ChildrenWithinRank(root, ranks, s, rank);
    ChildrenWithinRank(root', ranks, s', rank);
    PartsAreSmaller(v);
  }

  lemma {:fuel Holds, 0} {:fuel StripSchema, 0, 1} {:fuel Refs, 0}
  ThenStripped(root: Root, ranks: map<string, nat>, rank: nat, s: Schema, v: Json, o: Oracles)
    requires Evaluable(root, ranks, rank, s) && s.Node?
    ensures SameKeyword(root, ranks, rank, s, v, o, KThen)
    decreases Size(v), rank, s, 8
  {
    var root' := Strip(root);
    var s' := StripSchema(s);
    StrippedNode(s);
    var k := s.keywords;
    var k' := s'.keywords;
    var top := RootRank(root);
    StripKeepsEvaluable(root, ranks, rank, s);
    StripKeepsDefs(root);
    ChildrenWithinRank(root, ranks, s, rank);
    ChildrenWithinRank(root', ranks, s', rank);
    PartsAreSmaller(v);
    if k.if_.Some? && k.then_.Some? {
      HoldsStripped(root, ranks, rank, k.if_.value, v, o);
      HoldsStripped(root, ranks, rank, k.then_.value, v, o);
    }
  }

  lemma {:fuel Holds, 0} {:fuel StripSchema, 0, 1} {:fuel Refs, 0}
  ElseStripped(root: Root, ranks: map<string, nat>, rank: nat, s: Schema, v: Json, o: Oracles)
    requires Evaluable(root, ranks, rank, s) && s.Node?
    ensures SameKeyword(root, ranks, rank, s, v, o, KElse)
    decreases Size(v), rank, s, 8
  {
    var root' := Strip(root);
    var s' := StripSchema(s);
    StrippedNode(s);
    var k := s.keywords;
    var k' := s'.keywords;
    var top := RootRank(root);
    StripKeepsEvaluable(root, ranks, rank, s);
    StripKeepsDefs(root);
    ChildrenWithinRank(root, ranks, s, rank);
    ChildrenWithinRank(root', ranks, s', rank);
    PartsAreSmaller(v);
    if k.if_.Some? && k.else_.Some? {
      HoldsStripped(root, ranks, rank, k.if_.value, v, o);
      HoldsStripped(root, ranks, rank, k.else_.value, v, o);
    }
  }

  lemma {:fuel Holds, 0} {:fuel StripSchema, 0, 1} {:fuel Refs, 0}
  PrefixItemsStripped(root: Root, ranks: map<string, nat>, rank: nat, s: Schema, v: Json, o: Oracles)
    requires Evaluable(root, ranks, rank, s) && s.Node?
    ensures SameKeyword(root, ranks, rank, s, v, o, KPrefixItems)
    decreases Size(v), rank, s, 8
  {
    var root' := Strip(root);
    var s' := StripSchema(s);
    StrippedNode(s);
    var k := s.keywords;
    var k' := s'.keywords;
    var top := RootRank(root);
    StripKeepsEvaluable(root, ranks, rank, s);
    StripKeepsDefs(root);
    ChildrenWithinRank(root, ranks, s, rank);
    ChildrenWithinRank(root', ranks, s', rank);
    PartsAreSmaller(v);
    if v.Arr? && k.prefixItems.Schemas? {
      forall i | 0 <= i < |k.prefixItems.value| && i < |v.items|
        ensures k'.prefixItems.value[i] == StripSchema(k.prefixItems.value[i])
        ensures SameAnswer(root, ranks, top, k.prefixItems.value[i], v.items[i], o)
      {
        StrippedAt(s, k.prefixItems.value, i);
        HoldsStripped(root, ranks, top, k.prefixItems.value[i], v.items[i], o);
      }
    }
  }

  lemma {:fuel Holds, 0} {:fuel StripSchema, 0, 1} {:fuel Refs, 0}
  ItemsStripped(root: Root, ranks: map<string, nat>, rank: nat, s: Schema, v: Json, o: Oracles)
    requires Evaluable(root, ranks, rank, s) && s.Node?
    ensures SameKeyword(root, ranks, rank, s, v, o, KItems)
    decreases Size(v), rank, s, 8
  {
    var root' := Strip(root);
    var s' := StripSchema(s);
    StrippedNode(s);
    var k := s.keywords;
    var k' := s'.keywords;
    var top := RootRank(root);
    StripKeepsEvaluable(root, ranks, rank, s);
    StripKeepsDefs(root);
    ChildrenWithinRank(root, ranks, s, rank);
    ChildrenWithinRank(root', ranks, s', rank);
    PartsAreSmaller(v);
    if v.Arr? && k.items.Some? {
      forall i | 0 <= i < |v.items|
        ensures SameAnswer(root, ranks, top, k.items.value, v.items[i], o)
      {
        HoldsStripped(root, ranks, top, k.items.value, v.items[i], o);
      }
    }
  }

  lemma {:fuel Holds, 0} {:fuel StripSchema, 0, 1} {:fuel Refs, 0}
  ContainsStripped(root: Root, ranks: map<string, nat>, rank: nat, s: Schema, v: Json, o: Oracles)
    requires Evaluable(root, ranks, rank, s) && s.Node?
    ensures SameKeyword(root, ranks, rank, s, v, o, KContains)
    decreases Size(v), rank, s, 8
  {
    var root' := Strip(root);
    var s' := StripSchema(s);
    StrippedNode(s);
    var k := s.keywords;
    var k' := s'.keywords;
    var top := RootRank(root);
    StripKeepsEvaluable(root, ranks, rank, s);
    StripKeepsDefs(root);
    ChildrenWithinRank(root, ranks, s, rank);
    ChildrenWithinRank(root', ranks, s', rank);
    PartsAreSmaller(v);
    if v.Arr? && k.contains.Some? {
      forall i | 0 <= i < |v.items|
        ensures SameAnswer(root, ranks, top, k.contains.value, v.items[i], o)
      {
        HoldsStripped(root, ranks, top, k.contains.value, v.items[i], o);
      }
    }
  }

  lemma {:fuel Holds, 0} {:fuel StripSchema, 0, 1} {:fuel Refs, 0} {:isolate_assertions}
  PropertiesStripped(root: Root, ranks: map<string, nat>, rank: nat, s: Schema, v: Json, o: Oracles)
    requires Evaluable(root, ranks, rank, s) && s.Node?
    ensures SameKeyword(root, ranks, rank, s, v, o, KProperties)
    decreases Size(v), rank, s, 8
  {
    var root' := Strip(root);
    var s' := StripSchema(s);
    StrippedNode(s);
    var k := s.keywords;
    var k' := s'.keywords;
    var top := RootRank(root);
    StripKeepsEvaluable(root, ranks, rank, s);
    StripKeepsDefs(root);
    ChildrenWithinRank(root, ranks, s, rank);
    ChildrenWithinRank(root', ranks, s', rank);
    PartsAreSmaller(v);
    if v.Obj? && k.properties.Properties? {
      var entries := k.properties.value;
      var entries' := k'.properties.value;
      if KeywordHolds(root, ranks, rank, s, KProperties, v, o) {
        forall m, p | 0 <= m < |v.members| && 0 <= p < |entries'| && v.members[m].0 == k'.properties.value[p].0
          ensures Holds(root', ranks, top, entries'[p].1, v.members[m].1, o)
        {
          StrippedEntryAt(s, entries, p);
          HoldsStripped(root, ranks, top, entries[p].1, v.members[m].1, o);
        }
      }
      if KeywordHolds(root', ranks, rank, s', KProperties, v, o) {
        forall m, p | 0 <= m < |v.members| && 0 <= p < |entries| && v.members[m].0 == k.properties.value[p].0
          ensures Holds(root, ranks, top, entries[p].1, v.members[m].1, o)
        {
          StrippedEntryAt(s, entries, p);
          HoldsStripped(root, ranks, top, entries[p].1, v.members[m].1, o);
        }
      }
    }
  }

  lemma {:fuel Holds, 0} {:fuel StripSchema, 0, 1} {:fuel Refs, 0} {:isolate_assertions}
  PatternPropertiesStripped(root: Root, ranks: map<string, nat>, rank: nat, s: Schema, v: Json, o: Oracles)
    requires Evaluable(root, ranks, rank, s) && s.Node?
    ensures SameKeyword(root, ranks, rank, s, v, o, KPatternProperties)
    decreases Size(v), rank, s, 8
  {
    var root' := Strip(root);
    var s' := StripSchema(s);
    StrippedNode(s);
    var k := s.keywords;
    var k' := s'.keywords;
    var top := RootRank(root);
    StripKeepsEvaluable(root, ranks, rank, s);
    StripKeepsDefs(root);
    ChildrenWithinRank(root, ranks, s, rank);
    ChildrenWithinRank(root', ranks, s', rank);
    PartsAreSmaller(v);
    if v.Obj? && k.patternProperties.Patterns? {
      var entries := k.patternProperties.value;
      var entries' := k'.patternProperties.value;
      if KeywordHolds(root, ranks, rank, s, KPatternProperties, v, o) {
        forall m, p | 0 <= m < |v.members| && 0 <= p < |entries'| && Matches(o, k'.patternProperties.value[p].0, v.members[m].0)
          ensures Holds(root', ranks, top, entries'[p].1, v.members[m].1, o)
        {
          StrippedEntryAt(s, entries, p);
          HoldsStripped(root, ranks, top, entries[p].1, v.members[m].1, o);
        }
      }
      if KeywordHolds(root', ranks, rank, s', KPatternProperties, v, o) {
        forall m, p | 0 <= m < |v.members| && 0 <= p < |entries| && Matches(o, k.patternProperties.value[p].0, v.members[m].0)
          ensures Holds(root, ranks, top, entries[p].1, v.members[m].1, o)
        {
          StrippedEntryAt(s, entries, p);
          HoldsStripped(root, ranks, top, entries[p].1, v.members[m].1, o);
        }
      }
    }
  }

  lemma {:fuel Holds, 0} {:fuel StripSchema, 0, 1} {:fuel Refs, 0}
  AdditionalPropertiesStripped(root: Root, ranks: map<string, nat>, rank: nat, s: Schema, v: Json, o: Oracles)
    requires Evaluable(root, ranks, rank, s) && s.Node?
    ensures SameKeyword(root, ranks, rank, s, v, o, KAdditionalProperties)
    decreases Size(v), rank, s, 8
  {
    var root' := Strip(root);
    var s' := StripSchema(s);
    StrippedNode(s);
    var k := s.keywords;
    var k' := s'.keywords;
    var top := RootRank(root);
    StripKeepsEvaluable(root, ranks, rank, s);
    StripKeepsDefs(root);
    ChildrenWithinRank(root, ranks, s, rank);
    ChildrenWithinRank(root', ranks, s', rank);
    PartsAreSmaller(v);
    if v.Obj? && k.additionalProperties.Some? {
      forall m | 0 <= m < |v.members|
        ensures SameAnswer(root, ranks, top, k.additionalProperties.value, v.members[m].1, o)
        ensures IsAdditional(k', v.members[m].0, o) <==> IsAdditional(k, v.members[m].0, o)
      {
        HoldsStripped(root, ranks, top, k.additionalProperties.value, v.members[m].1, o);
        SameGoverning(s, v.members[m].0, o);
      }
    }
  }

  lemma {:fuel Holds, 0} {:fuel StripSchema, 0, 1} {:fuel Refs, 0}
  PropertyNamesStripped(root: Root, ranks: map<string, nat>, rank: nat, s: Schema, v: Json, o: Oracles)
    requires Evaluable(root, ranks, rank, s) && s.Node?
    ensures SameKeyword(root, ranks, rank, s, v, o, KPropertyNames)
    decreases Size(v), rank, s, 8
  {
    var root' := Strip(root);
    var s' := StripSchema(s);
    StrippedNode(s);
    var k := s.keywords;
    var k' := s'.keywords;
    var top := RootRank(root);
    StripKeepsEvaluable(root, ranks, rank, s);
    StripKeepsDefs(root);
    ChildrenWithinRank(root, ranks, s, rank);
    ChildrenWithinRank(root', ranks, s', rank);
    PartsAreSmaller(v);
    if v.Obj? && k.propertyNames.Some? {
      forall m | 0 <= m < |v.members|
        ensures (KeyIsSmaller(v, m);
                 SameAnswer(root, ranks, rank, k.propertyNames.value, Str(v.members[m].0), o))
      {
        KeyIsSmaller(v, m);
        HoldsStripped(root, ranks, rank, k.propertyNames.value, Str(v.members[m].0), o);
      }
    }
  }

  // Stripping changes neither the names of `properties` nor the Patterns of
  // `patternProperties`, so `additionalProperties` governs the same members.
  lemma SameGoverning(s: Schema, key: string, o: Oracles)
    requires s.Node?
    ensures StripSchema(s).Node?
    ensures IsAdditional(StripSchema(s).keywords, key, o) <==> IsAdditional(s.keywords, key, o)
  {
    SameNamed(s, key);
    SameMatched(s, key, o);
  }

  lemma {:fuel StripSchema, 0, 1} {:isolate_assertions} SameNamed(s: Schema, key: string)
    requires s.Node?
    ensures StripSchema(s).Node?
    ensures NamedByProperties(StripSchema(s).keywords, key) <==> NamedByProperties(s.keywords, key)
  {
    StrippedNode(s);
    var k := s.keywords;
    var k' := StripSchema(s).keywords;
    if NamedByProperties(k', key) {
      var p :| 0 <= p < |k'.properties.value| && k'.properties.value[p].0 == key;
      StrippedEntryAt(s, k.properties.value, p);
      assert k.properties.value[p].0 == key;
    }
    if NamedByProperties(k, key) {
      var p :| 0 <= p < |k.properties.value| && k.properties.value[p].0 == key;
      StrippedEntryAt(s, k.properties.value, p);
      assert k'.properties.value[p].0 == key;
    }
  }

  lemma {:fuel StripSchema, 0, 1} {:isolate_assertions} SameMatched(s: Schema, key: string, o: Oracles)
    requires s.Node?
    ensures StripSchema(s).Node?
    ensures MatchedByPatternProperties(StripSchema(s).keywords, key, o)
       <==> MatchedByPatternProperties(s.keywords, key, o)
  {
    StrippedNode(s);
    var k := s.keywords;
    var k' := StripSchema(s).keywords;
    if MatchedByPatternProperties(k', key, o) {
      var p :| 0 <= p < |k'.patternProperties.value| && Matches(o, k'.patternProperties.value[p].0, key);
      StrippedEntryAt(s, k.patternProperties.value, p);
      assert Matches(o, k.patternProperties.value[p].0, key);
    }
    if MatchedByPatternProperties(k, key, o) {
      var p :| 0 <= p < |k.patternProperties.value| && Matches(o, k.patternProperties.value[p].0, key);
      StrippedEntryAt(s, k.patternProperties.value, p);
      assert Matches(o, k'.patternProperties.value[p].0, key);
    }
  }

  // Kernel theorem K8 (Requirements 37.8 and 26.11, and the last clause of
  // 3.9). Adding, changing, or removing an annotation keyword or an `x-`
  // keyword anywhere in a schema document changes the set of values it accepts
  // in no way: the document accepts exactly what the stripped document accepts.
  //
  // Mutation register (verification/mutations.toml, K8). A code mutation, `StripSchema` also setting
  // `format` to `None`, makes `StrippedNode` fail, on which this lemma
  // rests. A statement mutation, dropping `requires Guarded(root)`, makes this
  // lemma fail: `Valid` is not defined without it.
  lemma AnnotationsNeutral(root: Root, v: Json, o: Oracles)
    requires Guarded(root)
    ensures Guarded(Strip(root))
    ensures Valid.Valid(root, v, o) <==> Valid.Valid(Strip(root), v, o)
  {
    StripKeepsGuard(root);
    RootIsWithinRank(root, Ranks(root));
    HoldsStripped(root, Ranks(root), RootRank(root), root.schema, v, o);
  }

  // Two documents that differ only in annotations accept the same values.
  lemma EqualStripsAcceptTheSame(a: Root, b: Root, v: Json, o: Oracles)
    requires Guarded(a) && Guarded(b)
    requires Strip(a) == Strip(b)
    ensures Valid.Valid(a, v, o) <==> Valid.Valid(b, v, o)
  {
    AnnotationsNeutral(a, v, o);
    AnnotationsNeutral(b, v, o);
  }

  // ---------------------------------------------------------------------
  // One total order on Kernel values
  // ---------------------------------------------------------------------

  // The order `Canon` sorts by: first by the type of the value (null, boolean,
  // number, string, array, object), then by the value. `false` comes before
  // `true`, numbers go by Number_Value, strings by Unicode scalar value, and
  // arrays and objects by their first difference, a proper prefix first. A
  // member of an object goes by its key and then by its value. Nothing here
  // asks Python to compare anything.

  function Kind(v: Json): nat
  {
    match v
    case Null => 0
    case Bool(_) => 1
    case Num(_) => 2
    case Str(_) => 3
    case Arr(_) => 4
    case Obj(_) => 5
  }

  predicate Less(a: Json, b: Json)
    decreases a, 1
  {
    if Kind(a) != Kind(b) then Kind(a) < Kind(b)
    else
      match a
      case Null => false
      case Bool(x) => !x && b.b
      case Num(x) => x < b.n
      case Str(x) => StrLess(x, b.s)
      case Arr(xs) => ItemsLess(a, xs, b.items, 0)
      case Obj(ms) => MembersLess(a, ms, b.members, 0)
  } by method {
    if Kind(a) != Kind(b) {
      return Kind(a) < Kind(b);
    }
    match a {
      case Null =>
        return false;
      case Bool(x) =>
        return !x && b.b;
      case Num(x) =>
        return x < b.n;
      case Str(x) =>
        return StrLess(x, b.s);
      case Arr(xs) =>
        var ys := b.items;
        var j := 0;
        while j < |xs| && j < |ys| && xs[j] == ys[j]
          invariant 0 <= j <= |xs| && j <= |ys|
          invariant ItemsLess(a, xs, ys, 0) == ItemsLess(a, xs, ys, j)
        {
          j := j + 1;
        }
        if j == |xs| {
          return j < |ys|;
        }
        if j == |ys| {
          return false;
        }
        return Less(xs[j], ys[j]);
      case Obj(ms) =>
        var ys := b.members;
        var j := 0;
        while j < |ms| && j < |ys| && ms[j] == ys[j]
          invariant 0 <= j <= |ms| && j <= |ys|
          invariant MembersLess(a, ms, ys, 0) == MembersLess(a, ms, ys, j)
        {
          j := j + 1;
        }
        if j == |ms| {
          return j < |ys|;
        }
        if j == |ys| {
          return false;
        }
        if ms[j].0 != ys[j].0 {
          return StrLess(ms[j].0, ys[j].0);
        }
        return Less(ms[j].1, ys[j].1);
    }
  }

  // The two lists agree before position `i`; which comes first from there.
  // `owner` is the value that holds `xs`; it is there for termination only.
  ghost predicate ItemsLess(owner: Json, xs: seq<Json>, ys: seq<Json>, i: nat)
    requires i <= |xs| && i <= |ys|
    requires forall j | 0 <= j < |xs| :: xs[j] < owner
    decreases owner, 0, |xs| - i
  {
    if i == |xs| then i < |ys|
    else if i == |ys| then false
    else if xs[i] == ys[i] then ItemsLess(owner, xs, ys, i + 1)
    else Less(xs[i], ys[i])
  }

  // One member of an object before another: by key, then by value.
  ghost predicate MemberLess(owner: Json, x: (string, Json), y: (string, Json))
    requires x.1 < owner
    decreases owner, 0, 0
  {
    if x.0 != y.0 then StrLess(x.0, y.0) else Less(x.1, y.1)
  }

  ghost predicate MembersLess(owner: Json, xs: seq<(string, Json)>, ys: seq<(string, Json)>, i: nat)
    requires i <= |xs| && i <= |ys|
    requires forall j | 0 <= j < |xs| :: xs[j].1 < owner
    decreases owner, 0, |xs| - i + 1
  {
    if i == |xs| then i < |ys|
    else if i == |ys| then false
    else if xs[i] == ys[i] then MembersLess(owner, xs, ys, i + 1)
    else MemberLess(owner, xs[i], ys[i])
  }

  // No value comes before itself.
  lemma LessIrreflexive(a: Json)
    ensures !Less(a, a)
  {
    match a
    case Str(x) => StrLessIrreflexive(x);
    case Arr(xs) => ItemsIrreflexive(a, xs, 0);
    case Obj(ms) => MembersIrreflexive(a, ms, 0);
    case _ =>
  }

  lemma ItemsIrreflexive(owner: Json, xs: seq<Json>, i: nat)
    requires i <= |xs|
    requires forall j | 0 <= j < |xs| :: xs[j] < owner
    ensures !ItemsLess(owner, xs, xs, i)
    decreases |xs| - i
  {
    if i < |xs| {
      ItemsIrreflexive(owner, xs, i + 1);
    }
  }

  lemma MembersIrreflexive(owner: Json, xs: seq<(string, Json)>, i: nat)
    requires i <= |xs|
    requires forall j | 0 <= j < |xs| :: xs[j].1 < owner
    ensures !MembersLess(owner, xs, xs, i)
    decreases |xs| - i
  {
    if i < |xs| {
      MembersIrreflexive(owner, xs, i + 1);
    }
  }

  // Of two different values, one comes before the other.
  lemma LessTotal(a: Json, b: Json)
    ensures a == b || Less(a, b) || Less(b, a)
    decreases a, 1
  {
    if Kind(a) == Kind(b) {
      match a
      case Str(x) => StrLessTotal(x, b.s);
      case Arr(xs) => ItemsTotal(a, b, xs, b.items, 0);
      case Obj(ms) => MembersTotal(a, b, ms, b.members, 0);
      case _ =>
    }
  }

  lemma ItemsTotal(oa: Json, ob: Json, xs: seq<Json>, ys: seq<Json>, i: nat)
    requires i <= |xs| && i <= |ys| && xs[..i] == ys[..i]
    requires forall j | 0 <= j < |xs| :: xs[j] < oa
    requires forall j | 0 <= j < |ys| :: ys[j] < ob
    ensures xs == ys || ItemsLess(oa, xs, ys, i) || ItemsLess(ob, ys, xs, i)
    decreases oa, 0, |xs| - i
  {
    if i == |xs| || i == |ys| {
      if i == |xs| && i == |ys| {
        assert xs == xs[..i] && ys == ys[..i];
      }
    } else if xs[i] == ys[i] {
      assert xs[..i + 1] == xs[..i] + [xs[i]] && ys[..i + 1] == ys[..i] + [ys[i]];
      ItemsTotal(oa, ob, xs, ys, i + 1);
    } else {
      LessTotal(xs[i], ys[i]);
    }
  }

  lemma MembersTotal(oa: Json, ob: Json, xs: seq<(string, Json)>, ys: seq<(string, Json)>, i: nat)
    requires i <= |xs| && i <= |ys| && xs[..i] == ys[..i]
    requires forall j | 0 <= j < |xs| :: xs[j].1 < oa
    requires forall j | 0 <= j < |ys| :: ys[j].1 < ob
    ensures xs == ys || MembersLess(oa, xs, ys, i) || MembersLess(ob, ys, xs, i)
    decreases oa, 0, |xs| - i
  {
    if i == |xs| || i == |ys| {
      if i == |xs| && i == |ys| {
        assert xs == xs[..i] && ys == ys[..i];
      }
    } else if xs[i] == ys[i] {
      assert xs[..i + 1] == xs[..i] + [xs[i]] && ys[..i + 1] == ys[..i] + [ys[i]];
      MembersTotal(oa, ob, xs, ys, i + 1);
    } else if xs[i].0 != ys[i].0 {
      StrLessTotal(xs[i].0, ys[i].0);
    } else {
      LessTotal(xs[i].1, ys[i].1);
    }
  }

  // Before, and before again, is before.
  lemma LessTransitive(a: Json, b: Json, c: Json)
    requires Less(a, b) && Less(b, c)
    ensures Less(a, c)
    decreases a, 1
  {
    if Kind(a) == Kind(b) && Kind(b) == Kind(c) {
      match a
      case Str(x) => StrLessTransitive(x, b.s, c.s);
      case Arr(xs) => ItemsTransitive(a, b, c, xs, b.items, c.items, 0);
      case Obj(ms) => MembersTransitive(a, b, c, ms, b.members, c.members, 0);
      case _ =>
    }
  }

  lemma ItemsTransitive(oa: Json, ob: Json, oc: Json, xs: seq<Json>, ys: seq<Json>, zs: seq<Json>, i: nat)
    requires i <= |xs| && i <= |ys| && i <= |zs|
    requires forall j | 0 <= j < |xs| :: xs[j] < oa
    requires forall j | 0 <= j < |ys| :: ys[j] < ob
    requires forall j | 0 <= j < |zs| :: zs[j] < oc
    requires ItemsLess(oa, xs, ys, i) && ItemsLess(ob, ys, zs, i)
    ensures ItemsLess(oa, xs, zs, i)
    decreases oa, 0, |xs| - i
  {
    if i < |xs| {
      assert i < |ys| && i < |zs|;
      if xs[i] == ys[i] && ys[i] == zs[i] {
        ItemsTransitive(oa, ob, oc, xs, ys, zs, i + 1);
      } else {
        // The first difference of `xs` and `zs` is here, and it goes the same way.
        if xs[i] != ys[i] && ys[i] != zs[i] {
          LessTransitive(xs[i], ys[i], zs[i]);
        }
        assert Less(xs[i], zs[i]);
        LessIrreflexive(xs[i]);
      }
    }
  }

  lemma MemberTransitive(oa: Json, ob: Json, x: (string, Json), y: (string, Json), z: (string, Json))
    requires x.1 < oa && y.1 < ob
    requires MemberLess(oa, x, y) && MemberLess(ob, y, z)
    ensures MemberLess(oa, x, z) && x != z
    decreases oa, 0, 0
  {
    if x.0 != y.0 && y.0 != z.0 {
      StrLessTransitive(x.0, y.0, z.0);
      StrLessIrreflexive(x.0);
    } else if x.0 == y.0 && y.0 == z.0 {
      LessTransitive(x.1, y.1, z.1);
      LessIrreflexive(x.1);
    } else {
      StrLessIrreflexive(x.0);
    }
  }

  lemma MembersTransitive(oa: Json, ob: Json, oc: Json, xs: seq<(string, Json)>, ys: seq<(string, Json)>,
                          zs: seq<(string, Json)>, i: nat)
    requires i <= |xs| && i <= |ys| && i <= |zs|
    requires forall j | 0 <= j < |xs| :: xs[j].1 < oa
    requires forall j | 0 <= j < |ys| :: ys[j].1 < ob
    requires forall j | 0 <= j < |zs| :: zs[j].1 < oc
    requires MembersLess(oa, xs, ys, i) && MembersLess(ob, ys, zs, i)
    ensures MembersLess(oa, xs, zs, i)
    decreases oa, 0, |xs| - i + 1
  {
    if i < |xs| {
      assert i < |ys| && i < |zs|;
      if xs[i] == ys[i] && ys[i] == zs[i] {
        MembersTransitive(oa, ob, oc, xs, ys, zs, i + 1);
      } else if xs[i] == ys[i] {
        assert MemberLess(oa, xs[i], zs[i]);
      } else if ys[i] == zs[i] {
        assert MemberLess(oa, xs[i], zs[i]);
      } else {
        MemberTransitive(oa, ob, xs[i], ys[i], zs[i]);
      }
    }
  }

  // ---------------------------------------------------------------------
  // Sorting a list and removing its duplicates
  // ---------------------------------------------------------------------

  // `less` is a strict total order: no member before itself, before and before
  // again is before, and of two different members one is before the other.
  ghost predicate StrictTotal<T(!new)>(less: (T, T) -> bool)
  {
    && (forall a :: !less(a, a))
    && (forall a, b, c :: less(a, b) && less(b, c) ==> less(a, c))
    && (forall a, b :: a == b || less(a, b) || less(b, a))
  }

  lemma NamesAreOrdered()
    ensures StrictTotal<string>(StrLess)
  {
    forall a: string
      ensures !StrLess(a, a)
    {
      StrLessIrreflexive(a);
    }
    forall a: string, b: string, c: string | StrLess(a, b) && StrLess(b, c)
      ensures StrLess(a, c)
    {
      StrLessTransitive(a, b, c);
    }
    forall a: string, b: string
      ensures a == b || StrLess(a, b) || StrLess(b, a)
    {
      StrLessTotal(a, b);
    }
  }

  lemma ValuesAreOrdered()
    ensures StrictTotal<Json>(Less)
  {
    forall a: Json
      ensures !Less(a, a)
    {
      LessIrreflexive(a);
    }
    forall a: Json, b: Json, c: Json | Less(a, b) && Less(b, c)
      ensures Less(a, c)
    {
      LessTransitive(a, b, c);
    }
    forall a: Json, b: Json
      ensures a == b || Less(a, b) || Less(b, a)
    {
      LessTotal(a, b);
    }
  }

  // Every member before every later one.
  ghost predicate Sorted<T>(less: (T, T) -> bool, s: seq<T>)
  {
    forall i, j | 0 <= i < j < |s| :: less(s[i], s[j])
  }

  // `s` with `x` put before the first member it comes before, or `s` itself
  // when it holds `x` at or before that place.
  function Insert<T(==)>(less: (T, T) -> bool, x: T, s: seq<T>): seq<T>
  {
    if |s| == 0 then [x]
    else if x == s[0] then s
    else if less(x, s[0]) then [x] + s
    else [s[0]] + Insert(less, x, s[1..])
  } by method {
    var j := 0;
    assert s[..0] + Insert(less, x, s[0..]) == Insert(less, x, s) by {
      assert s[0..] == s && s[..0] == [];
    }
    while j < |s| && x != s[j] && !less(x, s[j])
      invariant 0 <= j <= |s|
      invariant Insert(less, x, s) == s[..j] + Insert(less, x, s[j..])
    {
      ghost var rest := s[j..];
      assert |rest| > 0 && rest[0] == s[j];
      assert Insert(less, x, rest) == [s[j]] + Insert(less, x, rest[1..]);
      assert rest[1..] == s[j + 1..];
      assert s[..j + 1] == s[..j] + [s[j]];
      assert s[..j] + ([s[j]] + Insert(less, x, s[j + 1..])) == (s[..j] + [s[j]]) + Insert(less, x, s[j + 1..]);
      j := j + 1;
    }
    ghost var rest := s[j..];
    if j < |s| && x == s[j] {
      assert rest[0] == x && Insert(less, x, rest) == rest;
      assert s[..j] + s[j..] == s;
      return s;
    }
    assert |rest| == 0 || (rest[0] == s[j] && x != rest[0] && less(x, rest[0]));
    assert Insert(less, x, rest) == [x] + rest;
    assert s[..j] + [x] + rest == s[..j] + ([x] + rest);
    return s[..j] + [x] + s[j..];
  }

  // The members of `xs`, each once, in the order `less`.
  function SortDedup<T(==)>(less: (T, T) -> bool, xs: seq<T>): seq<T>
    decreases |xs|
  {
    if |xs| == 0 then [] else Insert(less, xs[|xs| - 1], SortDedup(less, xs[..|xs| - 1]))
  } by method {
    var r: seq<T> := [];
    for i := 0 to |xs|
      invariant r == SortDedup(less, xs[..i])
    {
      assert xs[..i + 1][..i] == xs[..i];
      r := Insert(less, xs[i], r);
    }
    assert xs[..|xs|] == xs;
    return r;
  }

  lemma InsertMembers<T>(less: (T, T) -> bool, x: T, s: seq<T>)
    ensures forall y :: y in Insert(less, x, s) <==> y == x || y in s
  {
    if |s| != 0 && x != s[0] && !less(x, s[0]) {
      InsertMembers(less, x, s[1..]);
      assert s == [s[0]] + s[1..];
    }
  }

  lemma InsertSorted<T(!new)>(less: (T, T) -> bool, x: T, s: seq<T>)
    requires StrictTotal(less) && Sorted(less, s)
    ensures Sorted(less, Insert(less, x, s))
  {
    if |s| == 0 || x == s[0] {
    } else if less(x, s[0]) {
      var r := [x] + s;
      forall i, j | 0 <= i < j < |r|
        ensures less(r[i], r[j])
      {
        if i == 0 && j > 1 {
          assert less(x, s[0]) && less(s[0], s[j - 1]);
        }
      }
    } else {
      var tail := Insert(less, x, s[1..]);
      InsertSorted(less, x, s[1..]);
      InsertMembers(less, x, s[1..]);
      var r := [s[0]] + tail;
      forall i, j | 0 <= i < j < |r|
        ensures less(r[i], r[j])
      {
        if i == 0 {
          assert tail[j - 1] in tail;
          if tail[j - 1] == x {
            assert x == s[0] || less(x, s[0]) || less(s[0], x);
          } else {
            var m :| 0 <= m < |s[1..]| && s[1..][m] == tail[j - 1];
            assert less(s[0], s[m + 1]);
          }
        } else {
          assert less(tail[i - 1], tail[j - 1]);
        }
      }
    }
  }

  lemma SortMembers<T>(less: (T, T) -> bool, xs: seq<T>)
    ensures forall y :: y in SortDedup(less, xs) <==> y in xs
    decreases |xs|
  {
    if |xs| != 0 {
      var front := xs[..|xs| - 1];
      SortMembers(less, front);
      InsertMembers(less, xs[|xs| - 1], SortDedup(less, front));
      assert xs == front + [xs[|xs| - 1]];
    }
  }

  lemma SortSorted<T(!new)>(less: (T, T) -> bool, xs: seq<T>)
    requires StrictTotal(less)
    ensures Sorted(less, SortDedup(less, xs))
    decreases |xs|
  {
    if |xs| != 0 {
      SortSorted(less, xs[..|xs| - 1]);
      InsertSorted(less, xs[|xs| - 1], SortDedup(less, xs[..|xs| - 1]));
    }
  }

  // Two sorted lists with the same members are one list.
  lemma SortedIsUnique<T(!new)>(less: (T, T) -> bool, a: seq<T>, b: seq<T>)
    requires StrictTotal(less) && Sorted(less, a) && Sorted(less, b)
    requires forall y :: y in a <==> y in b
    ensures a == b
    decreases |a|
  {
    if |a| == 0 {
      if |b| != 0 {
        assert b[0] in b;
      }
    } else {
      assert a[0] in a;
      assert |b| != 0;
      assert b[0] in b;
      var i :| 0 <= i < |b| && b[i] == a[0];
      var j :| 0 <= j < |a| && a[j] == b[0];
      if i != 0 && j != 0 {
        assert less(b[0], b[i]) && less(a[0], a[j]);
        assert less(a[0], a[0]);
      } else if i != 0 {
        assert less(b[0], b[i]);
      } else if j != 0 {
        assert less(a[0], a[j]);
      }
      assert a[0] == b[0];
      forall y
        ensures y in a[1..] <==> y in b[1..]
      {
        if y in a[1..] {
          var m :| 0 <= m < |a[1..]| && a[1..][m] == y;
          assert less(a[0], a[m + 1]);
          assert y in a && y != b[0];
          var n :| 0 <= n < |b| && b[n] == y;
          assert b[1..][n - 1] == y;
        }
        if y in b[1..] {
          var m :| 0 <= m < |b[1..]| && b[1..][m] == y;
          assert less(b[0], b[m + 1]);
          assert y in b && y != a[0];
          var n :| 0 <= n < |a| && a[n] == y;
          assert a[1..][n - 1] == y;
        }
      }
      SortedIsUnique(less, a[1..], b[1..]);
      assert a == [a[0]] + a[1..] && b == [b[0]] + b[1..];
    }
  }

  // The helper lemma of K7. Sorting and removing duplicates does not change
  // which members a list has, and two lists with the same members sort to the
  // same list.
  lemma SortGoesByMembers<T(!new)>(less: (T, T) -> bool, xs: seq<T>, ys: seq<T>)
    requires StrictTotal(less)
    ensures forall y :: y in SortDedup(less, xs) <==> y in xs
    ensures (forall y :: y in xs <==> y in ys) <==> SortDedup(less, xs) == SortDedup(less, ys)
  {
    SortMembers(less, xs);
    SortMembers(less, ys);
    SortSorted(less, xs);
    SortSorted(less, ys);
    if forall y :: y in xs <==> y in ys {
      SortedIsUnique(less, SortDedup(less, xs), SortDedup(less, ys));
    }
  }

  // A sorted list is already what sorting it gives.
  lemma SortKeepsSorted<T(!new)>(less: (T, T) -> bool, s: seq<T>)
    requires StrictTotal(less) && Sorted(less, s)
    ensures SortDedup(less, s) == s
  {
    SortMembers(less, s);
    SortSorted(less, s);
    SortedIsUnique(less, SortDedup(less, s), s);
  }

  lemma SortIsIdempotent<T(!new)>(less: (T, T) -> bool, xs: seq<T>)
    requires StrictTotal(less)
    ensures SortDedup(less, SortDedup(less, xs)) == SortDedup(less, xs)
  {
    SortSorted(less, xs);
    SortKeepsSorted(less, SortDedup(less, xs));
  }

  lemma SortedHasNoDuplicates<T(!new)>(less: (T, T) -> bool, s: seq<T>)
    requires StrictTotal(less) && Sorted(less, s)
    ensures NoDuplicates(s)
  {
    forall i, j | 0 <= i < j < |s|
      ensures s[i] != s[j]
    {
      assert less(s[i], s[j]);
    }
  }

  // The four lists as `Canon` writes them.
  function SortNames(names: seq<string>): seq<string>
  {
    SortDedup(StrLess, names)
  }

  function SortValues(values: seq<Json>): seq<Json>
  {
    SortDedup(Less, values)
  }

  // Each list of `dependentRequired` sorted, under the key it had.
  function SortEach(entries: seq<(string, seq<string>)>): (sorted: seq<(string, seq<string>)>)
    ensures |sorted| == |entries|
  {
    seq(|entries|, i requires 0 <= i < |entries| => (entries[i].0, SortNames(entries[i].1)))
  }

  // ---------------------------------------------------------------------
  // Canon
  // ---------------------------------------------------------------------

  // The two entries of the annotation field that the equality of Requirement 2
  // criterion 7 leaves out.
  const Skipped: set<string> := {"$schema", "x-provenance"}

  // What `Canon` does to the fields of a schema object that hold no subschema:
  // the four lists sorted with duplicates removed, and the annotation field
  // without the two entries.
  function CanonPlain(k: Keywords): Keywords
  {
    k.(annotations := k.annotations - Skipped,
       type_ := if k.type_.Some? then Some(SortNames(k.type_.value)) else None,
       required := if k.required.Some? then Some(SortNames(k.required.value)) else None,
       enum := if k.enum.Some? then Some(SortValues(k.enum.value)) else None,
       dependentRequired := if k.dependentRequired.Some? then Some(SortEach(k.dependentRequired.value)) else None)
  }

  // The fields `CanonPlain` writes.
  function Lists(k: Keywords): (Option<seq<string>>, Option<seq<string>>, Option<seq<Json>>,
                                Option<seq<(string, seq<string>)>>, map<string, Json>)
  {
    (k.type_, k.required, k.enum, k.dependentRequired, k.annotations)
  }

  // The other fields that hold no subschema.
  function Scalars(k: Keywords): (Option<Json>, Option<string>, Option<Pattern>,
                                  (Option<real>, Option<real>, Option<real>, Option<real>),
                                  (Option<int>, Option<int>, Option<int>, Option<int>, Option<int>, Option<int>),
                                  Option<bool>, Option<string>)
  {
    (k.const_, k.format, k.pattern,
     (k.minimum, k.maximum, k.exclusiveMinimum, k.exclusiveMaximum),
     (k.minLength, k.maxLength, k.minItems, k.maxItems, k.minProperties, k.maxProperties),
     k.uniqueItems, k.ref)
  }

  // The two lists read as sets.
  ghost predicate SameMembers<T(!new)>(a: seq<T>, b: seq<T>)
  {
    forall y :: y in a <==> y in b
  }

  ghost predicate SameList<T(!new)>(a: Option<seq<T>>, b: Option<seq<T>>)
  {
    a.Some? == b.Some? && (a.Some? ==> SameMembers(a.value, b.value))
  }

  // The same keys, each with the same list read as a set.
  ghost predicate SameDependent(a: Option<seq<(string, seq<string>)>>, b: Option<seq<(string, seq<string>)>>)
  {
    a.Some? == b.Some?
    && (a.Some? ==>
          |a.value| == |b.value|
          && forall i | 0 <= i < |a.value| :: a.value[i].0 == b.value[i].0 && SameMembers(a.value[i].1, b.value[i].1))
  }

  // The equality of Requirement 2 criterion 7 on the fields of one schema
  // object that hold no subschema: `required`, `enum`, `type` and each list of
  // `dependentRequired` as sets, the annotation field without `$schema` and
  // `x-provenance`, every other field equal.
  ghost predicate SamePlain(k: Keywords, j: Keywords)
  {
    && SameList(k.type_, j.type_)
    && SameList(k.required, j.required)
    && SameList(k.enum, j.enum)
    && SameDependent(k.dependentRequired, j.dependentRequired)
    && k.annotations - Skipped == j.annotations - Skipped
    && Scalars(k) == Scalars(j)
  }

  lemma PlainIsSame(k: Keywords)
    ensures SamePlain(k, CanonPlain(k))
  {
    if k.type_.Some? {
      SortMembers(StrLess, k.type_.value);
    }
    if k.required.Some? {
      SortMembers(StrLess, k.required.value);
    }
    if k.enum.Some? {
      SortMembers(Less, k.enum.value);
    }
    if k.dependentRequired.Some? {
      forall i | 0 <= i < |k.dependentRequired.value|
        ensures SameMembers(k.dependentRequired.value[i].1, SortNames(k.dependentRequired.value[i].1))
      {
        SortMembers(StrLess, k.dependentRequired.value[i].1);
      }
    }
    assert (k.annotations - Skipped) - Skipped == k.annotations - Skipped;
  }

  // Two schema objects are equal on these fields, in the sense above, exactly
  // when `CanonPlain` gives them the same fields.
  lemma PlainGoesBySame(k: Keywords, j: Keywords)
    ensures SamePlain(k, j) <==> Lists(CanonPlain(k)) == Lists(CanonPlain(j)) && Scalars(k) == Scalars(j)
  {
    NamesAreOrdered();
    ValuesAreOrdered();
    if k.type_.Some? && j.type_.Some? {
      SortGoesByMembers(StrLess, k.type_.value, j.type_.value);
    }
    if k.required.Some? && j.required.Some? {
      SortGoesByMembers(StrLess, k.required.value, j.required.value);
    }
    if k.enum.Some? && j.enum.Some? {
      SortGoesByMembers(Less, k.enum.value, j.enum.value);
    }
    if k.dependentRequired.Some? && j.dependentRequired.Some? {
      EachGoesBySame(k.dependentRequired.value, j.dependentRequired.value);
    }
    assert SameList(k.type_, j.type_) <==> CanonPlain(k).type_ == CanonPlain(j).type_;
    assert SameList(k.required, j.required) <==> CanonPlain(k).required == CanonPlain(j).required;
    assert SameList(k.enum, j.enum) <==> CanonPlain(k).enum == CanonPlain(j).enum;
    assert SameDependent(k.dependentRequired, j.dependentRequired)
      <==> CanonPlain(k).dependentRequired == CanonPlain(j).dependentRequired;
  }

  lemma EachGoesBySame(a: seq<(string, seq<string>)>, b: seq<(string, seq<string>)>)
    ensures SameDependent(Some(a), Some(b)) <==> SortEach(a) == SortEach(b)
  {
    NamesAreOrdered();
    if |a| == |b| {
      forall i | 0 <= i < |a|
        ensures SameMembers(a[i].1, b[i].1) <==> SortNames(a[i].1) == SortNames(b[i].1)
      {
        SortGoesByMembers(StrLess, a[i].1, b[i].1);
      }
      if SortEach(a) == SortEach(b) {
        forall i | 0 <= i < |a|
          ensures a[i].0 == b[i].0 && SameMembers(a[i].1, b[i].1)
        {
          assert SortEach(a)[i] == SortEach(b)[i];
        }
      }
    }
  }

  // `CanonPlain` changes nothing in what it wrote.
  lemma PlainIsFixed(k: Keywords, once: Keywords)
    requires Lists(once) == Lists(CanonPlain(k))
    ensures Lists(CanonPlain(once)) == Lists(once)
  {
    NamesAreOrdered();
    ValuesAreOrdered();
    if k.type_.Some? {
      SortIsIdempotent(StrLess, k.type_.value);
    }
    if k.required.Some? {
      SortIsIdempotent(StrLess, k.required.value);
    }
    if k.enum.Some? {
      SortIsIdempotent(Less, k.enum.value);
    }
    if k.dependentRequired.Some? {
      var entries := k.dependentRequired.value;
      forall i | 0 <= i < |entries|
        ensures SortNames(SortNames(entries[i].1)) == SortNames(entries[i].1)
      {
        SortIsIdempotent(StrLess, entries[i].1);
      }
      assert SortEach(SortEach(entries)) == SortEach(entries);
    }
    assert (k.annotations - Skipped) - Skipped == k.annotations - Skipped;
  }

  // What well-formedness asks of the fields `CanonPlain` writes still holds.
  lemma PlainKeepsWellFormed(k: Keywords)
    requires KeywordsWellFormed(k)
    ensures var p := CanonPlain(k);
            && (p.type_.Some? ==> |p.type_.value| > 0 && AllTypeNames(p.type_.value) && NoDuplicates(p.type_.value))
            && (p.required.Some? ==> NoDuplicates(p.required.value))
            && (p.dependentRequired.Some? ==>
                  Names(p.dependentRequired.value) == Names(k.dependentRequired.value)
                  && DependentListsUnique(p.dependentRequired.value))
            && (p.enum.Some? ==> AllValuesWellFormed(p.enum.value))
            && (forall name | name in p.annotations :: WellFormed(p.annotations[name]))
  {
    NamesAreOrdered();
    ValuesAreOrdered();
    if k.type_.Some? {
      var xs := k.type_.value;
      var sorted := SortNames(xs);
      SortMembers(StrLess, xs);
      SortSorted(StrLess, xs);
      SortedHasNoDuplicates(StrLess, sorted);
      assert xs[0] in xs && xs[0] in sorted;
      forall i | 0 <= i < |sorted|
        ensures IsTypeName(sorted[i])
      {
        assert sorted[i] in sorted && sorted[i] in xs;
      }
    }
    if k.required.Some? {
      SortSorted(StrLess, k.required.value);
      SortedHasNoDuplicates(StrLess, SortNames(k.required.value));
    }
    if k.dependentRequired.Some? {
      var entries := k.dependentRequired.value;
      forall i | 0 <= i < |entries|
        ensures NoDuplicates(SortEach(entries)[i].1)
      {
        SortSorted(StrLess, entries[i].1);
        SortedHasNoDuplicates(StrLess, SortNames(entries[i].1));
      }
      assert Names(SortEach(entries)) == Names(entries);
    }
    if k.enum.Some? {
      var xs := k.enum.value;
      var sorted := SortValues(xs);
      SortMembers(Less, xs);
      forall i | 0 <= i < |sorted|
        ensures WellFormed(sorted[i])
      {
        assert sorted[i] in sorted && sorted[i] in xs;
      }
    }
  }

  // One of `a` has the type of `v`, so one of `b` has: they have the same
  // members.
  lemma TypeByMembers(a: seq<string>, b: seq<string>, v: Json)
    requires SameMembers(a, b)
    requires exists i :: 0 <= i < |a| && HasType(v, a[i])
    ensures exists i :: 0 <= i < |b| && HasType(v, b[i])
  {
    var i :| 0 <= i < |a| && HasType(v, a[i]);
    assert a[i] in a && a[i] in b;
    var m :| 0 <= m < |b| && b[m] == a[i];
    assert HasType(v, b[m]);
  }

  lemma EnumByMembers(a: seq<Json>, b: seq<Json>, v: Json)
    requires SameMembers(a, b)
    requires exists i :: 0 <= i < |a| && a[i] == v
    ensures exists i :: 0 <= i < |b| && b[i] == v
  {
    var i :| 0 <= i < |a| && a[i] == v;
    assert a[i] in a && a[i] in b;
    var m :| 0 <= m < |b| && b[m] == a[i];
  }

  lemma RequiredByMembers(a: seq<string>, b: seq<string>, members: seq<(string, Json)>)
    requires SameMembers(a, b)
    requires forall i :: 0 <= i < |a| ==> HasKey(members, a[i])
    ensures forall i :: 0 <= i < |b| ==> HasKey(members, b[i])
  {
    forall i | 0 <= i < |b|
      ensures HasKey(members, b[i])
    {
      assert b[i] in b && b[i] in a;
      var m :| 0 <= m < |a| && a[m] == b[i];
    }
  }

  // `Valid` reads the four lists only through their members, and never reads
  // the annotation field: two schema objects equal in the sense above say the
  // same of a value through every keyword that needs no subschema.
  lemma SamePlainSameAnswer(k: Keywords, j: Keywords, kw: Keyword, v: Json, o: Oracles)
    requires SamePlain(k, j) && NeedsNoSubschema(kw)
    ensures ValueKeywordHolds(k, kw, v, o) <==> ValueKeywordHolds(j, kw, v, o)
  {
    match kw {
      case KType =>
        if k.type_.Some? {
          var a, b := k.type_.value, j.type_.value;
          if exists i :: 0 <= i < |a| && HasType(v, a[i]) {
            TypeByMembers(a, b, v);
          }
          if exists i :: 0 <= i < |b| && HasType(v, b[i]) {
            TypeByMembers(b, a, v);
          }
        }
      case KEnum =>
        if k.enum.Some? {
          var a, b := k.enum.value, j.enum.value;
          if exists i :: 0 <= i < |a| && a[i] == v {
            EnumByMembers(a, b, v);
          }
          if exists i :: 0 <= i < |b| && b[i] == v {
            EnumByMembers(b, a, v);
          }
        }
      case KRequired =>
        if v.Obj? && k.required.Some? {
          var a, b := k.required.value, j.required.value;
          if forall i :: 0 <= i < |a| ==> HasKey(v.members, a[i]) {
            RequiredByMembers(a, b, v.members);
          }
          if forall i :: 0 <= i < |b| ==> HasKey(v.members, b[i]) {
            RequiredByMembers(b, a, v.members);
          }
        }
      case KDependentRequired =>
        if v.Obj? && k.dependentRequired.Some? {
          var a, b := k.dependentRequired.value, j.dependentRequired.value;
          if ValueKeywordHolds(k, kw, v, o) {
            forall d | 0 <= d < |b| && HasKey(v.members, b[d].0)
              ensures forall i :: 0 <= i < |b[d].1| ==> HasKey(v.members, b[d].1[i])
            {
              RequiredByMembers(a[d].1, b[d].1, v.members);
            }
          }
          if ValueKeywordHolds(j, kw, v, o) {
            forall d | 0 <= d < |a| && HasKey(v.members, a[d].0)
              ensures forall i :: 0 <= i < |a[d].1| ==> HasKey(v.members, a[d].1[i])
            {
              RequiredByMembers(b[d].1, a[d].1, v.members);
            }
          }
        }
      case _ =>
    }
  }

  // The schema in canonical form: `CanonPlain` at every schema object, at every
  // depth, and nothing else changed.
  function CanonSchema(s: Schema): Schema
    decreases s, 1
  {
    match s
    case True => True
    case False => False
    case Node(k) =>
      Node(CanonPlain(k).(
        properties := if k.properties.Properties? then Properties(CanonEntries(s, k.properties.value))
                      else NoProperties,
        patternProperties := if k.patternProperties.Patterns?
                             then Patterns(CanonEntries(s, k.patternProperties.value))
                             else NoPatterns,
        additionalProperties := if k.additionalProperties.Some? then Some(CanonSchema(k.additionalProperties.value)) else None,
        propertyNames := if k.propertyNames.Some? then Some(CanonSchema(k.propertyNames.value)) else None,
        items := if k.items.Some? then Some(CanonSchema(k.items.value)) else None,
        contains := if k.contains.Some? then Some(CanonSchema(k.contains.value)) else None,
        not := if k.not.Some? then Some(CanonSchema(k.not.value)) else None,
        if_ := if k.if_.Some? then Some(CanonSchema(k.if_.value)) else None,
        then_ := if k.then_.Some? then Some(CanonSchema(k.then_.value)) else None,
        else_ := if k.else_.Some? then Some(CanonSchema(k.else_.value)) else None,
        prefixItems := if k.prefixItems.Schemas? then Schemas(CanonAll(s, k.prefixItems.value)) else NoSchemas,
        anyOf := if k.anyOf.Schemas? then Schemas(CanonAll(s, k.anyOf.value)) else NoSchemas,
        oneOf := if k.oneOf.Schemas? then Schemas(CanonAll(s, k.oneOf.value)) else NoSchemas,
        allOf := if k.allOf.Schemas? then Schemas(CanonAll(s, k.allOf.value)) else NoSchemas
      ))
  }

  // Each schema of a list (`prefixItems`, a combinator list), canonical.
  // `owner` is the schema that holds the list; it is there for termination
  // only.
  opaque function CanonAll(ghost owner: Schema, schemas: seq<Schema>): (canonical: seq<Schema>)
    requires forall i | 0 <= i < |schemas| :: schemas[i] < owner
    ensures |canonical| == |schemas|
    decreases owner, 0
  {
    seq(|schemas|, i requires 0 <= i < |schemas| => CanonSchema(schemas[i]))
  }

  // Each subschema of `properties` or `patternProperties`, canonical, under the
  // key it had.
  opaque function CanonEntries<K>(ghost owner: Schema, entries: seq<(K, Schema)>): (canonical: seq<(K, Schema)>)
    requires forall i | 0 <= i < |entries| :: entries[i].1 < owner
    ensures |canonical| == |entries|
    decreases owner, 0
  {
    seq(|entries|, i requires 0 <= i < |entries| => (entries[i].0, CanonSchema(entries[i].1)))
  }

  lemma CanonicalAt(owner: Schema, schemas: seq<Schema>, i: nat)
    requires forall j | 0 <= j < |schemas| :: schemas[j] < owner
    requires i < |schemas|
    ensures CanonAll(owner, schemas)[i] == CanonSchema(schemas[i])
  {
    reveal CanonAll();
  }

  lemma CanonicalEntryAt<K>(owner: Schema, entries: seq<(K, Schema)>, i: nat)
    requires forall j | 0 <= j < |entries| :: entries[j].1 < owner
    requires i < |entries|
    ensures CanonEntries(owner, entries)[i] == (entries[i].0, CanonSchema(entries[i].1))
  {
    reveal CanonEntries();
  }

  // What `CanonSchema` does to a schema object, field by field: the lemmas
  // below use this in place of unfolding the definition.
  lemma CanonicalNode(s: Schema)
    requires s.Node?
    ensures CanonSchema(s).Node?
    ensures var k := s.keywords;
            var k' := CanonSchema(s).keywords;
            && Lists(k') == Lists(CanonPlain(k))
            && k'.const_ == k.const_ && k'.format == k.format && k'.pattern == k.pattern
            && k'.minimum == k.minimum && k'.maximum == k.maximum && k'.exclusiveMinimum == k.exclusiveMinimum
            && k'.exclusiveMaximum == k.exclusiveMaximum && k'.minLength == k.minLength && k'.maxLength == k.maxLength
            && k'.minItems == k.minItems && k'.maxItems == k.maxItems && k'.minProperties == k.minProperties
            && k'.maxProperties == k.maxProperties && k'.uniqueItems == k.uniqueItems
            && k'.ref == k.ref
            && k'.additionalProperties == (if k.additionalProperties.Some? then Some(CanonSchema(k.additionalProperties.value)) else None)
            && k'.propertyNames == (if k.propertyNames.Some? then Some(CanonSchema(k.propertyNames.value)) else None)
            && k'.items == (if k.items.Some? then Some(CanonSchema(k.items.value)) else None)
            && k'.contains == (if k.contains.Some? then Some(CanonSchema(k.contains.value)) else None)
            && k'.not == (if k.not.Some? then Some(CanonSchema(k.not.value)) else None)
            && k'.if_ == (if k.if_.Some? then Some(CanonSchema(k.if_.value)) else None)
            && k'.then_ == (if k.then_.Some? then Some(CanonSchema(k.then_.value)) else None)
            && k'.else_ == (if k.else_.Some? then Some(CanonSchema(k.else_.value)) else None)
            && k'.prefixItems == (if k.prefixItems.Schemas? then Schemas(CanonAll(s, k.prefixItems.value)) else NoSchemas)
            && k'.anyOf == (if k.anyOf.Schemas? then Schemas(CanonAll(s, k.anyOf.value)) else NoSchemas)
            && k'.oneOf == (if k.oneOf.Schemas? then Schemas(CanonAll(s, k.oneOf.value)) else NoSchemas)
            && k'.allOf == (if k.allOf.Schemas? then Schemas(CanonAll(s, k.allOf.value)) else NoSchemas)
            && k'.properties == (if k.properties.Properties? then Properties(CanonEntries(s, k.properties.value))
                               else NoProperties)
            && k'.patternProperties == (if k.patternProperties.Patterns?
                                      then Patterns(CanonEntries(s, k.patternProperties.value))
                                      else NoPatterns)
  {
  }

  lemma CanonicalLeaf()
    ensures CanonSchema(True) == True && CanonSchema(False) == False
  {
  }

  // Kernel function `Canon` (Requirement 36.8): the schema document in
  // canonical form. At every subschema position, every `$defs` entry among
  // them, `required`, `enum`, `type` and each list of `dependentRequired` are
  // sorted by the one order above with duplicates removed, and the annotation
  // field loses `$schema` and `x-provenance`. Nothing else changes.
  function Canon(root: Root): Root
  {
    Root(CanonSchema(root.schema), map name | name in root.defs :: CanonSchema(root.defs[name]))
  }

  // ---------------------------------------------------------------------
  // Canon changes a canonical form in no way
  // ---------------------------------------------------------------------

  lemma {:fuel CanonSchema, 0, 1} CanonAllIsIdempotent(owner: Schema, schemas: seq<Schema>, owner': Schema)
    requires forall i | 0 <= i < |schemas| :: schemas[i] < owner
    requires forall i | 0 <= i < |schemas| :: CanonAll(owner, schemas)[i] < owner'
    requires forall i | 0 <= i < |schemas| :: CanonSchema(CanonSchema(schemas[i])) == CanonSchema(schemas[i])
    ensures CanonAll(owner', CanonAll(owner, schemas)) == CanonAll(owner, schemas)
  {
    var once := CanonAll(owner, schemas);
    var twice := CanonAll(owner', once);
    forall i | 0 <= i < |schemas|
      ensures twice[i] == once[i]
    {
      CanonicalAt(owner, schemas, i);
      CanonicalAt(owner', once, i);
    }
  }

  lemma {:fuel CanonSchema, 0, 1} CanonEntriesIsIdempotent<K>(owner: Schema, entries: seq<(K, Schema)>,
                                                               owner': Schema)
    requires forall i | 0 <= i < |entries| :: entries[i].1 < owner
    requires forall i | 0 <= i < |entries| :: CanonEntries(owner, entries)[i].1 < owner'
    requires forall i | 0 <= i < |entries| :: CanonSchema(CanonSchema(entries[i].1)) == CanonSchema(entries[i].1)
    ensures CanonEntries(owner', CanonEntries(owner, entries)) == CanonEntries(owner, entries)
  {
    var once := CanonEntries(owner, entries);
    var twice := CanonEntries(owner', once);
    forall i | 0 <= i < |entries|
      ensures twice[i] == once[i]
    {
      CanonicalEntryAt(owner, entries, i);
      CanonicalEntryAt(owner', once, i);
    }
  }

  lemma {:fuel CanonSchema, 0, 1} CanonSchemaIsIdempotent(s: Schema)
    ensures CanonSchema(CanonSchema(s)) == CanonSchema(s)
    decreases s
  {
    CanonicalLeaf();
    if s.Node? {
      var k := s.keywords;
      var t := CanonSchema(s);
      CanonicalNode(s);
      CanonicalNode(t);
      if k.additionalProperties.Some? {
        CanonSchemaIsIdempotent(k.additionalProperties.value);
      }
      assert {:split_here} true;
      if k.propertyNames.Some? {
        CanonSchemaIsIdempotent(k.propertyNames.value);
      }
      assert {:split_here} true;
      if k.items.Some? {
        CanonSchemaIsIdempotent(k.items.value);
      }
      assert {:split_here} true;
      if k.contains.Some? {
        CanonSchemaIsIdempotent(k.contains.value);
      }
      assert {:split_here} true;
      if k.not.Some? {
        CanonSchemaIsIdempotent(k.not.value);
      }
      assert {:split_here} true;
      if k.if_.Some? {
        CanonSchemaIsIdempotent(k.if_.value);
      }
      assert {:split_here} true;
      if k.then_.Some? {
        CanonSchemaIsIdempotent(k.then_.value);
      }
      assert {:split_here} true;
      if k.else_.Some? {
        CanonSchemaIsIdempotent(k.else_.value);
      }
      assert {:split_here} true;
      if k.prefixItems.Schemas? {
        forall i | 0 <= i < |k.prefixItems.value|
          ensures CanonSchema(CanonSchema(k.prefixItems.value[i])) == CanonSchema(k.prefixItems.value[i])
        {
          CanonSchemaIsIdempotent(k.prefixItems.value[i]);
        }
        CanonAllIsIdempotent(s, k.prefixItems.value, t);
      }
      assert {:split_here} true;
      if k.anyOf.Schemas? {
        forall i | 0 <= i < |k.anyOf.value|
          ensures CanonSchema(CanonSchema(k.anyOf.value[i])) == CanonSchema(k.anyOf.value[i])
        {
          CanonSchemaIsIdempotent(k.anyOf.value[i]);
        }
        CanonAllIsIdempotent(s, k.anyOf.value, t);
      }
      assert {:split_here} true;
      if k.oneOf.Schemas? {
        forall i | 0 <= i < |k.oneOf.value|
          ensures CanonSchema(CanonSchema(k.oneOf.value[i])) == CanonSchema(k.oneOf.value[i])
        {
          CanonSchemaIsIdempotent(k.oneOf.value[i]);
        }
        CanonAllIsIdempotent(s, k.oneOf.value, t);
      }
      assert {:split_here} true;
      if k.allOf.Schemas? {
        forall i | 0 <= i < |k.allOf.value|
          ensures CanonSchema(CanonSchema(k.allOf.value[i])) == CanonSchema(k.allOf.value[i])
        {
          CanonSchemaIsIdempotent(k.allOf.value[i]);
        }
        CanonAllIsIdempotent(s, k.allOf.value, t);
      }
      assert {:split_here} true;
      if k.properties.Properties? {
        forall i | 0 <= i < |k.properties.value|
          ensures CanonSchema(CanonSchema(k.properties.value[i].1)) == CanonSchema(k.properties.value[i].1)
        {
          CanonSchemaIsIdempotent(k.properties.value[i].1);
        }
        CanonEntriesIsIdempotent(s, k.properties.value, t);
      }
      assert {:split_here} true;
      if k.patternProperties.Patterns? {
        forall i | 0 <= i < |k.patternProperties.value|
          ensures CanonSchema(CanonSchema(k.patternProperties.value[i].1)) == CanonSchema(k.patternProperties.value[i].1)
        {
          CanonSchemaIsIdempotent(k.patternProperties.value[i].1);
        }
        CanonEntriesIsIdempotent(s, k.patternProperties.value, t);
      }
      assert {:split_here} true;
      // Field by field, the keywords of the canonical form taken twice are
      // those of the canonical form.
      var once := t.keywords;
      var twice := CanonSchema(t).keywords;
      PlainIsFixed(k, once);
      assert Lists(twice) == Lists(once);
      assert twice.const_ == once.const_ && twice.format == once.format;
      assert twice.pattern == once.pattern && twice.minimum == once.minimum;
      assert {:split_here} true;
      assert twice.maximum == once.maximum && twice.exclusiveMinimum == once.exclusiveMinimum;
      assert twice.exclusiveMaximum == once.exclusiveMaximum && twice.minLength == once.minLength;
      assert twice.maxLength == once.maxLength && twice.minItems == once.minItems;
      assert twice.maxItems == once.maxItems && twice.minProperties == once.minProperties;
      assert {:split_here} true;
      assert twice.maxProperties == once.maxProperties && twice.uniqueItems == once.uniqueItems;
      assert twice.ref == once.ref;
      assert twice.additionalProperties == once.additionalProperties && twice.propertyNames == once.propertyNames;
      assert twice.items == once.items && twice.contains == once.contains;
      assert {:split_here} true;
      assert twice.not == once.not && twice.if_ == once.if_;
      assert twice.then_ == once.then_ && twice.else_ == once.else_;
      assert twice.prefixItems == once.prefixItems && twice.anyOf == once.anyOf;
      assert twice.oneOf == once.oneOf && twice.allOf == once.allOf;
      assert {:split_here} true;
      assert twice.properties == once.properties && twice.patternProperties == once.patternProperties;
      assert {:split_here} true;
      assert twice == once;
      assert CanonSchema(t) == t;
    }
  }

  lemma CanonIsIdempotent(root: Root)
    ensures Canon(Canon(root)) == Canon(root)
  {
    CanonSchemaIsIdempotent(root.schema);
    forall name | name in root.defs
      ensures Canon(Canon(root)).defs[name] == Canon(root).defs[name]
    {
      CanonSchemaIsIdempotent(root.defs[name]);
    }
    assert Canon(Canon(root)).defs == Canon(root).defs;
  }

  // ---------------------------------------------------------------------
  // Canon keeps the references, and so the result of Guard
  // ---------------------------------------------------------------------

  // A canonical list references what the list referenced, when each of its
  // schemas does.
  lemma {:fuel CanonSchema, 0, 1} {:fuel Refs, 0, 1} CanonAllKeepsRefs(owner: Schema, schemas: seq<Schema>,
                                                                        owner': Schema, u: bool)
    requires forall i | 0 <= i < |schemas| :: schemas[i] < owner
    requires forall i | 0 <= i < |schemas| :: CanonAll(owner, schemas)[i] < owner'
    requires forall i | 0 <= i < |schemas| :: Refs(CanonSchema(schemas[i]), u) == Refs(schemas[i], u)
    ensures RefsOfSchemas(owner', CanonAll(owner, schemas), u) == RefsOfSchemas(owner, schemas, u)
  {
    var canonical := CanonAll(owner, schemas);
    forall i | 0 <= i < |schemas|
      ensures Refs(canonical[i], u) == Refs(schemas[i], u)
    {
      CanonicalAt(owner, schemas, i);
    }
    var a := RefsOfSchemas(owner', canonical, u);
    var b := RefsOfSchemas(owner, schemas, u);
    forall name
      ensures name in a <==> name in b
    {
      if name in a {
        var i :| 0 <= i < |canonical| && name in Refs(canonical[i], u);
        assert name in Refs(schemas[i], u);
      }
      if name in b {
        var i :| 0 <= i < |schemas| && name in Refs(schemas[i], u);
        assert name in Refs(canonical[i], u);
      }
    }
  }

  lemma {:fuel CanonSchema, 0, 1} {:fuel Refs, 0, 1} CanonEntriesKeepsRefs<K>(
    owner: Schema, entries: seq<(K, Schema)>, owner': Schema, u: bool)
    requires forall i | 0 <= i < |entries| :: entries[i].1 < owner
    requires forall i | 0 <= i < |entries| :: CanonEntries(owner, entries)[i].1 < owner'
    requires forall i | 0 <= i < |entries| :: Refs(CanonSchema(entries[i].1), u) == Refs(entries[i].1, u)
    ensures RefsOfEntries(owner', CanonEntries(owner, entries), u) == RefsOfEntries(owner, entries, u)
  {
    var canonical := CanonEntries(owner, entries);
    forall i | 0 <= i < |entries|
      ensures Refs(canonical[i].1, u) == Refs(entries[i].1, u)
    {
      CanonicalEntryAt(owner, entries, i);
    }
    var a := RefsOfEntries(owner', canonical, u);
    var b := RefsOfEntries(owner, entries, u);
    forall name
      ensures name in a <==> name in b
    {
      if name in a {
        var i :| 0 <= i < |canonical| && name in Refs(canonical[i].1, u);
        assert name in Refs(entries[i].1, u);
      }
      if name in b {
        var i :| 0 <= i < |entries| && name in Refs(entries[i].1, u);
        assert name in Refs(canonical[i].1, u);
      }
    }
  }

  // A canonical schema references what the schema referenced, guarded or not.
  lemma {:fuel CanonSchema, 0, 1} CanonKeepsRefs(s: Schema, u: bool)
    ensures Refs(CanonSchema(s), u) == Refs(s, u)
    decreases s
  {
    CanonicalLeaf();
    if s.Node? {
      var k := s.keywords;
      var t := CanonSchema(s);
      CanonicalNode(s);
      if k.not.Some? {
        CanonKeepsRefs(k.not.value, u);
      }
      assert {:split_here} true;
      if k.if_.Some? {
        CanonKeepsRefs(k.if_.value, u);
      }
      assert {:split_here} true;
      if k.then_.Some? {
        CanonKeepsRefs(k.then_.value, u);
      }
      assert {:split_here} true;
      if k.else_.Some? {
        CanonKeepsRefs(k.else_.value, u);
      }
      assert {:split_here} true;
      if k.propertyNames.Some? {
        CanonKeepsRefs(k.propertyNames.value, u);
      }
      assert {:split_here} true;
      if k.anyOf.Schemas? {
        forall i | 0 <= i < |k.anyOf.value|
          ensures Refs(CanonSchema(k.anyOf.value[i]), u) == Refs(k.anyOf.value[i], u)
        {
          CanonKeepsRefs(k.anyOf.value[i], u);
        }
        CanonAllKeepsRefs(s, k.anyOf.value, t, u);
      }
      assert {:split_here} true;
      if k.oneOf.Schemas? {
        forall i | 0 <= i < |k.oneOf.value|
          ensures Refs(CanonSchema(k.oneOf.value[i]), u) == Refs(k.oneOf.value[i], u)
        {
          CanonKeepsRefs(k.oneOf.value[i], u);
        }
        CanonAllKeepsRefs(s, k.oneOf.value, t, u);
      }
      assert {:split_here} true;
      if k.allOf.Schemas? {
        forall i | 0 <= i < |k.allOf.value|
          ensures Refs(CanonSchema(k.allOf.value[i]), u) == Refs(k.allOf.value[i], u)
        {
          CanonKeepsRefs(k.allOf.value[i], u);
        }
        CanonAllKeepsRefs(s, k.allOf.value, t, u);
      }
      assert {:split_here} true;
      if !u {
        if k.additionalProperties.Some? {
          CanonKeepsRefs(k.additionalProperties.value, false);
        }
        if k.items.Some? {
          CanonKeepsRefs(k.items.value, false);
        }
        if k.contains.Some? {
          CanonKeepsRefs(k.contains.value, false);
        }
        if k.prefixItems.Schemas? {
          forall i | 0 <= i < |k.prefixItems.value|
            ensures Refs(CanonSchema(k.prefixItems.value[i]), false) == Refs(k.prefixItems.value[i], false)
          {
            CanonKeepsRefs(k.prefixItems.value[i], false);
          }
          CanonAllKeepsRefs(s, k.prefixItems.value, t, false);
        }
        if k.properties.Properties? {
          forall i | 0 <= i < |k.properties.value|
            ensures Refs(CanonSchema(k.properties.value[i].1), false) == Refs(k.properties.value[i].1, false)
          {
            CanonKeepsRefs(k.properties.value[i].1, false);
          }
          CanonEntriesKeepsRefs(s, k.properties.value, t, false);
        }
        if k.patternProperties.Patterns? {
          forall i | 0 <= i < |k.patternProperties.value|
            ensures Refs(CanonSchema(k.patternProperties.value[i].1), false) == Refs(k.patternProperties.value[i].1, false)
          {
            CanonKeepsRefs(k.patternProperties.value[i].1, false);
          }
          CanonEntriesKeepsRefs(s, k.patternProperties.value, t, false);
        }
      }
      assert {:split_here} true;
      assert SameRefParts(s, t, u);
      RefsFromParts(s, t, u);
    }
  }

  // A canonical document has the same entries, with the same references.
  lemma CanonKeepsDefs(root: Root)
    ensures Canon(root).defs.Keys == root.defs.Keys
    ensures RootRank(Canon(root)) == RootRank(root)
    ensures forall u :: Refs(Canon(root).schema, u) == Refs(root.schema, u)
    ensures forall e, u | e in root.defs :: Refs(Canon(root).defs[e], u) == Refs(root.defs[e], u)
  {
    forall u
      ensures Refs(Canon(root).schema, u) == Refs(root.schema, u)
    {
      CanonKeepsRefs(root.schema, u);
    }
    forall e, u | e in root.defs
      ensures Refs(Canon(root).defs[e], u) == Refs(root.defs[e], u)
    {
      CanonKeepsRefs(root.defs[e], u);
    }
    assert Canon(root).defs.Keys == root.defs.Keys;
    assert |Canon(root).defs| == |Canon(root).defs.Keys| && |root.defs| == |root.defs.Keys|;
  }

  // `Guard` returns for the canonical document what it returns for the
  // document: the same ranks, or none.
  lemma CanonKeepsGuard(root: Root)
    ensures Guard.Guard(Canon(root)) == Guard.Guard(root)
    ensures Guarded(Canon(root)) <==> Guarded(root)
  {
    CanonKeepsDefs(root);
    assert Resolves(Canon(root)) <==> Resolves(root);
    assert UnguardedDeps(Canon(root)) == UnguardedDeps(root);
    GuardDecidesGuarded(root);
    GuardDecidesGuarded(Canon(root));
  }

  // ---------------------------------------------------------------------
  // Canon keeps well-formedness
  // ---------------------------------------------------------------------

  lemma {:fuel CanonSchema, 0, 1} {:fuel WellFormedSchema, 0, 1} CanonAllKeepsWellFormed(
    owner: Schema, schemas: seq<Schema>, owner': Schema)
    requires forall i | 0 <= i < |schemas| :: schemas[i] < owner
    requires forall i | 0 <= i < |schemas| :: CanonAll(owner, schemas)[i] < owner'
    requires forall i | 0 <= i < |schemas| :: WellFormedSchema(CanonSchema(schemas[i]))
    ensures AllWellFormed(owner', CanonAll(owner, schemas))
  {
    forall i | 0 <= i < |schemas|
      ensures WellFormedSchema(CanonAll(owner, schemas)[i])
    {
      CanonicalAt(owner, schemas, i);
    }
  }

  lemma {:fuel CanonSchema, 0, 1} {:fuel WellFormedSchema, 0, 1} CanonEntriesKeepsWellFormed<K>(
    owner: Schema, entries: seq<(K, Schema)>, owner': Schema)
    requires forall i | 0 <= i < |entries| :: entries[i].1 < owner
    requires forall i | 0 <= i < |entries| :: CanonEntries(owner, entries)[i].1 < owner'
    requires forall i | 0 <= i < |entries| :: WellFormedSchema(CanonSchema(entries[i].1))
    ensures EntriesWellFormed(owner', CanonEntries(owner, entries))
  {
    forall i | 0 <= i < |entries|
      ensures WellFormedSchema(CanonEntries(owner, entries)[i].1)
    {
      CanonicalEntryAt(owner, entries, i);
    }
  }

  // The canonical form keeps the keys of `properties` and of `patternProperties`.
  lemma {:fuel CanonSchema, 0, 1} CanonEntriesKeepsNames(owner: Schema, entries: seq<(string, Schema)>)
    requires forall i | 0 <= i < |entries| :: entries[i].1 < owner
    ensures Names(CanonEntries(owner, entries)) == Names(entries)
  {
    forall i | 0 <= i < |entries|
      ensures CanonEntries(owner, entries)[i].0 == entries[i].0
    {
      CanonicalEntryAt(owner, entries, i);
    }
  }

  lemma {:fuel CanonSchema, 0, 1} CanonEntriesKeepsPatternKeys(owner: Schema, entries: seq<(Pattern, Schema)>)
    requires forall i | 0 <= i < |entries| :: entries[i].1 < owner
    ensures PatternKeys(CanonEntries(owner, entries)) == PatternKeys(entries)
  {
    forall i | 0 <= i < |entries|
      ensures CanonEntries(owner, entries)[i].0 == entries[i].0
    {
      CanonicalEntryAt(owner, entries, i);
    }
  }

  lemma {:fuel CanonSchema, 0, 1} CanonKeepsWellFormedSchema(s: Schema)
    requires WellFormedSchema(s)
    ensures WellFormedSchema(CanonSchema(s))
    decreases s
  {
    CanonicalLeaf();
    if s.Node? {
      var k := s.keywords;
      var t := CanonSchema(s);
      CanonicalNode(s);
      if k.additionalProperties.Some? {
        CanonKeepsWellFormedSchema(k.additionalProperties.value);
      }
      assert {:split_here} true;
      if k.propertyNames.Some? {
        CanonKeepsWellFormedSchema(k.propertyNames.value);
      }
      assert {:split_here} true;
      if k.items.Some? {
        CanonKeepsWellFormedSchema(k.items.value);
      }
      assert {:split_here} true;
      if k.contains.Some? {
        CanonKeepsWellFormedSchema(k.contains.value);
      }
      assert {:split_here} true;
      if k.not.Some? {
        CanonKeepsWellFormedSchema(k.not.value);
      }
      assert {:split_here} true;
      if k.if_.Some? {
        CanonKeepsWellFormedSchema(k.if_.value);
      }
      assert {:split_here} true;
      if k.then_.Some? {
        CanonKeepsWellFormedSchema(k.then_.value);
      }
      assert {:split_here} true;
      if k.else_.Some? {
        CanonKeepsWellFormedSchema(k.else_.value);
      }
      assert {:split_here} true;
      if k.prefixItems.Schemas? {
        forall i | 0 <= i < |k.prefixItems.value|
          ensures WellFormedSchema(CanonSchema(k.prefixItems.value[i]))
        {
          CanonKeepsWellFormedSchema(k.prefixItems.value[i]);
        }
        CanonAllKeepsWellFormed(s, k.prefixItems.value, t);
      }
      assert {:split_here} true;
      if k.anyOf.Schemas? {
        forall i | 0 <= i < |k.anyOf.value|
          ensures WellFormedSchema(CanonSchema(k.anyOf.value[i]))
        {
          CanonKeepsWellFormedSchema(k.anyOf.value[i]);
        }
        CanonAllKeepsWellFormed(s, k.anyOf.value, t);
      }
      assert {:split_here} true;
      if k.oneOf.Schemas? {
        forall i | 0 <= i < |k.oneOf.value|
          ensures WellFormedSchema(CanonSchema(k.oneOf.value[i]))
        {
          CanonKeepsWellFormedSchema(k.oneOf.value[i]);
        }
        CanonAllKeepsWellFormed(s, k.oneOf.value, t);
      }
      assert {:split_here} true;
      if k.allOf.Schemas? {
        forall i | 0 <= i < |k.allOf.value|
          ensures WellFormedSchema(CanonSchema(k.allOf.value[i]))
        {
          CanonKeepsWellFormedSchema(k.allOf.value[i]);
        }
        CanonAllKeepsWellFormed(s, k.allOf.value, t);
      }
      assert {:split_here} true;
      if k.properties.Properties? {
        forall i | 0 <= i < |k.properties.value|
          ensures WellFormedSchema(CanonSchema(k.properties.value[i].1))
        {
          CanonKeepsWellFormedSchema(k.properties.value[i].1);
        }
        CanonEntriesKeepsWellFormed(s, k.properties.value, t);
        CanonEntriesKeepsNames(s, k.properties.value);
      }
      assert {:split_here} true;
      if k.patternProperties.Patterns? {
        forall i | 0 <= i < |k.patternProperties.value|
          ensures WellFormedSchema(CanonSchema(k.patternProperties.value[i].1))
        {
          CanonKeepsWellFormedSchema(k.patternProperties.value[i].1);
        }
        CanonEntriesKeepsWellFormed(s, k.patternProperties.value, t);
        CanonEntriesKeepsPatternKeys(s, k.patternProperties.value);
      }
      assert {:split_here} true;
      PlainKeepsWellFormed(k);
      assert KeywordsWellFormed(t.keywords);
      assert {:split_here} true;
      assert WellFormedSchema(t);
    }
  }

  lemma CanonKeepsWellFormed(root: Root)
    requires WellFormedRoot(root)
    ensures WellFormedRoot(Canon(root))
  {
    CanonKeepsWellFormedSchema(root.schema);
    forall name | name in root.defs
      ensures WellFormedSchema(Canon(root).defs[name])
    {
      CanonKeepsWellFormedSchema(root.defs[name]);
    }
  }

  // ---------------------------------------------------------------------
  // Canon accepts what the document accepts
  // ---------------------------------------------------------------------

  // What the document's ranks say of a schema, they say of the canonical
  // schema inside the canonical document.
  lemma CanonKeepsEvaluable(root: Root, ranks: map<string, nat>, rank: nat, s: Schema)
    requires Evaluable(root, ranks, rank, s)
    ensures Evaluable(Canon(root), ranks, rank, CanonSchema(s))
  {
    CanonKeepsDefs(root);
    CanonKeepsRefs(s, false);
    CanonKeepsRefs(s, true);
  }

  // The schema and the canonical schema give the same answer on `v`.
  ghost predicate CanonAnswer(root: Root, ranks: map<string, nat>, rank: nat, s: Schema, v: Json, o: Oracles)
    requires Evaluable(root, ranks, rank, s)
  {
    CanonKeepsEvaluable(root, ranks, rank, s);
    Holds(root, ranks, rank, s, v, o) <==> Holds(Canon(root), ranks, rank, CanonSchema(s), v, o)
  }

  // The keyword `kw` says the same of `v` in the schema and in its canonical form.
  ghost predicate CanonKeyword(root: Root, ranks: map<string, nat>, rank: nat, s: Schema, v: Json, o: Oracles, kw: Keyword)
    requires Evaluable(root, ranks, rank, s) && s.Node?
  {
    CanonKeepsEvaluable(root, ranks, rank, s);
    KeywordHolds(root, ranks, rank, s, kw, v, o)
    <==> KeywordHolds(Canon(root), ranks, rank, CanonSchema(s), kw, v, o)
  }

  // By induction on the measure of `Holds`: `Holds` reads the four lists only
  // through their members and never reads the annotation field, and every
  // subschema it does read is the canonical subschema. One lemma per keyword.
  lemma {:fuel KeywordHolds, 0} {:fuel CanonSchema, 0, 1} {:fuel Refs, 0} HoldsCanonical(root: Root, ranks: map<string, nat>, rank: nat, s: Schema, v: Json, o: Oracles)
    requires Evaluable(root, ranks, rank, s)
    ensures CanonAnswer(root, ranks, rank, s, v, o)
    decreases Size(v), rank, s, 10
  {
    CanonKeepsEvaluable(root, ranks, rank, s);
    if s.Node? {
      CanonicalNode(s);
      forall kw: Keyword
        ensures CanonKeyword(root, ranks, rank, s, v, o, kw)
      {
        KeywordCanonical(root, ranks, rank, s, v, o, kw);
        assert CanonKeyword(root, ranks, rank, s, v, o, kw);
      }
      var root' := Canon(root);
      var s' := CanonSchema(s);
      assert Evaluable(root', ranks, rank, s') && s'.Node?;
      if Holds(root, ranks, rank, s, v, o) {
        HoldsGivesEveryKeyword(root, ranks, rank, s, v, o);
        forall kw: Keyword
          ensures KeywordHolds(root', ranks, rank, s', kw, v, o)
        {
          assert CanonKeyword(root, ranks, rank, s, v, o, kw);
          assert KeywordHolds(root, ranks, rank, s, kw, v, o);
        }
        EveryKeywordGivesHolds(root', ranks, rank, s', v, o);
      }
      assert {:split_here} true;
      if Holds(root', ranks, rank, s', v, o) {
        HoldsGivesEveryKeyword(root', ranks, rank, s', v, o);
        forall kw: Keyword
          ensures KeywordHolds(root, ranks, rank, s, kw, v, o)
        {
          assert CanonKeyword(root, ranks, rank, s, v, o, kw);
          assert KeywordHolds(root', ranks, rank, s', kw, v, o);
        }
        EveryKeywordGivesHolds(root, ranks, rank, s, v, o);
      }
    } else {
      CanonicalLeaf();
    }
  }

  lemma {:fuel Holds, 0} {:fuel KeywordHolds, 0} KeywordCanonical(root: Root, ranks: map<string, nat>, rank: nat, s: Schema, v: Json, o: Oracles, kw: Keyword)
    requires Evaluable(root, ranks, rank, s) && s.Node?
    ensures CanonKeyword(root, ranks, rank, s, v, o, kw)
    decreases Size(v), rank, s, 9
  {
    match kw {
      case KRef => RefCanonical(root, ranks, rank, s, v, o);
      case KAllOf => AllOfCanonical(root, ranks, rank, s, v, o);
      case KAnyOf => AnyOfCanonical(root, ranks, rank, s, v, o);
      case KOneOf => OneOfCanonical(root, ranks, rank, s, v, o);
      case KNot => NotCanonical(root, ranks, rank, s, v, o);
      case KIf => IfCanonical(root, ranks, rank, s, v, o);
      case KThen => ThenCanonical(root, ranks, rank, s, v, o);
      case KElse => ElseCanonical(root, ranks, rank, s, v, o);
      case KPrefixItems => PrefixItemsCanonical(root, ranks, rank, s, v, o);
      case KItems => ItemsCanonical(root, ranks, rank, s, v, o);
      case KContains => ContainsCanonical(root, ranks, rank, s, v, o);
      case KProperties => PropertiesCanonical(root, ranks, rank, s, v, o);
      case KPatternProperties => PatternPropertiesCanonical(root, ranks, rank, s, v, o);
      case KAdditionalProperties => AdditionalPropertiesCanonical(root, ranks, rank, s, v, o);
      case KPropertyNames => PropertyNamesCanonical(root, ranks, rank, s, v, o);
      case KType | KEnum | KConst | KFormat | KPattern | KMinLength | KMaxLength
         | KMinimum | KMaximum | KExclusiveMinimum | KExclusiveMaximum
         | KMinItems | KMaxItems | KUniqueItems
         | KMinProperties | KMaxProperties | KRequired | KDependentRequired =>
        ValueKeywordCanonical(root, ranks, rank, s, v, o, kw);
    }
  }

  // A keyword that needs no subschema is in a field `CanonSchema` leaves as it
  // is, or is one of the four lists, which keep their members.
  lemma {:fuel Holds, 0} {:fuel CanonSchema, 0, 1} {:fuel Refs, 0}
  ValueKeywordCanonical(root: Root, ranks: map<string, nat>, rank: nat, s: Schema, v: Json, o: Oracles, kw: Keyword)
    requires Evaluable(root, ranks, rank, s) && s.Node? && NeedsNoSubschema(kw)
    ensures CanonKeyword(root, ranks, rank, s, v, o, kw)
  {
    CanonicalNode(s);
    CanonKeepsEvaluable(root, ranks, rank, s);
    var k := s.keywords;
    var k' := CanonSchema(s).keywords;
    PlainIsSame(k);
    assert SamePlain(k, k');
    SamePlainSameAnswer(k, k', kw, v, o);
    assert KeywordHolds(root, ranks, rank, s, kw, v, o) == ValueKeywordHolds(k, kw, v, o);
    assert KeywordHolds(Canon(root), ranks, rank, CanonSchema(s), kw, v, o) == ValueKeywordHolds(k', kw, v, o);
  }

  lemma {:fuel Holds, 0} {:fuel CanonSchema, 0, 1} {:fuel Refs, 0}
  RefCanonical(root: Root, ranks: map<string, nat>, rank: nat, s: Schema, v: Json, o: Oracles)
    requires Evaluable(root, ranks, rank, s) && s.Node?
    ensures CanonKeyword(root, ranks, rank, s, v, o, KRef)
    decreases Size(v), rank, s, 8
  {
    var root' := Canon(root);
    var s' := CanonSchema(s);
    CanonicalNode(s);
    var k := s.keywords;
    var k' := s'.keywords;
    var top := RootRank(root);
    CanonKeepsEvaluable(root, ranks, rank, s);
    CanonKeepsDefs(root);
    ChildrenWithinRank(root, ranks, s, rank);
    ChildrenWithinRank(root', ranks, s', rank);
    PartsAreSmaller(v);
    if k.ref.Some? {
      HoldsCanonical(root, ranks, ranks[k.ref.value], root.defs[k.ref.value], v, o);
    }
  }

  lemma {:fuel Holds, 0} {:fuel CanonSchema, 0, 1} {:fuel Refs, 0}
  AllOfCanonical(root: Root, ranks: map<string, nat>, rank: nat, s: Schema, v: Json, o: Oracles)
    requires Evaluable(root, ranks, rank, s) && s.Node?
    ensures CanonKeyword(root, ranks, rank, s, v, o, KAllOf)
    decreases Size(v), rank, s, 8
  {
    var root' := Canon(root);
    var s' := CanonSchema(s);
    CanonicalNode(s);
    var k := s.keywords;
    var k' := s'.keywords;
    var top := RootRank(root);
    CanonKeepsEvaluable(root, ranks, rank, s);
    CanonKeepsDefs(root);
    ChildrenWithinRank(root, ranks, s, rank);
    ChildrenWithinRank(root', ranks, s', rank);
    PartsAreSmaller(v);
    if k.allOf.Schemas? {
      forall i | 0 <= i < |k.allOf.value|
        ensures k'.allOf.value[i] == CanonSchema(k.allOf.value[i])
        ensures CanonAnswer(root, ranks, rank, k.allOf.value[i], v, o)
      {
        CanonicalAt(s, k.allOf.value, i);
        HoldsCanonical(root, ranks, rank, k.allOf.value[i], v, o);
      }
    }
  }

  lemma {:fuel Holds, 0} {:fuel CanonSchema, 0, 1} {:fuel Refs, 0}
  AnyOfCanonical(root: Root, ranks: map<string, nat>, rank: nat, s: Schema, v: Json, o: Oracles)
    requires Evaluable(root, ranks, rank, s) && s.Node?
    ensures CanonKeyword(root, ranks, rank, s, v, o, KAnyOf)
    decreases Size(v), rank, s, 8
  {
    var root' := Canon(root);
    var s' := CanonSchema(s);
    CanonicalNode(s);
    var k := s.keywords;
    var k' := s'.keywords;
    var top := RootRank(root);
    CanonKeepsEvaluable(root, ranks, rank, s);
    CanonKeepsDefs(root);
    ChildrenWithinRank(root, ranks, s, rank);
    ChildrenWithinRank(root', ranks, s', rank);
    PartsAreSmaller(v);
    if k.anyOf.Schemas? {
      forall i | 0 <= i < |k.anyOf.value|
        ensures k'.anyOf.value[i] == CanonSchema(k.anyOf.value[i])
        ensures CanonAnswer(root, ranks, rank, k.anyOf.value[i], v, o)
      {
        CanonicalAt(s, k.anyOf.value, i);
        HoldsCanonical(root, ranks, rank, k.anyOf.value[i], v, o);
      }
    }
  }

  lemma {:fuel Holds, 0} {:fuel CanonSchema, 0, 1} {:fuel Refs, 0}
  OneOfCanonical(root: Root, ranks: map<string, nat>, rank: nat, s: Schema, v: Json, o: Oracles)
    requires Evaluable(root, ranks, rank, s) && s.Node?
    ensures CanonKeyword(root, ranks, rank, s, v, o, KOneOf)
    decreases Size(v), rank, s, 8
  {
    var root' := Canon(root);
    var s' := CanonSchema(s);
    CanonicalNode(s);
    var k := s.keywords;
    var k' := s'.keywords;
    var top := RootRank(root);
    CanonKeepsEvaluable(root, ranks, rank, s);
    CanonKeepsDefs(root);
    ChildrenWithinRank(root, ranks, s, rank);
    ChildrenWithinRank(root', ranks, s', rank);
    PartsAreSmaller(v);
    if k.oneOf.Schemas? {
      forall i | 0 <= i < |k.oneOf.value|
        ensures k'.oneOf.value[i] == CanonSchema(k.oneOf.value[i])
        ensures CanonAnswer(root, ranks, rank, k.oneOf.value[i], v, o)
      {
        CanonicalAt(s, k.oneOf.value, i);
        HoldsCanonical(root, ranks, rank, k.oneOf.value[i], v, o);
      }
    }
  }

  lemma {:fuel Holds, 0} {:fuel CanonSchema, 0, 1} {:fuel Refs, 0}
  NotCanonical(root: Root, ranks: map<string, nat>, rank: nat, s: Schema, v: Json, o: Oracles)
    requires Evaluable(root, ranks, rank, s) && s.Node?
    ensures CanonKeyword(root, ranks, rank, s, v, o, KNot)
    decreases Size(v), rank, s, 8
  {
    var root' := Canon(root);
    var s' := CanonSchema(s);
    CanonicalNode(s);
    var k := s.keywords;
    var k' := s'.keywords;
    var top := RootRank(root);
    CanonKeepsEvaluable(root, ranks, rank, s);
    CanonKeepsDefs(root);
    ChildrenWithinRank(root, ranks, s, rank);
    ChildrenWithinRank(root', ranks, s', rank);
    PartsAreSmaller(v);
    if k.not.Some? {
      HoldsCanonical(root, ranks, rank, k.not.value, v, o);
    }
  }

  lemma {:fuel Holds, 0} {:fuel CanonSchema, 0, 1} {:fuel Refs, 0}
  IfCanonical(root: Root, ranks: map<string, nat>, rank: nat, s: Schema, v: Json, o: Oracles)
    requires Evaluable(root, ranks, rank, s) && s.Node?
    ensures CanonKeyword(root, ranks, rank, s, v, o, KIf)
    decreases Size(v), rank, s, 8
  {
    var root' := Canon(root);
    var s' := CanonSchema(s);
    CanonicalNode(s);
    var k := s.keywords;
    var k' := s'.keywords;
    var top := RootRank(root);
    CanonKeepsEvaluable(root, ranks, rank, s);
    CanonKeepsDefs(root);
    ChildrenWithinRank(root, ranks, s, rank);
    ChildrenWithinRank(root', ranks, s', rank);
    PartsAreSmaller(v);
  }

  lemma {:fuel Holds, 0} {:fuel CanonSchema, 0, 1} {:fuel Refs, 0}
  ThenCanonical(root: Root, ranks: map<string, nat>, rank: nat, s: Schema, v: Json, o: Oracles)
    requires Evaluable(root, ranks, rank, s) && s.Node?
    ensures CanonKeyword(root, ranks, rank, s, v, o, KThen)
    decreases Size(v), rank, s, 8
  {
    var root' := Canon(root);
    var s' := CanonSchema(s);
    CanonicalNode(s);
    var k := s.keywords;
    var k' := s'.keywords;
    var top := RootRank(root);
    CanonKeepsEvaluable(root, ranks, rank, s);
    CanonKeepsDefs(root);
    ChildrenWithinRank(root, ranks, s, rank);
    ChildrenWithinRank(root', ranks, s', rank);
    PartsAreSmaller(v);
    if k.if_.Some? && k.then_.Some? {
      HoldsCanonical(root, ranks, rank, k.if_.value, v, o);
      HoldsCanonical(root, ranks, rank, k.then_.value, v, o);
    }
  }

  lemma {:fuel Holds, 0} {:fuel CanonSchema, 0, 1} {:fuel Refs, 0}
  ElseCanonical(root: Root, ranks: map<string, nat>, rank: nat, s: Schema, v: Json, o: Oracles)
    requires Evaluable(root, ranks, rank, s) && s.Node?
    ensures CanonKeyword(root, ranks, rank, s, v, o, KElse)
    decreases Size(v), rank, s, 8
  {
    var root' := Canon(root);
    var s' := CanonSchema(s);
    CanonicalNode(s);
    var k := s.keywords;
    var k' := s'.keywords;
    var top := RootRank(root);
    CanonKeepsEvaluable(root, ranks, rank, s);
    CanonKeepsDefs(root);
    ChildrenWithinRank(root, ranks, s, rank);
    ChildrenWithinRank(root', ranks, s', rank);
    PartsAreSmaller(v);
    if k.if_.Some? && k.else_.Some? {
      HoldsCanonical(root, ranks, rank, k.if_.value, v, o);
      HoldsCanonical(root, ranks, rank, k.else_.value, v, o);
    }
  }

  lemma {:fuel Holds, 0} {:fuel CanonSchema, 0, 1} {:fuel Refs, 0}
  PrefixItemsCanonical(root: Root, ranks: map<string, nat>, rank: nat, s: Schema, v: Json, o: Oracles)
    requires Evaluable(root, ranks, rank, s) && s.Node?
    ensures CanonKeyword(root, ranks, rank, s, v, o, KPrefixItems)
    decreases Size(v), rank, s, 8
  {
    var root' := Canon(root);
    var s' := CanonSchema(s);
    CanonicalNode(s);
    var k := s.keywords;
    var k' := s'.keywords;
    var top := RootRank(root);
    CanonKeepsEvaluable(root, ranks, rank, s);
    CanonKeepsDefs(root);
    ChildrenWithinRank(root, ranks, s, rank);
    ChildrenWithinRank(root', ranks, s', rank);
    PartsAreSmaller(v);
    if v.Arr? && k.prefixItems.Schemas? {
      forall i | 0 <= i < |k.prefixItems.value| && i < |v.items|
        ensures k'.prefixItems.value[i] == CanonSchema(k.prefixItems.value[i])
        ensures CanonAnswer(root, ranks, top, k.prefixItems.value[i], v.items[i], o)
      {
        CanonicalAt(s, k.prefixItems.value, i);
        HoldsCanonical(root, ranks, top, k.prefixItems.value[i], v.items[i], o);
      }
    }
  }

  lemma {:fuel Holds, 0} {:fuel CanonSchema, 0, 1} {:fuel Refs, 0}
  ItemsCanonical(root: Root, ranks: map<string, nat>, rank: nat, s: Schema, v: Json, o: Oracles)
    requires Evaluable(root, ranks, rank, s) && s.Node?
    ensures CanonKeyword(root, ranks, rank, s, v, o, KItems)
    decreases Size(v), rank, s, 8
  {
    var root' := Canon(root);
    var s' := CanonSchema(s);
    CanonicalNode(s);
    var k := s.keywords;
    var k' := s'.keywords;
    var top := RootRank(root);
    CanonKeepsEvaluable(root, ranks, rank, s);
    CanonKeepsDefs(root);
    ChildrenWithinRank(root, ranks, s, rank);
    ChildrenWithinRank(root', ranks, s', rank);
    PartsAreSmaller(v);
    if v.Arr? && k.items.Some? {
      forall i | 0 <= i < |v.items|
        ensures CanonAnswer(root, ranks, top, k.items.value, v.items[i], o)
      {
        HoldsCanonical(root, ranks, top, k.items.value, v.items[i], o);
      }
    }
  }

  lemma {:fuel Holds, 0} {:fuel CanonSchema, 0, 1} {:fuel Refs, 0}
  ContainsCanonical(root: Root, ranks: map<string, nat>, rank: nat, s: Schema, v: Json, o: Oracles)
    requires Evaluable(root, ranks, rank, s) && s.Node?
    ensures CanonKeyword(root, ranks, rank, s, v, o, KContains)
    decreases Size(v), rank, s, 8
  {
    var root' := Canon(root);
    var s' := CanonSchema(s);
    CanonicalNode(s);
    var k := s.keywords;
    var k' := s'.keywords;
    var top := RootRank(root);
    CanonKeepsEvaluable(root, ranks, rank, s);
    CanonKeepsDefs(root);
    ChildrenWithinRank(root, ranks, s, rank);
    ChildrenWithinRank(root', ranks, s', rank);
    PartsAreSmaller(v);
    if v.Arr? && k.contains.Some? {
      forall i | 0 <= i < |v.items|
        ensures CanonAnswer(root, ranks, top, k.contains.value, v.items[i], o)
      {
        HoldsCanonical(root, ranks, top, k.contains.value, v.items[i], o);
      }
    }
  }

  lemma {:fuel Holds, 0} {:fuel CanonSchema, 0, 1} {:fuel Refs, 0} {:isolate_assertions}
  PropertiesCanonical(root: Root, ranks: map<string, nat>, rank: nat, s: Schema, v: Json, o: Oracles)
    requires Evaluable(root, ranks, rank, s) && s.Node?
    ensures CanonKeyword(root, ranks, rank, s, v, o, KProperties)
    decreases Size(v), rank, s, 8
  {
    var root' := Canon(root);
    var s' := CanonSchema(s);
    CanonicalNode(s);
    var k := s.keywords;
    var k' := s'.keywords;
    var top := RootRank(root);
    CanonKeepsEvaluable(root, ranks, rank, s);
    CanonKeepsDefs(root);
    ChildrenWithinRank(root, ranks, s, rank);
    ChildrenWithinRank(root', ranks, s', rank);
    PartsAreSmaller(v);
    if v.Obj? && k.properties.Properties? {
      var entries := k.properties.value;
      var entries' := k'.properties.value;
      if KeywordHolds(root, ranks, rank, s, KProperties, v, o) {
        forall m, p | 0 <= m < |v.members| && 0 <= p < |entries'| && v.members[m].0 == k'.properties.value[p].0
          ensures Holds(root', ranks, top, entries'[p].1, v.members[m].1, o)
        {
          CanonicalEntryAt(s, entries, p);
          HoldsCanonical(root, ranks, top, entries[p].1, v.members[m].1, o);
        }
        assert KeywordHolds(root', ranks, rank, s', KProperties, v, o);
      }
      if KeywordHolds(root', ranks, rank, s', KProperties, v, o) {
        forall m, p | 0 <= m < |v.members| && 0 <= p < |entries| && v.members[m].0 == k.properties.value[p].0
          ensures Holds(root, ranks, top, entries[p].1, v.members[m].1, o)
        {
          CanonicalEntryAt(s, entries, p);
          HoldsCanonical(root, ranks, top, entries[p].1, v.members[m].1, o);
        }
        assert KeywordHolds(root, ranks, rank, s, KProperties, v, o);
      }
    }
  }

  lemma {:fuel Holds, 0} {:fuel CanonSchema, 0, 1} {:fuel Refs, 0} {:isolate_assertions}
  PatternPropertiesCanonical(root: Root, ranks: map<string, nat>, rank: nat, s: Schema, v: Json, o: Oracles)
    requires Evaluable(root, ranks, rank, s) && s.Node?
    ensures CanonKeyword(root, ranks, rank, s, v, o, KPatternProperties)
    decreases Size(v), rank, s, 8
  {
    var root' := Canon(root);
    var s' := CanonSchema(s);
    CanonicalNode(s);
    var k := s.keywords;
    var k' := s'.keywords;
    var top := RootRank(root);
    CanonKeepsEvaluable(root, ranks, rank, s);
    CanonKeepsDefs(root);
    ChildrenWithinRank(root, ranks, s, rank);
    ChildrenWithinRank(root', ranks, s', rank);
    PartsAreSmaller(v);
    if v.Obj? && k.patternProperties.Patterns? {
      var entries := k.patternProperties.value;
      var entries' := k'.patternProperties.value;
      if KeywordHolds(root, ranks, rank, s, KPatternProperties, v, o) {
        forall m, p | 0 <= m < |v.members| && 0 <= p < |entries'| && Matches(o, k'.patternProperties.value[p].0, v.members[m].0)
          ensures Holds(root', ranks, top, entries'[p].1, v.members[m].1, o)
        {
          CanonicalEntryAt(s, entries, p);
          HoldsCanonical(root, ranks, top, entries[p].1, v.members[m].1, o);
        }
        assert KeywordHolds(root', ranks, rank, s', KPatternProperties, v, o);
      }
      if KeywordHolds(root', ranks, rank, s', KPatternProperties, v, o) {
        forall m, p | 0 <= m < |v.members| && 0 <= p < |entries| && Matches(o, k.patternProperties.value[p].0, v.members[m].0)
          ensures Holds(root, ranks, top, entries[p].1, v.members[m].1, o)
        {
          CanonicalEntryAt(s, entries, p);
          HoldsCanonical(root, ranks, top, entries[p].1, v.members[m].1, o);
        }
        assert KeywordHolds(root, ranks, rank, s, KPatternProperties, v, o);
      }
    }
  }

  lemma {:fuel Holds, 0} {:fuel CanonSchema, 0, 1} {:fuel Refs, 0}
  AdditionalPropertiesCanonical(root: Root, ranks: map<string, nat>, rank: nat, s: Schema, v: Json, o: Oracles)
    requires Evaluable(root, ranks, rank, s) && s.Node?
    ensures CanonKeyword(root, ranks, rank, s, v, o, KAdditionalProperties)
    decreases Size(v), rank, s, 8
  {
    var root' := Canon(root);
    var s' := CanonSchema(s);
    CanonicalNode(s);
    var k := s.keywords;
    var k' := s'.keywords;
    var top := RootRank(root);
    CanonKeepsEvaluable(root, ranks, rank, s);
    CanonKeepsDefs(root);
    ChildrenWithinRank(root, ranks, s, rank);
    ChildrenWithinRank(root', ranks, s', rank);
    PartsAreSmaller(v);
    if v.Obj? && k.additionalProperties.Some? {
      forall m | 0 <= m < |v.members|
        ensures CanonAnswer(root, ranks, top, k.additionalProperties.value, v.members[m].1, o)
        ensures IsAdditional(k', v.members[m].0, o) <==> IsAdditional(k, v.members[m].0, o)
      {
        HoldsCanonical(root, ranks, top, k.additionalProperties.value, v.members[m].1, o);
        CanonGoverning(s, v.members[m].0, o);
      }
    }
  }

  lemma {:fuel Holds, 0} {:fuel CanonSchema, 0, 1} {:fuel Refs, 0}
  PropertyNamesCanonical(root: Root, ranks: map<string, nat>, rank: nat, s: Schema, v: Json, o: Oracles)
    requires Evaluable(root, ranks, rank, s) && s.Node?
    ensures CanonKeyword(root, ranks, rank, s, v, o, KPropertyNames)
    decreases Size(v), rank, s, 8
  {
    var root' := Canon(root);
    var s' := CanonSchema(s);
    CanonicalNode(s);
    var k := s.keywords;
    var k' := s'.keywords;
    var top := RootRank(root);
    CanonKeepsEvaluable(root, ranks, rank, s);
    CanonKeepsDefs(root);
    ChildrenWithinRank(root, ranks, s, rank);
    ChildrenWithinRank(root', ranks, s', rank);
    PartsAreSmaller(v);
    if v.Obj? && k.propertyNames.Some? {
      forall m | 0 <= m < |v.members|
        ensures (KeyIsSmaller(v, m);
                 CanonAnswer(root, ranks, rank, k.propertyNames.value, Str(v.members[m].0), o))
      {
        KeyIsSmaller(v, m);
        HoldsCanonical(root, ranks, rank, k.propertyNames.value, Str(v.members[m].0), o);
      }
    }
  }

  // The canonical form changes neither the names of `properties` nor the Patterns of
  // `patternProperties`, so `additionalProperties` governs the same members.
  lemma CanonGoverning(s: Schema, key: string, o: Oracles)
    requires s.Node?
    ensures CanonSchema(s).Node?
    ensures IsAdditional(CanonSchema(s).keywords, key, o) <==> IsAdditional(s.keywords, key, o)
  {
    CanonNamed(s, key);
    CanonMatched(s, key, o);
  }

  lemma {:fuel CanonSchema, 0, 1} {:isolate_assertions} CanonNamed(s: Schema, key: string)
    requires s.Node?
    ensures CanonSchema(s).Node?
    ensures NamedByProperties(CanonSchema(s).keywords, key) <==> NamedByProperties(s.keywords, key)
  {
    CanonicalNode(s);
    var k := s.keywords;
    var k' := CanonSchema(s).keywords;
    if NamedByProperties(k', key) {
      var p :| 0 <= p < |k'.properties.value| && k'.properties.value[p].0 == key;
      CanonicalEntryAt(s, k.properties.value, p);
      assert k.properties.value[p].0 == key;
    }
    if NamedByProperties(k, key) {
      var p :| 0 <= p < |k.properties.value| && k.properties.value[p].0 == key;
      CanonicalEntryAt(s, k.properties.value, p);
      assert k'.properties.value[p].0 == key;
    }
  }

  lemma {:fuel CanonSchema, 0, 1} {:isolate_assertions} CanonMatched(s: Schema, key: string, o: Oracles)
    requires s.Node?
    ensures CanonSchema(s).Node?
    ensures MatchedByPatternProperties(CanonSchema(s).keywords, key, o)
       <==> MatchedByPatternProperties(s.keywords, key, o)
  {
    CanonicalNode(s);
    var k := s.keywords;
    var k' := CanonSchema(s).keywords;
    if MatchedByPatternProperties(k', key, o) {
      var p :| 0 <= p < |k'.patternProperties.value| && Matches(o, k'.patternProperties.value[p].0, key);
      CanonicalEntryAt(s, k.patternProperties.value, p);
      assert Matches(o, k.patternProperties.value[p].0, key);
    }
    if MatchedByPatternProperties(k, key, o) {
      var p :| 0 <= p < |k.patternProperties.value| && Matches(o, k.patternProperties.value[p].0, key);
      CanonicalEntryAt(s, k.patternProperties.value, p);
      assert Matches(o, k'.patternProperties.value[p].0, key);
    }
  }
  // ---------------------------------------------------------------------
  // Theorem K7: the canonical form is faithful
  // ---------------------------------------------------------------------

  // The equality of Requirement 2 criterion 7 on two schemas: the same
  // keywords with equal values at every location, with `required`, `enum`,
  // `type` and each list of `dependentRequired` compared as sets and the
  // annotation-field entries `$schema` and `x-provenance` left out.
  ghost predicate SameSchema(s: Schema, t: Schema)
    decreases s, 1
  {
    match s
    case True => t.True?
    case False => t.False?
    case Node(k) =>
      t.Node? &&
      var j := t.keywords;
      && SamePlain(k, j)
      && SameOption(s, k.additionalProperties, j.additionalProperties)
      && SameOption(s, k.propertyNames, j.propertyNames)
      && SameOption(s, k.items, j.items)
      && SameOption(s, k.contains, j.contains)
      && SameOption(s, k.not, j.not)
      && SameOption(s, k.if_, j.if_)
      && SameOption(s, k.then_, j.then_)
      && SameOption(s, k.else_, j.else_)
      && k.prefixItems.Schemas? == j.prefixItems.Schemas?
      && (k.prefixItems.Schemas? ==> SameAll(s, k.prefixItems.value, j.prefixItems.value))
      && k.anyOf.Schemas? == j.anyOf.Schemas?
      && (k.anyOf.Schemas? ==> SameAll(s, k.anyOf.value, j.anyOf.value))
      && k.oneOf.Schemas? == j.oneOf.Schemas?
      && (k.oneOf.Schemas? ==> SameAll(s, k.oneOf.value, j.oneOf.value))
      && k.allOf.Schemas? == j.allOf.Schemas?
      && (k.allOf.Schemas? ==> SameAll(s, k.allOf.value, j.allOf.value))
      && k.properties.Properties? == j.properties.Properties?
      && (k.properties.Properties? ==> SameEntries(s, k.properties.value, j.properties.value))
      && k.patternProperties.Patterns? == j.patternProperties.Patterns?
      && (k.patternProperties.Patterns? ==> SameEntries(s, k.patternProperties.value, j.patternProperties.value))
  }

  // Both absent, or both present and equal in that sense. `owner` is the
  // schema that holds `a`; it is there for termination only.
  ghost predicate SameOption(owner: Schema, a: Option<Schema>, b: Option<Schema>)
    requires a.Some? ==> a.value < owner
    decreases owner, 0
  {
    a.Some? == b.Some? && (a.Some? ==> SameSchema(a.value, b.value))
  }

  ghost predicate SameAll(owner: Schema, xs: seq<Schema>, ys: seq<Schema>)
    requires forall i | 0 <= i < |xs| :: xs[i] < owner
    decreases owner, 0
  {
    |xs| == |ys| && forall i | 0 <= i < |xs| :: SameSchema(xs[i], ys[i])
  }

  ghost predicate SameEntries<K>(owner: Schema, xs: seq<(K, Schema)>, ys: seq<(K, Schema)>)
    requires forall i | 0 <= i < |xs| :: xs[i].1 < owner
    decreases owner, 0
  {
    |xs| == |ys| && forall i | 0 <= i < |xs| :: xs[i].0 == ys[i].0 && SameSchema(xs[i].1, ys[i].1)
  }

  // The equality of Requirement 2 criterion 7 on two schema documents: the
  // root schemas and the entries of the same names.
  ghost predicate Same(a: Root, b: Root)
  {
    && SameSchema(a.schema, b.schema)
    && a.defs.Keys == b.defs.Keys
    && forall name | name in a.defs :: SameSchema(a.defs[name], b.defs[name])
  }

  lemma {:fuel CanonSchema, 0, 1} AllEqual(s: Schema, xs: seq<Schema>, t: Schema, ys: seq<Schema>)
    requires forall i | 0 <= i < |xs| :: xs[i] < s
    requires forall i | 0 <= i < |ys| :: ys[i] < t
    requires |xs| == |ys|
    requires forall i | 0 <= i < |xs| :: CanonSchema(xs[i]) == CanonSchema(ys[i])
    ensures CanonAll(s, xs) == CanonAll(t, ys)
  {
    forall i | 0 <= i < |xs|
      ensures CanonAll(s, xs)[i] == CanonAll(t, ys)[i]
    {
      CanonicalAt(s, xs, i);
      CanonicalAt(t, ys, i);
    }
  }

  lemma {:fuel CanonSchema, 0, 1} EntriesEqual<K>(s: Schema, xs: seq<(K, Schema)>, t: Schema, ys: seq<(K, Schema)>)
    requires forall i | 0 <= i < |xs| :: xs[i].1 < s
    requires forall i | 0 <= i < |ys| :: ys[i].1 < t
    requires |xs| == |ys|
    requires forall i | 0 <= i < |xs| :: xs[i].0 == ys[i].0 && CanonSchema(xs[i].1) == CanonSchema(ys[i].1)
    ensures CanonEntries(s, xs) == CanonEntries(t, ys)
  {
    forall i | 0 <= i < |xs|
      ensures CanonEntries(s, xs)[i] == CanonEntries(t, ys)[i]
    {
      CanonicalEntryAt(s, xs, i);
      CanonicalEntryAt(t, ys, i);
    }
  }

  // Two schemas equal in the sense of criterion 7 have one canonical form.
  lemma {:fuel CanonSchema, 0, 1} {:fuel SameSchema, 1, 2} SameGivesEqual(s: Schema, t: Schema)
    requires SameSchema(s, t)
    ensures CanonSchema(s) == CanonSchema(t)
    decreases s
  {
    CanonicalLeaf();
    if s.Node? {
      var k, j := s.keywords, t.keywords;
      CanonicalNode(s);
      CanonicalNode(t);
      var k', j' := CanonSchema(s).keywords, CanonSchema(t).keywords;
      PlainGoesBySame(k, j);
      assert Lists(k') == Lists(j');
      assert {:split_here} true;
      if k.additionalProperties.Some? {
        SameGivesEqual(k.additionalProperties.value, j.additionalProperties.value);
      }
      assert k'.additionalProperties == j'.additionalProperties;
      assert {:split_here} true;
      if k.propertyNames.Some? {
        SameGivesEqual(k.propertyNames.value, j.propertyNames.value);
      }
      assert k'.propertyNames == j'.propertyNames;
      assert {:split_here} true;
      if k.items.Some? {
        SameGivesEqual(k.items.value, j.items.value);
      }
      assert k'.items == j'.items;
      assert {:split_here} true;
      if k.contains.Some? {
        SameGivesEqual(k.contains.value, j.contains.value);
      }
      assert k'.contains == j'.contains;
      assert {:split_here} true;
      if k.not.Some? {
        SameGivesEqual(k.not.value, j.not.value);
      }
      assert k'.not == j'.not;
      assert {:split_here} true;
      if k.if_.Some? {
        SameGivesEqual(k.if_.value, j.if_.value);
      }
      assert k'.if_ == j'.if_;
      assert {:split_here} true;
      if k.then_.Some? {
        SameGivesEqual(k.then_.value, j.then_.value);
      }
      assert k'.then_ == j'.then_;
      assert {:split_here} true;
      if k.else_.Some? {
        SameGivesEqual(k.else_.value, j.else_.value);
      }
      assert k'.else_ == j'.else_;
      assert {:split_here} true;
      if k.prefixItems.Schemas? {
        forall i | 0 <= i < |k.prefixItems.value|
          ensures CanonSchema(k.prefixItems.value[i]) == CanonSchema(j.prefixItems.value[i])
        {
          SameGivesEqual(k.prefixItems.value[i], j.prefixItems.value[i]);
        }
        AllEqual(s, k.prefixItems.value, t, j.prefixItems.value);
      }
      assert k'.prefixItems == j'.prefixItems;
      assert {:split_here} true;
      if k.anyOf.Schemas? {
        forall i | 0 <= i < |k.anyOf.value|
          ensures CanonSchema(k.anyOf.value[i]) == CanonSchema(j.anyOf.value[i])
        {
          SameGivesEqual(k.anyOf.value[i], j.anyOf.value[i]);
        }
        AllEqual(s, k.anyOf.value, t, j.anyOf.value);
      }
      assert k'.anyOf == j'.anyOf;
      assert {:split_here} true;
      if k.oneOf.Schemas? {
        forall i | 0 <= i < |k.oneOf.value|
          ensures CanonSchema(k.oneOf.value[i]) == CanonSchema(j.oneOf.value[i])
        {
          SameGivesEqual(k.oneOf.value[i], j.oneOf.value[i]);
        }
        AllEqual(s, k.oneOf.value, t, j.oneOf.value);
      }
      assert k'.oneOf == j'.oneOf;
      assert {:split_here} true;
      if k.allOf.Schemas? {
        forall i | 0 <= i < |k.allOf.value|
          ensures CanonSchema(k.allOf.value[i]) == CanonSchema(j.allOf.value[i])
        {
          SameGivesEqual(k.allOf.value[i], j.allOf.value[i]);
        }
        AllEqual(s, k.allOf.value, t, j.allOf.value);
      }
      assert k'.allOf == j'.allOf;
      assert {:split_here} true;
      if k.properties.Properties? {
        forall i | 0 <= i < |k.properties.value|
          ensures CanonSchema(k.properties.value[i].1) == CanonSchema(j.properties.value[i].1)
        {
          SameGivesEqual(k.properties.value[i].1, j.properties.value[i].1);
        }
        EntriesEqual(s, k.properties.value, t, j.properties.value);
      }
      assert k'.properties == j'.properties;
      assert {:split_here} true;
      if k.patternProperties.Patterns? {
        forall i | 0 <= i < |k.patternProperties.value|
          ensures CanonSchema(k.patternProperties.value[i].1) == CanonSchema(j.patternProperties.value[i].1)
        {
          SameGivesEqual(k.patternProperties.value[i].1, j.patternProperties.value[i].1);
        }
        EntriesEqual(s, k.patternProperties.value, t, j.patternProperties.value);
      }
      assert k'.patternProperties == j'.patternProperties;
      assert {:split_here} true;
      assert k'.type_ == j'.type_ && k'.required == j'.required && k'.enum == j'.enum;
      assert k'.dependentRequired == j'.dependentRequired && k'.annotations == j'.annotations;
      assert k'.const_ == j'.const_ && k'.format == j'.format && k'.pattern == j'.pattern;
      assert k'.minimum == j'.minimum && k'.maximum == j'.maximum;
      assert k'.exclusiveMinimum == j'.exclusiveMinimum && k'.exclusiveMaximum == j'.exclusiveMaximum;
      assert {:split_here} true;
      assert k'.minLength == j'.minLength && k'.maxLength == j'.maxLength;
      assert k'.minItems == j'.minItems && k'.maxItems == j'.maxItems;
      assert k'.minProperties == j'.minProperties && k'.maxProperties == j'.maxProperties;
      assert k'.uniqueItems == j'.uniqueItems && k'.ref == j'.ref;
      assert {:split_here} true;
      assert k' == j';
    }
  }

  // Two schemas with one canonical form are equal in the sense of criterion 7.
  lemma {:fuel CanonSchema, 0, 1} {:fuel SameSchema, 1, 2} EqualGivesSame(s: Schema, t: Schema)
    requires CanonSchema(s) == CanonSchema(t)
    ensures SameSchema(s, t)
    decreases s
  {
    CanonicalLeaf();
    if t.Node? {
      CanonicalNode(t);
    }
    if s.Node? {
      CanonicalNode(s);
      var k, j := s.keywords, t.keywords;
      var k', j' := CanonSchema(s).keywords, CanonSchema(t).keywords;
      assert k' == j';
      PlainGoesBySame(k, j);
      assert Scalars(k) == Scalars(j);
      assert SamePlain(k, j);
      assert {:split_here} true;
      assert k'.additionalProperties == j'.additionalProperties;
      if k.additionalProperties.Some? {
        EqualGivesSame(k.additionalProperties.value, j.additionalProperties.value);
      }
      assert SameOption(s, k.additionalProperties, j.additionalProperties);
      assert {:split_here} true;
      assert k'.propertyNames == j'.propertyNames;
      if k.propertyNames.Some? {
        EqualGivesSame(k.propertyNames.value, j.propertyNames.value);
      }
      assert SameOption(s, k.propertyNames, j.propertyNames);
      assert {:split_here} true;
      assert k'.items == j'.items;
      if k.items.Some? {
        EqualGivesSame(k.items.value, j.items.value);
      }
      assert SameOption(s, k.items, j.items);
      assert {:split_here} true;
      assert k'.contains == j'.contains;
      if k.contains.Some? {
        EqualGivesSame(k.contains.value, j.contains.value);
      }
      assert SameOption(s, k.contains, j.contains);
      assert {:split_here} true;
      assert k'.not == j'.not;
      if k.not.Some? {
        EqualGivesSame(k.not.value, j.not.value);
      }
      assert SameOption(s, k.not, j.not);
      assert {:split_here} true;
      assert k'.if_ == j'.if_;
      if k.if_.Some? {
        EqualGivesSame(k.if_.value, j.if_.value);
      }
      assert SameOption(s, k.if_, j.if_);
      assert {:split_here} true;
      assert k'.then_ == j'.then_;
      if k.then_.Some? {
        EqualGivesSame(k.then_.value, j.then_.value);
      }
      assert SameOption(s, k.then_, j.then_);
      assert {:split_here} true;
      assert k'.else_ == j'.else_;
      if k.else_.Some? {
        EqualGivesSame(k.else_.value, j.else_.value);
      }
      assert SameOption(s, k.else_, j.else_);
      assert {:split_here} true;
      assert k'.prefixItems == j'.prefixItems;
      if k.prefixItems.Schemas? {
        forall i | 0 <= i < |k.prefixItems.value|
          ensures SameSchema(k.prefixItems.value[i], j.prefixItems.value[i])
        {
          CanonicalAt(s, k.prefixItems.value, i);
          CanonicalAt(t, j.prefixItems.value, i);
          EqualGivesSame(k.prefixItems.value[i], j.prefixItems.value[i]);
        }
        assert SameAll(s, k.prefixItems.value, j.prefixItems.value);
      }
      assert {:split_here} true;
      assert k'.anyOf == j'.anyOf;
      if k.anyOf.Schemas? {
        forall i | 0 <= i < |k.anyOf.value|
          ensures SameSchema(k.anyOf.value[i], j.anyOf.value[i])
        {
          CanonicalAt(s, k.anyOf.value, i);
          CanonicalAt(t, j.anyOf.value, i);
          EqualGivesSame(k.anyOf.value[i], j.anyOf.value[i]);
        }
        assert SameAll(s, k.anyOf.value, j.anyOf.value);
      }
      assert {:split_here} true;
      assert k'.oneOf == j'.oneOf;
      if k.oneOf.Schemas? {
        forall i | 0 <= i < |k.oneOf.value|
          ensures SameSchema(k.oneOf.value[i], j.oneOf.value[i])
        {
          CanonicalAt(s, k.oneOf.value, i);
          CanonicalAt(t, j.oneOf.value, i);
          EqualGivesSame(k.oneOf.value[i], j.oneOf.value[i]);
        }
        assert SameAll(s, k.oneOf.value, j.oneOf.value);
      }
      assert {:split_here} true;
      assert k'.allOf == j'.allOf;
      if k.allOf.Schemas? {
        forall i | 0 <= i < |k.allOf.value|
          ensures SameSchema(k.allOf.value[i], j.allOf.value[i])
        {
          CanonicalAt(s, k.allOf.value, i);
          CanonicalAt(t, j.allOf.value, i);
          EqualGivesSame(k.allOf.value[i], j.allOf.value[i]);
        }
        assert SameAll(s, k.allOf.value, j.allOf.value);
      }
      assert {:split_here} true;
      assert k'.properties == j'.properties;
      if k.properties.Properties? {
        forall i | 0 <= i < |k.properties.value|
          ensures k.properties.value[i].0 == j.properties.value[i].0
          ensures SameSchema(k.properties.value[i].1, j.properties.value[i].1)
        {
          CanonicalEntryAt(s, k.properties.value, i);
          CanonicalEntryAt(t, j.properties.value, i);
          EqualGivesSame(k.properties.value[i].1, j.properties.value[i].1);
        }
        assert SameEntries(s, k.properties.value, j.properties.value);
      }
      assert {:split_here} true;
      assert k'.patternProperties == j'.patternProperties;
      if k.patternProperties.Patterns? {
        forall i | 0 <= i < |k.patternProperties.value|
          ensures k.patternProperties.value[i].0 == j.patternProperties.value[i].0
          ensures SameSchema(k.patternProperties.value[i].1, j.patternProperties.value[i].1)
        {
          CanonicalEntryAt(s, k.patternProperties.value, i);
          CanonicalEntryAt(t, j.patternProperties.value, i);
          EqualGivesSame(k.patternProperties.value[i].1, j.patternProperties.value[i].1);
        }
        assert SameEntries(s, k.patternProperties.value, j.patternProperties.value);
      }
      assert {:split_here} true;
    }
  }

  // Kernel theorem K7 (Requirements 37.7, 2.3 and 2.7). `Canon` is idempotent,
  // the canonical form accepts exactly the values the document accepts, and
  // two documents have identical canonical forms if and only if they are
  // equal under Requirement 2 criterion 7.
  //
  // The helper is `SortGoesByMembers`: sorting and removing duplicates does
  // not change the members of a list, and two lists with the same members sort
  // to the same list.
  //
  // Mutation register (verification/mutations.toml, K7). A code mutation,
  // `CanonPlain` leaving `type` as it is, makes `PlainGoesBySame` fail, on
  // which this lemma rests: two `type` lists with the same members in two
  // orders are equal in the sense of criterion 7 and would keep two forms. A
  // statement mutation, the second clause without its hypothesis
  // `Guarded(a)`, makes this lemma fail: the canonical form of a document
  // that is not Guarded is not Guarded, and `Valid` is not defined for it.
  lemma CanonFaithful(a: Root, b: Root, v: Json, o: Oracles)
    ensures Canon(Canon(a)) == Canon(a)
    ensures Guarded(a) ==> Guarded(Canon(a)) && (Valid.Valid(a, v, o) <==> Valid.Valid(Canon(a), v, o))
    ensures Canon(a) == Canon(b) <==> Same(a, b)
  {
    CanonIsIdempotent(a);
    if Guarded(a) {
      CanonAccepts(a, v, o);
    }
    assert Canon(a).defs.Keys == a.defs.Keys && Canon(b).defs.Keys == b.defs.Keys;
    if Canon(a) == Canon(b) {
      assert a.defs.Keys == b.defs.Keys;
      EqualGivesSame(a.schema, b.schema);
      forall name | name in a.defs
        ensures SameSchema(a.defs[name], b.defs[name])
      {
        assert Canon(a).defs[name] == Canon(b).defs[name];
        EqualGivesSame(a.defs[name], b.defs[name]);
      }
    }
    if Same(a, b) {
      SameGivesEqual(a.schema, b.schema);
      forall name | name in a.defs
        ensures Canon(a).defs[name] == Canon(b).defs[name]
      {
        SameGivesEqual(a.defs[name], b.defs[name]);
      }
      assert Canon(a).schema == Canon(b).schema;
      assert Canon(a).defs == Canon(b).defs;
      assert Canon(a) == Canon(b);
    }
  }

  // The canonical form of a Guarded document is Guarded and accepts what the
  // document accepts.
  lemma CanonAccepts(root: Root, v: Json, o: Oracles)
    requires Guarded(root)
    ensures Guarded(Canon(root))
    ensures Valid.Valid(root, v, o) <==> Valid.Valid(Canon(root), v, o)
  {
    CanonKeepsGuard(root);
    RootIsWithinRank(root, Ranks(root));
    HoldsCanonical(root, Ranks(root), RootRank(root), root.schema, v, o);
  }

  // ---------------------------------------------------------------------
  // Fold and Unfold
  // ---------------------------------------------------------------------

  // A schema object that is only a reference to the entry `name`.
  function Reference(name: string): (s: Schema)
    ensures s == RefTo(name)
  {
    Node(EmptyKeywords.(ref := Some(name)))
  }

  // The schema with `c` in place of the subschema the pointer leads to, as
  // `Disjoint.Below` reads pointers; `None` when the pointer leads nowhere.
  function Put(s: Schema, p: Pointer, c: Schema): Option<Schema>
    decreases |p|
  {
    if p == [] then Some(c)
    else if !s.Node? then None
    else
      var slot := W.SlotOf(s.keywords, p[0], p[1..]);
      if slot.None? then None
      else
        var inner := Put(W.Child(s.keywords, slot.value.0), slot.value.1, c);
        if inner.None? then None else Some(Node(W.WithChild(s.keywords, slot.value.0, inner.value)))
  }

  // The document with `c` in place of the subschema the pointer names, as
  // `Disjoint.At` reads pointers.
  function PutAt(root: Root, p: Pointer, c: Schema): Option<Root>
  {
    if |p| >= 2 && p[0] == "$defs" then
      if p[1] in root.defs then
        var s := Put(root.defs[p[1]], p[2..], c);
        if s.Some? then Some(Root(root.schema, root.defs[p[1] := s.value])) else None
      else None
    else
      var s := Put(root.schema, p, c);
      if s.Some? then Some(Root(s.value, root.defs)) else None
  }

  // What `Fold` and `Unfold` return: the document, or why there is none.
  // `NoSuchPlace`: the pointer names no subschema. `OtherEntry`: the name is
  // taken by an entry that is not the subschema. `NoReference`: the subschema
  // is not a schema object that is only a `$ref` to an entry. `Unguarded`: the
  // document that would result is not Guarded.
  datatype Refolding = Refolded(root: Root) | NoSuchPlace | OtherEntry | NoReference | Unguarded

  // Kernel function `Fold` (Requirement 37.9): the document with a `$ref` to
  // the entry `name` in place of the subschema the pointer names. A fresh
  // name gets the subschema as its entry; a taken name must hold an entry
  // identical to the subschema. The result is Guarded: `Guard` is asked.
  function Fold(root: Root, p: Pointer, name: string): (r: Refolding)
    ensures r.Refolded? ==> Guarded(r.root)
  {
    var sub := D.At(root, p);
    if sub.None? then NoSuchPlace
    else if name in root.defs && root.defs[name] != sub.value then OtherEntry
    else
      var put := PutAt(root, p, Reference(name));
      if put.None? then NoSuchPlace
      else
        var folded := Root(put.value.schema, put.value.defs[name := sub.value]);
        GuardDecidesGuarded(folded);
        if Guard.Guard(folded).None? then Unguarded else Refolded(folded)
  }

  // Kernel function `Unfold` (Requirement 37.9): the document with the entry
  // a `$ref` names in place of the `$ref` the pointer names.
  function Unfold(root: Root, p: Pointer): (r: Refolding)
    ensures r.Refolded? ==> Guarded(r.root)
  {
    var sub := D.At(root, p);
    if sub.None? then NoSuchPlace
    else if !sub.value.Node? || sub.value.keywords.ref.None? then NoReference
    else
      var name := sub.value.keywords.ref.value;
      if sub.value != Reference(name) || name !in root.defs then NoReference
      else
        var put := PutAt(root, p, root.defs[name]);
        if put.None? then NoSuchPlace
        else
          GuardDecidesGuarded(put.value);
          if Guard.Guard(put.value).None? then Unguarded else Refolded(put.value)
  }

  // ---------------------------------------------------------------------
  // Two schemas that differ by references to one entry
  // ---------------------------------------------------------------------

  // `t` is `s` with, in some places, a `$ref` to the entry `name` where `s`
  // holds the schema `sub`.
  ghost predicate Rel(sub: Schema, name: string, s: Schema, t: Schema)
    decreases s, 2
  {
    || t == s
    || (s == sub && t == RefTo(name))
    || (s.Node? && t.Node? && Structural(sub, name, s, t))
  }

  // Two schema objects with the same keywords, whose subschemas are related.
  ghost predicate Structural(sub: Schema, name: string, s: Schema, t: Schema)
    requires s.Node? && t.Node?
    decreases s, 1
  {
    var k, j := s.keywords, t.keywords;
    && Lists(k) == Lists(j) && Scalars(k) == Scalars(j)
    && RelOption(sub, name, s, k.additionalProperties, j.additionalProperties)
    && RelOption(sub, name, s, k.propertyNames, j.propertyNames)
    && RelOption(sub, name, s, k.items, j.items)
    && RelOption(sub, name, s, k.contains, j.contains)
    && RelOption(sub, name, s, k.not, j.not)
    && RelOption(sub, name, s, k.if_, j.if_)
    && RelOption(sub, name, s, k.then_, j.then_)
    && RelOption(sub, name, s, k.else_, j.else_)
    && k.prefixItems.Schemas? == j.prefixItems.Schemas?
    && (k.prefixItems.Schemas? ==> RelAll(sub, name, s, k.prefixItems.value, j.prefixItems.value))
    && k.anyOf.Schemas? == j.anyOf.Schemas?
    && (k.anyOf.Schemas? ==> RelAll(sub, name, s, k.anyOf.value, j.anyOf.value))
    && k.oneOf.Schemas? == j.oneOf.Schemas?
    && (k.oneOf.Schemas? ==> RelAll(sub, name, s, k.oneOf.value, j.oneOf.value))
    && k.allOf.Schemas? == j.allOf.Schemas?
    && (k.allOf.Schemas? ==> RelAll(sub, name, s, k.allOf.value, j.allOf.value))
    && k.properties.Properties? == j.properties.Properties?
    && (k.properties.Properties? ==> RelEntries(sub, name, s, k.properties.value, j.properties.value))
    && k.patternProperties.Patterns? == j.patternProperties.Patterns?
    && (k.patternProperties.Patterns? ==> RelEntries(sub, name, s, k.patternProperties.value, j.patternProperties.value))
  }

  ghost predicate RelOption(sub: Schema, name: string, owner: Schema, a: Option<Schema>, b: Option<Schema>)
    requires a.Some? ==> a.value < owner
    decreases owner, 0
  {
    a.Some? == b.Some? && (a.Some? ==> Rel(sub, name, a.value, b.value))
  }

  ghost predicate RelAll(sub: Schema, name: string, owner: Schema, xs: seq<Schema>, ys: seq<Schema>)
    requires forall i | 0 <= i < |xs| :: xs[i] < owner
    decreases owner, 0
  {
    |xs| == |ys| && forall i | 0 <= i < |xs| :: Rel(sub, name, xs[i], ys[i])
  }

  ghost predicate RelEntries<K>(sub: Schema, name: string, owner: Schema, xs: seq<(K, Schema)>, ys: seq<(K, Schema)>)
    requires forall i | 0 <= i < |xs| :: xs[i].1 < owner
    decreases owner, 0
  {
    |xs| == |ys| && forall i | 0 <= i < |xs| :: xs[i].0 == ys[i].0 && Rel(sub, name, xs[i].1, ys[i].1)
  }

  // A schema object is related to itself keyword by keyword.
  lemma StructuralIsReflexive(sub: Schema, name: string, s: Schema)
    requires s.Node?
    ensures Structural(sub, name, s, s)
  {
  }

  // Away from the place of a reference, related schema objects are related
  // keyword by keyword.
  lemma RelIsStructural(sub: Schema, name: string, s: Schema, t: Schema)
    requires Rel(sub, name, s, t) && s.Node?
    requires t == s || !(s == sub && t == RefTo(name))
    ensures t.Node? && Structural(sub, name, s, t)
  {
    if t == s {
      StructuralIsReflexive(sub, name, s);
    }
  }

  // A schema object with one subschema replaced by a related one is related
  // to the schema object, in the direction the subschemas are.
  lemma {:fuel Rel, 1, 2} {:isolate_assertions} WithChildIsRelated(sub: Schema, name: string, k: Keywords, slot: W.Slot, c: Schema, forward: bool)
    requires W.HasSlot(k, slot)
    requires forward ==> Rel(sub, name, W.Child(k, slot), c)
    requires !forward ==> Rel(sub, name, c, W.Child(k, slot))
    ensures forward ==> Rel(sub, name, Node(k), Node(W.WithChild(k, slot, c)))
    ensures !forward ==> Rel(sub, name, Node(W.WithChild(k, slot, c)), Node(k))
  {
    var s, t := Node(k), Node(W.WithChild(k, slot, c));
    var j := t.keywords;
    StructuralIsReflexive(sub, name, s);
    StructuralIsReflexive(sub, name, t);
    match slot {
      case SAnyOf(i) =>
        assert forward ==> RelAll(sub, name, s, k.anyOf.value, j.anyOf.value);
        assert !forward ==> RelAll(sub, name, t, j.anyOf.value, k.anyOf.value);
      case SOneOf(i) =>
        assert forward ==> RelAll(sub, name, s, k.oneOf.value, j.oneOf.value);
        assert !forward ==> RelAll(sub, name, t, j.oneOf.value, k.oneOf.value);
      case SAllOf(i) =>
        assert forward ==> RelAll(sub, name, s, k.allOf.value, j.allOf.value);
        assert !forward ==> RelAll(sub, name, t, j.allOf.value, k.allOf.value);
      case SPrefix(i) =>
        assert forward ==> RelAll(sub, name, s, k.prefixItems.value, j.prefixItems.value);
        assert !forward ==> RelAll(sub, name, t, j.prefixItems.value, k.prefixItems.value);
      case SProperty(i) =>
        assert forward ==> RelEntries(sub, name, s, k.properties.value, j.properties.value);
        assert !forward ==> RelEntries(sub, name, t, j.properties.value, k.properties.value);
      case SPattern(i) =>
        assert forward ==> RelEntries(sub, name, s, k.patternProperties.value, j.patternProperties.value);
        assert !forward ==> RelEntries(sub, name, t, j.patternProperties.value, k.patternProperties.value);
      case _ =>
    }
    assert forward ==> Structural(sub, name, s, t);
    assert !forward ==> Structural(sub, name, t, s);
  }

  // Putting a `$ref` to `name` where the schema holds `sub` (forward), or
  // `sub` where it holds such a `$ref`, gives a related schema.
  lemma {:fuel Rel, 1, 2} PutIsRelated(sub: Schema, name: string, s: Schema, p: Pointer, forward: bool)
    requires D.Below(s, p) == Some(if forward then sub else RefTo(name))
    ensures var t := Put(s, p, if forward then RefTo(name) else sub);
            && t.Some?
            && (forward ==> Rel(sub, name, s, t.value))
            && (!forward ==> Rel(sub, name, t.value, s))
    decreases |p|
  {
    if p != [] {
      var slot := W.SlotOf(s.keywords, p[0], p[1..]);
      var child := W.Child(s.keywords, slot.value.0);
      PutIsRelated(sub, name, child, slot.value.1, forward);
      var inner := Put(child, slot.value.1, if forward then RefTo(name) else sub).value;
      WithChildIsRelated(sub, name, s.keywords, slot.value.0, inner, forward);
    }
  }

  // ---------------------------------------------------------------------
  // Theorem K9: references and combination preserve acceptance
  // ---------------------------------------------------------------------

  // Two documents and their ranks: `a` holds the schema `sub` where `b` holds
  // a `$ref` to its entry `name`.
  datatype Sides = Sides(a: Root, b: Root, ranksA: map<string, nat>, ranksB: map<string, nat>, sub: Schema,
                         name: string)

  // The entry `name` of `b` is `sub`, and every entry of `a` is an entry of
  // `b` related to it.
  ghost predicate Linked(c: Sides)
  {
    && c.name in c.b.defs && c.b.defs[c.name] == c.sub
    && forall e | e in c.a.defs :: e in c.b.defs && Rel(c.sub, c.name, c.a.defs[e], c.b.defs[e])
  }

  // Related schemas accept the same values, each inside its document. By
  // induction on the measure of `Holds` in `a`; at the place of a reference
  // the schema of `a` stays and `b` moves to the entry, which is that schema.
  lemma {:fuel KeywordHolds, 0} {:fuel Rel, 1, 2} HoldsFolded(c: Sides, ra: nat, rb: nat, s: Schema, t: Schema, v: Json, o: Oracles)
    requires Linked(c) && Rel(c.sub, c.name, s, t)
    requires Evaluable(c.a, c.ranksA, ra, s) && Evaluable(c.b, c.ranksB, rb, t)
    ensures Holds(c.a, c.ranksA, ra, s, v, o) <==> Holds(c.b, c.ranksB, rb, t, v, o)
    decreases Size(v), ra, s, if t == s then 0 else 1, 10
  {
    if t != s && s == c.sub && t == RefTo(c.name) {
      ReferenceMeansEntry(c.b, c.ranksB, rb, c.name, v, o);
      HoldsFolded(c, ra, c.ranksB[c.name], s, c.b.defs[c.name], v, o);
    } else if s.Node? {
      RelIsStructural(c.sub, c.name, s, t);
      forall kw: Keyword
        ensures KeywordHolds(c.a, c.ranksA, ra, s, kw, v, o) <==> KeywordHolds(c.b, c.ranksB, rb, t, kw, v, o)
      {
        KeywordFolded(c, ra, rb, s, t, v, o, kw);
      }
      if Holds(c.a, c.ranksA, ra, s, v, o) {
        HoldsGivesEveryKeyword(c.a, c.ranksA, ra, s, v, o);
        EveryKeywordGivesHolds(c.b, c.ranksB, rb, t, v, o);
      }
      if Holds(c.b, c.ranksB, rb, t, v, o) {
        HoldsGivesEveryKeyword(c.b, c.ranksB, rb, t, v, o);
        EveryKeywordGivesHolds(c.a, c.ranksA, ra, s, v, o);
      }
    }
  }

  lemma {:fuel Holds, 0} {:fuel KeywordHolds, 0} {:fuel Rel, 0} KeywordFolded(c: Sides, ra: nat, rb: nat, s: Schema, t: Schema, v: Json, o: Oracles, kw: Keyword)
    requires Linked(c) && s.Node? && t.Node? && Structural(c.sub, c.name, s, t)
    requires Evaluable(c.a, c.ranksA, ra, s) && Evaluable(c.b, c.ranksB, rb, t)
    ensures KeywordHolds(c.a, c.ranksA, ra, s, kw, v, o) <==> KeywordHolds(c.b, c.ranksB, rb, t, kw, v, o)
    decreases Size(v), ra, s, 0, 9
  {
    match kw {
      case KRef => RefFolded(c, ra, rb, s, t, v, o);
      case KAllOf => AllOfFolded(c, ra, rb, s, t, v, o);
      case KAnyOf => AnyOfFolded(c, ra, rb, s, t, v, o);
      case KOneOf => OneOfFolded(c, ra, rb, s, t, v, o);
      case KNot => NotFolded(c, ra, rb, s, t, v, o);
      case KIf => IfFolded(c, ra, rb, s, t, v, o);
      case KThen => ThenFolded(c, ra, rb, s, t, v, o);
      case KElse => ElseFolded(c, ra, rb, s, t, v, o);
      case KPrefixItems => PrefixItemsFolded(c, ra, rb, s, t, v, o);
      case KItems => ItemsFolded(c, ra, rb, s, t, v, o);
      case KContains => ContainsFolded(c, ra, rb, s, t, v, o);
      case KProperties => PropertiesFolded(c, ra, rb, s, t, v, o);
      case KPatternProperties => PatternPropertiesFolded(c, ra, rb, s, t, v, o);
      case KAdditionalProperties => AdditionalPropertiesFolded(c, ra, rb, s, t, v, o);
      case KPropertyNames => PropertyNamesFolded(c, ra, rb, s, t, v, o);
      case KType | KEnum | KConst | KFormat | KPattern | KMinLength | KMaxLength
         | KMinimum | KMaximum | KExclusiveMinimum | KExclusiveMaximum
         | KMinItems | KMaxItems | KUniqueItems
         | KMinProperties | KMaxProperties | KRequired | KDependentRequired =>
        ValueKeywordFolded(c, ra, rb, s, t, v, o, kw);
    }
  }

  // The keywords that need no subschema are in fields the two schema objects
  // share.
  lemma {:fuel Holds, 0} {:fuel Rel, 0} {:fuel Refs, 0}
  ValueKeywordFolded(c: Sides, ra: nat, rb: nat, s: Schema, t: Schema, v: Json, o: Oracles, kw: Keyword)
    requires s.Node? && t.Node? && Structural(c.sub, c.name, s, t) && NeedsNoSubschema(kw)
    requires Evaluable(c.a, c.ranksA, ra, s) && Evaluable(c.b, c.ranksB, rb, t)
    ensures KeywordHolds(c.a, c.ranksA, ra, s, kw, v, o) <==> KeywordHolds(c.b, c.ranksB, rb, t, kw, v, o)
  {
    var k, j := s.keywords, t.keywords;
    assert SamePlain(k, j);
    SamePlainSameAnswer(k, j, kw, v, o);
    assert KeywordHolds(c.a, c.ranksA, ra, s, kw, v, o) == ValueKeywordHolds(k, kw, v, o);
    assert KeywordHolds(c.b, c.ranksB, rb, t, kw, v, o) == ValueKeywordHolds(j, kw, v, o);
  }

  lemma {:fuel Holds, 0} {:fuel Rel, 0} {:fuel Refs, 0}
  RefFolded(c: Sides, ra: nat, rb: nat, s: Schema, t: Schema, v: Json, o: Oracles)
    requires Linked(c) && s.Node? && t.Node? && Structural(c.sub, c.name, s, t)
    requires Evaluable(c.a, c.ranksA, ra, s) && Evaluable(c.b, c.ranksB, rb, t)
    ensures KeywordHolds(c.a, c.ranksA, ra, s, KRef, v, o) <==> KeywordHolds(c.b, c.ranksB, rb, t, KRef, v, o)
    decreases Size(v), ra, s, 0, 8
  {
    var k, j := s.keywords, t.keywords;
    var topA, topB := RootRank(c.a), RootRank(c.b);
    ChildrenWithinRank(c.a, c.ranksA, s, ra);
    ChildrenWithinRank(c.b, c.ranksB, t, rb);
    PartsAreSmaller(v);
    if k.ref.Some? {
      var e := k.ref.value;
      assert j.ref == k.ref && e in c.a.defs;
      HoldsFolded(c, c.ranksA[e], c.ranksB[e], c.a.defs[e], c.b.defs[e], v, o);
    }
  }

  lemma {:fuel Holds, 0} {:fuel Rel, 0} {:fuel Refs, 0}
  AllOfFolded(c: Sides, ra: nat, rb: nat, s: Schema, t: Schema, v: Json, o: Oracles)
    requires Linked(c) && s.Node? && t.Node? && Structural(c.sub, c.name, s, t)
    requires Evaluable(c.a, c.ranksA, ra, s) && Evaluable(c.b, c.ranksB, rb, t)
    ensures KeywordHolds(c.a, c.ranksA, ra, s, KAllOf, v, o) <==> KeywordHolds(c.b, c.ranksB, rb, t, KAllOf, v, o)
    decreases Size(v), ra, s, 0, 8
  {
    var k, j := s.keywords, t.keywords;
    var topA, topB := RootRank(c.a), RootRank(c.b);
    ChildrenWithinRank(c.a, c.ranksA, s, ra);
    ChildrenWithinRank(c.b, c.ranksB, t, rb);
    PartsAreSmaller(v);
    if k.allOf.Schemas? {
      forall i | 0 <= i < |k.allOf.value|
        ensures Holds(c.a, c.ranksA, ra, k.allOf.value[i], v, o) <==> Holds(c.b, c.ranksB, rb, j.allOf.value[i], v, o)
      {
        HoldsFolded(c, ra, rb, k.allOf.value[i], j.allOf.value[i], v, o);
      }
    }
  }

  lemma {:fuel Holds, 0} {:fuel Rel, 0} {:fuel Refs, 0}
  AnyOfFolded(c: Sides, ra: nat, rb: nat, s: Schema, t: Schema, v: Json, o: Oracles)
    requires Linked(c) && s.Node? && t.Node? && Structural(c.sub, c.name, s, t)
    requires Evaluable(c.a, c.ranksA, ra, s) && Evaluable(c.b, c.ranksB, rb, t)
    ensures KeywordHolds(c.a, c.ranksA, ra, s, KAnyOf, v, o) <==> KeywordHolds(c.b, c.ranksB, rb, t, KAnyOf, v, o)
    decreases Size(v), ra, s, 0, 8
  {
    var k, j := s.keywords, t.keywords;
    var topA, topB := RootRank(c.a), RootRank(c.b);
    ChildrenWithinRank(c.a, c.ranksA, s, ra);
    ChildrenWithinRank(c.b, c.ranksB, t, rb);
    PartsAreSmaller(v);
    if k.anyOf.Schemas? {
      forall i | 0 <= i < |k.anyOf.value|
        ensures Holds(c.a, c.ranksA, ra, k.anyOf.value[i], v, o) <==> Holds(c.b, c.ranksB, rb, j.anyOf.value[i], v, o)
      {
        HoldsFolded(c, ra, rb, k.anyOf.value[i], j.anyOf.value[i], v, o);
      }
    }
  }

  lemma {:fuel Holds, 0} {:fuel Rel, 0} {:fuel Refs, 0}
  OneOfFolded(c: Sides, ra: nat, rb: nat, s: Schema, t: Schema, v: Json, o: Oracles)
    requires Linked(c) && s.Node? && t.Node? && Structural(c.sub, c.name, s, t)
    requires Evaluable(c.a, c.ranksA, ra, s) && Evaluable(c.b, c.ranksB, rb, t)
    ensures KeywordHolds(c.a, c.ranksA, ra, s, KOneOf, v, o) <==> KeywordHolds(c.b, c.ranksB, rb, t, KOneOf, v, o)
    decreases Size(v), ra, s, 0, 8
  {
    var k, j := s.keywords, t.keywords;
    var topA, topB := RootRank(c.a), RootRank(c.b);
    ChildrenWithinRank(c.a, c.ranksA, s, ra);
    ChildrenWithinRank(c.b, c.ranksB, t, rb);
    PartsAreSmaller(v);
    if k.oneOf.Schemas? {
      forall i | 0 <= i < |k.oneOf.value|
        ensures Holds(c.a, c.ranksA, ra, k.oneOf.value[i], v, o) <==> Holds(c.b, c.ranksB, rb, j.oneOf.value[i], v, o)
      {
        HoldsFolded(c, ra, rb, k.oneOf.value[i], j.oneOf.value[i], v, o);
      }
    }
  }

  lemma {:fuel Holds, 0} {:fuel Rel, 0} {:fuel Refs, 0}
  NotFolded(c: Sides, ra: nat, rb: nat, s: Schema, t: Schema, v: Json, o: Oracles)
    requires Linked(c) && s.Node? && t.Node? && Structural(c.sub, c.name, s, t)
    requires Evaluable(c.a, c.ranksA, ra, s) && Evaluable(c.b, c.ranksB, rb, t)
    ensures KeywordHolds(c.a, c.ranksA, ra, s, KNot, v, o) <==> KeywordHolds(c.b, c.ranksB, rb, t, KNot, v, o)
    decreases Size(v), ra, s, 0, 8
  {
    var k, j := s.keywords, t.keywords;
    var topA, topB := RootRank(c.a), RootRank(c.b);
    ChildrenWithinRank(c.a, c.ranksA, s, ra);
    ChildrenWithinRank(c.b, c.ranksB, t, rb);
    PartsAreSmaller(v);
    if k.not.Some? {
      HoldsFolded(c, ra, rb, k.not.value, j.not.value, v, o);
    }
  }

  lemma {:fuel Holds, 0} {:fuel Rel, 0} {:fuel Refs, 0}
  IfFolded(c: Sides, ra: nat, rb: nat, s: Schema, t: Schema, v: Json, o: Oracles)
    requires Linked(c) && s.Node? && t.Node? && Structural(c.sub, c.name, s, t)
    requires Evaluable(c.a, c.ranksA, ra, s) && Evaluable(c.b, c.ranksB, rb, t)
    ensures KeywordHolds(c.a, c.ranksA, ra, s, KIf, v, o) <==> KeywordHolds(c.b, c.ranksB, rb, t, KIf, v, o)
    decreases Size(v), ra, s, 0, 8
  {
    var k, j := s.keywords, t.keywords;
    var topA, topB := RootRank(c.a), RootRank(c.b);
    ChildrenWithinRank(c.a, c.ranksA, s, ra);
    ChildrenWithinRank(c.b, c.ranksB, t, rb);
    PartsAreSmaller(v);
  }

  lemma {:fuel Holds, 0} {:fuel Rel, 0} {:fuel Refs, 0}
  ThenFolded(c: Sides, ra: nat, rb: nat, s: Schema, t: Schema, v: Json, o: Oracles)
    requires Linked(c) && s.Node? && t.Node? && Structural(c.sub, c.name, s, t)
    requires Evaluable(c.a, c.ranksA, ra, s) && Evaluable(c.b, c.ranksB, rb, t)
    ensures KeywordHolds(c.a, c.ranksA, ra, s, KThen, v, o) <==> KeywordHolds(c.b, c.ranksB, rb, t, KThen, v, o)
    decreases Size(v), ra, s, 0, 8
  {
    var k, j := s.keywords, t.keywords;
    var topA, topB := RootRank(c.a), RootRank(c.b);
    ChildrenWithinRank(c.a, c.ranksA, s, ra);
    ChildrenWithinRank(c.b, c.ranksB, t, rb);
    PartsAreSmaller(v);
    if k.if_.Some? && k.then_.Some? {
      HoldsFolded(c, ra, rb, k.if_.value, j.if_.value, v, o);
      HoldsFolded(c, ra, rb, k.then_.value, j.then_.value, v, o);
    }
  }

  lemma {:fuel Holds, 0} {:fuel Rel, 0} {:fuel Refs, 0}
  ElseFolded(c: Sides, ra: nat, rb: nat, s: Schema, t: Schema, v: Json, o: Oracles)
    requires Linked(c) && s.Node? && t.Node? && Structural(c.sub, c.name, s, t)
    requires Evaluable(c.a, c.ranksA, ra, s) && Evaluable(c.b, c.ranksB, rb, t)
    ensures KeywordHolds(c.a, c.ranksA, ra, s, KElse, v, o) <==> KeywordHolds(c.b, c.ranksB, rb, t, KElse, v, o)
    decreases Size(v), ra, s, 0, 8
  {
    var k, j := s.keywords, t.keywords;
    var topA, topB := RootRank(c.a), RootRank(c.b);
    ChildrenWithinRank(c.a, c.ranksA, s, ra);
    ChildrenWithinRank(c.b, c.ranksB, t, rb);
    PartsAreSmaller(v);
    if k.if_.Some? && k.else_.Some? {
      HoldsFolded(c, ra, rb, k.if_.value, j.if_.value, v, o);
      HoldsFolded(c, ra, rb, k.else_.value, j.else_.value, v, o);
    }
  }

  lemma {:fuel Holds, 0} {:fuel Rel, 0} {:fuel Refs, 0}
  PrefixItemsFolded(c: Sides, ra: nat, rb: nat, s: Schema, t: Schema, v: Json, o: Oracles)
    requires Linked(c) && s.Node? && t.Node? && Structural(c.sub, c.name, s, t)
    requires Evaluable(c.a, c.ranksA, ra, s) && Evaluable(c.b, c.ranksB, rb, t)
    ensures KeywordHolds(c.a, c.ranksA, ra, s, KPrefixItems, v, o) <==> KeywordHolds(c.b, c.ranksB, rb, t, KPrefixItems, v, o)
    decreases Size(v), ra, s, 0, 8
  {
    var k, j := s.keywords, t.keywords;
    var topA, topB := RootRank(c.a), RootRank(c.b);
    ChildrenWithinRank(c.a, c.ranksA, s, ra);
    ChildrenWithinRank(c.b, c.ranksB, t, rb);
    PartsAreSmaller(v);
    if v.Arr? && k.prefixItems.Schemas? {
      forall i | 0 <= i < |k.prefixItems.value| && i < |v.items|
        ensures Holds(c.a, c.ranksA, topA, k.prefixItems.value[i], v.items[i], o)
           <==> Holds(c.b, c.ranksB, topB, j.prefixItems.value[i], v.items[i], o)
      {
        HoldsFolded(c, topA, topB, k.prefixItems.value[i], j.prefixItems.value[i], v.items[i], o);
      }
    }
  }

  lemma {:fuel Holds, 0} {:fuel Rel, 0} {:fuel Refs, 0}
  ItemsFolded(c: Sides, ra: nat, rb: nat, s: Schema, t: Schema, v: Json, o: Oracles)
    requires Linked(c) && s.Node? && t.Node? && Structural(c.sub, c.name, s, t)
    requires Evaluable(c.a, c.ranksA, ra, s) && Evaluable(c.b, c.ranksB, rb, t)
    ensures KeywordHolds(c.a, c.ranksA, ra, s, KItems, v, o) <==> KeywordHolds(c.b, c.ranksB, rb, t, KItems, v, o)
    decreases Size(v), ra, s, 0, 8
  {
    var k, j := s.keywords, t.keywords;
    var topA, topB := RootRank(c.a), RootRank(c.b);
    ChildrenWithinRank(c.a, c.ranksA, s, ra);
    ChildrenWithinRank(c.b, c.ranksB, t, rb);
    PartsAreSmaller(v);
    assert PrefixLength(k) == PrefixLength(j);
    if v.Arr? && k.items.Some? {
      forall i | 0 <= i < |v.items|
        ensures Holds(c.a, c.ranksA, topA, k.items.value, v.items[i], o)
           <==> Holds(c.b, c.ranksB, topB, j.items.value, v.items[i], o)
      {
        HoldsFolded(c, topA, topB, k.items.value, j.items.value, v.items[i], o);
      }
    }
  }

  lemma {:fuel Holds, 0} {:fuel Rel, 0} {:fuel Refs, 0}
  ContainsFolded(c: Sides, ra: nat, rb: nat, s: Schema, t: Schema, v: Json, o: Oracles)
    requires Linked(c) && s.Node? && t.Node? && Structural(c.sub, c.name, s, t)
    requires Evaluable(c.a, c.ranksA, ra, s) && Evaluable(c.b, c.ranksB, rb, t)
    ensures KeywordHolds(c.a, c.ranksA, ra, s, KContains, v, o) <==> KeywordHolds(c.b, c.ranksB, rb, t, KContains, v, o)
    decreases Size(v), ra, s, 0, 8
  {
    var k, j := s.keywords, t.keywords;
    var topA, topB := RootRank(c.a), RootRank(c.b);
    ChildrenWithinRank(c.a, c.ranksA, s, ra);
    ChildrenWithinRank(c.b, c.ranksB, t, rb);
    PartsAreSmaller(v);
    if v.Arr? && k.contains.Some? {
      forall i | 0 <= i < |v.items|
        ensures Holds(c.a, c.ranksA, topA, k.contains.value, v.items[i], o)
           <==> Holds(c.b, c.ranksB, topB, j.contains.value, v.items[i], o)
      {
        HoldsFolded(c, topA, topB, k.contains.value, j.contains.value, v.items[i], o);
      }
    }
  }

  lemma {:fuel Holds, 0} {:fuel Rel, 0} {:fuel Refs, 0} {:isolate_assertions}
  PropertiesFolded(c: Sides, ra: nat, rb: nat, s: Schema, t: Schema, v: Json, o: Oracles)
    requires Linked(c) && s.Node? && t.Node? && Structural(c.sub, c.name, s, t)
    requires Evaluable(c.a, c.ranksA, ra, s) && Evaluable(c.b, c.ranksB, rb, t)
    ensures KeywordHolds(c.a, c.ranksA, ra, s, KProperties, v, o) <==> KeywordHolds(c.b, c.ranksB, rb, t, KProperties, v, o)
    decreases Size(v), ra, s, 0, 8
  {
    var k, j := s.keywords, t.keywords;
    var topA, topB := RootRank(c.a), RootRank(c.b);
    ChildrenWithinRank(c.a, c.ranksA, s, ra);
    ChildrenWithinRank(c.b, c.ranksB, t, rb);
    PartsAreSmaller(v);
    if v.Obj? && k.properties.Properties? {
      var xs, ys := k.properties.value, j.properties.value;
      forall m, p | 0 <= m < |v.members| && 0 <= p < |xs|
        ensures xs[p].0 == ys[p].0
        ensures Holds(c.a, c.ranksA, topA, xs[p].1, v.members[m].1, o)
           <==> Holds(c.b, c.ranksB, topB, ys[p].1, v.members[m].1, o)
      {
        HoldsFolded(c, topA, topB, xs[p].1, ys[p].1, v.members[m].1, o);
      }
    }
  }

  lemma {:fuel Holds, 0} {:fuel Rel, 0} {:fuel Refs, 0} {:isolate_assertions}
  PatternPropertiesFolded(c: Sides, ra: nat, rb: nat, s: Schema, t: Schema, v: Json, o: Oracles)
    requires Linked(c) && s.Node? && t.Node? && Structural(c.sub, c.name, s, t)
    requires Evaluable(c.a, c.ranksA, ra, s) && Evaluable(c.b, c.ranksB, rb, t)
    ensures KeywordHolds(c.a, c.ranksA, ra, s, KPatternProperties, v, o) <==> KeywordHolds(c.b, c.ranksB, rb, t, KPatternProperties, v, o)
    decreases Size(v), ra, s, 0, 8
  {
    var k, j := s.keywords, t.keywords;
    var topA, topB := RootRank(c.a), RootRank(c.b);
    ChildrenWithinRank(c.a, c.ranksA, s, ra);
    ChildrenWithinRank(c.b, c.ranksB, t, rb);
    PartsAreSmaller(v);
    if v.Obj? && k.patternProperties.Patterns? {
      var xs, ys := k.patternProperties.value, j.patternProperties.value;
      forall m, p | 0 <= m < |v.members| && 0 <= p < |xs|
        ensures xs[p].0 == ys[p].0
        ensures Holds(c.a, c.ranksA, topA, xs[p].1, v.members[m].1, o)
           <==> Holds(c.b, c.ranksB, topB, ys[p].1, v.members[m].1, o)
      {
        HoldsFolded(c, topA, topB, xs[p].1, ys[p].1, v.members[m].1, o);
      }
    }
  }

  lemma {:fuel Holds, 0} {:fuel Rel, 0} {:fuel Refs, 0}
  AdditionalPropertiesFolded(c: Sides, ra: nat, rb: nat, s: Schema, t: Schema, v: Json, o: Oracles)
    requires Linked(c) && s.Node? && t.Node? && Structural(c.sub, c.name, s, t)
    requires Evaluable(c.a, c.ranksA, ra, s) && Evaluable(c.b, c.ranksB, rb, t)
    ensures KeywordHolds(c.a, c.ranksA, ra, s, KAdditionalProperties, v, o) <==> KeywordHolds(c.b, c.ranksB, rb, t, KAdditionalProperties, v, o)
    decreases Size(v), ra, s, 0, 8
  {
    var k, j := s.keywords, t.keywords;
    var topA, topB := RootRank(c.a), RootRank(c.b);
    ChildrenWithinRank(c.a, c.ranksA, s, ra);
    ChildrenWithinRank(c.b, c.ranksB, t, rb);
    PartsAreSmaller(v);
    if v.Obj? && k.additionalProperties.Some? {
      forall m | 0 <= m < |v.members|
        ensures Holds(c.a, c.ranksA, topA, k.additionalProperties.value, v.members[m].1, o)
           <==> Holds(c.b, c.ranksB, topB, j.additionalProperties.value, v.members[m].1, o)
        ensures IsAdditional(j, v.members[m].0, o) <==> IsAdditional(k, v.members[m].0, o)
      {
        HoldsFolded(c, topA, topB, k.additionalProperties.value, j.additionalProperties.value, v.members[m].1, o);
        FoldedGoverning(c.sub, c.name, s, t, v.members[m].0, o);
      }
    }
  }

  lemma {:fuel Holds, 0} {:fuel Rel, 0} {:fuel Refs, 0}
  PropertyNamesFolded(c: Sides, ra: nat, rb: nat, s: Schema, t: Schema, v: Json, o: Oracles)
    requires Linked(c) && s.Node? && t.Node? && Structural(c.sub, c.name, s, t)
    requires Evaluable(c.a, c.ranksA, ra, s) && Evaluable(c.b, c.ranksB, rb, t)
    ensures KeywordHolds(c.a, c.ranksA, ra, s, KPropertyNames, v, o) <==> KeywordHolds(c.b, c.ranksB, rb, t, KPropertyNames, v, o)
    decreases Size(v), ra, s, 0, 8
  {
    var k, j := s.keywords, t.keywords;
    var topA, topB := RootRank(c.a), RootRank(c.b);
    ChildrenWithinRank(c.a, c.ranksA, s, ra);
    ChildrenWithinRank(c.b, c.ranksB, t, rb);
    PartsAreSmaller(v);
    if v.Obj? && k.propertyNames.Some? {
      forall m | 0 <= m < |v.members|
        ensures (KeyIsSmaller(v, m);
                 Holds(c.a, c.ranksA, ra, k.propertyNames.value, Str(v.members[m].0), o)
                 <==> Holds(c.b, c.ranksB, rb, j.propertyNames.value, Str(v.members[m].0), o))
      {
        KeyIsSmaller(v, m);
        HoldsFolded(c, ra, rb, k.propertyNames.value, j.propertyNames.value, Str(v.members[m].0), o);
      }
    }
  }

  // The two schema objects have the same names in `properties` and the same
  // Patterns in `patternProperties`, so `additionalProperties` governs the
  // same members.
  lemma {:fuel Rel, 0} FoldedGoverning(sub: Schema, name: string, s: Schema, t: Schema, key: string, o: Oracles)
    requires s.Node? && t.Node? && Structural(sub, name, s, t)
    ensures IsAdditional(t.keywords, key, o) <==> IsAdditional(s.keywords, key, o)
  {
    var k, j := s.keywords, t.keywords;
    if NamedByProperties(k, key) {
      var p :| 0 <= p < |k.properties.value| && k.properties.value[p].0 == key;
      assert j.properties.value[p].0 == key;
    }
    if NamedByProperties(j, key) {
      var p :| 0 <= p < |j.properties.value| && j.properties.value[p].0 == key;
      assert k.properties.value[p].0 == key;
    }
    if MatchedByPatternProperties(k, key, o) {
      var p :| 0 <= p < |k.patternProperties.value| && Matches(o, k.patternProperties.value[p].0, key);
      assert Matches(o, j.patternProperties.value[p].0, key);
    }
    if MatchedByPatternProperties(j, key, o) {
      var p :| 0 <= p < |j.patternProperties.value| && Matches(o, j.patternProperties.value[p].0, key);
      assert Matches(o, k.patternProperties.value[p].0, key);
    }
  }

  // Kernel theorem K9, the reference half (Requirements 37.9, 8.2 and 8.4).
  // The document `b` holds a `$ref` to its entry `name` in some places where
  // the document `a` holds the schema `sub`, the entry is identical to `sub`,
  // and nothing else differs: the two accept exactly the same values. Read
  // from `a` to `b` this is replacing a subschema with a `$ref` to an entry
  // identical to it; read from `b` to `a` it is replacing a `$ref` with the
  // entry it names.
  //
  // The proof unfolds `Valid` once at the `$ref` (`Valid.ReferenceMeansEntry`):
  // the reference evaluates to the entry, which is the replaced subschema.
  // The measure of the induction is that of `Valid` in `a`; at the `$ref` it
  // keeps the schema and the rank of `a`, and `b` moves to the rank of the
  // entry, which the Guardedness of `b` provides.
  //
  // Mutation register (verification/mutations.toml, K9). A code mutation, `Fold` accepting a taken
  // name whose entry differs from the subschema (the `OtherEntry` test
  // removed), makes `FoldAccepts` fail, which applies this lemma to `Fold`.
  // A statement mutation, dropping `requires b.defs[name] == sub`, makes this
  // lemma fail: `Linked` no longer holds.
  lemma RefFold(a: Root, b: Root, sub: Schema, name: string, v: Json, o: Oracles)
    requires Guarded(a) && Guarded(b)
    requires name in b.defs
    requires b.defs[name] == sub
    requires Rel(sub, name, a.schema, b.schema)
    requires forall e | e in a.defs :: e in b.defs && Rel(sub, name, a.defs[e], b.defs[e])
    ensures Valid.Valid(a, v, o) <==> Valid.Valid(b, v, o)
  {
    var c := Sides(a, b, Ranks(a), Ranks(b), sub, name);
    RootIsWithinRank(a, Ranks(a));
    RootIsWithinRank(b, Ranks(b));
    HoldsFolded(c, RootRank(a), RootRank(b), a.schema, b.schema, v, o);
  }

  // `PutAt` relates the documents as `Put` relates the schemas.
  lemma {:fuel Rel, 1, 2} PutAtIsRelated(sub: Schema, name: string, root: Root, p: Pointer, forward: bool)
    requires D.At(root, p) == Some(if forward then sub else RefTo(name))
    ensures var put := PutAt(root, p, if forward then RefTo(name) else sub);
            && put.Some?
            && put.value.defs.Keys == root.defs.Keys
            && (forward ==>
                  && Rel(sub, name, root.schema, put.value.schema)
                  && forall e | e in root.defs :: Rel(sub, name, root.defs[e], put.value.defs[e]))
            && (!forward ==>
                  && Rel(sub, name, put.value.schema, root.schema)
                  && forall e | e in root.defs :: Rel(sub, name, put.value.defs[e], root.defs[e]))
  {
    if |p| >= 2 && p[0] == "$defs" {
      PutIsRelated(sub, name, root.defs[p[1]], p[2..], forward);
    } else {
      PutIsRelated(sub, name, root.schema, p, forward);
    }
  }

  // What `Fold` returns accepts exactly what the document accepts.
  lemma {:fuel Rel, 1, 2} FoldAccepts(root: Root, p: Pointer, name: string, v: Json, o: Oracles)
    requires Guarded(root) && Fold(root, p, name).Refolded?
    ensures Guarded(Fold(root, p, name).root)
    ensures Valid.Valid(root, v, o) <==> Valid.Valid(Fold(root, p, name).root, v, o)
  {
    var sub := D.At(root, p).value;
    var folded := Fold(root, p, name).root;
    PutAtIsRelated(sub, name, root, p, true);
    var put := PutAt(root, p, RefTo(name)).value;
    forall e | e in root.defs
      ensures e in folded.defs && Rel(sub, name, root.defs[e], folded.defs[e])
    {
      if e == name {
        assert folded.defs[e] == sub && root.defs[e] == sub;
      } else {
        assert folded.defs[e] == put.defs[e];
      }
    }
    RefFold(root, folded, sub, name, v, o);
  }

  // What `Unfold` returns accepts exactly what the document accepts.
  lemma {:fuel Rel, 1, 2} UnfoldAccepts(root: Root, p: Pointer, v: Json, o: Oracles)
    requires Guarded(root) && Unfold(root, p).Refolded?
    ensures Guarded(Unfold(root, p).root)
    ensures Valid.Valid(root, v, o) <==> Valid.Valid(Unfold(root, p).root, v, o)
  {
    var name := D.At(root, p).value.keywords.ref.value;
    var sub := root.defs[name];
    var unfolded := Unfold(root, p).root;
    PutAtIsRelated(sub, name, root, p, false);
    RefFold(unfolded, root, sub, name, v, o);
  }

  // The schema object that is only `anyOf` over the list.
  ghost function AnyOf(branches: seq<Schema>): Schema
  {
    Node(EmptyKeywords.(anyOf := Schemas(branches)))
  }

  // Kernel theorem K9, the combination half (Requirements 37.9 and 18.8). A
  // value accepted by one of a list of schemas is accepted by `anyOf` over the
  // list, under one root and at one rank. By unfolding `Valid` for `anyOf`
  // once.
  lemma AnyOfIntro(root: Root, ranks: map<string, nat>, rank: nat, branches: seq<Schema>, i: nat, v: Json,
                   o: Oracles)
    requires Evaluable(root, ranks, rank, AnyOf(branches)) && i < |branches|
    ensures Evaluable(root, ranks, rank, branches[i])
    ensures Holds(root, ranks, rank, branches[i], v, o) ==> Holds(root, ranks, rank, AnyOf(branches), v, o)
  {
    ChildrenWithinRank(root, ranks, AnyOf(branches), rank);
  }

  // ---------------------------------------------------------------------
  // Examples
  // ---------------------------------------------------------------------

  // `Canon` sorts the four lists, removes their duplicates and the two
  // entries of the annotation field, and keeps every other annotation.
  lemma ExampleCanon()
    ensures SortNames(["b", "a", "b"]) == ["a", "b"]
    ensures SortValues([Num(1.0), Null, Num(1.0)]) == [Null, Num(1.0)]
    ensures CanonPlain(EmptyKeywords.(annotations := map["$schema" := Str("s"), "title" := Str("t")])).annotations
         == map["title" := Str("t")]
  {
    var names := ["b", "a", "b"];
    assert names[..2] == ["b", "a"] && names[..2][..1] == ["b"] && names[..2][..1][..0] == [];
    assert SortNames(["b"]) == ["b"];
    assert StrLess("a", "b");
    assert SortNames(["b", "a"]) == ["a", "b"];
    assert !StrLess("b", "a");
    assert ["a", "b"][1..] == ["b"];
    assert Insert(StrLess, "b", ["a", "b"]) == ["a"] + Insert(StrLess, "b", ["b"]) == ["a", "b"];
    assert SortNames(names) == Insert(StrLess, "b", SortNames(names[..2]));
    var values := [Num(1.0), Null, Num(1.0)];
    assert values[..2] == [Num(1.0), Null] && values[..2][..1] == [Num(1.0)] && values[..2][..1][..0] == [];
    assert SortValues([Num(1.0)]) == [Num(1.0)];
    assert Less(Null, Num(1.0));
    assert SortValues([Num(1.0), Null]) == [Null, Num(1.0)];
    assert !Less(Num(1.0), Null);
    assert [Null, Num(1.0)][1..] == [Num(1.0)];
    assert Insert(Less, Num(1.0), [Null, Num(1.0)]) == [Null] + Insert(Less, Num(1.0), [Num(1.0)]) == [Null, Num(1.0)];
    assert SortValues(values) == Insert(Less, Num(1.0), SortValues(values[..2]));
  }

  // `Strip` removes annotations at every depth and keeps every other keyword,
  // `format` among them.
  lemma ExampleStrip()
    ensures StripSchema(Node(EmptyKeywords.(format := Some("email"), annotations := map["title" := Str("t")])))
         == Node(EmptyKeywords.(format := Some("email")))
    ensures StripSchema(Node(EmptyKeywords.(
                               items := Some(Node(EmptyKeywords.(annotations := map["x-note" := Null]))))))
         == Node(EmptyKeywords.(items := Some(Node(EmptyKeywords))))
    ensures StripSchema(True) == True && StripSchema(False) == False
  {
  }
}
