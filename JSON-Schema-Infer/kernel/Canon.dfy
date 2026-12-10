// Annotations in the Kernel: `Strip`, which removes them, and theorem K8,
// which says they never change what a schema accepts (Requirements 37.8,
// 26.11, and the last clause of 3.9).
//
// An annotation here is everything the `annotations` field of a schema object
// holds: the annotation keywords, `$schema`, the root `$id`, and `x-` keywords.
// `Strip` empties that field in the root schema, in every `$defs` entry, and in
// every subschema at every depth, and changes nothing else.
//
// This file holds only `Strip` at this milestone; the canonical form `Canon`
// is added to it later.

module Canon {
  import opened Json
  import opened Schema
  import opened Guard
  import opened Valid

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

  // What `StripSchema` does to a schema object, field by field: the lemmas
  // below use this in place of unfolding the definition.
  lemma StrippedNode(s: Schema)
    requires s.Node?
    ensures StripSchema(s).Node?
    ensures var k := s.keywords;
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
                                      else NoPatterns)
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
    var k := s.keywords;
    var k' := s'.keywords;
    var top := RootRank(root);
    StripKeepsEvaluable(root, ranks, rank, s);
    StripKeepsDefs(root);
    ChildrenWithinRank(root, ranks, s, rank);
    ChildrenWithinRank(root', ranks, s', rank);
    PartsAreSmaller(v);
    if k.anyOf.Schemas? {
      forall i | 0 <= i < |k.anyOf.value|
        ensures k'.anyOf.value[i] == StripSchema(k.anyOf.value[i])
        ensures SameAnswer(root, ranks, rank, k.anyOf.value[i], v, o)
      {
        StrippedAt(s, k.anyOf.value, i);
        HoldsStripped(root, ranks, rank, k.anyOf.value[i], v, o);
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
  // Mutation register (task 52). A code mutation, `StripSchema` also setting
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
  // Examples
  // ---------------------------------------------------------------------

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
