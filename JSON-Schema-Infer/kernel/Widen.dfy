// The Widening check of the Kernel (Requirement 36.6), the removal of one
// Removable_Keyword, and Kernel theorems K3 and K4 (Requirements 37.3, 37.4).
//
// `Widens(root, root')` answers yes only when every value `root` accepts,
// `root'` accepts (`WidensSound`). It is sound and not complete: it may answer
// no for a true Widening. It is reflexive (`WidensIsReflexive`) and transitive
// (`WidensIsTransitive`).
//
// The check walks the two schemas together (`Walk`). Each keyword of the new
// schema must be absent or no stronger than what the old schema says at the
// same place, where a keyword the old schema lacks counts as its trivial form.
// `not`, `if` and `oneOf` are dropped or kept as they are, because under them
// a weaker subschema can make the whole schema accept less: those are the
// positions that are not Monotone_Positions. What is kept there may refer
// only to entries that do not change (`Unchanged`): entries that are the same
// in both roots and reach, through references, only entries that are the
// same. A `$ref` names the same entry on both sides, and each entry both
// roots hold is walked.
//
// `KeywordCount` is the Removable_Keyword count, `RemoveAt` removes one
// Removable_Keyword and `IsMonotone` says whether a pointer is at a
// Monotone_Position. A removal at a Monotone_Position is accepted by the
// check and lowers the count (`RemovalProgress`), and a root that counts zero
// accepts every value (`EmptyAcceptsAll`).
//
// Every function here terminates by the structure of a schema or the length
// of a pointer; no reference is followed.
//
// Mutation register (verification/mutations.toml, K3 and K4).
// - K3, code: `LowerOk` accepts a raised bound (`old_.value <= new_.value`).
//   `PlainMono` fails, on which `WidensSound` rests.
// - K3, statement: the hypothesis `Widens` of `WidensSound` without the
//   Monotone_Position condition, that is, `WalkNode` without `NegationsOk`.
//   `NotMono` fails, on which `WidensSound` rests.
// - K4, code: `Count` gives 0 for `False`. `ZeroHolds` fails, on which
//   `EmptyAcceptsAll` rests.
// - K4, statement: `RemovalProgress` without `IsMonotone(root, p)`. The
//   lemma fails.

module Widen {
  import opened Json
  import opened Schema
  import opened Guard
  import opened Valid

  // ---------------------------------------------------------------------
  // Keywords that hold no subschema
  // ---------------------------------------------------------------------

  // An absent subschema says what `true` says.
  function Sub(x: Option<Schema>): Schema
  {
    if x.Some? then x.value else True
  }

  // The keywords of a schema that is not `false`; `true` holds none.
  function KeywordsOf(s: Schema): Keywords
    requires !s.False?
  {
    if s.True? then EmptyKeywords else s.keywords
  }

  function Entries(p: PropertyList): seq<(string, Schema)>
  {
    if p.Properties? then p.value else []
  }

  function PatternEntries(p: PatternList): seq<(Pattern, Schema)>
  {
    if p.Patterns? then p.value else []
  }

  function Listed(s: SchemaList): seq<Schema>
  {
    if s.Schemas? then s.value else []
  }

  // Every member of `a` is a member of `b`.
  predicate Subset<T(==)>(a: seq<T>, b: seq<T>)
  {
    forall i | 0 <= i < |a| :: a[i] in b
  }

  // `dependentRequired` of the old schema asks for `name` beside `key`.
  predicate Depends(entries: seq<(string, seq<string>)>, key: string, name: string)
  {
    exists e | 0 <= e < |entries| :: entries[e].0 == key && name in entries[e].1
  }

  predicate LowerOk(old_: Option<real>, new_: Option<real>)
  {
    new_.None? || (old_.Some? && new_.value <= old_.value)
  }

  predicate UpperOk(old_: Option<real>, new_: Option<real>)
  {
    new_.None? || (old_.Some? && old_.value <= new_.value)
  }

  predicate LowerCountOk(old_: Option<int>, new_: Option<int>)
  {
    new_.None? || (old_.Some? && new_.value <= old_.value)
  }

  predicate UpperCountOk(old_: Option<int>, new_: Option<int>)
  {
    new_.None? || (old_.Some? && old_.value <= new_.value)
  }

  predicate TypeOk(k: Keywords, k': Keywords)
  {
    k'.type_.None? || (k.type_.Some? && Subset(k.type_.value, k'.type_.value))
  }

  // A superset of the values, or an `enum` that holds the old `const`.
  predicate EnumOk(k: Keywords, k': Keywords)
  {
    || k'.enum.None?
    || (k.enum.Some? && Subset(k.enum.value, k'.enum.value))
    || (k.const_.Some? && k.const_.value in k'.enum.value)
  }

  predicate RequiredOk(k: Keywords, k': Keywords)
  {
    k'.required.None? || Subset(k'.required.value, if k.required.Some? then k.required.value else [])
  }

  predicate DependentOk(k: Keywords, k': Keywords)
  {
    k'.dependentRequired.None?
    || forall d | 0 <= d < |k'.dependentRequired.value| ::
         forall j | 0 <= j < |k'.dependentRequired.value[d].1| ::
           Depends(if k.dependentRequired.Some? then k.dependentRequired.value else [],
                   k'.dependentRequired.value[d].0, k'.dependentRequired.value[d].1[j])
  }

  // `not`, `if` and `oneOf` are dropped, or kept as they are; then every entry
  // they refer to must be one of `st`, the entries that do not change.
  predicate NegationsOk(st: set<string>, k: Keywords, k': Keywords)
  {
    && (k'.not.None? || (k.not == k'.not && Refs(k'.not.value, false) <= st))
    && (k'.if_.None? || (k.if_ == k'.if_ && Refs(k'.if_.value, false) <= st))
    && (k'.oneOf.NoSchemas?
        || (k.oneOf == k'.oneOf && forall i | 0 <= i < |k'.oneOf.value| :: Refs(k'.oneOf.value[i], false) <= st))
  }

  // The keywords that are compared without a walk. A `$ref` is kept or
  // dropped.
  predicate PlainOk(k: Keywords, k': Keywords)
  {
    && TypeOk(k, k') && EnumOk(k, k')
    && (k'.const_.None? || k.const_ == k'.const_)
    && (k'.format.None? || k.format == k'.format)
    && (k'.pattern.None? || k.pattern == k'.pattern)
    && LowerOk(k.minimum, k'.minimum) && LowerOk(k.exclusiveMinimum, k'.exclusiveMinimum)
    && UpperOk(k.maximum, k'.maximum) && UpperOk(k.exclusiveMaximum, k'.exclusiveMaximum)
    && LowerCountOk(k.minLength, k'.minLength) && UpperCountOk(k.maxLength, k'.maxLength)
    && LowerCountOk(k.minItems, k'.minItems) && UpperCountOk(k.maxItems, k'.maxItems)
    && LowerCountOk(k.minProperties, k'.minProperties) && UpperCountOk(k.maxProperties, k'.maxProperties)
    && (k'.uniqueItems == Some(true) ==> k.uniqueItems == Some(true))
    && RequiredOk(k, k') && DependentOk(k, k')
    && (k'.ref.None? || k.ref == k'.ref)
  }

  // ---------------------------------------------------------------------
  // The walk
  // ---------------------------------------------------------------------

  // Whether the change from `s` to `s'`, at a Monotone_Position, is one the
  // check accepts, given the entries `st` that do not change. `false` may
  // become anything, and anything may become `true`.
  predicate Walk(st: set<string>, s: Schema, s': Schema)
    decreases s', 3
  {
    if s.False? then true
    else if s'.True? then true
    else if s'.False? then false
    else WalkNode(st, KeywordsOf(s), s')
  }

  // The same for a schema object `s'`, against the keywords `k` of the old
  // schema.
  predicate WalkNode(st: set<string>, k: Keywords, s': Schema)
    requires s'.Node?
    decreases s', 2
  {
    && PlainOk(k, s'.keywords) && NegationsOk(st, k, s'.keywords)
    && ThenOk(st, k, s') && ElseOk(st, k, s')
    && AnyOfOk(st, k, s') && AllOfOk(st, k, s')
    && PropertyNamesOk(st, k, s') && ContainsOk(st, k, s')
    && ItemsOk(st, k, s') && PrefixOk(st, k, s')
    && PropertiesOk(st, k, s') && PatternsOk(st, k, s') && AdditionalOk(st, k, s')
  }

  // `then` matters only beside `if`, which is then the same on both sides.
  predicate ThenOk(st: set<string>, k: Keywords, s': Schema)
    requires s'.Node?
    decreases s', 1
  {
    var k' := s'.keywords;
    k'.if_.None? || k'.then_.None? || Walk(st, Sub(k.then_), k'.then_.value)
  }

  predicate ElseOk(st: set<string>, k: Keywords, s': Schema)
    requires s'.Node?
    decreases s', 1
  {
    var k' := s'.keywords;
    k'.if_.None? || k'.else_.None? || Walk(st, Sub(k.else_), k'.else_.value)
  }

  // The new list starts with a walk of each member of the old list, in order;
  // it may hold more.
  predicate PrefixWidens(st: set<string>, ghost owner: Schema, old_: seq<Schema>, new_: seq<Schema>)
    requires forall i | 0 <= i < |new_| :: new_[i] < owner
    decreases owner, 0
  {
    |old_| <= |new_| && forall i | 0 <= i < |old_| :: Walk(st, old_[i], new_[i])
  }

  // The branches of `anyOf` come from the old `anyOf`, or from the old
  // `oneOf`: exactly one of them held, so at least one does.
  predicate AnyOfOk(st: set<string>, k: Keywords, s': Schema)
    requires s'.Node?
    decreases s', 1
  {
    var k' := s'.keywords;
    || k'.anyOf.NoSchemas?
    || (k.anyOf.Schemas? && PrefixWidens(st, s', k.anyOf.value, k'.anyOf.value))
    || (k.oneOf.Schemas? && PrefixWidens(st, s', k.oneOf.value, k'.anyOf.value))
  }

  // Each entry of `allOf` comes from the old entry at its position, or from
  // the old schema object as a whole.
  predicate AllOfOk(st: set<string>, k: Keywords, s': Schema)
    requires s'.Node?
    decreases s', 1
  {
    var k' := s'.keywords;
    k'.allOf.NoSchemas?
    || forall j | 0 <= j < |k'.allOf.value| ::
         || (j < |Listed(k.allOf)| && Walk(st, Listed(k.allOf)[j], k'.allOf.value[j]))
         || Walk(st, Node(k), k'.allOf.value[j])
  }

  predicate PropertyNamesOk(st: set<string>, k: Keywords, s': Schema)
    requires s'.Node?
    decreases s', 1
  {
    var k' := s'.keywords;
    k'.propertyNames.None? || Walk(st, Sub(k.propertyNames), k'.propertyNames.value)
  }

  // An absent `contains` is not `contains: true`, which asks for an element.
  predicate ContainsOk(st: set<string>, k: Keywords, s': Schema)
    requires s'.Node?
    decreases s', 1
  {
    var k' := s'.keywords;
    k'.contains.None? || (k.contains.Some? && Walk(st, k.contains.value, k'.contains.value))
  }

  // `items` governs the positions past the new tuple prefix: those the old
  // `items` governed, and the positions of the old prefix that the new one
  // no longer has.
  predicate ItemsOk(st: set<string>, k: Keywords, s': Schema)
    requires s'.Node?
    decreases s', 1
  {
    var k' := s'.keywords;
    k'.items.None?
    || (&& Walk(st, Sub(k.items), k'.items.value)
        && forall i | PrefixLength(k') <= i < PrefixLength(k) :: Walk(st, k.prefixItems.value[i], k'.items.value))
  }

  // A position of the new prefix was governed by the old prefix, or past it
  // by the old `items`.
  predicate PrefixOk(st: set<string>, k: Keywords, s': Schema)
    requires s'.Node?
    decreases s', 1
  {
    var k' := s'.keywords;
    k'.prefixItems.NoSchemas?
    || forall i | 0 <= i < |k'.prefixItems.value| ::
         Walk(st, if i < PrefixLength(k) then k.prefixItems.value[i] else Sub(k.items), k'.prefixItems.value[i])
  }

  // A property of the new schema was a property before, or its members were
  // governed by `additionalProperties` and by any of the `patternProperties`:
  // the check does not decide which Pattern matches the name. For each
  // Pattern, one subschema held under that Pattern must walk to the new one.
  predicate PropertiesOk(st: set<string>, k: Keywords, s': Schema)
    requires s'.Node?
    decreases s', 1
  {
    var k' := s'.keywords;
    k'.properties.NoProperties?
    || forall j | 0 <= j < |k'.properties.value| ::
         || FromProperty(st, k, s', k'.properties.value[j])
         || (&& !NamedByProperties(k, k'.properties.value[j].0)
             && Walk(st, Sub(k.additionalProperties), k'.properties.value[j].1)
             && forall q | 0 <= q < |PatternEntries(k.patternProperties)| ::
                  FromPattern(st, k, s', (PatternEntries(k.patternProperties)[q].0, k'.properties.value[j].1)))
  }

  // A Pattern of the new schema was a Pattern before.
  predicate PatternsOk(st: set<string>, k: Keywords, s': Schema)
    requires s'.Node?
    decreases s', 1
  {
    var k' := s'.keywords;
    k'.patternProperties.NoPatterns?
    || forall j | 0 <= j < |k'.patternProperties.value| ::
         FromPattern(st, k, s', k'.patternProperties.value[j])
  }

  // The old schema has a property of this name whose subschema walks to the
  // entry's. `owner` is the schema that holds the entry; it is there for
  // termination only.
  predicate FromProperty(st: set<string>, k: Keywords, ghost owner: Schema, entry: (string, Schema))
    requires entry.1 < owner
    decreases owner, 0
  {
    exists i | 0 <= i < |Entries(k.properties)| ::
      Entries(k.properties)[i].0 == entry.0 && Walk(st, Entries(k.properties)[i].1, entry.1)
  }

  // The same for a Pattern of `patternProperties`.
  predicate FromPattern(st: set<string>, k: Keywords, ghost owner: Schema, entry: (Pattern, Schema))
    requires entry.1 < owner
    decreases owner, 0
  {
    exists i | 0 <= i < |PatternEntries(k.patternProperties)| ::
      PatternEntries(k.patternProperties)[i].0 == entry.0 && Walk(st, PatternEntries(k.patternProperties)[i].1, entry.1)
  }

  predicate HasPattern(k: Keywords, p: Pattern)
  {
    exists j | 0 <= j < |PatternEntries(k.patternProperties)| :: PatternEntries(k.patternProperties)[j].0 == p
  }

  // `additionalProperties` governs what it governed before, and the members
  // of every property and Pattern the new schema no longer has.
  predicate AdditionalOk(st: set<string>, k: Keywords, s': Schema)
    requires s'.Node?
    decreases s', 1
  {
    var k' := s'.keywords;
    k'.additionalProperties.None?
    || (&& Walk(st, Sub(k.additionalProperties), k'.additionalProperties.value)
        && (forall i | 0 <= i < |Entries(k.properties)| ::
              NamedByProperties(k', Entries(k.properties)[i].0)
              || FromProperty(st, k, s', (Entries(k.properties)[i].0, k'.additionalProperties.value)))
        && (forall i | 0 <= i < |PatternEntries(k.patternProperties)| ::
              HasPattern(k', PatternEntries(k.patternProperties)[i].0)
              || FromPattern(st, k, s', (PatternEntries(k.patternProperties)[i].0, k'.additionalProperties.value))))
  }

  // ---------------------------------------------------------------------
  // References from positions that are not Monotone_Positions
  // ---------------------------------------------------------------------

  // The references of a schema that lie under a `not`, an `if` or a `oneOf`
  // branch, at any depth.
  function Hidden(s: Schema): set<string>
    decreases s, 1
  {
    match s
    case True => {}
    case False => {}
    case Node(k) =>
      (if k.not.Some? then Refs(k.not.value, false) else {})
      + (if k.if_.Some? then Refs(k.if_.value, false) else {})
      + (if k.oneOf.Schemas? then RefsOfSchemas(s, k.oneOf.value, false) else {})
      + (if k.then_.Some? then Hidden(k.then_.value) else {})
      + (if k.else_.Some? then Hidden(k.else_.value) else {})
      + (if k.propertyNames.Some? then Hidden(k.propertyNames.value) else {})
      + (if k.additionalProperties.Some? then Hidden(k.additionalProperties.value) else {})
      + (if k.items.Some? then Hidden(k.items.value) else {})
      + (if k.contains.Some? then Hidden(k.contains.value) else {})
      + (if k.allOf.Schemas? then HiddenOfSchemas(s, k.allOf.value) else {})
      + (if k.anyOf.Schemas? then HiddenOfSchemas(s, k.anyOf.value) else {})
      + (if k.prefixItems.Schemas? then HiddenOfSchemas(s, k.prefixItems.value) else {})
      + (if k.properties.Properties? then HiddenOfEntries(s, k.properties.value) else {})
      + (if k.patternProperties.Patterns? then HiddenOfEntries(s, k.patternProperties.value) else {})
  }

  function HiddenOfSchemas(ghost owner: Schema, schemas: seq<Schema>): set<string>
    requires forall i | 0 <= i < |schemas| :: schemas[i] < owner
    decreases owner, 0
  {
    set i, name | 0 <= i < |schemas| && name in Hidden(schemas[i]) :: name
  } by method {
    var found: set<string> := {};
    for n := 0 to |schemas|
      invariant forall name :: name in found <==> exists i :: 0 <= i < n && name in Hidden(schemas[i])
    {
      var hidden := Hidden(schemas[n]);
      found := found + hidden;
    }
    return found;
  }

  function HiddenOfEntries<K>(ghost owner: Schema, entries: seq<(K, Schema)>): set<string>
    requires forall i | 0 <= i < |entries| :: entries[i].1 < owner
    decreases owner, 0
  {
    set i, name | 0 <= i < |entries| && name in Hidden(entries[i].1) :: name
  } by method {
    var found: set<string> := {};
    for n := 0 to |entries|
      invariant forall name :: name in found <==> exists i :: 0 <= i < n && name in Hidden(entries[i].1)
    {
      var hidden := Hidden(entries[n].1);
      found := found + hidden;
    }
    return found;
  }

  // The references hidden in the root schema or in any entry.
  function HiddenOfRoot(root: Root): set<string>
  {
    Hidden(root.schema) + (set e, name | e in root.defs && name in Hidden(root.defs[e]) :: name)
  }

  // One more round of following references from the entries in `names`.
  function Reached(defs: map<string, Schema>, names: set<string>): set<string>
  {
    names + (set e, name | e in names && e in defs && name in Refs(defs[e], false) && name in defs :: name)
  }

  // The entries reached from `names` through references, `names` included.
  function Closure(defs: map<string, Schema>, names: set<string>): set<string>
    requires names <= defs.Keys
    decreases |defs.Keys - names|
  {
    var next := Reached(defs, names);
    if next == names then names
    else
      GrowingIsBounded(defs.Keys, names, next);
      Closure(defs, next)
  }

  lemma GrowingIsBounded(all: set<string>, names: set<string>, next: set<string>)
    requires names <= next <= all && next != names
    ensures |all - next| < |all - names|
  {
    var x :| x in next && x !in names;
    assert all - next <= all - names - {x};
    SubsetIsNoLarger(all - next, all - names - {x});
    assert |all - names - {x}| == |all - names| - 1;
  }

  // The entries of `root` that are not at Monotone_Positions: those a
  // reference under a `not`, an `if` or a `oneOf` branch reaches, directly or
  // through other entries.
  function Frozen(root: Root): set<string>
  {
    Closure(root.defs, HiddenOfRoot(root) * root.defs.Keys)
  }

  // ---------------------------------------------------------------------
  // The check
  // ---------------------------------------------------------------------

  // The entries of `names` that both roots hold with the same schema and that
  // refer only to entries of `names`.
  function Keep(root: Root, root': Root, names: set<string>): set<string>
  {
    set e | e in names && e in root.defs && e in root'.defs
            && root.defs[e] == root'.defs[e] && Refs(root.defs[e], false) <= names
  }

  // The largest part of `names` whose entries are the same in both roots and
  // refer only to one another.
  function Stable(root: Root, root': Root, names: set<string>): set<string>
    decreases |names|
  {
    var next := Keep(root, root', names);
    if next == names then names
    else
      KeepIsSmaller(root, root', names);
      Stable(root, root', next)
  }

  lemma KeepIsSmaller(root: Root, root': Root, names: set<string>)
    requires Keep(root, root', names) != names
    ensures |Keep(root, root', names)| < |names|
  {
    var next := Keep(root, root', names);
    assert next <= names;
    assert names - next != {} by {
      if names - next == {} {
        assert forall x | x in names :: x !in names - next;
        assert next == names;
      }
    }
    RemovingSomeIsSmaller(names, names - next);
    assert names - (names - next) == next;
  }

  // The entries that do not change from `root` to `root'`: the same in both,
  // and so is every entry they reach through references.
  function Unchanged(root: Root, root': Root): set<string>
  {
    Stable(root, root', root.defs.Keys * root'.defs.Keys)
  }

  // The Widening check: yes only if every value `root` accepts, `root'`
  // accepts. The root schemas are walked, and so is each entry both hold.
  predicate Widens(root: Root, root': Root)
  {
    var st := Unchanged(root, root');
    && Walk(st, root.schema, root'.schema)
    && forall e | e in root.defs && e in root'.defs :: Walk(st, root.defs[e], root'.defs[e])
  }

  // ---------------------------------------------------------------------
  // Reflexivity
  // ---------------------------------------------------------------------

  lemma PlainIsReflexive(k: Keywords)
    ensures PlainOk(k, k)
  {
    if k.dependentRequired.Some? {
      var entries := k.dependentRequired.value;
      forall d, j | 0 <= d < |entries| && 0 <= j < |entries[d].1|
        ensures Depends(entries, entries[d].0, entries[d].1[j])
      {
        assert entries[d].0 == entries[d].0 && entries[d].1[j] in entries[d].1;
      }
    }
  }

  // An absent subschema, or a walk of the old one.
  ghost predicate OptLifts(st: set<string>, x: Option<Schema>, x': Option<Schema>)
  {
    x'.None? || (x.Some? && Walk(st, x.value, x'.value))
  }

  // The new list starts with a walk of each member of the old one.
  ghost predicate StartLifts(st: set<string>, x: seq<Schema>, x': seq<Schema>)
  {
    |x| <= |x'| && forall i | 0 <= i < |x| :: Walk(st, x[i], x'[i])
  }

  // `anyOf` is absent, or starts with a walk of the old `anyOf` or of the
  // old `oneOf`.
  ghost predicate AnyOfLifts(st: set<string>, k: Keywords, k': Keywords)
  {
    || k'.anyOf.NoSchemas?
    || (k.anyOf.Schemas? && StartLifts(st, k.anyOf.value, k'.anyOf.value))
    || (k.oneOf.Schemas? && StartLifts(st, k.oneOf.value, k'.anyOf.value))
  }

  // `prefixItems` keeps its positions, each walked, and may go on with
  // subschemas the old `items` walks to.
  ghost predicate PrefixLifts(st: set<string>, k: Keywords, k': Keywords)
  {
    var x, x' := Listed(k.prefixItems), Listed(k'.prefixItems);
    && (k.prefixItems.Schemas? ==> k'.prefixItems.Schemas?)
    && StartLifts(st, x, x')
    && forall i | |x| <= i < |x'| :: Walk(st, Sub(k.items), x'[i])
  }

  // The entries keep their keys, each subschema walked.
  ghost predicate EntriesLift<K>(st: set<string>, x: seq<(K, Schema)>, x': seq<(K, Schema)>)
  {
    |x| <= |x'| && forall i | 0 <= i < |x| :: x[i].0 == x'[i].0 && Walk(st, x[i].1, x'[i].1)
  }

  // A property the old schema does not name may be added when
  // `additionalProperties` and every Pattern's subschema walk to its
  // subschema.
  ghost predicate AddedPropertyOk(st: set<string>, k: Keywords, entry: (string, Schema))
  {
    && !NamedByProperties(k, entry.0)
    && Walk(st, Sub(k.additionalProperties), entry.1)
    && forall q | 0 <= q < |PatternEntries(k.patternProperties)| :: Walk(st, PatternEntries(k.patternProperties)[q].1, entry.1)
  }

  // `s'` is `s` after any number of the changes criterion 36.6 lists, at
  // this schema object and in its subschemas: keywords dropped or made no
  // stronger, subschemas walked, branches added to `anyOf`, `oneOf` turned
  // into `anyOf`, entries added to `allOf`, properties added and
  // `prefixItems` extended. The keys of `patternProperties` stay, and what
  // stays under `not`, `if` and `oneOf` is within `st`.
  ghost predicate Lifts(st: set<string>, s: Schema, s': Schema)
  {
    && s.Node? && s'.Node?
    && var k, k' := s.keywords, s'.keywords;
    && PlainOk(k, k') && NegationsOk(st, k, k')
    && OptLifts(st, k.then_, k'.then_) && OptLifts(st, k.else_, k'.else_)
    && OptLifts(st, k.propertyNames, k'.propertyNames) && OptLifts(st, k.contains, k'.contains)
    && OptLifts(st, k.items, k'.items) && OptLifts(st, k.additionalProperties, k'.additionalProperties)
    && AnyOfLifts(st, k, k') && AllOfOk(st, k, s')
    && PrefixLifts(st, k, k')
    && (k.properties.Properties? ==> k'.properties.Properties?)
    && EntriesLift(st, Entries(k.properties), Entries(k'.properties))
    && (forall j | |Entries(k.properties)| <= j < |Entries(k'.properties)| ::
          AddedPropertyOk(st, k, Entries(k'.properties)[j]))
    && k.patternProperties.Patterns? == k'.patternProperties.Patterns?
    && |PatternEntries(k.patternProperties)| == |PatternEntries(k'.patternProperties)|
    && EntriesLift(st, PatternEntries(k.patternProperties), PatternEntries(k'.patternProperties))
  }

  // Such a change is one the check accepts.
  lemma {:fuel Hidden, 0} {:fuel Refs, 0} LiftsWalk(st: set<string>, s: Schema, s': Schema)
    requires Lifts(st, s, s')
    ensures Walk(st, s, s')
  {
    BranchesLift(st, s, s');
    ListsLift(st, s, s');
    SinglesLift(st, s, s');
    ArraysLift(st, s, s');
    PropertiesLift(st, s, s');
    PatternsLift(st, s, s');
    AdditionalLifts(st, s, s');
  }

  lemma {:fuel Walk, 0} {:fuel Hidden, 0} {:fuel Refs, 0} BranchesLift(st: set<string>, s: Schema, s': Schema)
    requires Lifts(st, s, s')
    ensures ThenOk(st, s.keywords, s') && ElseOk(st, s.keywords, s')
  {
    var k, k' := s.keywords, s'.keywords;
  }

  lemma {:fuel Walk, 0} {:fuel Hidden, 0} {:fuel Refs, 0} ListsLift(st: set<string>, s: Schema, s': Schema)
    requires Lifts(st, s, s')
    ensures AnyOfOk(st, s.keywords, s') && AllOfOk(st, s.keywords, s')
  {
    var k, k' := s.keywords, s'.keywords;
    if k'.anyOf.Schemas? {
      if k.anyOf.Schemas? && StartLifts(st, k.anyOf.value, k'.anyOf.value) {
        assert PrefixWidens(st, s', k.anyOf.value, k'.anyOf.value);
      } else {
        assert PrefixWidens(st, s', k.oneOf.value, k'.anyOf.value);
      }
    }
  }

  lemma {:fuel Walk, 0} {:fuel Hidden, 0} {:fuel Refs, 0} SinglesLift(st: set<string>, s: Schema, s': Schema)
    requires Lifts(st, s, s')
    ensures PropertyNamesOk(st, s.keywords, s') && ContainsOk(st, s.keywords, s')
  {
    var k, k' := s.keywords, s'.keywords;
  }

  lemma {:fuel Walk, 0} {:fuel Hidden, 0} {:fuel Refs, 0} ArraysLift(st: set<string>, s: Schema, s': Schema)
    requires Lifts(st, s, s')
    ensures ItemsOk(st, s.keywords, s') && PrefixOk(st, s.keywords, s')
  {
    var k, k' := s.keywords, s'.keywords;
    var x, x' := Listed(k.prefixItems), Listed(k'.prefixItems);
    assert PrefixLength(k) == |x| && PrefixLength(k') == |x'|;
    if k'.prefixItems.Schemas? {
      assert x' == k'.prefixItems.value;
      forall i | 0 <= i < |k'.prefixItems.value|
        ensures Walk(st, if i < PrefixLength(k) then k.prefixItems.value[i] else Sub(k.items), k'.prefixItems.value[i])
      {
        if i < |x| { assert x[i] == k.prefixItems.value[i] && Walk(st, x[i], x'[i]); }
        else { assert Walk(st, Sub(k.items), x'[i]); }
      }
    }
  }

  lemma {:fuel Walk, 0} {:fuel Hidden, 0} {:fuel Refs, 0} PropertiesLift(st: set<string>, s: Schema, s': Schema)
    requires Lifts(st, s, s')
    ensures PropertiesOk(st, s.keywords, s')
  {
    var k, k' := s.keywords, s'.keywords;
    if k'.properties.Properties? {
      var before, after := Entries(k.properties), Entries(k'.properties);
      var patterns := PatternEntries(k.patternProperties);
      forall j | 0 <= j < |k'.properties.value|
        ensures || FromProperty(st, k, s', k'.properties.value[j])
                || (&& !NamedByProperties(k, k'.properties.value[j].0)
                    && Walk(st, Sub(k.additionalProperties), k'.properties.value[j].1)
                    && forall q | 0 <= q < |patterns| :: FromPattern(st, k, s', (patterns[q].0, k'.properties.value[j].1)))
      {
        assert after[j] == k'.properties.value[j];
        if j < |before| {
          assert before[j].0 == k'.properties.value[j].0 && Walk(st, before[j].1, k'.properties.value[j].1);
        } else {
          assert AddedPropertyOk(st, k, after[j]);
          forall q | 0 <= q < |patterns|
            ensures FromPattern(st, k, s', (patterns[q].0, k'.properties.value[j].1))
          {
            assert patterns[q].0 == patterns[q].0 && Walk(st, patterns[q].1, k'.properties.value[j].1);
          }
        }
      }
    }
  }

  lemma {:fuel Walk, 0} {:fuel Hidden, 0} {:fuel Refs, 0} PatternsLift(st: set<string>, s: Schema, s': Schema)
    requires Lifts(st, s, s')
    ensures PatternsOk(st, s.keywords, s')
  {
    var k, k' := s.keywords, s'.keywords;
    if k'.patternProperties.Patterns? {
      var before, after := PatternEntries(k.patternProperties), PatternEntries(k'.patternProperties);
      forall j | 0 <= j < |k'.patternProperties.value|
        ensures FromPattern(st, k, s', k'.patternProperties.value[j])
      {
        assert after[j] == k'.patternProperties.value[j];
        assert before[j].0 == k'.patternProperties.value[j].0 && Walk(st, before[j].1, k'.patternProperties.value[j].1);
      }
    }
  }

  lemma {:fuel Walk, 0} {:fuel Hidden, 0} {:fuel Refs, 0} AdditionalLifts(st: set<string>, s: Schema, s': Schema)
    requires Lifts(st, s, s')
    ensures AdditionalOk(st, s.keywords, s')
  {
    var k, k' := s.keywords, s'.keywords;
    if k'.additionalProperties.Some? {
      var before, after := Entries(k.properties), Entries(k'.properties);
      forall i | 0 <= i < |before|
        ensures NamedByProperties(k', before[i].0)
      {
        assert k'.properties.value[i] == after[i] && after[i].0 == before[i].0;
      }
      var patterns, patterns' := PatternEntries(k.patternProperties), PatternEntries(k'.patternProperties);
      forall i | 0 <= i < |patterns|
        ensures HasPattern(k', patterns[i].0)
      {
        assert patterns'[i].0 == patterns[i].0;
      }
    }
  }

  // Every subschema at a Monotone_Position is walked to itself, and what is
  // under `not`, `if` and `oneOf` is within `st`.
  lemma {:fuel Hidden, 0} {:fuel Refs, 0} SelfLifts(st: set<string>, s: Schema)
    requires s.Node? && Hidden(s) <= st
    ensures Lifts(st, s, s)
    decreases s, 0
  {
    var k := s.keywords;
    PlainIsReflexive(k);
    HiddenChildrenWithin(st, s);
    assert Listed(k.oneOf) == (if k.oneOf.Schemas? then k.oneOf.value else []);
    assert Listed(k.anyOf) == (if k.anyOf.Schemas? then k.anyOf.value else []);
    assert Listed(k.allOf) == (if k.allOf.Schemas? then k.allOf.value else []);
    assert Listed(k.prefixItems) == (if k.prefixItems.Schemas? then k.prefixItems.value else []);
    assert NegationsOk(st, k, k);
    if k.then_.Some? { WalkIsReflexive(st, k.then_.value); }
    if k.else_.Some? { WalkIsReflexive(st, k.else_.value); }
    if k.propertyNames.Some? { WalkIsReflexive(st, k.propertyNames.value); }
    if k.contains.Some? { WalkIsReflexive(st, k.contains.value); }
    if k.items.Some? { WalkIsReflexive(st, k.items.value); }
    if k.additionalProperties.Some? { WalkIsReflexive(st, k.additionalProperties.value); }
    forall i | 0 <= i < |Listed(k.anyOf)| ensures Walk(st, Listed(k.anyOf)[i], Listed(k.anyOf)[i]) {
      WalkIsReflexive(st, k.anyOf.value[i]);
    }
    forall i | 0 <= i < |Listed(k.allOf)| ensures Walk(st, Listed(k.allOf)[i], Listed(k.allOf)[i]) {
      WalkIsReflexive(st, k.allOf.value[i]);
    }
    assert AllOfOk(st, k, s);
    assert AnyOfLifts(st, k, k);
    forall i | 0 <= i < |Listed(k.prefixItems)| ensures Walk(st, Listed(k.prefixItems)[i], Listed(k.prefixItems)[i]) {
      WalkIsReflexive(st, k.prefixItems.value[i]);
    }
    forall i | 0 <= i < |Entries(k.properties)| ensures Walk(st, Entries(k.properties)[i].1, Entries(k.properties)[i].1) {
      WalkIsReflexive(st, k.properties.value[i].1);
    }
    forall i | 0 <= i < |PatternEntries(k.patternProperties)|
      ensures Walk(st, PatternEntries(k.patternProperties)[i].1, PatternEntries(k.patternProperties)[i].1)
    {
      WalkIsReflexive(st, k.patternProperties.value[i].1);
    }
  }

  // The check answers yes when nothing changed, given that `st` holds the
  // references under the `not`, `if` and `oneOf` of the schema.
  lemma {:fuel Hidden, 0} {:fuel Refs, 0} WalkIsReflexive(st: set<string>, s: Schema)
    requires Hidden(s) <= st
    ensures Walk(st, s, s)
    decreases s, 1
  {
    if s.Node? {
      SelfLifts(st, s);
      LiftsWalk(st, s, s);
    }
  }

  // ---------------------------------------------------------------------
  // Hidden references
  // ---------------------------------------------------------------------

  // A hidden reference is a reference.
  lemma {:fuel Refs, 0} {:fuel Hidden, 0} {:isolate_assertions} HiddenAreRefs(s: Schema)
    ensures Hidden(s) <= Refs(s, false)
    decreases s, 1
  {
    if s.Node? {
      var k := s.keywords;
      var all := Refs(s, false);
      SameValueChildRefs(s, false);
      PartChildRefs(s);
      if k.then_.Some? { HiddenAreRefs(k.then_.value); }
      if k.else_.Some? { HiddenAreRefs(k.else_.value); }
      if k.propertyNames.Some? { HiddenAreRefs(k.propertyNames.value); }
      if k.additionalProperties.Some? { HiddenAreRefs(k.additionalProperties.value); }
      if k.items.Some? { HiddenAreRefs(k.items.value); }
      if k.contains.Some? { HiddenAreRefs(k.contains.value); }
      forall i | 0 <= i < |Listed(k.allOf)| ensures Hidden(Listed(k.allOf)[i]) <= all { HiddenAreRefs(k.allOf.value[i]); }
      forall i | 0 <= i < |Listed(k.anyOf)| ensures Hidden(Listed(k.anyOf)[i]) <= all { HiddenAreRefs(k.anyOf.value[i]); }
      forall i | 0 <= i < |Listed(k.prefixItems)| ensures Hidden(Listed(k.prefixItems)[i]) <= all { HiddenAreRefs(k.prefixItems.value[i]); }
      forall i | 0 <= i < |Entries(k.properties)| ensures Hidden(Entries(k.properties)[i].1) <= all { HiddenAreRefs(k.properties.value[i].1); }
      forall i | 0 <= i < |PatternEntries(k.patternProperties)| ensures Hidden(PatternEntries(k.patternProperties)[i].1) <= all { HiddenAreRefs(k.patternProperties.value[i].1); }
      HiddenParts(s, all);
    } else {
      NothingIsHiddenInABooleanSchema(s);
    }
  }

  lemma NothingIsHiddenInABooleanSchema(s: Schema)
    requires !s.Node?
    ensures Hidden(s) == {}
  {
  }

  // The hidden references of a schema object lie in any set that holds the
  // hidden references of its subschemas and the references under `not`, `if`
  // and `oneOf`.
  lemma HiddenParts(s: Schema, all: set<string>)
    requires s.Node?
    requires s.keywords.not.Some? ==> Refs(s.keywords.not.value, false) <= all
    requires s.keywords.if_.Some? ==> Refs(s.keywords.if_.value, false) <= all
    requires forall i | 0 <= i < |Listed(s.keywords.oneOf)| :: Refs(Listed(s.keywords.oneOf)[i], false) <= all
    requires s.keywords.then_.Some? ==> Hidden(s.keywords.then_.value) <= all
    requires s.keywords.else_.Some? ==> Hidden(s.keywords.else_.value) <= all
    requires s.keywords.propertyNames.Some? ==> Hidden(s.keywords.propertyNames.value) <= all
    requires s.keywords.additionalProperties.Some? ==> Hidden(s.keywords.additionalProperties.value) <= all
    requires s.keywords.items.Some? ==> Hidden(s.keywords.items.value) <= all
    requires s.keywords.contains.Some? ==> Hidden(s.keywords.contains.value) <= all
    requires forall i | 0 <= i < |Listed(s.keywords.allOf)| :: Hidden(Listed(s.keywords.allOf)[i]) <= all
    requires forall i | 0 <= i < |Listed(s.keywords.anyOf)| :: Hidden(Listed(s.keywords.anyOf)[i]) <= all
    requires forall i | 0 <= i < |Listed(s.keywords.prefixItems)| :: Hidden(Listed(s.keywords.prefixItems)[i]) <= all
    requires forall i | 0 <= i < |Entries(s.keywords.properties)| :: Hidden(Entries(s.keywords.properties)[i].1) <= all
    requires forall i | 0 <= i < |PatternEntries(s.keywords.patternProperties)| ::
               Hidden(PatternEntries(s.keywords.patternProperties)[i].1) <= all
    ensures Hidden(s) <= all
  {
    var k := s.keywords;
    if k.oneOf.Schemas? {
      assert Listed(k.oneOf) == k.oneOf.value;
      RefsOfSchemasWithin(s, k.oneOf.value, all);
    }
    if k.allOf.Schemas? {
      assert Listed(k.allOf) == k.allOf.value;
      HiddenOfSchemasWithin(s, k.allOf.value, all);
    }
    if k.anyOf.Schemas? {
      assert Listed(k.anyOf) == k.anyOf.value;
      HiddenOfSchemasWithin(s, k.anyOf.value, all);
    }
    if k.prefixItems.Schemas? {
      assert Listed(k.prefixItems) == k.prefixItems.value;
      HiddenOfSchemasWithin(s, k.prefixItems.value, all);
    }
    if k.properties.Properties? {
      assert Entries(k.properties) == k.properties.value;
      HiddenOfEntriesWithin(s, k.properties.value, all);
    }
    if k.patternProperties.Patterns? {
      assert PatternEntries(k.patternProperties) == k.patternProperties.value;
      HiddenOfEntriesWithin(s, k.patternProperties.value, all);
    }
    assert EachPartWithin(s, all);
    HiddenFromParts(s, all);
  }

  // Each part of the union `Hidden` is written as lies in `all`.
  ghost predicate EachPartWithin(s: Schema, all: set<string>)
    requires s.Node?
  {
    var k := s.keywords;
    && (if k.not.Some? then Refs(k.not.value, false) else {}) <= all
    && (if k.if_.Some? then Refs(k.if_.value, false) else {}) <= all
    && (if k.oneOf.Schemas? then RefsOfSchemas(s, k.oneOf.value, false) else {}) <= all
    && (if k.then_.Some? then Hidden(k.then_.value) else {}) <= all
    && (if k.else_.Some? then Hidden(k.else_.value) else {}) <= all
    && (if k.propertyNames.Some? then Hidden(k.propertyNames.value) else {}) <= all
    && (if k.additionalProperties.Some? then Hidden(k.additionalProperties.value) else {}) <= all
    && (if k.items.Some? then Hidden(k.items.value) else {}) <= all
    && (if k.contains.Some? then Hidden(k.contains.value) else {}) <= all
    && (if k.allOf.Schemas? then HiddenOfSchemas(s, k.allOf.value) else {}) <= all
    && (if k.anyOf.Schemas? then HiddenOfSchemas(s, k.anyOf.value) else {}) <= all
    && (if k.prefixItems.Schemas? then HiddenOfSchemas(s, k.prefixItems.value) else {}) <= all
    && (if k.properties.Properties? then HiddenOfEntries(s, k.properties.value) else {}) <= all
    && (if k.patternProperties.Patterns? then HiddenOfEntries(s, k.patternProperties.value) else {}) <= all
  }

  lemma HiddenFromParts(s: Schema, all: set<string>)
    requires s.Node? && EachPartWithin(s, all)
    ensures Hidden(s) <= all
  {
  }

  lemma RefsOfSchemasWithin(owner: Schema, schemas: seq<Schema>, all: set<string>)
    requires forall i | 0 <= i < |schemas| :: schemas[i] < owner
    requires forall i | 0 <= i < |schemas| :: Refs(schemas[i], false) <= all
    ensures RefsOfSchemas(owner, schemas, false) <= all
  {
  }

  lemma HiddenOfSchemasWithin(owner: Schema, schemas: seq<Schema>, all: set<string>)
    requires forall i | 0 <= i < |schemas| :: schemas[i] < owner
    requires forall i | 0 <= i < |schemas| :: Hidden(schemas[i]) <= all
    ensures HiddenOfSchemas(owner, schemas) <= all
  {
  }

  lemma HiddenOfEntriesWithin<K>(owner: Schema, entries: seq<(K, Schema)>, all: set<string>)
    requires forall i | 0 <= i < |entries| :: entries[i].1 < owner
    requires forall i | 0 <= i < |entries| :: Hidden(entries[i].1) <= all
    ensures HiddenOfEntries(owner, entries) <= all
  {
  }

  // What is hidden in a subschema is hidden in the schema, and every
  // reference under `not`, `if` and `oneOf` is hidden.
  ghost predicate HiddenChildrenOk(s: Schema)
    requires s.Node?
  {
    var k := s.keywords;
    var h := Hidden(s);
    && (k.not.Some? ==> Refs(k.not.value, false) <= h)
    && (k.if_.Some? ==> Refs(k.if_.value, false) <= h)
    && (forall i | 0 <= i < |Listed(k.oneOf)| :: Refs(Listed(k.oneOf)[i], false) <= h)
    && (k.then_.Some? ==> Hidden(k.then_.value) <= h)
    && (k.else_.Some? ==> Hidden(k.else_.value) <= h)
    && (k.propertyNames.Some? ==> Hidden(k.propertyNames.value) <= h)
    && (k.additionalProperties.Some? ==> Hidden(k.additionalProperties.value) <= h)
    && (k.items.Some? ==> Hidden(k.items.value) <= h)
    && (k.contains.Some? ==> Hidden(k.contains.value) <= h)
    && (forall i | 0 <= i < |Listed(k.allOf)| :: Hidden(Listed(k.allOf)[i]) <= h)
    && (forall i | 0 <= i < |Listed(k.anyOf)| :: Hidden(Listed(k.anyOf)[i]) <= h)
    && (forall i | 0 <= i < |Listed(k.prefixItems)| :: Hidden(Listed(k.prefixItems)[i]) <= h)
    && (forall i | 0 <= i < |Entries(k.properties)| :: Hidden(Entries(k.properties)[i].1) <= h)
    && (forall i | 0 <= i < |PatternEntries(k.patternProperties)| ::
          Hidden(PatternEntries(k.patternProperties)[i].1) <= h)
  }

  lemma HiddenChildren(s: Schema)
    requires s.Node?
    ensures HiddenChildrenOk(s)
  {
  }

  // The same, for a set that holds the hidden references of the schema.
  ghost predicate HiddenChildrenIn(st: set<string>, s: Schema)
    requires s.Node?
  {
    var k := s.keywords;
    && (k.not.Some? ==> Refs(k.not.value, false) <= st)
    && (k.if_.Some? ==> Refs(k.if_.value, false) <= st)
    && (forall i | 0 <= i < |Listed(k.oneOf)| :: Refs(Listed(k.oneOf)[i], false) <= st)
    && (k.then_.Some? ==> Hidden(k.then_.value) <= st)
    && (k.else_.Some? ==> Hidden(k.else_.value) <= st)
    && (k.propertyNames.Some? ==> Hidden(k.propertyNames.value) <= st)
    && (k.additionalProperties.Some? ==> Hidden(k.additionalProperties.value) <= st)
    && (k.items.Some? ==> Hidden(k.items.value) <= st)
    && (k.contains.Some? ==> Hidden(k.contains.value) <= st)
    && (forall i | 0 <= i < |Listed(k.allOf)| :: Hidden(Listed(k.allOf)[i]) <= st)
    && (forall i | 0 <= i < |Listed(k.anyOf)| :: Hidden(Listed(k.anyOf)[i]) <= st)
    && (forall i | 0 <= i < |Listed(k.prefixItems)| :: Hidden(Listed(k.prefixItems)[i]) <= st)
    && (forall i | 0 <= i < |Entries(k.properties)| :: Hidden(Entries(k.properties)[i].1) <= st)
    && (forall i | 0 <= i < |PatternEntries(k.patternProperties)| ::
          Hidden(PatternEntries(k.patternProperties)[i].1) <= st)
  }

  lemma {:fuel Hidden, 0} {:fuel Refs, 0} HiddenChildrenWithin(st: set<string>, s: Schema)
    requires s.Node? && Hidden(s) <= st
    ensures HiddenChildrenIn(st, s)
  {
    HiddenChildren(s);
  }

  // ---------------------------------------------------------------------
  // Soundness: the two sides of the induction
  // ---------------------------------------------------------------------

  // The entries in `names` are in both roots, are the same in both, and refer
  // only to entries in `names`.
  ghost predicate Shared(r: Root, r': Root, names: set<string>)
  {
    forall e | e in names ::
      e in r.defs && e in r'.defs && r.defs[e] == r'.defs[e] && Refs(r.defs[e], false) <= names
  }

  // Every reference of `s` that `r'` can resolve is in `names`.
  ghost predicate Within(r': Root, s: Schema, names: set<string>)
  {
    forall x | x in Refs(s, false) && x in r'.defs :: x in names
  }

  // The two documents of an induction step with their ranks; `e` names the
  // entries that are walked from `r` to `r'`, and `f` those that must not
  // change.
  datatype Sides = Sides(r: Root, r': Root, e: set<string>, f: set<string>,
                         ranks: map<string, nat>, ranks': map<string, nat>)

  ghost predicate Linked(c: Sides)
  {
    && RanksOk(c.r, c.ranks) && RanksBelow(c.ranks, RootRank(c.r))
    && RanksOk(c.r', c.ranks') && RanksBelow(c.ranks', RootRank(c.r'))
    && Tied(c)
  }

  // The entries in `f` are the same in both documents and refer only to one
  // another, and each entry in `e` is walked.
  opaque ghost predicate Tied(c: Sides)
  {
    && Shared(c.r, c.r', c.f)
    && forall e | e in c.e ::
         && e in c.r.defs && e in c.r'.defs
         && Walk(c.f, c.r.defs[e], c.r'.defs[e])
         && Within(c.r', c.r.defs[e], c.e)
  }

  // What the induction needs of a schema of the old document.
  ghost predicate OldOk(c: Sides, rank: nat, g: Schema)
  {
    WithinRank(c.r, c.ranks, g, rank) && Within(c.r', g, c.e)
  }

  ghost predicate NewOk(c: Sides, rank': nat, g': Schema)
  {
    WithinRank(c.r', c.ranks', g', rank')
  }

  // A schema whose every reference is to an entry that does not change.
  ghost predicate FrozenOk(c: Sides, rank: nat, g: Schema)
  {
    WithinRank(c.r, c.ranks, g, rank) && Refs(g, false) <= c.f
  }

  ghost predicate OldChildrenOk(c: Sides, rank: nat, s: Schema)
    requires s.Node?
  {
    var k := s.keywords;
    var top := RootRank(c.r);
    && OldOk(c, rank, True) && OldOk(c, top, True)
    && (k.not.Some? ==> WithinRank(c.r, c.ranks, k.not.value, rank))
    && (k.if_.Some? ==> WithinRank(c.r, c.ranks, k.if_.value, rank))
    && (forall i | 0 <= i < |Listed(k.oneOf)| :: OldOk(c, rank, Listed(k.oneOf)[i]))
    && (k.then_.Some? ==> OldOk(c, rank, k.then_.value))
    && (k.else_.Some? ==> OldOk(c, rank, k.else_.value))
    && (k.propertyNames.Some? ==> OldOk(c, rank, k.propertyNames.value))
    && (forall i | 0 <= i < |Listed(k.allOf)| :: OldOk(c, rank, Listed(k.allOf)[i]))
    && (forall i | 0 <= i < |Listed(k.anyOf)| :: OldOk(c, rank, Listed(k.anyOf)[i]))
    && (k.additionalProperties.Some? ==> OldOk(c, top, k.additionalProperties.value))
    && (k.items.Some? ==> OldOk(c, top, k.items.value))
    && (k.contains.Some? ==> OldOk(c, top, k.contains.value))
    && (forall i | 0 <= i < |Listed(k.prefixItems)| :: OldOk(c, top, Listed(k.prefixItems)[i]))
    && (forall i | 0 <= i < |Entries(k.properties)| :: OldOk(c, top, Entries(k.properties)[i].1))
    && (forall i | 0 <= i < |PatternEntries(k.patternProperties)| ::
          OldOk(c, top, PatternEntries(k.patternProperties)[i].1))
  }

  // Every reference of a subschema that `r'` can resolve is in `names`.
  ghost predicate WithinChildrenOk(r': Root, s: Schema, names: set<string>)
    requires s.Node?
  {
    var k := s.keywords;
    && (k.not.Some? ==> Within(r', k.not.value, names))
    && (k.if_.Some? ==> Within(r', k.if_.value, names))
    && (k.then_.Some? ==> Within(r', k.then_.value, names))
    && (k.else_.Some? ==> Within(r', k.else_.value, names))
    && (k.propertyNames.Some? ==> Within(r', k.propertyNames.value, names))
    && (k.additionalProperties.Some? ==> Within(r', k.additionalProperties.value, names))
    && (k.items.Some? ==> Within(r', k.items.value, names))
    && (k.contains.Some? ==> Within(r', k.contains.value, names))
    && (forall i | 0 <= i < |Listed(k.oneOf)| :: Within(r', Listed(k.oneOf)[i], names))
    && (forall i | 0 <= i < |Listed(k.allOf)| :: Within(r', Listed(k.allOf)[i], names))
    && (forall i | 0 <= i < |Listed(k.anyOf)| :: Within(r', Listed(k.anyOf)[i], names))
    && (forall i | 0 <= i < |Listed(k.prefixItems)| :: Within(r', Listed(k.prefixItems)[i], names))
    && (forall i | 0 <= i < |Entries(k.properties)| :: Within(r', Entries(k.properties)[i].1, names))
    && (forall i | 0 <= i < |PatternEntries(k.patternProperties)| ::
          Within(r', PatternEntries(k.patternProperties)[i].1, names))
  }

  lemma WithinChildren(r': Root, s: Schema, names: set<string>)
    requires s.Node? && Within(r', s, names)
    ensures WithinChildrenOk(r', s, names)
  {
    SameValueChildRefs(s, false);
    PartChildRefs(s);
  }

  lemma OldChildren(c: Sides, rank: nat, s: Schema)
    requires Linked(c) && OldOk(c, rank, s) && s.Node?
    ensures OldChildrenOk(c, rank, s)
  {
    var k := s.keywords;
    ChildrenWithinRank(c.r, c.ranks, s, rank);
    WithinChildren(c.r', s, c.e);
    assert Refs(True, false) == {} && Refs(True, true) == {};
    OldChildrenFromParts(c, rank, s);
  }

  lemma OldChildrenFromParts(c: Sides, rank: nat, s: Schema)
    requires s.Node?
    requires OldOk(c, rank, True) && OldOk(c, RootRank(c.r), True)
    requires SameValueChildrenWithinRank(c.r, c.ranks, s, rank)
    requires PartChildrenWithinRank(c.r, c.ranks, s, RootRank(c.r))
    requires WithinChildrenOk(c.r', s, c.e)
    ensures OldChildrenOk(c, rank, s)
  {
  }

  // The same documents with the roles exchanged, over the entries that do
  // not change.
  ghost function Back(c: Sides): Sides
  {
    Sides(c.r', c.r, c.f, c.f, c.ranks', c.ranks)
  }

  ghost function Forth(c: Sides): Sides
  {
    Sides(c.r, c.r', c.f, c.f, c.ranks, c.ranks')
  }

  lemma FrozenSidesAreLinked(c: Sides)
    requires Linked(c)
    ensures Linked(Back(c)) && Linked(Forth(c))
  {
    reveal Tied();
    forall e | e in c.f
      ensures Walk(c.f, c.r.defs[e], c.r'.defs[e]) && Walk(c.f, c.r'.defs[e], c.r.defs[e])
    {
      HiddenAreRefs(c.r.defs[e]);
      WalkIsReflexive(c.f, c.r.defs[e]);
    }
  }

  // ---------------------------------------------------------------------
  // Soundness: the keywords that hold no subschema
  // ---------------------------------------------------------------------

  lemma TypeMono(k: Keywords, k': Keywords, v: Json, o: Oracles)
    requires TypeOk(k, k') && ValueKeywordHolds(k, KType, v, o)
    ensures ValueKeywordHolds(k', KType, v, o)
  {
    if k'.type_.Some? {
      var i :| 0 <= i < |k.type_.value| && HasType(v, k.type_.value[i]);
      assert k.type_.value[i] in k'.type_.value;
      var j :| 0 <= j < |k'.type_.value| && k'.type_.value[j] == k.type_.value[i];
      assert HasType(v, k'.type_.value[j]);
    }
  }

  lemma EnumMono(k: Keywords, k': Keywords, v: Json, o: Oracles)
    requires EnumOk(k, k') && ValueKeywordHolds(k, KEnum, v, o) && ValueKeywordHolds(k, KConst, v, o)
    ensures ValueKeywordHolds(k', KEnum, v, o)
  {
    if k'.enum.Some? {
      if k.enum.Some? && Subset(k.enum.value, k'.enum.value) {
        var i :| 0 <= i < |k.enum.value| && k.enum.value[i] == v;
        assert k.enum.value[i] in k'.enum.value;
      }
      assert v in k'.enum.value;
      var j :| 0 <= j < |k'.enum.value| && k'.enum.value[j] == v;
    }
  }

  lemma RequiredMono(k: Keywords, k': Keywords, v: Json, o: Oracles)
    requires RequiredOk(k, k') && ValueKeywordHolds(k, KRequired, v, o)
    ensures ValueKeywordHolds(k', KRequired, v, o)
  {
    if v.Obj? && k'.required.Some? {
      var before := if k.required.Some? then k.required.value else [];
      forall i | 0 <= i < |k'.required.value|
        ensures HasKey(v.members, k'.required.value[i])
      {
        assert k'.required.value[i] in before;
        var j :| 0 <= j < |before| && before[j] == k'.required.value[i];
        assert HasKey(v.members, k.required.value[j]);
      }
    }
  }

  lemma DependentMono(k: Keywords, k': Keywords, v: Json, o: Oracles)
    requires DependentOk(k, k') && ValueKeywordHolds(k, KDependentRequired, v, o)
    ensures ValueKeywordHolds(k', KDependentRequired, v, o)
  {
    if v.Obj? && k'.dependentRequired.Some? {
      var after := k'.dependentRequired.value;
      var before := if k.dependentRequired.Some? then k.dependentRequired.value else [];
      forall d, j | 0 <= d < |after| && 0 <= j < |after[d].1| && HasKey(v.members, after[d].0)
        ensures HasKey(v.members, after[d].1[j])
      {
        assert Depends(before, after[d].0, after[d].1[j]);
        var e :| 0 <= e < |before| && before[e].0 == after[d].0 && after[d].1[j] in before[e].1;
        var l :| 0 <= l < |before[e].1| && before[e].1[l] == after[d].1[j];
        assert HasKey(v.members, k.dependentRequired.value[e].1[l]);
      }
    }
  }

  lemma PlainMono(k: Keywords, k': Keywords, v: Json, o: Oracles)
    requires PlainOk(k, k') && ValueKeywordsHold(k, v, o)
    ensures ValueKeywordsHold(k', v, o)
  {
    ValueKeywordsHoldByKeyword(k, v, o);
    TypeMono(k, k', v, o);
    EnumMono(k, k', v, o);
    RequiredMono(k, k', v, o);
    DependentMono(k, k', v, o);
    ValueKeywordsHoldByKeyword(k', v, o);
  }

  // ---------------------------------------------------------------------
  // Soundness: the induction
  // ---------------------------------------------------------------------

  // What a step of the induction has in hand at two schema objects.
  ghost predicate Step(c: Sides, rank: nat, rank': nat, s: Schema, s': Schema, v: Json, o: Oracles)
  {
    && Linked(c) && OldOk(c, rank, s) && NewOk(c, rank', s')
    && s.Node? && s'.Node? && WalkNode(c.f, s.keywords, s')
    && Holds(c.r, c.ranks, rank, s, v, o)
  }

  // A value the old schema accepts, the new schema accepts. By induction on
  // the measure of `Holds`, with the ranks of both documents.
  lemma Mono(c: Sides, rank: nat, rank': nat, s: Schema, s': Schema, v: Json, o: Oracles)
    requires Linked(c) && OldOk(c, rank, s) && NewOk(c, rank', s')
    requires Walk(c.f, s, s')
    requires Holds(c.r, c.ranks, rank, s, v, o)
    ensures Holds(c.r', c.ranks', rank', s', v, o)
    decreases Size(v), rank + rank', s', 1
  {
    if s'.Node? {
      var view := Node(KeywordsOf(s));
      assert view == s || (s.True? && Refs(view, false) == {} && Refs(view, true) == {});
      assert Holds(c.r, c.ranks, rank, view, v, o);
      assert Step(c, rank, rank', view, s', v, o);
      HoldsByGroup(c.r, c.ranks, rank, view, v, o);
      PlainMono(view.keywords, s'.keywords, v, o);
      SameKeywordsMono(c, rank, rank', view, s', v, o);
      ArrayKeywordsMono(c, rank, rank', view, s', v, o);
      ObjectKeywordsMono(c, rank, rank', view, s', v, o);
      GroupsGiveHolds(c.r', c.ranks', rank', s', v, o);
    }
  }

  // A schema that refers only to entries that do not change accepts the same
  // values in both documents.
  lemma Same(c: Sides, rank: nat, rank': nat, n: Schema, v: Json, o: Oracles)
    requires Linked(c) && FrozenOk(c, rank, n) && NewOk(c, rank', n)
    ensures Holds(c.r, c.ranks, rank, n, v, o) <==> Holds(c.r', c.ranks', rank', n, v, o)
    decreases Size(v), rank + rank', n, 2
  {
    FrozenSidesAreLinked(c);
    HiddenAreRefs(n);
    WalkIsReflexive(c.f, n);
    if Holds(c.r, c.ranks, rank, n, v, o) {
      Mono(Forth(c), rank, rank', n, n, v, o);
    }
    if Holds(c.r', c.ranks', rank', n, v, o) {
      Mono(Back(c), rank', rank, n, n, v, o);
    }
  }

  lemma {:fuel Holds, 0} SameKeywordsMono(c: Sides, rank: nat, rank': nat, s: Schema, s': Schema, v: Json, o: Oracles)
    requires Step(c, rank, rank', s, s', v, o)
    ensures SameKeywordsHold(c.r', c.ranks', rank', s', v, o)
    decreases Size(v), rank + rank', s', 0, 1
  {
    RefMono(c, rank, rank', s, s', v, o);
    AllOfMono(c, rank, rank', s, s', v, o);
    AnyOfMono(c, rank, rank', s, s', v, o);
    OneOfMono(c, rank, rank', s, s', v, o);
    NotMono(c, rank, rank', s, s', v, o);
    ThenMono(c, rank, rank', s, s', v, o);
    ElseMono(c, rank, rank', s, s', v, o);
  }

  lemma {:fuel Holds, 0} ArrayKeywordsMono(c: Sides, rank: nat, rank': nat, s: Schema, s': Schema, v: Json, o: Oracles)
    requires Step(c, rank, rank', s, s', v, o)
    ensures ArrayKeywordsHold(c.r', c.ranks', rank', s', v, o)
    decreases Size(v), rank + rank', s', 0, 1
  {
    PrefixItemsMono(c, rank, rank', s, s', v, o);
    ItemsMono(c, rank, rank', s, s', v, o);
    ContainsMono(c, rank, rank', s, s', v, o);
  }

  lemma {:fuel Holds, 0} ObjectKeywordsMono(c: Sides, rank: nat, rank': nat, s: Schema, s': Schema, v: Json, o: Oracles)
    requires Step(c, rank, rank', s, s', v, o)
    ensures ObjectKeywordsHold(c.r', c.ranks', rank', s', v, o)
    decreases Size(v), rank + rank', s', 0, 1
  {
    PropertiesMono(c, rank, rank', s, s', v, o);
    PatternPropertiesMono(c, rank, rank', s, s', v, o);
    AdditionalPropertiesMono(c, rank, rank', s, s', v, o);
    PropertyNamesMono(c, rank, rank', s, s', v, o);
  }

  // `$ref`: the same entry on both sides, and the entries are linked.
  lemma {:fuel Holds, 0} {:fuel Walk, 0} {:fuel Refs, 0} {:fuel Hidden, 0} RefMono(c: Sides, rank: nat, rank': nat, s: Schema, s': Schema, v: Json, o: Oracles)
    requires Step(c, rank, rank', s, s', v, o)
    ensures KeywordHolds(c.r', c.ranks', rank', s', KRef, v, o)
    decreases Size(v), rank + rank', s', 0, 0
  {
    var k, k' := s.keywords, s'.keywords;
    if k'.ref.Some? {
      var e := k'.ref.value;
      assert k.ref == k'.ref;
      ChildrenWithinRank(c.r, c.ranks, s, rank);
      ChildrenWithinRank(c.r', c.ranks', s', rank');
      SameValueChildRefs(s, false);
      reveal Tied();
      assert e in c.e;
      HoldsGivesSame(c.r, c.ranks, rank, s, v, o);
      assert KeywordHolds(c.r, c.ranks, rank, s, KRef, v, o);
      Mono(c, c.ranks[e], c.ranks'[e], c.r.defs[e], c.r'.defs[e], v, o);
    }
  }

  lemma {:fuel Holds, 0} {:fuel Walk, 0} {:fuel Refs, 0} {:fuel Hidden, 0} AllOfMono(c: Sides, rank: nat, rank': nat, s: Schema, s': Schema, v: Json, o: Oracles)
    requires Step(c, rank, rank', s, s', v, o)
    ensures KeywordHolds(c.r', c.ranks', rank', s', KAllOf, v, o)
    decreases Size(v), rank + rank', s', 0, 0, 1
  {
    var k, k' := s.keywords, s'.keywords;
    if k'.allOf.Schemas? {
      assert Listed(k.allOf) == (if k.allOf.Schemas? then k.allOf.value else []);
      assert Listed(k.anyOf) == (if k.anyOf.Schemas? then k.anyOf.value else []);
      assert Listed(k.oneOf) == (if k.oneOf.Schemas? then k.oneOf.value else []);
      OldChildren(c, rank, s);
      ChildrenWithinRank(c.r', c.ranks', s', rank');
      HoldsGivesSame(c.r, c.ranks, rank, s, v, o);
      assert AllOfOk(c.f, k, s');
      forall j | 0 <= j < |k'.allOf.value|
        ensures Holds(c.r', c.ranks', rank', k'.allOf.value[j], v, o)
      {
        if j < |Listed(k.allOf)| && Walk(c.f, Listed(k.allOf)[j], k'.allOf.value[j]) {
          AllOfEntryByPosition(c, rank, rank', s, s', v, o, j);
        } else {
          AllOfEntryBySelf(c, rank, rank', s, s', v, o, j);
        }
      }
    }
  }

  lemma {:fuel Holds, 0} {:fuel Walk, 0} {:fuel Refs, 0} {:fuel Hidden, 0} AllOfEntryByPosition(
    c: Sides, rank: nat, rank': nat, s: Schema, s': Schema, v: Json, o: Oracles, j: nat)
    requires Step(c, rank, rank', s, s', v, o)
    requires s'.keywords.allOf.Schemas? && j < |s'.keywords.allOf.value|
    requires j < |Listed(s.keywords.allOf)| && Walk(c.f, Listed(s.keywords.allOf)[j], s'.keywords.allOf.value[j])
    ensures WithinRank(c.r', c.ranks', s'.keywords.allOf.value[j], rank')
    ensures Holds(c.r', c.ranks', rank', s'.keywords.allOf.value[j], v, o)
    decreases Size(v), rank + rank', s', 0, 0, 0
  {
    var k, k' := s.keywords, s'.keywords;
    assert Listed(k.allOf) == k.allOf.value;
    OldChildren(c, rank, s);
    ChildrenWithinRank(c.r', c.ranks', s', rank');
    HoldsGivesSame(c.r, c.ranks, rank, s, v, o);
    assert KeywordHolds(c.r, c.ranks, rank, s, KAllOf, v, o);
    Mono(c, rank, rank', k.allOf.value[j], k'.allOf.value[j], v, o);
  }

  lemma {:fuel Holds, 0} {:fuel Walk, 0} {:fuel Refs, 0} {:fuel Hidden, 0} AllOfEntryBySelf(
    c: Sides, rank: nat, rank': nat, s: Schema, s': Schema, v: Json, o: Oracles, j: nat)
    requires Step(c, rank, rank', s, s', v, o)
    requires s'.keywords.allOf.Schemas? && j < |s'.keywords.allOf.value|
    requires Walk(c.f, Node(s.keywords), s'.keywords.allOf.value[j])
    ensures WithinRank(c.r', c.ranks', s'.keywords.allOf.value[j], rank')
    ensures Holds(c.r', c.ranks', rank', s'.keywords.allOf.value[j], v, o)
    decreases Size(v), rank + rank', s', 0, 0, 0
  {
    ChildrenWithinRank(c.r', c.ranks', s', rank');
    assert Node(s.keywords) == s;
    Mono(c, rank, rank', s, s'.keywords.allOf.value[j], v, o);
  }

  // The three facts `AnyOfPair` needs, each stated alone so that its proof
  // sees nothing else of the schema objects.
  lemma {:fuel Holds, 0} {:fuel Walk, 0} {:fuel Refs, 0} {:fuel Hidden, 0} OldBranchesOk(c: Sides, rank: nat, s: Schema)
    requires Linked(c) && OldOk(c, rank, s) && s.Node?
    ensures s.keywords.anyOf.Schemas? ==> forall i | 0 <= i < |s.keywords.anyOf.value| :: OldOk(c, rank, s.keywords.anyOf.value[i])
    ensures s.keywords.oneOf.Schemas? ==> forall i | 0 <= i < |s.keywords.oneOf.value| :: OldOk(c, rank, s.keywords.oneOf.value[i])
  {
    var k := s.keywords;
    OldChildren(c, rank, s);
    if k.anyOf.Schemas? {
      forall i | 0 <= i < |k.anyOf.value| ensures OldOk(c, rank, k.anyOf.value[i]) { assert Listed(k.anyOf)[i] == k.anyOf.value[i]; }
    }
    if k.oneOf.Schemas? {
      forall i | 0 <= i < |k.oneOf.value| ensures OldOk(c, rank, k.oneOf.value[i]) { assert Listed(k.oneOf)[i] == k.oneOf.value[i]; }
    }
  }

  lemma {:fuel Holds, 0} {:fuel Walk, 0} {:fuel Refs, 0} {:fuel Hidden, 0} NewAnyOfBranchOk(c: Sides, rank': nat, s': Schema, i: nat)
    requires Linked(c) && NewOk(c, rank', s') && s'.Node? && s'.keywords.anyOf.Schemas? && i < |s'.keywords.anyOf.value|
    ensures NewOk(c, rank', s'.keywords.anyOf.value[i])
  {
    ChildrenWithinRank(c.r', c.ranks', s', rank');
  }

  lemma {:fuel Walk, 0} {:fuel Refs, 0} {:fuel Hidden, 0} BranchKeywordsHold(root: Root, ranks: map<string, nat>, rank: nat, s: Schema, v: Json, o: Oracles)
    requires Evaluable(root, ranks, rank, s) && s.Node? && Holds(root, ranks, rank, s, v, o)
    ensures KeywordHolds(root, ranks, rank, s, KAnyOf, v, o) && KeywordHolds(root, ranks, rank, s, KOneOf, v, o)
  {
    HoldsGivesSame(root, ranks, rank, s, v, o);
  }

  // The old branch that holds and the new `anyOf` branch at its place: the
  // old one is of the old `anyOf`, or of the old `oneOf`, of which exactly
  // one held. No induction here; `AnyOfMono` applies it to the pair.
  lemma {:fuel Holds, 0} {:fuel Walk, 0} {:fuel Refs, 0} {:fuel Hidden, 0} AnyOfPair(c: Sides, rank: nat, rank': nat, s: Schema, s': Schema, v: Json, o: Oracles)
    returns (i: nat, g: Schema)
    requires Step(c, rank, rank', s, s', v, o) && s'.keywords.anyOf.Schemas?
    ensures i < |s'.keywords.anyOf.value|
    ensures OldOk(c, rank, g) && NewOk(c, rank', s'.keywords.anyOf.value[i])
    ensures Walk(c.f, g, s'.keywords.anyOf.value[i])
    ensures Holds(c.r, c.ranks, rank, g, v, o)
  {
    var k, k' := s.keywords, s'.keywords;
    OldBranchesOk(c, rank, s);
    BranchKeywordsHold(c.r, c.ranks, rank, s, v, o);
    assert AnyOfOk(c.f, k, s');
    if k.anyOf.Schemas? && PrefixWidens(c.f, s', k.anyOf.value, k'.anyOf.value) {
      i :| 0 <= i < |k.anyOf.value| && Holds(c.r, c.ranks, rank, k.anyOf.value[i], v, o);
      g := k.anyOf.value[i];
    } else {
      assert k.oneOf.Schemas? && PrefixWidens(c.f, s', k.oneOf.value, k'.anyOf.value);
      i :| 0 <= i < |k.oneOf.value| && Holds(c.r, c.ranks, rank, k.oneOf.value[i], v, o);
      g := k.oneOf.value[i];
    }
    assert Walk(c.f, g, k'.anyOf.value[i]);
    NewAnyOfBranchOk(c, rank', s', i);
  }

  lemma {:fuel Holds, 0} {:fuel Walk, 0} {:fuel Refs, 0} {:fuel Hidden, 0} AnyOfMono(c: Sides, rank: nat, rank': nat, s: Schema, s': Schema, v: Json, o: Oracles)
    requires Step(c, rank, rank', s, s', v, o)
    ensures KeywordHolds(c.r', c.ranks', rank', s', KAnyOf, v, o)
    decreases Size(v), rank + rank', s', 0, 0
  {
    var k' := s'.keywords;
    if k'.anyOf.Schemas? {
      var i, g := AnyOfPair(c, rank, rank', s, s', v, o);
      Mono(c, rank, rank', g, k'.anyOf.value[i], v, o);
      assert Holds(c.r', c.ranks', rank', k'.anyOf.value[i], v, o);
    }
  }

  lemma {:fuel Holds, 0} {:fuel Walk, 0} {:fuel Refs, 0} {:fuel Hidden, 0} OneOfMono(c: Sides, rank: nat, rank': nat, s: Schema, s': Schema, v: Json, o: Oracles)
    requires Step(c, rank, rank', s, s', v, o)
    ensures KeywordHolds(c.r', c.ranks', rank', s', KOneOf, v, o)
    decreases Size(v), rank + rank', s', 0, 0
  {
    var k, k' := s.keywords, s'.keywords;
    if k'.oneOf.Schemas? {
      assert Listed(k.allOf) == (if k.allOf.Schemas? then k.allOf.value else []);
      assert Listed(k.anyOf) == (if k.anyOf.Schemas? then k.anyOf.value else []);
      assert Listed(k.oneOf) == (if k.oneOf.Schemas? then k.oneOf.value else []);
      var branches := k'.oneOf.value;
      assert NegationsOk(c.f, k, k');
      assert k.oneOf == k'.oneOf;
      OldChildren(c, rank, s);
      ChildrenWithinRank(c.r', c.ranks', s', rank');
      HoldsGivesSame(c.r, c.ranks, rank, s, v, o);
      assert KeywordHolds(c.r, c.ranks, rank, s, KOneOf, v, o);
      forall j | 0 <= j < |branches|
        ensures Holds(c.r, c.ranks, rank, branches[j], v, o) <==> Holds(c.r', c.ranks', rank', branches[j], v, o)
      {
        assert Listed(k.oneOf)[j] == branches[j];
        assert Refs(k'.oneOf.value[j], false) <= c.f;
        Same(c, rank, rank', branches[j], v, o);
      }
      var i :| && 0 <= i < |branches| && Holds(c.r, c.ranks, rank, branches[i], v, o)
               && forall j :: 0 <= j < |branches| && j != i ==> !Holds(c.r, c.ranks, rank, branches[j], v, o);
      assert Holds(c.r', c.ranks', rank', branches[i], v, o);
    }
  }

  lemma {:fuel Holds, 0} {:fuel Walk, 0} {:fuel Refs, 0} {:fuel Hidden, 0} NotMono(c: Sides, rank: nat, rank': nat, s: Schema, s': Schema, v: Json, o: Oracles)
    requires Step(c, rank, rank', s, s', v, o)
    ensures KeywordHolds(c.r', c.ranks', rank', s', KNot, v, o)
    decreases Size(v), rank + rank', s', 0, 0
  {
    var k, k' := s.keywords, s'.keywords;
    if k'.not.Some? {
      assert NegationsOk(c.f, k, k');
      assert k.not == k'.not;
      OldChildren(c, rank, s);
      ChildrenWithinRank(c.r', c.ranks', s', rank');
      HoldsGivesSame(c.r, c.ranks, rank, s, v, o);
      assert KeywordHolds(c.r, c.ranks, rank, s, KNot, v, o);
      Same(c, rank, rank', k'.not.value, v, o);
    }
  }

  lemma {:fuel Holds, 0} {:fuel Walk, 0} {:fuel Refs, 0} {:fuel Hidden, 0} ThenMono(c: Sides, rank: nat, rank': nat, s: Schema, s': Schema, v: Json, o: Oracles)
    requires Step(c, rank, rank', s, s', v, o)
    ensures KeywordHolds(c.r', c.ranks', rank', s', KThen, v, o)
    decreases Size(v), rank + rank', s', 0, 0
  {
    var k, k' := s.keywords, s'.keywords;
    if k'.if_.Some? && k'.then_.Some? {
      assert NegationsOk(c.f, k, k');
      assert k.if_ == k'.if_;
      OldChildren(c, rank, s);
      ChildrenWithinRank(c.r', c.ranks', s', rank');
      HoldsGivesSame(c.r, c.ranks, rank, s, v, o);
      assert KeywordHolds(c.r, c.ranks, rank, s, KThen, v, o);
      Same(c, rank, rank', k'.if_.value, v, o);
      if Holds(c.r', c.ranks', rank', k'.if_.value, v, o) {
        assert ThenOk(c.f, k, s');
        assert Holds(c.r, c.ranks, rank, Sub(k.then_), v, o) by { reveal Holds(); }
        Mono(c, rank, rank', Sub(k.then_), k'.then_.value, v, o);
      }
    }
  }

  lemma {:fuel Holds, 0} {:fuel Walk, 0} {:fuel Refs, 0} {:fuel Hidden, 0} ElseMono(c: Sides, rank: nat, rank': nat, s: Schema, s': Schema, v: Json, o: Oracles)
    requires Step(c, rank, rank', s, s', v, o)
    ensures KeywordHolds(c.r', c.ranks', rank', s', KElse, v, o)
    decreases Size(v), rank + rank', s', 0, 0
  {
    var k, k' := s.keywords, s'.keywords;
    if k'.if_.Some? && k'.else_.Some? {
      assert NegationsOk(c.f, k, k');
      assert k.if_ == k'.if_;
      OldChildren(c, rank, s);
      ChildrenWithinRank(c.r', c.ranks', s', rank');
      HoldsGivesSame(c.r, c.ranks, rank, s, v, o);
      assert KeywordHolds(c.r, c.ranks, rank, s, KElse, v, o);
      Same(c, rank, rank', k'.if_.value, v, o);
      if !Holds(c.r', c.ranks', rank', k'.if_.value, v, o) {
        assert ElseOk(c.f, k, s');
        TrueHolds(c.r, c.ranks, rank, v, o);
        Mono(c, rank, rank', Sub(k.else_), k'.else_.value, v, o);
      }
    }
  }

  lemma TrueHolds(r: Root, ranks: map<string, nat>, rank: nat, v: Json, o: Oracles)
    requires Evaluable(r, ranks, rank, True)
    ensures Holds(r, ranks, rank, True, v, o)
  {
  }

  lemma {:fuel Holds, 0} {:fuel Walk, 0} {:fuel Refs, 0} {:fuel Hidden, 0} PropertyNamesMono(c: Sides, rank: nat, rank': nat, s: Schema, s': Schema, v: Json, o: Oracles)
    requires Step(c, rank, rank', s, s', v, o)
    ensures KeywordHolds(c.r', c.ranks', rank', s', KPropertyNames, v, o)
    decreases Size(v), rank + rank', s', 0, 0
  {
    var k, k' := s.keywords, s'.keywords;
    if v.Obj? && k'.propertyNames.Some? {
      OldChildren(c, rank, s);
      ChildrenWithinRank(c.r', c.ranks', s', rank');
      HoldsGivesObject(c.r, c.ranks, rank, s, v, o);
      assert KeywordHolds(c.r, c.ranks, rank, s, KPropertyNames, v, o);
      assert PropertyNamesOk(c.f, k, s');
      forall m | 0 <= m < |v.members|
        ensures Holds(c.r', c.ranks', rank', k'.propertyNames.value, Str(v.members[m].0), o)
      {
        KeyIsSmaller(v, m);
        TrueHolds(c.r, c.ranks, rank, Str(v.members[m].0), o);
        Mono(c, rank, rank', Sub(k.propertyNames), k'.propertyNames.value, Str(v.members[m].0), o);
      }
    }
  }

  lemma {:fuel Holds, 0} {:fuel Walk, 0} {:fuel Refs, 0} {:fuel Hidden, 0} ContainsMono(c: Sides, rank: nat, rank': nat, s: Schema, s': Schema, v: Json, o: Oracles)
    requires Step(c, rank, rank', s, s', v, o)
    ensures KeywordHolds(c.r', c.ranks', rank', s', KContains, v, o)
    decreases Size(v), rank + rank', s', 0, 0
  {
    var k, k' := s.keywords, s'.keywords;
    if v.Arr? && k'.contains.Some? {
      OldChildren(c, rank, s);
      ChildrenWithinRank(c.r', c.ranks', s', rank');
      HoldsGivesArray(c.r, c.ranks, rank, s, v, o);
      assert KeywordHolds(c.r, c.ranks, rank, s, KContains, v, o);
      assert ContainsOk(c.f, k, s');
      PartsAreSmaller(v);
      var top, top' := RootRank(c.r), RootRank(c.r');
      var i :| 0 <= i < |v.items| && Holds(c.r, c.ranks, top, k.contains.value, v.items[i], o);
      Mono(c, top, top', k.contains.value, k'.contains.value, v.items[i], o);
    }
  }

  lemma {:fuel Holds, 0} {:fuel Walk, 0} {:fuel Refs, 0} {:fuel Hidden, 0} ItemsMono(c: Sides, rank: nat, rank': nat, s: Schema, s': Schema, v: Json, o: Oracles)
    requires Step(c, rank, rank', s, s', v, o)
    ensures KeywordHolds(c.r', c.ranks', rank', s', KItems, v, o)
    decreases Size(v), rank + rank', s', 0, 0
  {
    var k, k' := s.keywords, s'.keywords;
    if v.Arr? && k'.items.Some? {
      OldChildren(c, rank, s);
      ChildrenWithinRank(c.r', c.ranks', s', rank');
      HoldsGivesArray(c.r, c.ranks, rank, s, v, o);
      assert KeywordHolds(c.r, c.ranks, rank, s, KItems, v, o);
      assert KeywordHolds(c.r, c.ranks, rank, s, KPrefixItems, v, o);
      assert ItemsOk(c.f, k, s');
      PartsAreSmaller(v);
      var top, top' := RootRank(c.r), RootRank(c.r');
      forall i | PrefixLength(k') <= i < |v.items|
        ensures Holds(c.r', c.ranks', top', k'.items.value, v.items[i], o)
      {
        if i < PrefixLength(k) {
          assert Listed(k.prefixItems)[i] == k.prefixItems.value[i];
          Mono(c, top, top', k.prefixItems.value[i], k'.items.value, v.items[i], o);
        } else {
          TrueHolds(c.r, c.ranks, top, v.items[i], o);
          Mono(c, top, top', Sub(k.items), k'.items.value, v.items[i], o);
        }
      }
    }
  }

  lemma {:fuel Holds, 0} {:fuel Walk, 0} {:fuel Refs, 0} {:fuel Hidden, 0} PrefixItemsMono(c: Sides, rank: nat, rank': nat, s: Schema, s': Schema, v: Json, o: Oracles)
    requires Step(c, rank, rank', s, s', v, o)
    ensures KeywordHolds(c.r', c.ranks', rank', s', KPrefixItems, v, o)
    decreases Size(v), rank + rank', s', 0, 0
  {
    var k, k' := s.keywords, s'.keywords;
    if v.Arr? && k'.prefixItems.Schemas? {
      OldChildren(c, rank, s);
      ChildrenWithinRank(c.r', c.ranks', s', rank');
      HoldsGivesArray(c.r, c.ranks, rank, s, v, o);
      assert KeywordHolds(c.r, c.ranks, rank, s, KItems, v, o);
      assert KeywordHolds(c.r, c.ranks, rank, s, KPrefixItems, v, o);
      assert PrefixOk(c.f, k, s');
      PartsAreSmaller(v);
      var top, top' := RootRank(c.r), RootRank(c.r');
      forall i | 0 <= i < |k'.prefixItems.value| && i < |v.items|
        ensures Holds(c.r', c.ranks', top', k'.prefixItems.value[i], v.items[i], o)
      {
        if i < PrefixLength(k) {
          assert Listed(k.prefixItems)[i] == k.prefixItems.value[i];
          Mono(c, top, top', k.prefixItems.value[i], k'.prefixItems.value[i], v.items[i], o);
        } else {
          TrueHolds(c.r, c.ranks, top, v.items[i], o);
          Mono(c, top, top', Sub(k.items), k'.prefixItems.value[i], v.items[i], o);
        }
      }
    }
  }

  // What the old schema says of a member that its `properties` does not
  // name: every matching Pattern's subschema holds, and without a match the
  // `additionalProperties` subschema does.
  lemma {:fuel Holds, 0} UnnamedMember(c: Sides, rank: nat, s: Schema, v: Json, o: Oracles, m: nat)
    requires Linked(c) && OldOk(c, rank, s) && s.Node? && Holds(c.r, c.ranks, rank, s, v, o)
    requires v.Obj? && m < |v.members|
    ensures OldChildrenOk(c, rank, s)
    ensures forall q | 0 <= q < |PatternEntries(s.keywords.patternProperties)|
                       && Matches(o, PatternEntries(s.keywords.patternProperties)[q].0, v.members[m].0) ::
              Holds(c.r, c.ranks, RootRank(c.r), PatternEntries(s.keywords.patternProperties)[q].1, v.members[m].1, o)
    ensures IsAdditional(s.keywords, v.members[m].0, o) ==>
              Holds(c.r, c.ranks, RootRank(c.r), Sub(s.keywords.additionalProperties), v.members[m].1, o)
  {
    OldChildren(c, rank, s);
    HoldsGivesObject(c.r, c.ranks, rank, s, v, o);
    assert KeywordHolds(c.r, c.ranks, rank, s, KPatternProperties, v, o);
    assert KeywordHolds(c.r, c.ranks, rank, s, KAdditionalProperties, v, o);
    TrueHolds(c.r, c.ranks, RootRank(c.r), v.members[m].1, o);
  }

  lemma {:fuel Holds, 0} {:fuel Walk, 0} {:fuel Refs, 0} {:fuel Hidden, 0} PropertiesMono(c: Sides, rank: nat, rank': nat, s: Schema, s': Schema, v: Json, o: Oracles)
    requires Step(c, rank, rank', s, s', v, o)
    ensures KeywordHolds(c.r', c.ranks', rank', s', KProperties, v, o)
    decreases Size(v), rank + rank', s', 0, 0
  {
    var k, k' := s.keywords, s'.keywords;
    if v.Obj? && k'.properties.Properties? {
      OldChildren(c, rank, s);
      ChildrenWithinRank(c.r', c.ranks', s', rank');
      HoldsGivesObject(c.r, c.ranks, rank, s, v, o);
      assert KeywordHolds(c.r, c.ranks, rank, s, KProperties, v, o);
      assert PropertiesOk(c.f, k, s');
      PartsAreSmaller(v);
      var top, top' := RootRank(c.r), RootRank(c.r');
      var before, patterns := Entries(k.properties), PatternEntries(k.patternProperties);
      forall m, j | 0 <= m < |v.members| && 0 <= j < |k'.properties.value|
                    && v.members[m].0 == k'.properties.value[j].0
        ensures Holds(c.r', c.ranks', top', k'.properties.value[j].1, v.members[m].1, o)
      {
        var key, w, c' := v.members[m].0, v.members[m].1, k'.properties.value[j].1;
        if FromProperty(c.f, k, s', k'.properties.value[j]) {
          var i :| 0 <= i < |before| && before[i].0 == key && Walk(c.f, before[i].1, c');
          assert k.properties.value[i] == before[i];
          Mono(c, top, top', before[i].1, c', w, o);
        } else {
          assert !NamedByProperties(k, key);
          UnnamedMember(c, rank, s, v, o, m);
          if q :| 0 <= q < |patterns| && Matches(o, patterns[q].0, key) {
            assert FromPattern(c.f, k, s', (patterns[q].0, c'));
            var p :| 0 <= p < |patterns| && patterns[p].0 == patterns[q].0 && Walk(c.f, patterns[p].1, c');
            Mono(c, top, top', patterns[p].1, c', w, o);
          } else {
            assert IsAdditional(k, key, o);
            Mono(c, top, top', Sub(k.additionalProperties), c', w, o);
          }
        }
      }
    }
  }

  lemma {:fuel Holds, 0} {:fuel Walk, 0} {:fuel Refs, 0} {:fuel Hidden, 0} PatternPropertiesMono(c: Sides, rank: nat, rank': nat, s: Schema, s': Schema, v: Json, o: Oracles)
    requires Step(c, rank, rank', s, s', v, o)
    ensures KeywordHolds(c.r', c.ranks', rank', s', KPatternProperties, v, o)
    decreases Size(v), rank + rank', s', 0, 0
  {
    var k, k' := s.keywords, s'.keywords;
    if v.Obj? && k'.patternProperties.Patterns? {
      OldChildren(c, rank, s);
      ChildrenWithinRank(c.r', c.ranks', s', rank');
      assert PatternsOk(c.f, k, s');
      PartsAreSmaller(v);
      var top, top' := RootRank(c.r), RootRank(c.r');
      var patterns := PatternEntries(k.patternProperties);
      forall m, j | 0 <= m < |v.members| && 0 <= j < |k'.patternProperties.value|
                    && Matches(o, k'.patternProperties.value[j].0, v.members[m].0)
        ensures Holds(c.r', c.ranks', top', k'.patternProperties.value[j].1, v.members[m].1, o)
      {
        assert FromPattern(c.f, k, s', k'.patternProperties.value[j]);
        var i :| 0 <= i < |patterns| && patterns[i].0 == k'.patternProperties.value[j].0
                 && Walk(c.f, patterns[i].1, k'.patternProperties.value[j].1);
        UnnamedMember(c, rank, s, v, o, m);
        Mono(c, top, top', patterns[i].1, k'.patternProperties.value[j].1, v.members[m].1, o);
      }
    }
  }

  lemma {:fuel Holds, 0} {:fuel Walk, 0} {:fuel Refs, 0} {:fuel Hidden, 0} AdditionalPropertiesMono(c: Sides, rank: nat, rank': nat, s: Schema, s': Schema, v: Json, o: Oracles)
    requires Step(c, rank, rank', s, s', v, o)
    ensures KeywordHolds(c.r', c.ranks', rank', s', KAdditionalProperties, v, o)
    decreases Size(v), rank + rank', s', 0, 0
  {
    var k, k' := s.keywords, s'.keywords;
    if v.Obj? && k'.additionalProperties.Some? {
      OldChildren(c, rank, s);
      ChildrenWithinRank(c.r', c.ranks', s', rank');
      HoldsGivesObject(c.r, c.ranks, rank, s, v, o);
      assert KeywordHolds(c.r, c.ranks, rank, s, KProperties, v, o);
      assert AdditionalOk(c.f, k, s');
      PartsAreSmaller(v);
      var top, top' := RootRank(c.r), RootRank(c.r');
      var before, patterns := Entries(k.properties), PatternEntries(k.patternProperties);
      var c' := k'.additionalProperties.value;
      forall m | 0 <= m < |v.members| && IsAdditional(k', v.members[m].0, o)
        ensures Holds(c.r', c.ranks', top', c', v.members[m].1, o)
      {
        var key, w := v.members[m].0, v.members[m].1;
        UnnamedMember(c, rank, s, v, o, m);
        if i :| 0 <= i < |before| && before[i].0 == key {
          // a property the new schema no longer has
          assert k.properties.value[i] == before[i];
          assert !NamedByProperties(k', before[i].0);
          assert FromProperty(c.f, k, s', (before[i].0, c'));
          var p :| 0 <= p < |before| && before[p].0 == before[i].0 && Walk(c.f, before[p].1, c');
          assert k.properties.value[p] == before[p];
          Mono(c, top, top', before[p].1, c', w, o);
        } else if q :| 0 <= q < |patterns| && Matches(o, patterns[q].0, key) {
          // a Pattern the new schema no longer has
          if HasPattern(k', patterns[q].0) {
            var j :| 0 <= j < |PatternEntries(k'.patternProperties)|
                     && PatternEntries(k'.patternProperties)[j].0 == patterns[q].0;
            assert Matches(o, k'.patternProperties.value[j].0, key);
          }
          assert FromPattern(c.f, k, s', (patterns[q].0, c'));
          var p :| 0 <= p < |patterns| && patterns[p].0 == patterns[q].0 && Walk(c.f, patterns[p].1, c');
          Mono(c, top, top', patterns[p].1, c', w, o);
        } else {
          assert IsAdditional(k, key, o);
          Mono(c, top, top', Sub(k.additionalProperties), c', w, o);
        }
      }
    }
  }

  // ---------------------------------------------------------------------
  // Kernel theorem K3: the Widening check is sound
  // ---------------------------------------------------------------------

  // The entries `Stable` returns are the same in both roots and refer only
  // to one another.
  lemma StableIsShared(root: Root, root': Root, names: set<string>)
    ensures Stable(root, root', names) <= names
    ensures Shared(root, root', Stable(root, root', names))
    decreases |names|
  {
    var next := Keep(root, root', names);
    if next != names {
      KeepIsSmaller(root, root', names);
      StableIsShared(root, root', next);
    } else {
      forall e | e in names
        ensures e in root.defs && e in root'.defs && root.defs[e] == root'.defs[e] && Refs(root.defs[e], false) <= names
      {
        assert e in next;
      }
    }
  }

  // `Stable` returns the largest such part of `names`.
  lemma StableIsLargest(root: Root, root': Root, names: set<string>, part: set<string>)
    requires part <= names && Shared(root, root', part)
    ensures part <= Stable(root, root', names)
    decreases |names|
  {
    var next := Keep(root, root', names);
    assert part <= next;
    if next != names {
      KeepIsSmaller(root, root', names);
      StableIsLargest(root, root', next, part);
    }
  }

  // The two roots of a yes answer, as the two sides of the induction.
  ghost function SidesOf(root: Root, root': Root): Sides
    requires Guarded(root) && Guarded(root')
  {
    Sides(root, root', root.defs.Keys * root'.defs.Keys, Unchanged(root, root'), Ranks(root), Ranks(root'))
  }

  lemma SidesAreLinked(root: Root, root': Root)
    requires Guarded(root) && Guarded(root') && Widens(root, root')
    ensures Linked(SidesOf(root, root'))
    ensures OldOk(SidesOf(root, root'), RootRank(root), root.schema)
    ensures NewOk(SidesOf(root, root'), RootRank(root'), root'.schema)
  {
    var c := SidesOf(root, root');
    StableIsShared(root, root', c.e);
    RootIsWithinRank(root, Ranks(root));
    RootIsWithinRank(root', Ranks(root'));
    assert Resolves(root) && Resolves(root');
    reveal Tied();
  }

  // Kernel theorem K3 (Requirement 37.3): a value the old root accepts, the
  // new root accepts, whatever the oracles answer.
  lemma WidensSound(root: Root, root': Root, v: Json, o: Oracles)
    requires Guarded(root) && Guarded(root') && Widens(root, root')
    requires Valid.Valid(root, v, o)
    ensures Valid.Valid(root', v, o)
  {
    SidesAreLinked(root, root');
    Mono(SidesOf(root, root'), RootRank(root), RootRank(root'), root.schema, root'.schema, v, o);
  }

  // The same for an entry both roots hold.
  lemma WidensSoundForEntry(root: Root, root': Root, name: string, v: Json, o: Oracles)
    requires Guarded(root) && Guarded(root') && Widens(root, root')
    requires name in root.defs && name in root'.defs
    requires ValidEntry(root, name, v, o)
    ensures ValidEntry(root', name, v, o)
  {
    SidesAreLinked(root, root');
    var c := SidesOf(root, root');
    EntryIsWithinRank(root, Ranks(root), name);
    EntryIsWithinRank(root', Ranks(root'), name);
    assert Resolves(root);
    Mono(c, Ranks(root)[name], Ranks(root')[name], root.defs[name], root'.defs[name], v, o);
  }

  // The check answers yes when the two roots are equal.
  lemma WidensIsReflexive(root: Root)
    requires Resolves(root)
    ensures Widens(root, root)
  {
    var all := root.defs.Keys * root.defs.Keys;
    assert Shared(root, root, all);
    StableIsLargest(root, root, all, all);
    var st := Unchanged(root, root);
    HiddenAreRefs(root.schema);
    WalkIsReflexive(st, root.schema);
    forall e | e in root.defs
      ensures Walk(st, root.defs[e], root.defs[e])
    {
      HiddenAreRefs(root.defs[e]);
      WalkIsReflexive(st, root.defs[e]);
    }
  }

  // ---------------------------------------------------------------------
  // Kernel theorem K3: the Widening check is transitive
  // ---------------------------------------------------------------------

  lemma SubsetIsTransitive<T>(a: seq<T>, b: seq<T>, c: seq<T>)
    requires Subset(a, b) && Subset(b, c)
    ensures Subset(a, c)
  {
    forall i | 0 <= i < |a| ensures a[i] in c {
      assert a[i] in b;
      var j :| 0 <= j < |b| && b[j] == a[i];
      assert b[j] in c;
    }
  }

  lemma TypeIsTransitive(k1: Keywords, k2: Keywords, k3: Keywords)
    requires TypeOk(k1, k2) && TypeOk(k2, k3)
    ensures TypeOk(k1, k3)
  {
    if k3.type_.Some? { SubsetIsTransitive(k1.type_.value, k2.type_.value, k3.type_.value); }
  }

  lemma EnumIsTransitive(k1: Keywords, k2: Keywords, k3: Keywords)
    requires EnumOk(k1, k2) && EnumOk(k2, k3) && (k2.const_.None? || k1.const_ == k2.const_)
    ensures EnumOk(k1, k3)
  {
    if k3.enum.Some? && k2.enum.Some? && Subset(k2.enum.value, k3.enum.value) {
      if k1.enum.Some? && Subset(k1.enum.value, k2.enum.value) {
        SubsetIsTransitive(k1.enum.value, k2.enum.value, k3.enum.value);
      } else {
        assert k1.const_.value in k2.enum.value;
        var j :| 0 <= j < |k2.enum.value| && k2.enum.value[j] == k1.const_.value;
        assert k2.enum.value[j] in k3.enum.value;
      }
    }
  }

  lemma RequiredIsTransitive(k1: Keywords, k2: Keywords, k3: Keywords)
    requires RequiredOk(k1, k2) && RequiredOk(k2, k3)
    ensures RequiredOk(k1, k3)
  {
    if k3.required.Some? {
      var r1 := if k1.required.Some? then k1.required.value else [];
      var r2 := if k2.required.Some? then k2.required.value else [];
      if k2.required.Some? {
        SubsetIsTransitive(k3.required.value, r2, r1);
      } else {
        if |k3.required.value| > 0 { assert k3.required.value[0] in r2; }
      }
    }
  }

  lemma DependentIsTransitive(k1: Keywords, k2: Keywords, k3: Keywords)
    requires DependentOk(k1, k2) && DependentOk(k2, k3)
    ensures DependentOk(k1, k3)
  {
    if k3.dependentRequired.Some? {
      var d1 := if k1.dependentRequired.Some? then k1.dependentRequired.value else [];
      var d2 := if k2.dependentRequired.Some? then k2.dependentRequired.value else [];
      var d3 := k3.dependentRequired.value;
      forall d, j | 0 <= d < |d3| && 0 <= j < |d3[d].1|
        ensures Depends(d1, d3[d].0, d3[d].1[j])
      {
        assert Depends(d2, d3[d].0, d3[d].1[j]);
        var e :| 0 <= e < |d2| && d2[e].0 == d3[d].0 && d3[d].1[j] in d2[e].1;
        var l :| 0 <= l < |d2[e].1| && d2[e].1[l] == d3[d].1[j];
        assert Depends(d1, k2.dependentRequired.value[e].0, k2.dependentRequired.value[e].1[l]);
      }
    }
  }

  lemma PlainIsTransitive(k1: Keywords, k2: Keywords, k3: Keywords)
    requires PlainOk(k1, k2) && PlainOk(k2, k3)
    ensures PlainOk(k1, k3)
  {
    TypeIsTransitive(k1, k2, k3);
    EnumIsTransitive(k1, k2, k3);
    RequiredIsTransitive(k1, k2, k3);
    DependentIsTransitive(k1, k2, k3);
  }

  lemma NegationsAreTransitive(a: set<string>, b: set<string>, t: set<string>, k1: Keywords, k2: Keywords, k3: Keywords)
    requires a * b <= t && NegationsOk(a, k1, k2) && NegationsOk(b, k2, k3)
    ensures NegationsOk(t, k1, k3)
  {
  }

  // Anything may become `true`.
  lemma WalkToTrue(st: set<string>, s: Schema)
    ensures Walk(st, s, True)
  {
  }

  // A schema object is walked by its keywords.
  lemma WalkOfNode(st: set<string>, k: Keywords, s': Schema)
    requires s'.Node?
    ensures Walk(st, Node(k), s') == WalkNode(st, k, s')
  {
  }

  // Nothing but `false` becomes `false`, and `false` becomes anything.
  lemma WalkOfFalse(st: set<string>, s: Schema, s': Schema)
    ensures s.False? ==> Walk(st, s, s')
    ensures Walk(st, s, False) ==> s.False?
  {
  }

  // A schema object with no keyword says what `true` says, and anything may
  // become it.
  lemma WalkToEmpty(st: set<string>, k: Keywords)
    ensures WalkNode(st, k, Node(EmptyKeywords))
  {
  }

  // Two accepted changes in a row, at schema objects: `k1` to `s2` under the
  // unchanged entries `a`, and `s2` to `s3` under `b`. `t` holds the entries
  // that change in neither.
  ghost predicate Chain(a: set<string>, b: set<string>, t: set<string>, k1: Keywords, s2: Schema, s3: Schema)
  {
    && a * b <= t && s2.Node? && s3.Node?
    && WalkNode(a, k1, s2) && WalkNode(b, s2.keywords, s3)
  }

  // The walk composes. By induction on the last schema.
  lemma WalkIsTransitive(a: set<string>, b: set<string>, t: set<string>, s1: Schema, s2: Schema, s3: Schema)
    requires a * b <= t && Walk(a, s1, s2) && Walk(b, s2, s3)
    ensures Walk(t, s1, s3)
    decreases s3, 2
  {
    if s1.False? || s3.True? {
    } else if s2.False? || s3.False? {
    } else {
      var k1 := KeywordsOf(s1);
      var mid := if s2.True? then Node(EmptyKeywords) else s2;
      WalkToEmpty(a, k1);
      assert Chain(a, b, t, k1, mid, s3);
      PlainIsTransitive(k1, mid.keywords, s3.keywords);
      NegationsAreTransitive(a, b, t, k1, mid.keywords, s3.keywords);
      BranchesCompose(a, b, t, k1, mid, s3);
      AnyOfComposes(a, b, t, k1, mid, s3);
      AllOfComposes(a, b, t, k1, mid, s3);
      SinglesCompose(a, b, t, k1, mid, s3);
      ItemsCompose(a, b, t, k1, mid, s3);
      PrefixComposes(a, b, t, k1, mid, s3);
      PropertiesCompose(a, b, t, k1, mid, s3);
      PatternsCompose(a, b, t, k1, mid, s3);
      AdditionalComposes(a, b, t, k1, mid, s3);
    }
  }

  // Through an absent keyword, which says what `true` says.
  lemma {:fuel Walk, 0} {:fuel Hidden, 0} {:fuel Refs, 0} ThroughSub(a: set<string>, b: set<string>, t: set<string>, x1: Schema, x2: Option<Schema>, x3: Schema)
    requires a * b <= t && Walk(b, Sub(x2), x3)
    requires x2.Some? ==> Walk(a, x1, x2.value)
    ensures Walk(t, x1, x3)
    decreases x3, 3
  {
    WalkToTrue(a, x1);
    WalkIsTransitive(a, b, t, x1, Sub(x2), x3);
  }

  lemma {:fuel Walk, 0} {:fuel Hidden, 0} {:fuel Refs, 0} BranchesCompose(a: set<string>, b: set<string>, t: set<string>, k1: Keywords, s2: Schema, s3: Schema)
    requires Chain(a, b, t, k1, s2, s3)
    ensures ThenOk(t, k1, s3) && ElseOk(t, k1, s3)
    decreases s3, 1
  {
    var k2, k3 := s2.keywords, s3.keywords;
    if k3.if_.Some? {
      assert k2.if_ == k3.if_;
      if k3.then_.Some? {
        assert ThenOk(a, k1, s2) && ThenOk(b, k2, s3);
        ThroughSub(a, b, t, Sub(k1.then_), k2.then_, k3.then_.value);
      }
      if k3.else_.Some? {
        assert ElseOk(a, k1, s2) && ElseOk(b, k2, s3);
        ThroughSub(a, b, t, Sub(k1.else_), k2.else_, k3.else_.value);
      }
    }
  }

  lemma {:fuel Walk, 0} {:fuel Hidden, 0} {:fuel Refs, 0} PrefixWidensComposes(a: set<string>, b: set<string>, t: set<string>,
                                  s2: Schema, s3: Schema, l1: seq<Schema>, l2: seq<Schema>, l3: seq<Schema>)
    requires a * b <= t
    requires forall i | 0 <= i < |l2| :: l2[i] < s2
    requires forall i | 0 <= i < |l3| :: l3[i] < s3
    requires PrefixWidens(a, s2, l1, l2) && PrefixWidens(b, s3, l2, l3)
    ensures PrefixWidens(t, s3, l1, l3)
    decreases s3, 0
  {
    forall i | 0 <= i < |l1| ensures Walk(t, l1[i], l3[i]) {
      WalkIsTransitive(a, b, t, l1[i], l2[i], l3[i]);
    }
  }

  // `oneOf` kept from `k1` to `s2`, then converted to `anyOf`.
  lemma {:fuel Walk, 0} {:fuel Hidden, 0} {:fuel Refs, 0} OneOfThenAnyOf(a: set<string>, b: set<string>, t: set<string>, s3: Schema, l1: seq<Schema>, l3: seq<Schema>)
    requires a * b <= t
    requires forall i | 0 <= i < |l3| :: l3[i] < s3
    requires forall i | 0 <= i < |l1| :: Refs(l1[i], false) <= a
    requires PrefixWidens(b, s3, l1, l3)
    ensures PrefixWidens(t, s3, l1, l3)
    decreases s3, 0
  {
    forall i | 0 <= i < |l1| ensures Walk(t, l1[i], l3[i]) {
      HiddenAreRefs(l1[i]);
      WalkIsReflexive(a, l1[i]);
      WalkIsTransitive(a, b, t, l1[i], l1[i], l3[i]);
    }
  }

  lemma {:fuel Walk, 0} {:fuel Hidden, 0} {:fuel Refs, 0} AnyOfComposes(a: set<string>, b: set<string>, t: set<string>, k1: Keywords, s2: Schema, s3: Schema)
    requires Chain(a, b, t, k1, s2, s3)
    ensures AnyOfOk(t, k1, s3)
    decreases s3, 1
  {
    var k2, k3 := s2.keywords, s3.keywords;
    if k3.anyOf.Schemas? {
      assert AnyOfOk(a, k1, s2) && AnyOfOk(b, k2, s3) && NegationsOk(a, k1, k2);
      if k2.anyOf.Schemas? && PrefixWidens(b, s3, k2.anyOf.value, k3.anyOf.value) {
        if k1.anyOf.Schemas? && PrefixWidens(a, s2, k1.anyOf.value, k2.anyOf.value) {
          PrefixWidensComposes(a, b, t, s2, s3, k1.anyOf.value, k2.anyOf.value, k3.anyOf.value);
        } else {
          PrefixWidensComposes(a, b, t, s2, s3, k1.oneOf.value, k2.anyOf.value, k3.anyOf.value);
        }
      } else {
        assert k1.oneOf == k2.oneOf;
        OneOfThenAnyOf(a, b, t, s3, k1.oneOf.value, k3.anyOf.value);
      }
    }
  }

  lemma {:fuel Walk, 0} {:fuel Hidden, 0} {:fuel Refs, 0} AllOfComposes(a: set<string>, b: set<string>, t: set<string>, k1: Keywords, s2: Schema, s3: Schema)
    requires Chain(a, b, t, k1, s2, s3)
    ensures AllOfOk(t, k1, s3)
    decreases s3, 1
  {
    var k2, k3 := s2.keywords, s3.keywords;
    if k3.allOf.Schemas? {
      assert AllOfOk(a, k1, s2) && AllOfOk(b, k2, s3);
      assert Node(k2) == s2;
      WalkOfNode(a, k1, s2);
      forall j | 0 <= j < |k3.allOf.value|
        ensures (j < |Listed(k1.allOf)| && Walk(t, Listed(k1.allOf)[j], k3.allOf.value[j]))
                || Walk(t, Node(k1), k3.allOf.value[j])
      {
        var e3 := k3.allOf.value[j];
        if j < |Listed(k2.allOf)| && Walk(b, Listed(k2.allOf)[j], e3) {
          assert Listed(k2.allOf)[j] == k2.allOf.value[j];
          if j < |Listed(k1.allOf)| && Walk(a, Listed(k1.allOf)[j], k2.allOf.value[j]) {
            WalkIsTransitive(a, b, t, Listed(k1.allOf)[j], k2.allOf.value[j], e3);
          } else {
            WalkIsTransitive(a, b, t, Node(k1), k2.allOf.value[j], e3);
          }
        } else {
          WalkIsTransitive(a, b, t, Node(k1), s2, e3);
        }
      }
    }
  }

  lemma {:fuel Walk, 0} {:fuel Hidden, 0} {:fuel Refs, 0} SinglesCompose(a: set<string>, b: set<string>, t: set<string>, k1: Keywords, s2: Schema, s3: Schema)
    requires Chain(a, b, t, k1, s2, s3)
    ensures PropertyNamesOk(t, k1, s3) && ContainsOk(t, k1, s3)
    decreases s3, 1
  {
    var k2, k3 := s2.keywords, s3.keywords;
    if k3.propertyNames.Some? {
      assert PropertyNamesOk(a, k1, s2) && PropertyNamesOk(b, k2, s3);
      ThroughSub(a, b, t, Sub(k1.propertyNames), k2.propertyNames, k3.propertyNames.value);
    }
    if k3.contains.Some? {
      assert ContainsOk(a, k1, s2) && ContainsOk(b, k2, s3);
      WalkIsTransitive(a, b, t, k1.contains.value, k2.contains.value, k3.contains.value);
    }
  }

  lemma {:fuel Walk, 0} {:fuel Hidden, 0} {:fuel Refs, 0} ItemsCompose(a: set<string>, b: set<string>, t: set<string>, k1: Keywords, s2: Schema, s3: Schema)
    requires Chain(a, b, t, k1, s2, s3)
    ensures ItemsOk(t, k1, s3)
    decreases s3, 1
  {
    var k2, k3 := s2.keywords, s3.keywords;
    if k3.items.Some? {
      var c := k3.items.value;
      assert ItemsOk(a, k1, s2) && ItemsOk(b, k2, s3) && PrefixOk(a, k1, s2);
      ThroughSub(a, b, t, Sub(k1.items), k2.items, c);
      forall i | PrefixLength(k3) <= i < PrefixLength(k1)
        ensures Walk(t, k1.prefixItems.value[i], c)
      {
        if i < PrefixLength(k2) {
          WalkIsTransitive(a, b, t, k1.prefixItems.value[i], k2.prefixItems.value[i], c);
        } else {
          ThroughSub(a, b, t, k1.prefixItems.value[i], k2.items, c);
        }
      }
    }
  }

  lemma {:fuel Walk, 0} {:fuel Hidden, 0} {:fuel Refs, 0} PrefixComposes(a: set<string>, b: set<string>, t: set<string>, k1: Keywords, s2: Schema, s3: Schema)
    requires Chain(a, b, t, k1, s2, s3)
    ensures PrefixOk(t, k1, s3)
    decreases s3, 1
  {
    var k2, k3 := s2.keywords, s3.keywords;
    if k3.prefixItems.Schemas? {
      assert ItemsOk(a, k1, s2) && PrefixOk(b, k2, s3) && PrefixOk(a, k1, s2);
      forall i | 0 <= i < |k3.prefixItems.value|
        ensures Walk(t, if i < PrefixLength(k1) then k1.prefixItems.value[i] else Sub(k1.items), k3.prefixItems.value[i])
      {
        var x1 := if i < PrefixLength(k1) then k1.prefixItems.value[i] else Sub(k1.items);
        if i < PrefixLength(k2) {
          WalkIsTransitive(a, b, t, x1, k2.prefixItems.value[i], k3.prefixItems.value[i]);
        } else {
          ThroughSub(a, b, t, x1, k2.items, k3.prefixItems.value[i]);
        }
      }
    }
  }

  // A property of `k1` that `s2` does not name: one subschema `k1` holds
  // under that name walks to what `additionalProperties` of `s2` says.
  lemma {:fuel Walk, 0} {:fuel Hidden, 0} {:fuel Refs, 0} PropertyThroughAdditional(a: set<string>, b: set<string>, t: set<string>,
                                       k1: Keywords, s2: Schema, s3: Schema, i: nat, c: Schema)
    requires Chain(a, b, t, k1, s2, s3) && c < s3
    requires i < |Entries(k1.properties)| && !NamedByProperties(s2.keywords, Entries(k1.properties)[i].0)
    requires Walk(b, Sub(s2.keywords.additionalProperties), c)
    ensures FromProperty(t, k1, s3, (Entries(k1.properties)[i].0, c))
    decreases s3, 0, 0
  {
    var k2 := s2.keywords;
    var before := Entries(k1.properties);
    assert AdditionalOk(a, k1, s2);
    if k2.additionalProperties.Some? {
      assert FromProperty(a, k1, s2, (before[i].0, k2.additionalProperties.value));
      var p :| 0 <= p < |before| && before[p].0 == before[i].0 && Walk(a, before[p].1, k2.additionalProperties.value);
      WalkIsTransitive(a, b, t, before[p].1, k2.additionalProperties.value, c);
      assert before[p].0 == before[i].0 && Walk(t, before[p].1, c);
    } else {
      WalkToTrue(a, before[i].1);
      WalkIsTransitive(a, b, t, before[i].1, True, c);
      assert before[i].0 == before[i].0 && Walk(t, before[i].1, c);
    }
  }

  // The same for a Pattern of `k1` that `s2` does not have.
  lemma {:fuel Walk, 0} {:fuel Hidden, 0} {:fuel Refs, 0} PatternThroughAdditional(a: set<string>, b: set<string>, t: set<string>,
                                      k1: Keywords, s2: Schema, s3: Schema, i: nat, c: Schema)
    requires Chain(a, b, t, k1, s2, s3) && c < s3
    requires i < |PatternEntries(k1.patternProperties)| && !HasPattern(s2.keywords, PatternEntries(k1.patternProperties)[i].0)
    requires Walk(b, Sub(s2.keywords.additionalProperties), c)
    ensures FromPattern(t, k1, s3, (PatternEntries(k1.patternProperties)[i].0, c))
    decreases s3, 0, 0
  {
    var k2 := s2.keywords;
    var before := PatternEntries(k1.patternProperties);
    assert AdditionalOk(a, k1, s2);
    if k2.additionalProperties.Some? {
      assert FromPattern(a, k1, s2, (before[i].0, k2.additionalProperties.value));
      var p :| 0 <= p < |before| && before[p].0 == before[i].0 && Walk(a, before[p].1, k2.additionalProperties.value);
      WalkIsTransitive(a, b, t, before[p].1, k2.additionalProperties.value, c);
      assert before[p].0 == before[i].0 && Walk(t, before[p].1, c);
    } else {
      WalkToTrue(a, before[i].1);
      WalkIsTransitive(a, b, t, before[i].1, True, c);
      assert before[i].0 == before[i].0 && Walk(t, before[i].1, c);
    }
  }

  // A Pattern of `k1` that `s2` has, when one subschema `s2` holds under it
  // walks to `c`.
  lemma {:fuel Walk, 0} {:fuel Hidden, 0} {:fuel Refs, 0} PatternThroughPattern(a: set<string>, b: set<string>, t: set<string>,
                                   k1: Keywords, s2: Schema, s3: Schema, key: Pattern, c: Schema)
    requires Chain(a, b, t, k1, s2, s3) && c < s3
    requires FromPattern(b, s2.keywords, s3, (key, c))
    ensures FromPattern(t, k1, s3, (key, c))
    decreases s3, 0, 0
  {
    var k2 := s2.keywords;
    var before, mid := PatternEntries(k1.patternProperties), PatternEntries(k2.patternProperties);
    var j :| 0 <= j < |mid| && mid[j].0 == key && Walk(b, mid[j].1, c);
    assert PatternsOk(a, k1, s2);
    assert mid[j] == k2.patternProperties.value[j];
    assert FromPattern(a, k1, s2, k2.patternProperties.value[j]);
    var p :| 0 <= p < |before| && before[p].0 == key && Walk(a, before[p].1, mid[j].1);
    WalkIsTransitive(a, b, t, before[p].1, mid[j].1, c);
    assert before[p].0 == key && Walk(t, before[p].1, c);
  }

  // A property of `s2` whose subschema walks to `c`, when `k1` names it.
  lemma {:fuel Walk, 0} {:fuel Hidden, 0} {:fuel Refs, 0} PropertyThroughProperty(a: set<string>, b: set<string>, t: set<string>,
                                     k1: Keywords, s2: Schema, s3: Schema, name: string, c: Schema)
    requires Chain(a, b, t, k1, s2, s3) && c < s3
    requires FromProperty(b, s2.keywords, s3, (name, c)) && NamedByProperties(k1, name)
    ensures FromProperty(t, k1, s3, (name, c))
    decreases s3, 0, 0
  {
    var k2 := s2.keywords;
    var before, mid := Entries(k1.properties), Entries(k2.properties);
    var j :| 0 <= j < |mid| && mid[j].0 == name && Walk(b, mid[j].1, c);
    assert PropertiesOk(a, k1, s2);
    assert mid[j] == k2.properties.value[j];
    assert FromProperty(a, k1, s2, k2.properties.value[j]);
    var p :| 0 <= p < |before| && before[p].0 == name && Walk(a, before[p].1, mid[j].1);
    WalkIsTransitive(a, b, t, before[p].1, mid[j].1, c);
    assert before[p].0 == name && Walk(t, before[p].1, c);
  }

  lemma {:fuel Walk, 0} {:fuel Hidden, 0} {:fuel Refs, 0} PropertiesCompose(a: set<string>, b: set<string>, t: set<string>, k1: Keywords, s2: Schema, s3: Schema)
    requires Chain(a, b, t, k1, s2, s3)
    ensures PropertiesOk(t, k1, s3)
    decreases s3, 1
  {
    var k2, k3 := s2.keywords, s3.keywords;
    if k3.properties.Properties? {
      forall j | 0 <= j < |k3.properties.value|
        ensures || FromProperty(t, k1, s3, k3.properties.value[j])
                || (&& !NamedByProperties(k1, k3.properties.value[j].0)
                    && Walk(t, Sub(k1.additionalProperties), k3.properties.value[j].1)
                    && forall q | 0 <= q < |PatternEntries(k1.patternProperties)| ::
                         FromPattern(t, k1, s3, (PatternEntries(k1.patternProperties)[q].0, k3.properties.value[j].1)))
      {
        PropertyComposes(a, b, t, k1, s2, s3, j);
        assert PropertyComesFrom(t, k1, s3, j);
      }
    }
  }

  // What `PropertiesOk` asks of the property at `j`.
  ghost predicate PropertyComesFrom(st: set<string>, k: Keywords, s': Schema, j: nat)
    requires s'.Node? && s'.keywords.properties.Properties? && j < |s'.keywords.properties.value|
  {
    var entry := s'.keywords.properties.value[j];
    || FromProperty(st, k, s', entry)
    || (&& !NamedByProperties(k, entry.0)
        && Walk(st, Sub(k.additionalProperties), entry.1)
        && forall q | 0 <= q < |PatternEntries(k.patternProperties)| ::
             FromPattern(st, k, s', (PatternEntries(k.patternProperties)[q].0, entry.1)))
  }

  lemma {:fuel Walk, 0} {:fuel Hidden, 0} {:fuel Refs, 0} PropertyComposes(a: set<string>, b: set<string>, t: set<string>, k1: Keywords, s2: Schema, s3: Schema, j: nat)
    requires Chain(a, b, t, k1, s2, s3)
    requires s3.keywords.properties.Properties? && j < |s3.keywords.properties.value|
    ensures PropertyComesFrom(t, k1, s3, j)
    decreases s3, 0, 1
  {
    var k2, k3 := s2.keywords, s3.keywords;
    var name, c := k3.properties.value[j].0, k3.properties.value[j].1;
    var before, mid := Entries(k1.properties), Entries(k2.properties);
    var patterns := PatternEntries(k1.patternProperties);
    assert PropertiesOk(b, k2, s3);
    assert PropertyComesFrom(b, k2, s3, j);
    if FromProperty(b, k2, s3, (name, c)) {
      var m :| 0 <= m < |mid| && mid[m].0 == name && Walk(b, mid[m].1, c);
      assert mid[m] == k2.properties.value[m];
      assert PropertiesOk(a, k1, s2);
      assert PropertyComesFrom(a, k1, s2, m);
      if FromProperty(a, k1, s2, k2.properties.value[m]) {
        var p :| 0 <= p < |before| && before[p].0 == name && Walk(a, before[p].1, mid[m].1);
        WalkIsTransitive(a, b, t, before[p].1, mid[m].1, c);
        assert before[p].0 == name && Walk(t, before[p].1, c);
        assert FromProperty(t, k1, s3, (name, c));
      } else {
        WalkIsTransitive(a, b, t, Sub(k1.additionalProperties), mid[m].1, c);
        forall q | 0 <= q < |patterns|
          ensures FromPattern(t, k1, s3, (patterns[q].0, c))
        {
          assert FromPattern(a, k1, s2, (patterns[q].0, mid[m].1));
          var p :| 0 <= p < |patterns| && patterns[p].0 == patterns[q].0 && Walk(a, patterns[p].1, mid[m].1);
          WalkIsTransitive(a, b, t, patterns[p].1, mid[m].1, c);
          assert patterns[p].0 == patterns[q].0 && Walk(t, patterns[p].1, c);
        }
      }
    } else {
      assert !NamedByProperties(k2, name) && Walk(b, Sub(k2.additionalProperties), c);
      if i :| 0 <= i < |before| && before[i].0 == name {
        PropertyThroughAdditional(a, b, t, k1, s2, s3, i, c);
      } else {
        assert !NamedByProperties(k1, name) by {
          if NamedByProperties(k1, name) {
            var i :| 0 <= i < |k1.properties.value| && k1.properties.value[i].0 == name;
            assert before[i].0 == name;
          }
        }
        assert AdditionalOk(a, k1, s2);
        ThroughSub(a, b, t, Sub(k1.additionalProperties), k2.additionalProperties, c);
        forall q | 0 <= q < |patterns|
          ensures FromPattern(t, k1, s3, (patterns[q].0, c))
        {
          if HasPattern(k2, patterns[q].0) {
            var m :| 0 <= m < |PatternEntries(k2.patternProperties)| && PatternEntries(k2.patternProperties)[m].0 == patterns[q].0;
            assert FromPattern(b, k2, s3, (PatternEntries(k2.patternProperties)[m].0, c));
            PatternThroughPattern(a, b, t, k1, s2, s3, patterns[q].0, c);
          } else {
            PatternThroughAdditional(a, b, t, k1, s2, s3, q, c);
          }
        }
      }
    }
  }

  lemma {:fuel Walk, 0} {:fuel Hidden, 0} {:fuel Refs, 0} PatternsCompose(a: set<string>, b: set<string>, t: set<string>, k1: Keywords, s2: Schema, s3: Schema)
    requires Chain(a, b, t, k1, s2, s3)
    ensures PatternsOk(t, k1, s3)
    decreases s3, 1
  {
    var k2, k3 := s2.keywords, s3.keywords;
    if k3.patternProperties.Patterns? {
      assert PatternsOk(b, k2, s3);
      forall j | 0 <= j < |k3.patternProperties.value|
        ensures FromPattern(t, k1, s3, k3.patternProperties.value[j])
      {
        assert FromPattern(b, k2, s3, k3.patternProperties.value[j]);
        PatternThroughPattern(a, b, t, k1, s2, s3, k3.patternProperties.value[j].0, k3.patternProperties.value[j].1);
      }
    }
  }

  lemma {:fuel Walk, 0} {:fuel Hidden, 0} {:fuel Refs, 0} AdditionalComposes(a: set<string>, b: set<string>, t: set<string>, k1: Keywords, s2: Schema, s3: Schema)
    requires Chain(a, b, t, k1, s2, s3)
    ensures AdditionalOk(t, k1, s3)
    decreases s3, 1
  {
    var k2, k3 := s2.keywords, s3.keywords;
    if k3.additionalProperties.Some? {
      var c := k3.additionalProperties.value;
      var before, patterns := Entries(k1.properties), PatternEntries(k1.patternProperties);
      assert AdditionalOk(a, k1, s2) && AdditionalOk(b, k2, s3);
      ThroughSub(a, b, t, Sub(k1.additionalProperties), k2.additionalProperties, c);
      forall i | 0 <= i < |before|
        ensures NamedByProperties(k3, before[i].0) || FromProperty(t, k1, s3, (before[i].0, c))
      {
        if !NamedByProperties(k3, before[i].0) {
          assert k1.properties.value[i] == before[i];
          if NamedByProperties(k2, before[i].0) {
            var m :| 0 <= m < |k2.properties.value| && k2.properties.value[m].0 == before[i].0;
            assert Entries(k2.properties)[m].0 == before[i].0;
            assert FromProperty(b, k2, s3, (Entries(k2.properties)[m].0, c));
            PropertyThroughProperty(a, b, t, k1, s2, s3, before[i].0, c);
          } else {
            PropertyThroughAdditional(a, b, t, k1, s2, s3, i, c);
          }
        }
      }
      forall i | 0 <= i < |patterns|
        ensures HasPattern(k3, patterns[i].0) || FromPattern(t, k1, s3, (patterns[i].0, c))
      {
        if !HasPattern(k3, patterns[i].0) {
          if HasPattern(k2, patterns[i].0) {
            var m :| 0 <= m < |PatternEntries(k2.patternProperties)| && PatternEntries(k2.patternProperties)[m].0 == patterns[i].0;
            assert FromPattern(b, k2, s3, (PatternEntries(k2.patternProperties)[m].0, c));
            PatternThroughPattern(a, b, t, k1, s2, s3, patterns[i].0, c);
          } else {
            PatternThroughAdditional(a, b, t, k1, s2, s3, i, c);
          }
        }
      }
    }
  }

  // The check composes. The middle root must hold every entry both ends
  // hold: an entry that `r2` lacks is not compared from `r1` to `r2` or from
  // `r2` to `r3`, and is compared from `r1` to `r3`.
  lemma WidensIsTransitive(r1: Root, r2: Root, r3: Root)
    requires Widens(r1, r2) && Widens(r2, r3)
    requires r1.defs.Keys * r3.defs.Keys <= r2.defs.Keys
    ensures Widens(r1, r3)
  {
    var a, b, t := Unchanged(r1, r2), Unchanged(r2, r3), Unchanged(r1, r3);
    StableIsShared(r1, r2, r1.defs.Keys * r2.defs.Keys);
    StableIsShared(r2, r3, r2.defs.Keys * r3.defs.Keys);
    assert Shared(r1, r3, a * b);
    StableIsLargest(r1, r3, r1.defs.Keys * r3.defs.Keys, a * b);
    WalkIsTransitive(a, b, t, r1.schema, r2.schema, r3.schema);
    forall e | e in r1.defs && e in r3.defs
      ensures Walk(t, r1.defs[e], r3.defs[e])
    {
      assert e in r1.defs.Keys * r3.defs.Keys;
      WalkIsTransitive(a, b, t, r1.defs[e], r2.defs[e], r3.defs[e]);
    }
  }

  // ---------------------------------------------------------------------
  // The Removable_Keyword count
  // ---------------------------------------------------------------------

  // One for a keyword that is present.
  opaque function One<T>(x: Option<T>): nat
  {
    if x.Some? then 1 else 0
  }

  opaque function OneList(x: SchemaList): nat
  {
    if x.Schemas? then 1 else 0
  }

  lemma OneValue<T>(x: Option<T>)
    ensures One(x) == if x.Some? then 1 else 0
  {
    reveal One();
  }

  lemma OneListValue(x: SchemaList)
    ensures OneList(x) == if x.Schemas? then 1 else 0
  {
    reveal OneList();
  }

  // The entries of every list of `dependentRequired`.
  function DependentCount(entries: seq<(string, seq<string>)>): nat
  {
    if entries == [] then 0 else |entries[0].1| + DependentCount(entries[1..])
  } by method {
    var total: nat := 0;
    for n := 0 to |entries|
      invariant total + DependentCount(entries[n..]) == DependentCount(entries)
    {
      assert entries[n..][1..] == entries[n + 1..];
      total := total + |entries[n].1|;
    }
    return total;
  }

  function RequiredCount(x: Option<seq<string>>): nat
  {
    if x.Some? then |x.value| else 0
  }

  function DependentOptCount(x: Option<seq<(string, seq<string>)>>): nat
  {
    if x.Some? then DependentCount(x.value) else 0
  }

  // The Removable_Keywords of a schema object that hold no subschema: one
  // for each keyword, and one for each entry of `required` and of each list
  // of `dependentRequired`.
  function PlainCount(k: Keywords): nat
  {
    One(k.type_) + One(k.enum) + One(k.const_) + One(k.format) + One(k.pattern) + One(k.minimum) + One(k.maximum) + One(k.exclusiveMinimum) + One(k.exclusiveMaximum) + One(k.minLength) + One(k.maxLength) + One(k.minItems) + One(k.maxItems) + One(k.minProperties) + One(k.maxProperties) + One(k.uniqueItems) + One(k.ref)
    + RequiredCount(k.required) + DependentOptCount(k.dependentRequired)
  }

  // `if` counts once with its `then` and `else`; without `if`, a `then` and
  // an `else` count one each.
  function IfCount(k: Keywords): nat
  {
    if k.if_.Some? then 1 else One(k.then_) + One(k.else_)
  }

  // The Removable_Keywords of a schema object that hold subschemas, not
  // counting what is inside them. `properties`, `patternProperties` and
  // `prefixItems` count nothing.
  function ApplicatorCount(k: Keywords): nat
  {
    One(k.additionalProperties) + One(k.propertyNames) + One(k.items) + One(k.contains)
    + OneList(k.anyOf) + OneList(k.oneOf) + OneList(k.allOf) + One(k.not)
    + IfCount(k)
  }

  // The Removable_Keyword count of a schema: its own, those of every
  // subschema at every depth, and one for each `false`.
  function Count(s: Schema): nat
    decreases s, 3
  {
    match s
    case True => 0
    case False => 1
    case Node(k) => PlainCount(k) + ApplicatorCount(k) + Inner(s)
  }

  // The counts of the subschemas of a schema object.
  function Inner(s: Schema): nat
    requires s.Node?
    decreases s, 2
  {
    var k := s.keywords;
    CountOfOption(s, k.not) + CountOfOption(s, k.if_) + CountOfOption(s, k.then_) + CountOfOption(s, k.else_)
    + CountOfOption(s, k.propertyNames) + CountOfOption(s, k.additionalProperties)
    + CountOfOption(s, k.items) + CountOfOption(s, k.contains)
    + CountOfList(s, k.anyOf) + CountOfList(s, k.oneOf) + CountOfList(s, k.allOf) + CountOfList(s, k.prefixItems)
    + CountOfProperties(s, k.properties) + CountOfPatterns(s, k.patternProperties)
  }

  // `owner` is the schema that holds the subschema; it is there for
  // termination only.
  function CountOfOption(ghost owner: Schema, x: Option<Schema>): nat
    requires x.Some? ==> x.value < owner
    decreases owner, 1
  {
    if x.Some? then Count(x.value) else 0
  }

  function CountOfList(ghost owner: Schema, x: SchemaList): nat
    requires x.Schemas? ==> forall i | 0 <= i < |x.value| :: x.value[i] < owner
    decreases owner, 1, 1
  {
    if x.Schemas? then CountOfSchemas(owner, x.value) else 0
  }

  function CountOfProperties(ghost owner: Schema, x: PropertyList): nat
    requires x.Properties? ==> forall i | 0 <= i < |x.value| :: x.value[i].1 < owner
    decreases owner, 1, 1
  {
    if x.Properties? then CountOfEntries(owner, x.value) else 0
  }

  function CountOfPatterns(ghost owner: Schema, x: PatternList): nat
    requires x.Patterns? ==> forall i | 0 <= i < |x.value| :: x.value[i].1 < owner
    decreases owner, 1, 1
  {
    if x.Patterns? then CountOfEntries(owner, x.value) else 0
  }

  // The sum of the counts of a list. `SumOfSchemas` is the definition the
  // proofs are about; `CountOfSchemas` is what is compiled.
  ghost function SumOfSchemas(owner: Schema, schemas: seq<Schema>): nat
    requires forall i | 0 <= i < |schemas| :: schemas[i] < owner
    decreases owner, 0, |schemas|
  {
    if schemas == [] then 0 else Count(schemas[0]) + SumOfSchemas(owner, schemas[1..])
  }

  function CountOfSchemas(ghost owner: Schema, schemas: seq<Schema>): nat
    requires forall i | 0 <= i < |schemas| :: schemas[i] < owner
    decreases owner, 1, 0
  {
    SumOfSchemas(owner, schemas)
  } by method {
    var total: nat := 0;
    for n := 0 to |schemas|
      invariant total + SumOfSchemas(owner, schemas[n..]) == SumOfSchemas(owner, schemas)
    {
      assert schemas[n..][1..] == schemas[n + 1..];
      var c := Count(schemas[n]);
      total := total + c;
    }
    return total;
  }

  ghost function SumOfEntries<K>(owner: Schema, entries: seq<(K, Schema)>): nat
    requires forall i | 0 <= i < |entries| :: entries[i].1 < owner
    decreases owner, 0, |entries|
  {
    if entries == [] then 0 else Count(entries[0].1) + SumOfEntries(owner, entries[1..])
  }

  function CountOfEntries<K>(ghost owner: Schema, entries: seq<(K, Schema)>): nat
    requires forall i | 0 <= i < |entries| :: entries[i].1 < owner
    decreases owner, 1, 0
  {
    SumOfEntries(owner, entries)
  } by method {
    var total: nat := 0;
    for n := 0 to |entries|
      invariant total + SumOfEntries(owner, entries[n..]) == SumOfEntries(owner, entries)
    {
      assert entries[n..][1..] == entries[n + 1..];
      var c := Count(entries[n].1);
      total := total + c;
    }
    return total;
  }

  ghost function Pick(names: set<string>): string
    requires names != {}
    ensures Pick(names) in names
  {
    var x :| x in names; x
  }

  // The sum of the counts of the entries in `names`.
  ghost function SumOfDefs(defs: map<string, Schema>, names: set<string>): nat
    requires names <= defs.Keys
    decreases |names|
  {
    if names == {} then 0
    else
      var x := Pick(names);
      Count(defs[x]) + SumOfDefs(defs, names - {x})
  }

  // The sum does not depend on the order the entries are taken in.
  lemma SumOfDefsSplit(defs: map<string, Schema>, names: set<string>, x: string)
    requires names <= defs.Keys && x in names
    ensures SumOfDefs(defs, names) == Count(defs[x]) + SumOfDefs(defs, names - {x})
    decreases |names|
  {
    var y := Pick(names);
    if y != x {
      SumOfDefsSplit(defs, names - {y}, x);
      SumOfDefsSplit(defs, names - {x}, y);
      assert names - {y} - {x} == names - {x} - {y};
    }
  }

  function CountOfDefs(defs: map<string, Schema>): nat
  {
    SumOfDefs(defs, defs.Keys)
  } by method {
    var total: nat := 0;
    var rest := defs.Keys;
    while rest != {}
      invariant rest <= defs.Keys
      invariant total + SumOfDefs(defs, rest) == SumOfDefs(defs, defs.Keys)
      decreases |rest|
    {
      var x :| x in rest;
      SumOfDefsSplit(defs, rest, x);
      var c := Count(defs[x]);
      total := total + c;
      rest := rest - {x};
    }
    return total;
  }

  // The Removable_Keyword count of the glossary: over the root schema and
  // every `$defs` entry.
  function KeywordCount(root: Root): nat
  {
    Count(root.schema) + CountOfDefs(root.defs)
  }

  // ---------------------------------------------------------------------
  // Removal of one Removable_Keyword
  // ---------------------------------------------------------------------

  datatype Removal = Removed(root: Root) | NotRemovable

  // The position below `n` whose decimal numeral is `token`.
  function IndexOf(token: string, n: nat): Option<nat>
    ensures IndexOf(token, n).Some? ==> IndexOf(token, n).value < n
  {
    if n == 0 then None
    else if NatToDecimal(n - 1) == token then Some(n - 1)
    else IndexOf(token, n - 1)
  } by method {
    var i := n;
    while i > 0
      invariant 0 <= i <= n
      invariant IndexOf(token, n) == IndexOf(token, i)
    {
      var numeral := NatToDecimal(i - 1);
      if numeral == token { return Some(i - 1); }
      i := i - 1;
    }
    return None;
  }

  // A position of `keys` that holds `key`.
  function Find(keys: seq<string>, key: string): Option<nat>
    ensures Find(keys, key).Some? ==> Find(keys, key).value < |keys| && keys[Find(keys, key).value] == key
  {
    if keys == [] then None
    else if keys[|keys| - 1] == key then Some(|keys| - 1)
    else Find(keys[..|keys| - 1], key)
  } by method {
    var i := |keys|;
    assert keys[..i] == keys;
    while i > 0
      invariant 0 <= i <= |keys|
      invariant Find(keys, key) == Find(keys[..i], key)
    {
      assert keys[..i][..i - 1] == keys[..i - 1];
      if keys[i - 1] == key { return Some(i - 1); }
      i := i - 1;
    }
    assert keys[..|keys|] == keys;
    return None;
  }

  function PropertyNames(entries: seq<(string, Schema)>): seq<string>
    ensures |PropertyNames(entries)| == |entries|
    ensures forall i | 0 <= i < |entries| :: PropertyNames(entries)[i] == entries[i].0
  {
    seq(|entries|, i requires 0 <= i < |entries| => entries[i].0)
  }

  function PatternNames(entries: seq<(Pattern, Schema)>): seq<string>
    ensures |PatternNames(entries)| == |entries|
    ensures forall i | 0 <= i < |entries| :: PatternNames(entries)[i] == PatternKey(entries[i].0)
  {
    seq(|entries|, i requires 0 <= i < |entries| => PatternKey(entries[i].0))
  }

  function DependentKeys(entries: seq<(string, seq<string>)>): seq<string>
    ensures |DependentKeys(entries)| == |entries|
    ensures forall i | 0 <= i < |entries| :: DependentKeys(entries)[i] == entries[i].0
  {
    seq(|entries|, i requires 0 <= i < |entries| => entries[i].0)
  }

  // The keyword a schema document writes as `name`.
  function Named(name: string): Option<Keyword>
  {
    if name == Name(KType) then Some(KType)
    else if name == Name(KEnum) then Some(KEnum)
    else if name == Name(KConst) then Some(KConst)
    else if name == Name(KFormat) then Some(KFormat)
    else if name == Name(KPattern) then Some(KPattern)
    else if name == Name(KMinLength) then Some(KMinLength)
    else if name == Name(KMaxLength) then Some(KMaxLength)
    else if name == Name(KMinimum) then Some(KMinimum)
    else if name == Name(KMaximum) then Some(KMaximum)
    else if name == Name(KExclusiveMinimum) then Some(KExclusiveMinimum)
    else if name == Name(KExclusiveMaximum) then Some(KExclusiveMaximum)
    else if name == Name(KMinItems) then Some(KMinItems)
    else if name == Name(KMaxItems) then Some(KMaxItems)
    else if name == Name(KUniqueItems) then Some(KUniqueItems)
    else if name == Name(KMinProperties) then Some(KMinProperties)
    else if name == Name(KMaxProperties) then Some(KMaxProperties)
    else if name == Name(KRequired) then Some(KRequired)
    else if name == Name(KDependentRequired) then Some(KDependentRequired)
    else if name == Name(KRef) then Some(KRef)
    else if name == Name(KAllOf) then Some(KAllOf)
    else if name == Name(KAnyOf) then Some(KAnyOf)
    else if name == Name(KOneOf) then Some(KOneOf)
    else if name == Name(KNot) then Some(KNot)
    else if name == Name(KIf) then Some(KIf)
    else if name == Name(KThen) then Some(KThen)
    else if name == Name(KElse) then Some(KElse)
    else if name == Name(KPrefixItems) then Some(KPrefixItems)
    else if name == Name(KItems) then Some(KItems)
    else if name == Name(KContains) then Some(KContains)
    else if name == Name(KProperties) then Some(KProperties)
    else if name == Name(KPatternProperties) then Some(KPatternProperties)
    else if name == Name(KAdditionalProperties) then Some(KAdditionalProperties)
    else if name == Name(KPropertyNames) then Some(KPropertyNames)
    else None
  }

  // Whether the whole keyword can be removed. `if` goes with its `then` and
  // `else`; a `then` or `else` goes only when there is no `if`.
  // `properties`, `patternProperties` and `prefixItems` are not removable,
  // and `required` and `dependentRequired` go entry by entry.
  predicate Present(k: Keywords, kw: Keyword)
  {
    match kw
    case KType => k.type_.Some?
    case KEnum => k.enum.Some?
    case KConst => k.const_.Some?
    case KFormat => k.format.Some?
    case KPattern => k.pattern.Some?
    case KMinLength => k.minLength.Some?
    case KMaxLength => k.maxLength.Some?
    case KMinimum => k.minimum.Some?
    case KMaximum => k.maximum.Some?
    case KExclusiveMinimum => k.exclusiveMinimum.Some?
    case KExclusiveMaximum => k.exclusiveMaximum.Some?
    case KMinItems => k.minItems.Some?
    case KMaxItems => k.maxItems.Some?
    case KUniqueItems => k.uniqueItems.Some?
    case KMinProperties => k.minProperties.Some?
    case KMaxProperties => k.maxProperties.Some?
    case KRef => k.ref.Some?
    case KNot => k.not.Some?
    case KItems => k.items.Some?
    case KContains => k.contains.Some?
    case KAdditionalProperties => k.additionalProperties.Some?
    case KPropertyNames => k.propertyNames.Some?
    case KAllOf => k.allOf.Schemas?
    case KAnyOf => k.anyOf.Schemas?
    case KOneOf => k.oneOf.Schemas?
    case KIf => k.if_.Some?
    case KThen => k.if_.None? && k.then_.Some?
    case KElse => k.if_.None? && k.else_.Some?
    case KRequired | KDependentRequired | KPrefixItems | KProperties | KPatternProperties => false
  }

  // The schema object without the keyword.
  function Clear(k: Keywords, kw: Keyword): Keywords
  {
    Keywords(
      type_ := if kw.KType? then None else k.type_,
      properties := k.properties,
      required := k.required,
      additionalProperties := if kw.KAdditionalProperties? then None else k.additionalProperties,
      patternProperties := k.patternProperties,
      propertyNames := if kw.KPropertyNames? then None else k.propertyNames,
      items := if kw.KItems? then None else k.items,
      prefixItems := k.prefixItems,
      contains := if kw.KContains? then None else k.contains,
      enum := if kw.KEnum? then None else k.enum,
      const_ := if kw.KConst? then None else k.const_,
      format := if kw.KFormat? then None else k.format,
      pattern := if kw.KPattern? then None else k.pattern,
      minimum := if kw.KMinimum? then None else k.minimum,
      maximum := if kw.KMaximum? then None else k.maximum,
      exclusiveMinimum := if kw.KExclusiveMinimum? then None else k.exclusiveMinimum,
      exclusiveMaximum := if kw.KExclusiveMaximum? then None else k.exclusiveMaximum,
      minLength := if kw.KMinLength? then None else k.minLength,
      maxLength := if kw.KMaxLength? then None else k.maxLength,
      minItems := if kw.KMinItems? then None else k.minItems,
      maxItems := if kw.KMaxItems? then None else k.maxItems,
      minProperties := if kw.KMinProperties? then None else k.minProperties,
      maxProperties := if kw.KMaxProperties? then None else k.maxProperties,
      uniqueItems := if kw.KUniqueItems? then None else k.uniqueItems,
      anyOf := if kw.KAnyOf? then NoSchemas else k.anyOf,
      oneOf := if kw.KOneOf? then NoSchemas else k.oneOf,
      allOf := if kw.KAllOf? then NoSchemas else k.allOf,
      not := if kw.KNot? then None else k.not,
      if_ := if kw.KIf? then None else k.if_,
      then_ := if kw.KIf? || kw.KThen? then None else k.then_,
      else_ := if kw.KIf? || kw.KElse? then None else k.else_,
      dependentRequired := k.dependentRequired,
      ref := if kw.KRef? then None else k.ref,
      annotations := k.annotations
    )
  }

  function Drop(k: Keywords, kw: Keyword): Option<Keywords>
  {
    if Present(k, kw) then Some(Clear(k, kw)) else None
  }

  function RemoveKeyword(k: Keywords, name: string): Option<Keywords>
  {
    var kw := Named(name);
    if kw.Some? then Drop(k, kw.value) else None
  }

  function Without<T>(list: seq<T>, i: nat): seq<T>
    requires i < |list|
  {
    list[..i] + list[i + 1..]
  }

  // The schema object without one entry of `required` (`required/<i>`) or of
  // a list of `dependentRequired` (`dependentRequired/<key>/<i>`); a key
  // whose list becomes empty goes too.
  function RemoveEntry(k: Keywords, name: string, rest: Pointer): Option<Keywords>
  {
    if name == "required" && |rest| == 1 && k.required.Some? then
      var i := IndexOf(rest[0], |k.required.value|);
      if i.Some? then Some(k.(required := Some(Without(k.required.value, i.value)))) else None
    else if name == "dependentRequired" && |rest| == 2 && k.dependentRequired.Some? then
      var entries := k.dependentRequired.value;
      var d := Find(DependentKeys(entries), rest[0]);
      if d.None? then None
      else
        var i := IndexOf(rest[1], |entries[d.value].1|);
        if i.None? then None
        else
          var list := Without(entries[d.value].1, i.value);
          Some(k.(dependentRequired := Some(if list == [] then Without(entries, d.value)
                                            else entries[d.value := (entries[d.value].0, list)])))
    else None
  }

  // A place of a schema object that holds a subschema.
  datatype Slot =
    | SAdditional | SPropertyNames | SItems | SContains | SNot | SIf | SThen | SElse
    | SAnyOf(i: nat) | SOneOf(i: nat) | SAllOf(i: nat) | SPrefix(i: nat) | SProperty(i: nat) | SPattern(i: nat)

  predicate HasSlot(k: Keywords, slot: Slot)
  {
    match slot
    case SAdditional => k.additionalProperties.Some?
    case SPropertyNames => k.propertyNames.Some?
    case SItems => k.items.Some?
    case SContains => k.contains.Some?
    case SNot => k.not.Some?
    case SIf => k.if_.Some?
    case SThen => k.then_.Some?
    case SElse => k.else_.Some?
    case SAnyOf(i) => k.anyOf.Schemas? && i < |k.anyOf.value|
    case SOneOf(i) => k.oneOf.Schemas? && i < |k.oneOf.value|
    case SAllOf(i) => k.allOf.Schemas? && i < |k.allOf.value|
    case SPrefix(i) => k.prefixItems.Schemas? && i < |k.prefixItems.value|
    case SProperty(i) => k.properties.Properties? && i < |k.properties.value|
    case SPattern(i) => k.patternProperties.Patterns? && i < |k.patternProperties.value|
  }

  function Child(k: Keywords, slot: Slot): Schema
    requires HasSlot(k, slot)
  {
    match slot
    case SAdditional => k.additionalProperties.value
    case SPropertyNames => k.propertyNames.value
    case SItems => k.items.value
    case SContains => k.contains.value
    case SNot => k.not.value
    case SIf => k.if_.value
    case SThen => k.then_.value
    case SElse => k.else_.value
    case SAnyOf(i) => k.anyOf.value[i]
    case SOneOf(i) => k.oneOf.value[i]
    case SAllOf(i) => k.allOf.value[i]
    case SPrefix(i) => k.prefixItems.value[i]
    case SProperty(i) => k.properties.value[i].1
    case SPattern(i) => k.patternProperties.value[i].1
  }

  function WithChild(k: Keywords, slot: Slot, c: Schema): Keywords
    requires HasSlot(k, slot)
  {
    match slot
    case SAdditional => k.(additionalProperties := Some(c))
    case SPropertyNames => k.(propertyNames := Some(c))
    case SItems => k.(items := Some(c))
    case SContains => k.(contains := Some(c))
    case SNot => k.(not := Some(c))
    case SIf => k.(if_ := Some(c))
    case SThen => k.(then_ := Some(c))
    case SElse => k.(else_ := Some(c))
    case SAnyOf(i) => k.(anyOf := Schemas(k.anyOf.value[i := c]))
    case SOneOf(i) => k.(oneOf := Schemas(k.oneOf.value[i := c]))
    case SAllOf(i) => k.(allOf := Schemas(k.allOf.value[i := c]))
    case SPrefix(i) => k.(prefixItems := Schemas(k.prefixItems.value[i := c]))
    case SProperty(i) => k.(properties := Properties(k.properties.value[i := (k.properties.value[i].0, c)]))
    case SPattern(i) =>
      k.(patternProperties := Patterns(k.patternProperties.value[i := (k.patternProperties.value[i].0, c)]))
  }

  // The place the tokens `name` and then `rest` lead to, with the tokens
  // left. A list is followed by a position, `properties` by a name and
  // `patternProperties` by a Pattern.
  function SlotOf(k: Keywords, name: string, rest: Pointer): Option<(Slot, Pointer)>
    ensures SlotOf(k, name, rest).Some? ==>
              HasSlot(k, SlotOf(k, name, rest).value.0) && |SlotOf(k, name, rest).value.1| <= |rest|
  {
    if name == "additionalProperties" then (if k.additionalProperties.Some? then Some((SAdditional, rest)) else None)
    else if name == "propertyNames" then (if k.propertyNames.Some? then Some((SPropertyNames, rest)) else None)
    else if name == "items" then (if k.items.Some? then Some((SItems, rest)) else None)
    else if name == "contains" then (if k.contains.Some? then Some((SContains, rest)) else None)
    else if name == "not" then (if k.not.Some? then Some((SNot, rest)) else None)
    else if name == "if" then (if k.if_.Some? then Some((SIf, rest)) else None)
    else if name == "then" then (if k.then_.Some? then Some((SThen, rest)) else None)
    else if name == "else" then (if k.else_.Some? then Some((SElse, rest)) else None)
    else if rest == [] then None
    else if name == "anyOf" then
      var i := if k.anyOf.Schemas? then IndexOf(rest[0], |k.anyOf.value|) else None;
      if i.Some? then Some((SAnyOf(i.value), rest[1..])) else None
    else if name == "oneOf" then
      var i := if k.oneOf.Schemas? then IndexOf(rest[0], |k.oneOf.value|) else None;
      if i.Some? then Some((SOneOf(i.value), rest[1..])) else None
    else if name == "allOf" then
      var i := if k.allOf.Schemas? then IndexOf(rest[0], |k.allOf.value|) else None;
      if i.Some? then Some((SAllOf(i.value), rest[1..])) else None
    else if name == "prefixItems" then
      var i := if k.prefixItems.Schemas? then IndexOf(rest[0], |k.prefixItems.value|) else None;
      if i.Some? then Some((SPrefix(i.value), rest[1..])) else None
    else if name == "properties" then
      var i := if k.properties.Properties? then Find(PropertyNames(k.properties.value), rest[0]) else None;
      if i.Some? then Some((SProperty(i.value), rest[1..])) else None
    else if name == "patternProperties" then
      var i := if k.patternProperties.Patterns? then Find(PatternNames(k.patternProperties.value), rest[0]) else None;
      if i.Some? then Some((SPattern(i.value), rest[1..])) else None
    else None
  }

  // The schema without the Removable_Keyword the pointer names, or with
  // `true` for the `false` subschema it names; `None` when it names neither.
  function RemoveIn(s: Schema, p: Pointer): Option<Schema>
    decreases |p|, 0
  {
    if p == [] then (if s.False? then Some(True) else None)
    else if !s.Node? then None
    else if |p| == 1 then
      var k := RemoveKeyword(s.keywords, p[0]);
      if k.Some? then Some(Node(k.value)) else None
    else
      var k := RemoveEntry(s.keywords, p[0], p[1..]);
      if k.Some? then Some(Node(k.value)) else RemoveBelow(s.keywords, p[0], p[1..])
  }

  function RemoveBelow(k: Keywords, name: string, rest: Pointer): Option<Schema>
    requires rest != []
    decreases |rest|, 1
  {
    var slot := SlotOf(k, name, rest);
    if slot.None? then None
    else
      var c := RemoveIn(Child(k, slot.value.0), slot.value.1);
      if c.Some? then Some(Node(WithChild(k, slot.value.0, c.value))) else None
  }

  // Kernel function `RemoveAt` (Requirement 36.6): the root without one
  // Removable_Keyword, or the declared error value. A pointer into an entry
  // starts with `$defs` and the entry's name.
  function RemoveAt(root: Root, p: Pointer): Removal
  {
    if |p| >= 2 && p[0] == "$defs" then
      if p[1] in root.defs then
        var s := RemoveIn(root.defs[p[1]], p[2..]);
        if s.Some? then Removed(Root(root.schema, root.defs[p[1] := s.value])) else NotRemovable
      else NotRemovable
    else
      var s := RemoveIn(root.schema, p);
      if s.Some? then Removed(Root(s.value, root.defs)) else NotRemovable
  }

  predicate MonotoneSlot(slot: Slot)
  {
    !slot.SNot? && !slot.SIf? && !slot.SOneOf?
  }

  // The pointer passes through no `not`, `if` or `oneOf` branch of `s`.
  predicate MonotoneIn(s: Schema, p: Pointer)
    decreases |p|
  {
    if |p| < 2 || !s.Node? then true
    else
      var slot := SlotOf(s.keywords, p[0], p[1..]);
      slot.None? || (MonotoneSlot(slot.value.0) && MonotoneIn(Child(s.keywords, slot.value.0), slot.value.1))
  }

  // Whether the pointer is at a Monotone_Position: it passes through no
  // `not`, `if` or `oneOf` branch and, inside an entry, no reference under
  // one of those reaches the entry, directly or through other entries.
  predicate IsMonotone(root: Root, p: Pointer)
  {
    if |p| >= 2 && p[0] == "$defs" then
      p[1] in root.defs ==> p[1] !in Frozen(root) && MonotoneIn(root.defs[p[1]], p[2..])
    else MonotoneIn(root.schema, p)
  }

  // ---------------------------------------------------------------------
  // The count of a schema object, part by part
  // ---------------------------------------------------------------------

  ghost function OptCount(x: Option<Schema>): nat
  {
    if x.Some? then Count(x.value) else 0
  }

  ghost function Total(schemas: seq<Schema>): nat
  {
    if schemas == [] then 0 else Count(schemas[0]) + Total(schemas[1..])
  }

  ghost function TotalOfEntries<K>(entries: seq<(K, Schema)>): nat
  {
    if entries == [] then 0 else Count(entries[0].1) + TotalOfEntries(entries[1..])
  }

  lemma SumIsTotal(owner: Schema, schemas: seq<Schema>)
    requires forall i | 0 <= i < |schemas| :: schemas[i] < owner
    ensures SumOfSchemas(owner, schemas) == Total(schemas)
  {
    if schemas != [] { SumIsTotal(owner, schemas[1..]); }
  }

  lemma SumOfEntriesIsTotal<K>(owner: Schema, entries: seq<(K, Schema)>)
    requires forall i | 0 <= i < |entries| :: entries[i].1 < owner
    ensures SumOfEntries(owner, entries) == TotalOfEntries(entries)
  {
    if entries != [] { SumOfEntriesIsTotal(owner, entries[1..]); }
  }

  // The subschema counts of a schema object.
  ghost function InnerCount(k: Keywords): nat
  {
    OptCount(k.not) + OptCount(k.if_) + OptCount(k.then_) + OptCount(k.else_)
    + OptCount(k.propertyNames) + OptCount(k.additionalProperties) + OptCount(k.items) + OptCount(k.contains)
    + Total(Listed(k.anyOf)) + Total(Listed(k.oneOf)) + Total(Listed(k.allOf)) + Total(Listed(k.prefixItems))
    + TotalOfEntries(Entries(k.properties)) + TotalOfEntries(PatternEntries(k.patternProperties))
  }

  lemma NothingTotalsZero()
    ensures Total([]) == 0
    ensures TotalOfEntries<string>([]) == 0 && TotalOfEntries<Pattern>([]) == 0
  {
  }

  lemma OptionCount(owner: Schema, x: Option<Schema>)
    requires x.Some? ==> x.value < owner
    ensures CountOfOption(owner, x) == OptCount(x)
  {
  }

  lemma ListCount(owner: Schema, x: SchemaList)
    requires x.Schemas? ==> forall i | 0 <= i < |x.value| :: x.value[i] < owner
    ensures CountOfList(owner, x) == Total(Listed(x))
  {
    if x.Schemas? { SumIsTotal(owner, x.value); }
  }

  lemma PropertiesCount(owner: Schema, x: PropertyList)
    requires x.Properties? ==> forall i | 0 <= i < |x.value| :: x.value[i].1 < owner
    ensures CountOfProperties(owner, x) == TotalOfEntries(Entries(x))
  {
    if x.Properties? { SumOfEntriesIsTotal(owner, x.value); }
  }

  lemma PatternsCount(owner: Schema, x: PatternList)
    requires x.Patterns? ==> forall i | 0 <= i < |x.value| :: x.value[i].1 < owner
    ensures CountOfPatterns(owner, x) == TotalOfEntries(PatternEntries(x))
  {
    if x.Patterns? { SumOfEntriesIsTotal(owner, x.value); }
  }

  lemma {:fuel Total, 0} {:fuel OptCount, 0} {:fuel CountOfOption, 0} {:fuel CountOfList, 0} {:fuel CountOfProperties, 0}
        {:fuel CountOfPatterns, 0} {:fuel Count, 0} InnerIsInnerCount(s: Schema)
    requires s.Node?
    ensures Inner(s) == InnerCount(s.keywords)
  {
    var k := s.keywords;
    OptionCount(s, k.not); OptionCount(s, k.if_); OptionCount(s, k.then_); OptionCount(s, k.else_);
    OptionCount(s, k.propertyNames); OptionCount(s, k.additionalProperties);
    OptionCount(s, k.items); OptionCount(s, k.contains);
    ListCount(s, k.anyOf); ListCount(s, k.oneOf); ListCount(s, k.allOf); ListCount(s, k.prefixItems);
    PropertiesCount(s, k.properties); PatternsCount(s, k.patternProperties);
  }

  lemma {:fuel PlainCount, 0} {:fuel ApplicatorCount, 0} {:fuel InnerCount, 0} {:fuel Inner, 0} CountOfNode(s: Schema)
    requires s.Node?
    ensures Count(s) == PlainCount(s.keywords) + ApplicatorCount(s.keywords) + InnerCount(s.keywords)
  {
    InnerIsInnerCount(s);
  }

  lemma TotalAfterUpdate(schemas: seq<Schema>, i: nat, c: Schema)
    requires i < |schemas|
    ensures Total(schemas[i := c]) + Count(schemas[i]) == Total(schemas) + Count(c)
  {
    if i == 0 {
      assert schemas[0 := c][1..] == schemas[1..];
    } else {
      assert schemas[i := c][1..] == schemas[1..][i - 1 := c];
      TotalAfterUpdate(schemas[1..], i - 1, c);
    }
  }

  lemma TotalOfEntriesAfterUpdate<K>(entries: seq<(K, Schema)>, i: nat, c: Schema)
    requires i < |entries|
    ensures TotalOfEntries(entries[i := (entries[i].0, c)]) + Count(entries[i].1) == TotalOfEntries(entries) + Count(c)
  {
    var after := entries[i := (entries[i].0, c)];
    if i == 0 {
      assert after[1..] == entries[1..];
    } else {
      assert after[1..] == entries[1..][i - 1 := (entries[1..][i - 1].0, c)];
      TotalOfEntriesAfterUpdate(entries[1..], i - 1, c);
    }
  }

  lemma TotalIsZero(schemas: seq<Schema>, i: nat)
    requires i < |schemas| && Total(schemas) == 0
    ensures Count(schemas[i]) == 0
  {
    if i > 0 { TotalIsZero(schemas[1..], i - 1); }
  }

  lemma TotalOfEntriesIsZero<K>(entries: seq<(K, Schema)>, i: nat)
    requires i < |entries| && TotalOfEntries(entries) == 0
    ensures Count(entries[i].1) == 0
  {
    if i > 0 { TotalOfEntriesIsZero(entries[1..], i - 1); }
  }

  lemma DependentCountAfterUpdate(entries: seq<(string, seq<string>)>, d: nat, list: seq<string>)
    requires d < |entries|
    ensures DependentCount(entries[d := (entries[d].0, list)]) + |entries[d].1| == DependentCount(entries) + |list|
  {
    var after := entries[d := (entries[d].0, list)];
    if d == 0 {
      assert after[1..] == entries[1..];
    } else {
      assert after[1..] == entries[1..][d - 1 := (entries[1..][d - 1].0, list)];
      DependentCountAfterUpdate(entries[1..], d - 1, list);
    }
  }

  lemma DependentCountWithout(entries: seq<(string, seq<string>)>, d: nat)
    requires d < |entries|
    ensures DependentCount(Without(entries, d)) + |entries[d].1| == DependentCount(entries)
  {
    if d == 0 {
      assert Without(entries, 0) == entries[1..];
    } else {
      assert Without(entries, d)[1..] == Without(entries[1..], d - 1);
      DependentCountWithout(entries[1..], d - 1);
    }
  }

  lemma DependentCountIsZero(entries: seq<(string, seq<string>)>, d: nat)
    requires d < |entries| && DependentCount(entries) == 0
    ensures entries[d].1 == []
  {
    if d > 0 { DependentCountIsZero(entries[1..], d - 1); }
  }

  // ---------------------------------------------------------------------
  // Kernel theorem K4: a removal is a Widening and lowers the count
  // ---------------------------------------------------------------------

  // The four comparisons of lists hold for a keyword that is dropped or
  // kept as it is.
  lemma ListKeywordsKept(k: Keywords, k': Keywords)
    requires k'.type_.None? || k'.type_ == k.type_
    requires k'.enum.None? || k'.enum == k.enum
    requires k'.required.None? || k'.required == k.required
    requires k'.dependentRequired.None? || k'.dependentRequired == k.dependentRequired
    ensures TypeOk(k, k') && EnumOk(k, k') && RequiredOk(k, k') && DependentOk(k, k')
  {
    PlainIsReflexive(k);
  }

  // Removing a whole keyword.
  // Each keyword of `k'` that may be dropped is absent or as in `k`, and
  // the others are as in `k`.
  ghost predicate Dropped(k: Keywords, k': Keywords)
  {
    && (k'.type_.None? || k'.type_ == k.type_)
    && (k'.enum.None? || k'.enum == k.enum)
    && (k'.const_.None? || k'.const_ == k.const_)
    && (k'.format.None? || k'.format == k.format)
    && (k'.pattern.None? || k'.pattern == k.pattern)
    && (k'.minimum.None? || k'.minimum == k.minimum)
    && (k'.maximum.None? || k'.maximum == k.maximum)
    && (k'.exclusiveMinimum.None? || k'.exclusiveMinimum == k.exclusiveMinimum)
    && (k'.exclusiveMaximum.None? || k'.exclusiveMaximum == k.exclusiveMaximum)
    && (k'.minLength.None? || k'.minLength == k.minLength)
    && (k'.maxLength.None? || k'.maxLength == k.maxLength)
    && (k'.minItems.None? || k'.minItems == k.minItems)
    && (k'.maxItems.None? || k'.maxItems == k.maxItems)
    && (k'.minProperties.None? || k'.minProperties == k.minProperties)
    && (k'.maxProperties.None? || k'.maxProperties == k.maxProperties)
    && (k'.uniqueItems.None? || k'.uniqueItems == k.uniqueItems)
    && (k'.ref.None? || k'.ref == k.ref)
    && (k'.additionalProperties.None? || k'.additionalProperties == k.additionalProperties)
    && (k'.propertyNames.None? || k'.propertyNames == k.propertyNames)
    && (k'.items.None? || k'.items == k.items)
    && (k'.contains.None? || k'.contains == k.contains)
    && (k'.not.None? || k'.not == k.not)
    && (k'.if_.None? || k'.if_ == k.if_)
    && (k'.then_.None? || k'.then_ == k.then_)
    && (k'.else_.None? || k'.else_ == k.else_)
    && (k'.anyOf.NoSchemas? || k'.anyOf == k.anyOf)
    && (k'.oneOf.NoSchemas? || k'.oneOf == k.oneOf)
    && (k'.allOf.NoSchemas? || k'.allOf == k.allOf)
    && k'.required == k.required && k'.dependentRequired == k.dependentRequired
    && k'.properties == k.properties && k'.patternProperties == k.patternProperties
    && k'.prefixItems == k.prefixItems && k'.annotations == k.annotations
  }

  lemma DropIsDropped(k: Keywords, kw: Keyword)
    requires Drop(k, kw).Some?
    ensures Dropped(k, Drop(k, kw).value)
  {
  }

  lemma {:fuel TypeOk, 0} {:fuel EnumOk, 0} {:fuel RequiredOk, 0} {:fuel DependentOk, 0} DroppedIsPlainOk(k: Keywords, k': Keywords)
    requires Dropped(k, k')
    ensures PlainOk(k, k')
  {
    ListKeywordsKept(k, k');
  }

  lemma {:fuel Hidden, 0} {:fuel Refs, 0} {:fuel Walk, 0} {:fuel PlainOk, 0} DroppedLifts(st: set<string>, s: Schema, k': Keywords)
    requires Lifts(st, s, s) && Dropped(s.keywords, k')
    ensures Lifts(st, s, Node(k'))
  {
    var k := s.keywords;
    DroppedIsPlainOk(k, k');
    assert AllOfOk(st, k, s);
    assert AllOfOk(st, k, Node(k'));
  }

  lemma DropLifts(st: set<string>, s: Schema, kw: Keyword)
    requires Lifts(st, s, s) && Drop(s.keywords, kw).Some?
    ensures Lifts(st, s, Node(Drop(s.keywords, kw).value))
  {
    DropIsDropped(s.keywords, kw);
    DroppedLifts(st, s, Drop(s.keywords, kw).value);
  }

  lemma NothingCountsZero()
    ensures OptCount(None) == 0 && Total(Listed(NoSchemas)) == 0
  {
  }

  lemma {:fuel Count, 0} {:fuel Total, 0} {:fuel OptCount, 0} {:fuel RequiredCount, 0} {:fuel DependentOptCount, 0}
        {:isolate_assertions} DropCounts(k: Keywords, kw: Keyword)
    requires Drop(k, kw).Some?
    ensures PlainCount(Drop(k, kw).value) + ApplicatorCount(Drop(k, kw).value) < PlainCount(k) + ApplicatorCount(k)
    ensures InnerCount(Drop(k, kw).value) <= InnerCount(k)
  {
    var k' := Drop(k, kw).value;
    NothingCountsZero();
    match kw {
      case KType => OneValue(k.type_); OneValue(k'.type_); assert PlainCount(k') + ApplicatorCount(k') < PlainCount(k) + ApplicatorCount(k) && InnerCount(k') <= InnerCount(k);
      case KEnum => OneValue(k.enum); OneValue(k'.enum); assert PlainCount(k') + ApplicatorCount(k') < PlainCount(k) + ApplicatorCount(k) && InnerCount(k') <= InnerCount(k);
      case KConst => OneValue(k.const_); OneValue(k'.const_); assert PlainCount(k') + ApplicatorCount(k') < PlainCount(k) + ApplicatorCount(k) && InnerCount(k') <= InnerCount(k);
      case KFormat => OneValue(k.format); OneValue(k'.format); assert PlainCount(k') + ApplicatorCount(k') < PlainCount(k) + ApplicatorCount(k) && InnerCount(k') <= InnerCount(k);
      case KPattern => OneValue(k.pattern); OneValue(k'.pattern); assert PlainCount(k') + ApplicatorCount(k') < PlainCount(k) + ApplicatorCount(k) && InnerCount(k') <= InnerCount(k);
      case KMinLength => OneValue(k.minLength); OneValue(k'.minLength); assert PlainCount(k') + ApplicatorCount(k') < PlainCount(k) + ApplicatorCount(k) && InnerCount(k') <= InnerCount(k);
      case KMaxLength => OneValue(k.maxLength); OneValue(k'.maxLength); assert PlainCount(k') + ApplicatorCount(k') < PlainCount(k) + ApplicatorCount(k) && InnerCount(k') <= InnerCount(k);
      case KMinimum => OneValue(k.minimum); OneValue(k'.minimum); assert PlainCount(k') + ApplicatorCount(k') < PlainCount(k) + ApplicatorCount(k) && InnerCount(k') <= InnerCount(k);
      case KMaximum => OneValue(k.maximum); OneValue(k'.maximum); assert PlainCount(k') + ApplicatorCount(k') < PlainCount(k) + ApplicatorCount(k) && InnerCount(k') <= InnerCount(k);
      case KExclusiveMinimum => OneValue(k.exclusiveMinimum); OneValue(k'.exclusiveMinimum); assert PlainCount(k') + ApplicatorCount(k') < PlainCount(k) + ApplicatorCount(k) && InnerCount(k') <= InnerCount(k);
      case KExclusiveMaximum => OneValue(k.exclusiveMaximum); OneValue(k'.exclusiveMaximum); assert PlainCount(k') + ApplicatorCount(k') < PlainCount(k) + ApplicatorCount(k) && InnerCount(k') <= InnerCount(k);
      case KMinItems => OneValue(k.minItems); OneValue(k'.minItems); assert PlainCount(k') + ApplicatorCount(k') < PlainCount(k) + ApplicatorCount(k) && InnerCount(k') <= InnerCount(k);
      case KMaxItems => OneValue(k.maxItems); OneValue(k'.maxItems); assert PlainCount(k') + ApplicatorCount(k') < PlainCount(k) + ApplicatorCount(k) && InnerCount(k') <= InnerCount(k);
      case KUniqueItems => OneValue(k.uniqueItems); OneValue(k'.uniqueItems); assert PlainCount(k') + ApplicatorCount(k') < PlainCount(k) + ApplicatorCount(k) && InnerCount(k') <= InnerCount(k);
      case KMinProperties => OneValue(k.minProperties); OneValue(k'.minProperties); assert PlainCount(k') + ApplicatorCount(k') < PlainCount(k) + ApplicatorCount(k) && InnerCount(k') <= InnerCount(k);
      case KMaxProperties => OneValue(k.maxProperties); OneValue(k'.maxProperties); assert PlainCount(k') + ApplicatorCount(k') < PlainCount(k) + ApplicatorCount(k) && InnerCount(k') <= InnerCount(k);
      case KRef => OneValue(k.ref); OneValue(k'.ref); assert PlainCount(k') + ApplicatorCount(k') < PlainCount(k) + ApplicatorCount(k) && InnerCount(k') <= InnerCount(k);
      case KAllOf => OneListValue(k.allOf); OneListValue(k'.allOf); assert PlainCount(k') + ApplicatorCount(k') < PlainCount(k) + ApplicatorCount(k) && InnerCount(k') <= InnerCount(k);
      case KAnyOf => OneListValue(k.anyOf); OneListValue(k'.anyOf); assert PlainCount(k') + ApplicatorCount(k') < PlainCount(k) + ApplicatorCount(k) && InnerCount(k') <= InnerCount(k);
      case KOneOf => OneListValue(k.oneOf); OneListValue(k'.oneOf); assert PlainCount(k') + ApplicatorCount(k') < PlainCount(k) + ApplicatorCount(k) && InnerCount(k') <= InnerCount(k);
      case KNot => OneValue(k.not); OneValue(k'.not); assert PlainCount(k') + ApplicatorCount(k') < PlainCount(k) + ApplicatorCount(k) && InnerCount(k') <= InnerCount(k);
      case KIf => OneValue(k.then_); OneValue(k'.then_); OneValue(k.else_); OneValue(k'.else_); assert PlainCount(k') + ApplicatorCount(k') < PlainCount(k) + ApplicatorCount(k) && InnerCount(k') <= InnerCount(k);
      case KThen => OneValue(k.then_); OneValue(k'.then_); OneValue(k.else_); OneValue(k'.else_); assert PlainCount(k') + ApplicatorCount(k') < PlainCount(k) + ApplicatorCount(k) && InnerCount(k') <= InnerCount(k);
      case KElse => OneValue(k.then_); OneValue(k'.then_); OneValue(k.else_); OneValue(k'.else_); assert PlainCount(k') + ApplicatorCount(k') < PlainCount(k) + ApplicatorCount(k) && InnerCount(k') <= InnerCount(k);
      case KItems => OneValue(k.items); OneValue(k'.items); assert PlainCount(k') + ApplicatorCount(k') < PlainCount(k) + ApplicatorCount(k) && InnerCount(k') <= InnerCount(k);
      case KContains => OneValue(k.contains); OneValue(k'.contains); assert PlainCount(k') + ApplicatorCount(k') < PlainCount(k) + ApplicatorCount(k) && InnerCount(k') <= InnerCount(k);
      case KAdditionalProperties => OneValue(k.additionalProperties); OneValue(k'.additionalProperties); assert PlainCount(k') + ApplicatorCount(k') < PlainCount(k) + ApplicatorCount(k) && InnerCount(k') <= InnerCount(k);
      case KPropertyNames => OneValue(k.propertyNames); OneValue(k'.propertyNames); assert PlainCount(k') + ApplicatorCount(k') < PlainCount(k) + ApplicatorCount(k) && InnerCount(k') <= InnerCount(k);
      case KRequired | KDependentRequired | KPrefixItems | KProperties | KPatternProperties =>
    }
  }

  lemma {:fuel Hidden, 0} {:fuel Refs, 0} {:fuel Walk, 0} {:fuel PlainCount, 0} {:fuel ApplicatorCount, 0} {:fuel InnerCount, 0} {:fuel Count, 0} KeywordRemoval(st: set<string>, s: Schema, name: string)
    requires Lifts(st, s, s) && RemoveKeyword(s.keywords, name).Some?
    ensures Lifts(st, s, Node(RemoveKeyword(s.keywords, name).value))
    ensures Count(Node(RemoveKeyword(s.keywords, name).value)) < Count(s)
  {
    var kw := Named(name).value;
    DropLifts(st, s, kw);
    DropCounts(s.keywords, kw);
    CountOfNode(s);
    CountOfNode(Node(Drop(s.keywords, kw).value));
  }

  lemma WithoutIsSubset<T>(list: seq<T>, i: nat)
    requires i < |list|
    ensures Subset(Without(list, i), list)
  {
    var after := Without(list, i);
    forall j | 0 <= j < |after| ensures after[j] in list {
      assert after[j] == (if j < i then list[j] else list[j + 1]);
    }
  }

  lemma {:fuel Count, 0} {:fuel Total, 0} EntryCounts(k: Keywords, name: string, rest: Pointer)
    requires RemoveEntry(k, name, rest).Some?
    ensures PlainCount(RemoveEntry(k, name, rest).value) < PlainCount(k)
    ensures ApplicatorCount(RemoveEntry(k, name, rest).value) == ApplicatorCount(k)
    ensures InnerCount(RemoveEntry(k, name, rest).value) == InnerCount(k)
  {
    if name == "required" && |rest| == 1 && k.required.Some? {
    } else {
      var entries := k.dependentRequired.value;
      var d := Find(DependentKeys(entries), rest[0]).value;
      var i := IndexOf(rest[1], |entries[d].1|).value;
      DependentCountAfterUpdate(entries, d, Without(entries[d].1, i));
      DependentCountWithout(entries, d);
    }
  }

  lemma EntryPlain(k: Keywords, name: string, rest: Pointer)
    requires RemoveEntry(k, name, rest).Some?
    ensures var k' := RemoveEntry(k, name, rest).value;
            PlainOk(k, k') && k' == k.(required := k'.required, dependentRequired := k'.dependentRequired)
  {
    var k' := RemoveEntry(k, name, rest).value;
    PlainIsReflexive(k);
    if name == "required" && |rest| == 1 && k.required.Some? {
      var i := IndexOf(rest[0], |k.required.value|).value;
      WithoutIsSubset(k.required.value, i);
    } else {
      var entries := k.dependentRequired.value;
      var d := Find(DependentKeys(entries), rest[0]).value;
      var i := IndexOf(rest[1], |entries[d].1|).value;
      var list := Without(entries[d].1, i);
      WithoutIsSubset(entries[d].1, i);
      var after := k'.dependentRequired.value;
      forall e, j | 0 <= e < |after| && 0 <= j < |after[e].1|
        ensures Depends(entries, after[e].0, after[e].1[j])
      {
        if list == [] {
          var from := if e < d then e else e + 1;
          assert after[e] == entries[from];
          assert entries[from].0 == after[e].0 && after[e].1[j] in entries[from].1;
        } else if e == d {
          assert after[e].1[j] in entries[d].1;
          assert entries[d].0 == after[e].0 && after[e].1[j] in entries[d].1;
        } else {
          assert entries[e].0 == after[e].0 && after[e].1[j] in entries[e].1;
        }
      }
      assert DependentOk(k, k');
    }
  }

  // Removing one entry of `required` or of a list of `dependentRequired`.
  lemma {:fuel Hidden, 0} {:fuel Refs, 0} {:fuel Walk, 0} {:fuel PlainOk, 0} {:fuel PlainCount, 0} {:fuel ApplicatorCount, 0} {:fuel InnerCount, 0} {:fuel Count, 0} {:fuel RemoveEntry, 0}
    EntryRemoval(st: set<string>, s: Schema, name: string, rest: Pointer)
    requires Lifts(st, s, s) && RemoveEntry(s.keywords, name, rest).Some?
    ensures Lifts(st, s, Node(RemoveEntry(s.keywords, name, rest).value))
    ensures Count(Node(RemoveEntry(s.keywords, name, rest).value)) < Count(s)
  {
    var k, k' := s.keywords, RemoveEntry(s.keywords, name, rest).value;
    CountOfNode(s);
    CountOfNode(Node(k'));
    EntryCounts(k, name, rest);
    EntryPlain(k, name, rest);
    assert AllOfOk(st, k, s);
    assert AllOfOk(st, k, Node(k'));
  }

  // What is hidden in a subschema at a Monotone_Position is hidden in the
  // schema.
  lemma {:fuel Hidden, 0} {:fuel Refs, 0} ChildIsWithin(st: set<string>, s: Schema, slot: Slot)
    requires s.Node? && Hidden(s) <= st && HasSlot(s.keywords, slot) && MonotoneSlot(slot)
    ensures Hidden(Child(s.keywords, slot)) <= st
  {
    var k := s.keywords;
    HiddenChildrenWithin(st, s);
    match slot {
      case SAnyOf(i) => assert Listed(k.anyOf)[i] == k.anyOf.value[i];
      case SAllOf(i) => assert Listed(k.allOf)[i] == k.allOf.value[i];
      case SPrefix(i) => assert Listed(k.prefixItems)[i] == k.prefixItems.value[i];
      case SProperty(i) => assert Entries(k.properties)[i] == k.properties.value[i];
      case SPattern(i) => assert PatternEntries(k.patternProperties)[i] == k.patternProperties.value[i];
      case _ =>
    }
  }

  lemma {:fuel TypeOk, 0} {:fuel EnumOk, 0} {:fuel RequiredOk, 0} {:fuel DependentOk, 0} SlotPlain(k: Keywords, slot: Slot, c: Schema)
    requires HasSlot(k, slot)
    ensures PlainOk(k, WithChild(k, slot, c))
  {
    ListKeywordsKept(k, WithChild(k, slot, c));
  }

  // Walking one subschema at a Monotone_Position.
  lemma {:fuel Hidden, 0} {:fuel Refs, 0} {:fuel Walk, 0} {:fuel PlainOk, 0} SlotLifts(st: set<string>, s: Schema, slot: Slot, c: Schema)
    requires s.Node? && Hidden(s) <= st && HasSlot(s.keywords, slot) && MonotoneSlot(slot)
    requires Walk(st, Child(s.keywords, slot), c)
    ensures Lifts(st, s, Node(WithChild(s.keywords, slot, c)))
  {
    var k, k' := s.keywords, WithChild(s.keywords, slot, c);
    SelfLifts(st, s);
    SlotPlain(k, slot, c);
    assert NegationsOk(st, k, k');
    if !slot.SAllOf? {
      assert AllOfOk(st, k, s) && k'.allOf == k.allOf;
      assert AllOfOk(st, k, Node(k'));
    }
    match slot {
      case SAnyOf(i) =>
        forall j | 0 <= j < |k.anyOf.value|
          ensures Walk(st, k.anyOf.value[j], k'.anyOf.value[j])
        {
          if j != i {
            ChildIsWithin(st, s, SAnyOf(j));
            WalkIsReflexive(st, k.anyOf.value[j]);
          }
        }
        assert StartLifts(st, k.anyOf.value, k'.anyOf.value);
      case SAllOf(i) =>
        assert AllOfOk(st, k, s);
        forall j | 0 <= j < |k'.allOf.value|
          ensures (j < |Listed(k.allOf)| && Walk(st, Listed(k.allOf)[j], k'.allOf.value[j]))
                  || Walk(st, Node(k), k'.allOf.value[j])
        {
          if j == i { assert Listed(k.allOf)[j] == k.allOf.value[i]; }
          else { assert k'.allOf.value[j] == k.allOf.value[j]; }
        }
      case SPrefix(i) =>
        assert Listed(k'.prefixItems) == Listed(k.prefixItems)[i := c];
        assert PrefixLifts(st, k, k');
      case SProperty(i) =>
        assert Entries(k'.properties) == Entries(k.properties)[i := (Entries(k.properties)[i].0, c)];
        assert EntriesLift(st, Entries(k.properties), Entries(k'.properties));
      case SPattern(i) =>
        var before := PatternEntries(k.patternProperties);
        assert PatternEntries(k'.patternProperties) == before[i := (before[i].0, c)];
        assert EntriesLift(st, before, PatternEntries(k'.patternProperties));
      case _ =>
    }
  }

  lemma {:fuel RequiredCount, 0} {:fuel DependentOptCount, 0} {:isolate_assertions} SlotKeepsOwnCounts(k: Keywords, slot: Slot, c: Schema)
    requires HasSlot(k, slot)
    ensures PlainCount(WithChild(k, slot, c)) == PlainCount(k)
    ensures ApplicatorCount(WithChild(k, slot, c)) == ApplicatorCount(k)
  {
    var k' := WithChild(k, slot, c);
    OneValue(k.additionalProperties); OneValue(k'.additionalProperties);
    OneValue(k.propertyNames); OneValue(k'.propertyNames);
    OneValue(k.items); OneValue(k'.items);
    OneValue(k.contains); OneValue(k'.contains);
    OneValue(k.not); OneValue(k'.not);
    OneValue(k.then_); OneValue(k'.then_);
    OneValue(k.else_); OneValue(k'.else_);
    OneListValue(k.anyOf); OneListValue(k'.anyOf);
    OneListValue(k.oneOf); OneListValue(k'.oneOf);
    OneListValue(k.allOf); OneListValue(k'.allOf);
    match slot {
      case SAdditional => assert PlainCount(k') == PlainCount(k) && ApplicatorCount(k') == ApplicatorCount(k);
      case SPropertyNames => assert PlainCount(k') == PlainCount(k) && ApplicatorCount(k') == ApplicatorCount(k);
      case SItems => assert PlainCount(k') == PlainCount(k) && ApplicatorCount(k') == ApplicatorCount(k);
      case SContains => assert PlainCount(k') == PlainCount(k) && ApplicatorCount(k') == ApplicatorCount(k);
      case SNot => assert PlainCount(k') == PlainCount(k) && ApplicatorCount(k') == ApplicatorCount(k);
      case SIf => assert PlainCount(k') == PlainCount(k) && ApplicatorCount(k') == ApplicatorCount(k);
      case SThen => assert PlainCount(k') == PlainCount(k) && ApplicatorCount(k') == ApplicatorCount(k);
      case SElse => assert PlainCount(k') == PlainCount(k) && ApplicatorCount(k') == ApplicatorCount(k);
      case SAnyOf(i) => assert PlainCount(k') == PlainCount(k) && ApplicatorCount(k') == ApplicatorCount(k);
      case SOneOf(i) => assert PlainCount(k') == PlainCount(k) && ApplicatorCount(k') == ApplicatorCount(k);
      case SAllOf(i) => assert PlainCount(k') == PlainCount(k) && ApplicatorCount(k') == ApplicatorCount(k);
      case SPrefix(i) => assert PlainCount(k') == PlainCount(k) && ApplicatorCount(k') == ApplicatorCount(k);
      case SProperty(i) => assert PlainCount(k') == PlainCount(k) && ApplicatorCount(k') == ApplicatorCount(k);
      case SPattern(i) => assert PlainCount(k') == PlainCount(k) && ApplicatorCount(k') == ApplicatorCount(k);
    }
  }

  lemma {:fuel Count, 0} {:fuel Total, 0} SlotInnerCount(k: Keywords, slot: Slot, c: Schema)
    requires HasSlot(k, slot)
    ensures InnerCount(WithChild(k, slot, c)) + Count(Child(k, slot)) == InnerCount(k) + Count(c)
  {
    var k' := WithChild(k, slot, c);
    match slot {
      case SAdditional => assert InnerCount(k') + Count(Child(k, slot)) == InnerCount(k) + Count(c);
      case SPropertyNames => assert InnerCount(k') + Count(Child(k, slot)) == InnerCount(k) + Count(c);
      case SItems => assert InnerCount(k') + Count(Child(k, slot)) == InnerCount(k) + Count(c);
      case SContains => assert InnerCount(k') + Count(Child(k, slot)) == InnerCount(k) + Count(c);
      case SNot => assert InnerCount(k') + Count(Child(k, slot)) == InnerCount(k) + Count(c);
      case SIf => assert InnerCount(k') + Count(Child(k, slot)) == InnerCount(k) + Count(c);
      case SThen => assert InnerCount(k') + Count(Child(k, slot)) == InnerCount(k) + Count(c);
      case SElse => assert InnerCount(k') + Count(Child(k, slot)) == InnerCount(k) + Count(c);
      case SAnyOf(i) => TotalAfterUpdate(k.anyOf.value, i, c); assert InnerCount(k') + Count(Child(k, slot)) == InnerCount(k) + Count(c);
      case SOneOf(i) => TotalAfterUpdate(k.oneOf.value, i, c); assert InnerCount(k') + Count(Child(k, slot)) == InnerCount(k) + Count(c);
      case SAllOf(i) => TotalAfterUpdate(k.allOf.value, i, c); assert InnerCount(k') + Count(Child(k, slot)) == InnerCount(k) + Count(c);
      case SPrefix(i) => TotalAfterUpdate(k.prefixItems.value, i, c); assert InnerCount(k') + Count(Child(k, slot)) == InnerCount(k) + Count(c);
      case SProperty(i) => TotalOfEntriesAfterUpdate(k.properties.value, i, c); assert InnerCount(k') + Count(Child(k, slot)) == InnerCount(k) + Count(c);
      case SPattern(i) => TotalOfEntriesAfterUpdate(k.patternProperties.value, i, c); assert InnerCount(k') + Count(Child(k, slot)) == InnerCount(k) + Count(c);
    }
  }

  lemma {:fuel PlainCount, 0} {:fuel ApplicatorCount, 0} {:fuel InnerCount, 0} {:fuel Count, 0} SlotCount(s: Schema, slot: Slot, c: Schema)
    requires s.Node? && HasSlot(s.keywords, slot)
    ensures Count(Node(WithChild(s.keywords, slot, c))) + Count(Child(s.keywords, slot)) == Count(s) + Count(c)
  {
    CountOfNode(s);
    CountOfNode(Node(WithChild(s.keywords, slot, c)));
    SlotKeepsOwnCounts(s.keywords, slot, c);
    SlotInnerCount(s.keywords, slot, c);
  }

  // A removal inside a schema, at a pointer that passes through no `not`,
  // `if` or `oneOf` branch, is a change the walk accepts and lowers the
  // count.
  lemma {:fuel Hidden, 0} {:fuel Refs, 0} RemoveInProgress(st: set<string>, s: Schema, p: Pointer)
    requires Hidden(s) <= st && RemoveIn(s, p).Some? && MonotoneIn(s, p)
    ensures Walk(st, s, RemoveIn(s, p).value)
    ensures Count(RemoveIn(s, p).value) < Count(s)
    decreases |p|
  {
    if p != [] {
      var k := s.keywords;
      SelfLifts(st, s);
      if |p| == 1 {
        KeywordRemoval(st, s, p[0]);
        LiftsWalk(st, s, RemoveIn(s, p).value);
      } else if RemoveEntry(k, p[0], p[1..]).Some? {
        EntryRemoval(st, s, p[0], p[1..]);
        LiftsWalk(st, s, RemoveIn(s, p).value);
      } else {
        var found := SlotOf(k, p[0], p[1..]).value;
        var slot, rest := found.0, found.1;
        var c := RemoveIn(Child(k, slot), rest).value;
        ChildIsWithin(st, s, slot);
        RemoveInProgress(st, Child(k, slot), rest);
        SlotLifts(st, s, slot, c);
        LiftsWalk(st, s, Node(WithChild(k, slot, c)));
        SlotCount(s, slot, c);
      }
    }
  }

  // The closure holds its seeds, holds only entries, and following a
  // reference from it leads nowhere new.
  lemma ClosureIsClosed(defs: map<string, Schema>, names: set<string>)
    requires names <= defs.Keys
    ensures names <= Closure(defs, names) <= defs.Keys
    ensures Reached(defs, Closure(defs, names)) == Closure(defs, names)
    decreases |defs.Keys - names|
  {
    var next := Reached(defs, names);
    if next != names {
      GrowingIsBounded(defs.Keys, names, next);
      ClosureIsClosed(defs, next);
    }
  }

  // What a reference under a `not`, an `if` or a `oneOf` branch reaches is
  // the same in a root and in the root after an edit outside those entries.
  lemma {:fuel Hidden, 0} {:fuel Refs, 0} FrozenIsUnchanged(root: Root, root': Root)
    requires Resolves(root) && root.defs.Keys == root'.defs.Keys
    requires forall e | e in root.defs && e in Frozen(root) :: root.defs[e] == root'.defs[e]
    ensures Frozen(root) <= Unchanged(root, root')
    ensures Hidden(root.schema) <= Frozen(root)
    ensures forall e | e in root.defs :: Hidden(root.defs[e]) <= Frozen(root)
  {
    var seeds := HiddenOfRoot(root) * root.defs.Keys;
    var frozen := Frozen(root);
    ClosureIsClosed(root.defs, seeds);
    HiddenAreRefs(root.schema);
    forall e | e in root.defs
      ensures Hidden(root.defs[e]) <= frozen
    {
      HiddenAreRefs(root.defs[e]);
      forall name | name in Hidden(root.defs[e]) ensures name in frozen {
        assert name in HiddenOfRoot(root);
      }
    }
    forall e | e in frozen
      ensures Refs(root.defs[e], false) <= frozen
    {
      forall name | name in Refs(root.defs[e], false) ensures name in frozen {
        assert name in Reached(root.defs, frozen);
      }
    }
    assert Shared(root, root', frozen);
    StableIsLargest(root, root', root.defs.Keys * root'.defs.Keys, frozen);
  }

  lemma SumOfDefsAgrees(defs: map<string, Schema>, defs': map<string, Schema>, names: set<string>)
    requires names <= defs.Keys && names <= defs'.Keys
    requires forall x | x in names :: defs[x] == defs'[x]
    ensures SumOfDefs(defs, names) == SumOfDefs(defs', names)
    decreases |names|
  {
    if names != {} {
      SumOfDefsAgrees(defs, defs', names - {Pick(names)});
    }
  }

  lemma CountOfDefsAfterUpdate(defs: map<string, Schema>, e: string, s: Schema)
    requires e in defs
    ensures CountOfDefs(defs[e := s]) + Count(defs[e]) == CountOfDefs(defs) + Count(s)
  {
    var defs' := defs[e := s];
    assert defs'.Keys == defs.Keys;
    SumOfDefsSplit(defs, defs.Keys, e);
    SumOfDefsSplit(defs', defs.Keys, e);
    SumOfDefsAgrees(defs, defs', defs.Keys - {e});
  }

  // Kernel theorem K4, first part (Requirement 37.4): a removal at a
  // Monotone_Position is accepted by the Widening check and lowers the
  // Removable_Keyword count.
  lemma {:fuel Hidden, 0} {:fuel Refs, 0} RemovalProgress(root: Root, p: Pointer)
    requires Resolves(root)
    requires RemoveAt(root, p).Removed? && IsMonotone(root, p)
    ensures Widens(root, RemoveAt(root, p).root)
    ensures KeywordCount(RemoveAt(root, p).root) < KeywordCount(root)
  {
    var root' := RemoveAt(root, p).root;
    var st := Unchanged(root, root');
    FrozenIsUnchanged(root, root');
    if |p| >= 2 && p[0] == "$defs" {
      var e := p[1];
      RemoveInProgress(st, root.defs[e], p[2..]);
      CountOfDefsAfterUpdate(root.defs, e, root'.defs[e]);
      WalkIsReflexive(st, root.schema);
      forall x | x in root.defs && x in root'.defs
        ensures Walk(st, root.defs[x], root'.defs[x])
      {
        if x != e { WalkIsReflexive(st, root.defs[x]); }
      }
    } else {
      RemoveInProgress(st, root.schema, p);
      forall x | x in root.defs && x in root'.defs
        ensures Walk(st, root.defs[x], root'.defs[x])
      {
        WalkIsReflexive(st, root.defs[x]);
      }
    }
  }

  // A schema object that counts zero holds no Removable_Keyword.
  ghost predicate HoldsNoRemovable(k: Keywords)
  {
    && k.type_.None?
    && k.enum.None?
    && k.const_.None?
    && k.format.None?
    && k.pattern.None?
    && k.minimum.None?
    && k.maximum.None?
    && k.exclusiveMinimum.None?
    && k.exclusiveMaximum.None?
    && k.minLength.None?
    && k.maxLength.None?
    && k.minItems.None?
    && k.maxItems.None?
    && k.minProperties.None?
    && k.maxProperties.None?
    && k.uniqueItems.None?
    && k.ref.None?
    && k.additionalProperties.None?
    && k.propertyNames.None?
    && k.items.None?
    && k.contains.None?
    && k.not.None?
    && k.if_.None?
    && k.then_.None?
    && k.else_.None?
    && k.anyOf.NoSchemas? && k.oneOf.NoSchemas? && k.allOf.NoSchemas?
    && RequiredCount(k.required) == 0 && DependentOptCount(k.dependentRequired) == 0
  }

  lemma NothingRemovable(k: Keywords)
    requires PlainCount(k) + ApplicatorCount(k) == 0
    ensures HoldsNoRemovable(k)
  {
    OneValue(k.type_);
    OneValue(k.enum);
    OneValue(k.const_);
    OneValue(k.format);
    OneValue(k.pattern);
    OneValue(k.minimum);
    OneValue(k.maximum);
    OneValue(k.exclusiveMinimum);
    OneValue(k.exclusiveMaximum);
    OneValue(k.minLength);
    OneValue(k.maxLength);
    OneValue(k.minItems);
    OneValue(k.maxItems);
    OneValue(k.minProperties);
    OneValue(k.maxProperties);
    OneValue(k.uniqueItems);
    OneValue(k.ref);
    OneValue(k.additionalProperties);
    OneValue(k.propertyNames);
    OneValue(k.items);
    OneValue(k.contains);
    OneValue(k.not);
    OneValue(k.then_);
    OneValue(k.else_);
    OneListValue(k.anyOf); OneListValue(k.oneOf); OneListValue(k.allOf);
  }

  // A schema that counts zero accepts every value: it holds only
  // `properties`, `patternProperties` and `prefixItems` over subschemas that
  // count zero.
  lemma {:fuel PlainCount, 0} {:fuel ApplicatorCount, 0} ZeroHolds(root: Root, ranks: map<string, nat>, rank: nat, s: Schema, v: Json, o: Oracles)
    requires Evaluable(root, ranks, rank, s) && Count(s) == 0
    ensures Holds(root, ranks, rank, s, v, o)
    decreases s
  {
    if s.Node? {
      var k := s.keywords;
      var top := RootRank(root);
      CountOfNode(s);
      NothingRemovable(k);
      ChildrenWithinRank(root, ranks, s, rank);
      if k.dependentRequired.Some? {
        forall d | 0 <= d < |k.dependentRequired.value| ensures k.dependentRequired.value[d].1 == [] {
          DependentCountIsZero(k.dependentRequired.value, d);
        }
      }
      assert ValueKeywordsHold(k, v, o);
      assert SameKeywordsHold(root, ranks, rank, s, v, o);
      if v.Arr? && k.prefixItems.Schemas? {
        forall i | 0 <= i < |k.prefixItems.value| && i < |v.items|
          ensures Holds(root, ranks, top, k.prefixItems.value[i], v.items[i], o)
        {
          TotalIsZero(k.prefixItems.value, i);
          ZeroHolds(root, ranks, top, k.prefixItems.value[i], v.items[i], o);
        }
      }
      assert ArrayKeywordsHold(root, ranks, rank, s, v, o);
      if v.Obj? && k.properties.Properties? {
        forall m, j | 0 <= m < |v.members| && 0 <= j < |k.properties.value|
          ensures Holds(root, ranks, top, k.properties.value[j].1, v.members[m].1, o)
        {
          TotalOfEntriesIsZero(k.properties.value, j);
          ZeroHolds(root, ranks, top, k.properties.value[j].1, v.members[m].1, o);
        }
      }
      if v.Obj? && k.patternProperties.Patterns? {
        forall m, j | 0 <= m < |v.members| && 0 <= j < |k.patternProperties.value|
          ensures Holds(root, ranks, top, k.patternProperties.value[j].1, v.members[m].1, o)
        {
          TotalOfEntriesIsZero(k.patternProperties.value, j);
          ZeroHolds(root, ranks, top, k.patternProperties.value[j].1, v.members[m].1, o);
        }
      }
      assert ObjectKeywordsHold(root, ranks, rank, s, v, o);
      GroupsGiveHolds(root, ranks, rank, s, v, o);
    }
  }

  // Kernel theorem K4, second part (Requirement 37.4): a root whose
  // Removable_Keyword count is zero accepts every value.
  lemma EmptyAcceptsAll(root: Root, v: Json, o: Oracles)
    requires Guarded(root) && KeywordCount(root) == 0
    ensures Valid.Valid(root, v, o)
  {
    RootIsWithinRank(root, Ranks(root));
    ZeroHolds(root, Ranks(root), RootRank(root), root.schema, v, o);
  }

  // A run of removals: each root is the one before it without one
  // Removable_Keyword at a Monotone_Position.
  ghost predicate IsRemovalRun(roots: seq<Root>, pointers: seq<Pointer>)
  {
    && |roots| == |pointers| + 1
    && forall i | 0 <= i < |pointers| ::
         Resolves(roots[i]) && IsMonotone(roots[i], pointers[i]) && RemoveAt(roots[i], pointers[i]) == Removed(roots[i + 1])
  }

  // The removal loop ends: a run is no longer than the count it starts from.
  lemma RemovalRunIsBounded(roots: seq<Root>, pointers: seq<Pointer>)
    requires IsRemovalRun(roots, pointers)
    ensures |pointers| + KeywordCount(roots[|pointers|]) <= KeywordCount(roots[0])
    decreases |pointers|
  {
    if pointers != [] {
      var n := |pointers| - 1;
      assert Resolves(roots[n]) && IsMonotone(roots[n], pointers[n]) && RemoveAt(roots[n], pointers[n]) == Removed(roots[n + 1]);
      RemovalProgress(roots[n], pointers[n]);
      assert IsRemovalRun(roots[..n + 1], pointers[..n]);
      RemovalRunIsBounded(roots[..n + 1], pointers[..n]);
    }
  }

  // ---------------------------------------------------------------------
  // The changes of criterion 36.6, one lemma each
  // ---------------------------------------------------------------------
  //
  // Each lemma below says the walk accepts one listed change at a schema
  // object. `LiftsWalk` accepts any number of them at one schema object and
  // in its subschemas; `RuleAtRoot` and `RuleAtEntry` carry a change of the
  // walk to the roots; and changes at different positions compose by
  // `WalkIsTransitive` and `WidensIsTransitive`. Removing a Removable_Keyword
  // is `RemovalProgress`, and equal roots are `WidensIsReflexive`.

  // A larger set of unchanged entries accepts what a smaller one does.
  lemma WalkGrows(a: set<string>, t: set<string>, s: Schema, s': Schema)
    requires a <= t && Hidden(s) <= t && Walk(a, s, s')
    ensures Walk(t, s, s')
  {
    WalkIsReflexive(t, s);
    WalkIsTransitive(t, a, t, s, s, s');
  }

  // A change of the root schema that the walk accepts.
  lemma {:fuel Hidden, 0} {:fuel Refs, 0} RuleAtRoot(root: Root, s': Schema)
    requires Resolves(root) && Walk(Frozen(root), root.schema, s')
    ensures Widens(root, Root(s', root.defs))
  {
    var root' := Root(s', root.defs);
    var st := Unchanged(root, root');
    FrozenIsUnchanged(root, root');
    WalkGrows(Frozen(root), st, root.schema, s');
    forall x | x in root.defs
      ensures Walk(st, root.defs[x], root'.defs[x])
    {
      WalkIsReflexive(st, root.defs[x]);
    }
  }

  // A change of an entry at a Monotone_Position that the walk accepts.
  lemma {:fuel Hidden, 0} {:fuel Refs, 0} RuleAtEntry(root: Root, e: string, s': Schema)
    requires Resolves(root) && e in root.defs && e !in Frozen(root)
    requires Walk(Frozen(root), root.defs[e], s')
    ensures Widens(root, Root(root.schema, root.defs[e := s']))
  {
    var root' := Root(root.schema, root.defs[e := s']);
    var st := Unchanged(root, root');
    FrozenIsUnchanged(root, root');
    WalkIsReflexive(st, root.schema);
    forall x | x in root.defs
      ensures Walk(st, root.defs[x], root'.defs[x])
    {
      if x == e { WalkGrows(Frozen(root), st, root.defs[e], s'); }
      else { WalkIsReflexive(st, root.defs[x]); }
    }
  }

  // A change inside one subschema at a Monotone_Position.
  lemma {:fuel Hidden, 0} {:fuel Refs, 0} {:fuel Walk, 0} RuleSubschema(st: set<string>, s: Schema, slot: Slot, c: Schema)
    requires s.Node? && Hidden(s) <= st && HasSlot(s.keywords, slot) && MonotoneSlot(slot)
    requires Walk(st, Child(s.keywords, slot), c)
    ensures Walk(st, s, Node(WithChild(s.keywords, slot, c)))
  {
    SlotLifts(st, s, slot, c);
    LiftsWalk(st, s, Node(WithChild(s.keywords, slot, c)));
  }

  // A `false` subschema replaced by any schema, and any subschema replaced
  // by `true`.
  lemma RuleFalseReplaced(st: set<string>, s: Schema, s': Schema)
    ensures Walk(st, False, s') && Walk(st, s, True)
  {
  }

  // `k'` is `k` apart from the keywords that hold no subschema.
  ghost predicate SameSubschemas(k: Keywords, k': Keywords)
  {
    k' == k.(type_ := k'.type_, enum := k'.enum, const_ := k'.const_,
             minimum := k'.minimum, maximum := k'.maximum,
             exclusiveMinimum := k'.exclusiveMinimum, exclusiveMaximum := k'.exclusiveMaximum,
             minLength := k'.minLength, maxLength := k'.maxLength, minItems := k'.minItems, maxItems := k'.maxItems,
             minProperties := k'.minProperties, maxProperties := k'.maxProperties,
             required := k'.required, dependentRequired := k'.dependentRequired)
  }

  // Keywords that hold no subschema made no stronger: a type added to
  // `type`, a value added to `enum`, `const` replaced by an `enum` that
  // holds it, a bound loosened, an entry of `required` or of a
  // `dependentRequired` list removed.
  lemma {:fuel Hidden, 0} {:fuel Refs, 0} {:fuel Walk, 0} {:fuel PlainOk, 0} RulePlain(st: set<string>, s: Schema, k': Keywords)
    requires s.Node? && Hidden(s) <= st && PlainOk(s.keywords, k') && SameSubschemas(s.keywords, k')
    ensures Walk(st, s, Node(k'))
  {
    var k := s.keywords;
    SelfLifts(st, s);
    assert AllOfOk(st, k, s);
    assert AllOfOk(st, k, Node(k'));
    LiftsWalk(st, s, Node(k'));
  }

  lemma RuleTypeAdded(k: Keywords, name: string)
    requires k.type_.Some?
    ensures PlainOk(k, k.(type_ := Some(k.type_.value + [name])))
  {
    PlainIsReflexive(k);
    var after := k.type_.value + [name];
    forall i | 0 <= i < |k.type_.value| ensures k.type_.value[i] in after { assert after[i] == k.type_.value[i]; }
  }

  lemma RuleEnumAdded(k: Keywords, value: Json)
    requires k.enum.Some?
    ensures PlainOk(k, k.(enum := Some(k.enum.value + [value])))
  {
    PlainIsReflexive(k);
    var after := k.enum.value + [value];
    forall i | 0 <= i < |k.enum.value| ensures k.enum.value[i] in after { assert after[i] == k.enum.value[i]; }
  }

  lemma RuleConstToEnum(k: Keywords, values: seq<Json>)
    requires k.const_.Some? && k.const_.value in values
    ensures PlainOk(k, k.(const_ := None, enum := Some(values)))
  {
    PlainIsReflexive(k);
  }

  lemma RuleBoundsLoosened(k: Keywords, k': Keywords)
    requires k' == k.(minimum := k'.minimum, maximum := k'.maximum, minLength := k'.minLength, maxLength := k'.maxLength,
                      minItems := k'.minItems, maxItems := k'.maxItems,
                      minProperties := k'.minProperties, maxProperties := k'.maxProperties)
    requires LowerOk(k.minimum, k'.minimum) && UpperOk(k.maximum, k'.maximum)
    requires LowerCountOk(k.minLength, k'.minLength) && UpperCountOk(k.maxLength, k'.maxLength)
    requires LowerCountOk(k.minItems, k'.minItems) && UpperCountOk(k.maxItems, k'.maxItems)
    requires LowerCountOk(k.minProperties, k'.minProperties) && UpperCountOk(k.maxProperties, k'.maxProperties)
    ensures PlainOk(k, k')
  {
    ListKeywordsKept(k, k');
    PlainIsReflexive(k);
  }

  // The keywords that hold no subschema are as they were.
  lemma {:fuel TypeOk, 0} {:fuel EnumOk, 0} {:fuel RequiredOk, 0} {:fuel DependentOk, 0} PlainKept(k: Keywords, k': Keywords)
    requires k' == k.(anyOf := k'.anyOf, oneOf := k'.oneOf, allOf := k'.allOf,
                      properties := k'.properties, prefixItems := k'.prefixItems)
    ensures PlainOk(k, k')
  {
    ListKeywordsKept(k, k');
  }

  // The members of a list at a Monotone_Position are walked to themselves.
  lemma {:fuel Hidden, 0} {:fuel Refs, 0} {:fuel Walk, 0} MembersAreReflexive(st: set<string>, s: Schema)
    requires s.Node? && Hidden(s) <= st
    ensures forall i | 0 <= i < |Listed(s.keywords.anyOf)| :: Walk(st, Listed(s.keywords.anyOf)[i], Listed(s.keywords.anyOf)[i])
    ensures forall i | 0 <= i < |Listed(s.keywords.oneOf)| :: Walk(st, Listed(s.keywords.oneOf)[i], Listed(s.keywords.oneOf)[i])
  {
    var k := s.keywords;
    HiddenChildrenWithin(st, s);
    forall i | 0 <= i < |Listed(k.anyOf)| ensures Walk(st, Listed(k.anyOf)[i], Listed(k.anyOf)[i]) {
      WalkIsReflexive(st, Listed(k.anyOf)[i]);
    }
    forall i | 0 <= i < |Listed(k.oneOf)| ensures Walk(st, Listed(k.oneOf)[i], Listed(k.oneOf)[i]) {
      HiddenAreRefs(Listed(k.oneOf)[i]);
      WalkIsReflexive(st, Listed(k.oneOf)[i]);
    }
  }

  // A branch added to `anyOf`.
  lemma {:fuel Hidden, 0} {:fuel Refs, 0} {:fuel Walk, 0} {:fuel PlainOk, 0} RuleAnyOfBranchAdded(st: set<string>, s: Schema, branch: Schema)
    requires s.Node? && Hidden(s) <= st && s.keywords.anyOf.Schemas?
    ensures Walk(st, s, Node(s.keywords.(anyOf := Schemas(s.keywords.anyOf.value + [branch]))))
  {
    var k := s.keywords;
    var k' := k.(anyOf := Schemas(k.anyOf.value + [branch]));
    SelfLifts(st, s);
    MembersAreReflexive(st, s);
    assert Listed(k.anyOf) == k.anyOf.value;
    assert StartLifts(st, k.anyOf.value, k'.anyOf.value);
    PlainKept(k, k');
    assert AllOfOk(st, k, s);
    assert AllOfOk(st, k, Node(k'));
    LiftsWalk(st, s, Node(k'));
  }

  // `oneOf` converted to `anyOf` over the same branches, in place.
  lemma {:fuel Hidden, 0} {:fuel Refs, 0} {:fuel Walk, 0} {:fuel PlainOk, 0} RuleOneOfToAnyOf(st: set<string>, s: Schema)
    requires s.Node? && Hidden(s) <= st && s.keywords.oneOf.Schemas?
    ensures Walk(st, s, Node(s.keywords.(oneOf := NoSchemas, anyOf := s.keywords.oneOf)))
  {
    var k := s.keywords;
    var k' := k.(oneOf := NoSchemas, anyOf := k.oneOf);
    SelfLifts(st, s);
    MembersAreReflexive(st, s);
    assert Listed(k.oneOf) == k.oneOf.value;
    assert StartLifts(st, k.oneOf.value, k'.anyOf.value);
    PlainKept(k, k');
    assert AllOfOk(st, k, s);
    assert AllOfOk(st, k, Node(k'));
    LiftsWalk(st, s, Node(k'));
  }

  // A schema object that holds only `anyOf`, over branches the old `oneOf`
  // walks to, is walked from the old schema object.
  lemma {:fuel Walk, 0} OnlyAnyOf(st: set<string>, k: Keywords, branches: seq<Schema>)
    requires k.oneOf.Schemas? && StartLifts(st, k.oneOf.value, branches)
    ensures Walk(st, Node(k), Node(EmptyKeywords.(anyOf := Schemas(branches))))
  {
    var s' := Node(EmptyKeywords.(anyOf := Schemas(branches)));
    var k' := s'.keywords;
    assert k' == EmptyKeywords.(anyOf := Schemas(branches));
    assert k'.if_.None? && k'.allOf.NoSchemas? && k'.propertyNames.None? && k'.contains.None? && k'.items.None?;
    assert k'.prefixItems.NoSchemas? && k'.properties.NoProperties? && k'.patternProperties.NoPatterns?;
    assert k'.additionalProperties.None? && k'.not.None? && k'.oneOf.NoSchemas?;
    assert PrefixWidens(st, s', k.oneOf.value, branches);
    assert PlainOk(k, s'.keywords);
    assert NegationsOk(st, k, s'.keywords);
    assert ThenOk(st, k, s');
    assert ElseOk(st, k, s');
    assert AnyOfOk(st, k, s');
    assert AllOfOk(st, k, s');
    assert PropertyNamesOk(st, k, s');
    assert ContainsOk(st, k, s');
    assert ItemsOk(st, k, s');
    assert PrefixOk(st, k, s');
    assert PropertiesOk(st, k, s');
    assert PatternsOk(st, k, s');
    assert AdditionalOk(st, k, s');
    assert WalkNode(st, k, s');
    WalkOfNode(st, k, s');
  }

  // `oneOf` converted to `anyOf` as a new `allOf` entry that holds the
  // branches, beside an `anyOf` that stays.
  lemma {:fuel Hidden, 0} {:fuel Refs, 0} {:fuel Walk, 0} {:fuel PlainOk, 0} RuleOneOfToAllOfEntry(st: set<string>, s: Schema)
    requires s.Node? && Hidden(s) <= st && s.keywords.oneOf.Schemas?
    ensures Walk(st, s, Node(s.keywords.(
                               oneOf := NoSchemas,
                               allOf := Schemas(Listed(s.keywords.allOf) + [Node(EmptyKeywords.(anyOf := s.keywords.oneOf))]))))
  {
    var k := s.keywords;
    var entry := Node(EmptyKeywords.(anyOf := k.oneOf));
    var k' := k.(oneOf := NoSchemas, allOf := Schemas(Listed(k.allOf) + [entry]));
    SelfLifts(st, s);
    MembersAreReflexive(st, s);
    assert Listed(k.oneOf) == k.oneOf.value;
    assert StartLifts(st, k.oneOf.value, k.oneOf.value);
    OnlyAnyOf(st, k, k.oneOf.value);
    PlainKept(k, k');
    assert AllOfOk(st, k, s);
    forall j | 0 <= j < |k'.allOf.value|
      ensures (j < |Listed(k.allOf)| && Walk(st, Listed(k.allOf)[j], k'.allOf.value[j]))
              || Walk(st, Node(k), k'.allOf.value[j])
    {
      if j < |Listed(k.allOf)| {
        assert k'.allOf.value[j] == k.allOf.value[j] && Listed(k.allOf)[j] == k.allOf.value[j];
      } else {
        assert k'.allOf.value[j] == entry;
      }
    }
    assert AllOfOk(st, k, Node(k'));
    LiftsWalk(st, s, Node(k'));
  }

  // A property added under `properties`, when `additionalProperties` and
  // every `patternProperties` subschema walk to the added subschema.
  lemma {:fuel Hidden, 0} {:fuel Refs, 0} {:fuel Walk, 0} {:fuel PlainOk, 0} RulePropertyAdded(st: set<string>, s: Schema, name: string, c: Schema)
    requires s.Node? && Hidden(s) <= st && AddedPropertyOk(st, s.keywords, (name, c))
    ensures Walk(st, s, Node(s.keywords.(properties := Properties(Entries(s.keywords.properties) + [(name, c)]))))
  {
    var k := s.keywords;
    var k' := k.(properties := Properties(Entries(k.properties) + [(name, c)]));
    SelfLifts(st, s);
    PlainKept(k, k');
    assert AllOfOk(st, k, s);
    assert AllOfOk(st, k, Node(k'));
    var before, after := Entries(k.properties), Entries(k'.properties);
    assert after == before + [(name, c)];
    assert EntriesLift(st, before, after);
    LiftsWalk(st, s, Node(k'));
  }

  // `prefixItems` extended by a subschema the old `items` walks to.
  lemma {:fuel Hidden, 0} {:fuel Refs, 0} {:fuel Walk, 0} {:fuel PlainOk, 0} RulePrefixExtended(st: set<string>, s: Schema, c: Schema)
    requires s.Node? && Hidden(s) <= st && Walk(st, Sub(s.keywords.items), c)
    ensures Walk(st, s, Node(s.keywords.(prefixItems := Schemas(Listed(s.keywords.prefixItems) + [c]))))
  {
    var k := s.keywords;
    var k' := k.(prefixItems := Schemas(Listed(k.prefixItems) + [c]));
    SelfLifts(st, s);
    PlainKept(k, k');
    assert AllOfOk(st, k, s);
    assert AllOfOk(st, k, Node(k'));
    var x, x' := Listed(k.prefixItems), Listed(k'.prefixItems);
    assert x' == x + [c];
    assert StartLifts(st, x, x');
    assert PrefixLifts(st, k, k');
    LiftsWalk(st, s, Node(k'));
  }

  // ---------------------------------------------------------------------
  // Examples
  // ---------------------------------------------------------------------

  // A root with no `$defs` entry.
  function Lone(s: Schema): Root
  {
    Root(s, map[])
  }

  // Without entries the check is the walk of the root schemas.
  lemma WidensOfLone(s: Schema, s': Schema)
    ensures Widens(Lone(s), Lone(s')) <==> Walk({}, s, s')
  {
    var none: set<string> := {};
    assert Lone(s).defs.Keys * Lone(s').defs.Keys == none;
    assert Keep(Lone(s), Lone(s'), none) == none;
  }

  const AtLeastFive: Schema := Node(EmptyKeywords.(minimum := Some(5.0)))
  const AtLeastThree: Schema := Node(EmptyKeywords.(minimum := Some(3.0)))
  const AtMostZero: Schema := Node(EmptyKeywords.(maximum := Some(0.0)))

  lemma ExampleEqualRootsWiden()
    ensures Widens(Lone(AtLeastFive), Lone(AtLeastFive))
  {
    assert Resolves(Lone(AtLeastFive));
    WidensIsReflexive(Lone(AtLeastFive));
  }

  lemma ExampleRemovedMaxLengthWidens()
    ensures Widens(Lone(Node(EmptyKeywords.(maxLength := Some(5)))), Lone(Node(EmptyKeywords)))
  {
    WidensOfLone(Node(EmptyKeywords.(maxLength := Some(5))), Node(EmptyKeywords));
  }

  lemma ExampleLoweredMinimumWidens()
    ensures Widens(Lone(AtLeastFive), Lone(AtLeastThree))
    ensures !Widens(Lone(AtLeastThree), Lone(AtLeastFive))
  {
    WidensOfLone(AtLeastFive, AtLeastThree);
    WidensOfLone(AtLeastThree, AtLeastFive);
    assert !LowerOk(AtLeastThree.keywords.minimum, AtLeastFive.keywords.minimum);
  }

  lemma ExampleAddedTypeWidens()
    ensures Widens(Lone(Node(EmptyKeywords.(type_ := Some(["string"])))),
                   Lone(Node(EmptyKeywords.(type_ := Some(["string", "null"])))))
  {
    var s, s' := Node(EmptyKeywords.(type_ := Some(["string"]))), Node(EmptyKeywords.(type_ := Some(["string", "null"])));
    WidensOfLone(s, s');
    assert ["string", "null"][0] == "string";
    assert Subset(["string"], ["string", "null"]);
  }

  // Under `not` a weaker subschema accepts less: the check answers no.
  lemma ExampleLoweredMinimumInsideNotIsRefused()
    ensures !Widens(Lone(Node(EmptyKeywords.(not := Some(AtLeastFive)))), Lone(Node(EmptyKeywords.(not := Some(AtLeastThree)))))
  {
    var s, s' := Node(EmptyKeywords.(not := Some(AtLeastFive))), Node(EmptyKeywords.(not := Some(AtLeastThree)));
    WidensOfLone(s, s');
    assert AtLeastFive != AtLeastThree;
    assert !NegationsOk({}, s.keywords, s'.keywords);
  }

  lemma ExampleConstToEnum()
    ensures Widens(Lone(Node(EmptyKeywords.(const_ := Some(Num(1.0))))),
                   Lone(Node(EmptyKeywords.(enum := Some([Num(1.0), Num(2.0)])))))
    ensures !Widens(Lone(Node(EmptyKeywords.(const_ := Some(Num(1.0))))),
                    Lone(Node(EmptyKeywords.(enum := Some([Num(2.0)])))))
  {
    var s := Node(EmptyKeywords.(const_ := Some(Num(1.0))));
    var yes, no := Node(EmptyKeywords.(enum := Some([Num(1.0), Num(2.0)]))), Node(EmptyKeywords.(enum := Some([Num(2.0)])));
    WidensOfLone(s, yes);
    WidensOfLone(s, no);
    assert [Num(1.0), Num(2.0)][0] == Num(1.0);
    assert EnumOk(s.keywords, yes.keywords);
    assert !EnumOk(s.keywords, no.keywords);
  }

  lemma ExampleFalseReplaced()
    ensures Widens(Lone(Node(EmptyKeywords.(items := Some(False)))), Lone(Node(EmptyKeywords.(items := Some(AtLeastFive)))))
  {
    WidensOfLone(Node(EmptyKeywords.(items := Some(False))), Node(EmptyKeywords.(items := Some(AtLeastFive))));
  }

  lemma NothingIsHiddenInABound(s: Schema)
    requires s == AtLeastFive || s == AtLeastThree || s == AtMostZero
    ensures Hidden(s) == {} && Walk({}, s, s)
  {
    WalkIsReflexive({}, s);
  }

  lemma ExampleOneOfToAnyOf()
    ensures Widens(Lone(Node(EmptyKeywords.(oneOf := Schemas([AtLeastFive, AtMostZero])))),
                   Lone(Node(EmptyKeywords.(anyOf := Schemas([AtLeastFive, AtMostZero])))))
  {
    var s, s' := Node(EmptyKeywords.(oneOf := Schemas([AtLeastFive, AtMostZero]))),
                 Node(EmptyKeywords.(anyOf := Schemas([AtLeastFive, AtMostZero])));
    WidensOfLone(s, s');
    NothingIsHiddenInABound(AtLeastFive);
    NothingIsHiddenInABound(AtMostZero);
    assert PrefixWidens({}, s', s.keywords.oneOf.value, s'.keywords.anyOf.value);
    assert PlainOk(s.keywords, s'.keywords);
    assert NegationsOk({}, s.keywords, s'.keywords);
    assert ThenOk({}, s.keywords, s');
    assert ElseOk({}, s.keywords, s');
    assert AnyOfOk({}, s.keywords, s');
    assert AllOfOk({}, s.keywords, s');
    assert PropertyNamesOk({}, s.keywords, s');
    assert ContainsOk({}, s.keywords, s');
    assert ItemsOk({}, s.keywords, s');
    assert PrefixOk({}, s.keywords, s');
    assert PropertiesOk({}, s.keywords, s');
    assert PatternsOk({}, s.keywords, s');
    assert AdditionalOk({}, s.keywords, s');
  }

  lemma ExampleOneOfToAnyOfInsideNotIsRefused()
    ensures !Widens(Lone(Node(EmptyKeywords.(not := Some(Node(EmptyKeywords.(oneOf := Schemas([AtLeastFive, AtMostZero]))))))),
                    Lone(Node(EmptyKeywords.(not := Some(Node(EmptyKeywords.(anyOf := Schemas([AtLeastFive, AtMostZero]))))))))
  {
    var a := Node(EmptyKeywords.(oneOf := Schemas([AtLeastFive, AtMostZero])));
    var b := Node(EmptyKeywords.(anyOf := Schemas([AtLeastFive, AtMostZero])));
    var s, s' := Node(EmptyKeywords.(not := Some(a))), Node(EmptyKeywords.(not := Some(b)));
    WidensOfLone(s, s');
    assert a.keywords.oneOf != b.keywords.oneOf;
    assert !NegationsOk({}, s.keywords, s'.keywords);
  }

  lemma ExampleAnyOfBranchAdded()
    ensures Widens(Lone(Node(EmptyKeywords.(anyOf := Schemas([AtLeastFive])))),
                   Lone(Node(EmptyKeywords.(anyOf := Schemas([AtLeastFive, AtMostZero])))))
  {
    var s, s' := Node(EmptyKeywords.(anyOf := Schemas([AtLeastFive]))), Node(EmptyKeywords.(anyOf := Schemas([AtLeastFive, AtMostZero])));
    WidensOfLone(s, s');
    NothingIsHiddenInABound(AtLeastFive);
    assert PrefixWidens({}, s', s.keywords.anyOf.value, s'.keywords.anyOf.value);
    assert PlainOk(s.keywords, s'.keywords);
    assert NegationsOk({}, s.keywords, s'.keywords);
    assert ThenOk({}, s.keywords, s');
    assert ElseOk({}, s.keywords, s');
    assert AnyOfOk({}, s.keywords, s');
    assert AllOfOk({}, s.keywords, s');
    assert PropertyNamesOk({}, s.keywords, s');
    assert ContainsOk({}, s.keywords, s');
    assert ItemsOk({}, s.keywords, s');
    assert PrefixOk({}, s.keywords, s');
    assert PropertiesOk({}, s.keywords, s');
    assert PatternsOk({}, s.keywords, s');
    assert AdditionalOk({}, s.keywords, s');
  }

  lemma ExampleOneOfToAllOfEntry()
    ensures Widens(Lone(Node(EmptyKeywords.(anyOf := Schemas([True]), oneOf := Schemas([AtLeastFive, AtMostZero])))),
                   Lone(Node(EmptyKeywords.(anyOf := Schemas([True]),
                                            allOf := Schemas([Node(EmptyKeywords.(anyOf := Schemas([AtLeastFive, AtMostZero])))])))))
  {
    var k := EmptyKeywords.(anyOf := Schemas([True]), oneOf := Schemas([AtLeastFive, AtMostZero]));
    var entry := Node(EmptyKeywords.(anyOf := Schemas([AtLeastFive, AtMostZero])));
    var s' := Node(EmptyKeywords.(anyOf := Schemas([True]), allOf := Schemas([entry])));
    WidensOfLone(Node(k), s');
    NothingIsHiddenInABound(AtLeastFive);
    NothingIsHiddenInABound(AtMostZero);
    assert StartLifts({}, k.oneOf.value, [AtLeastFive, AtMostZero]);
    OnlyAnyOf({}, k, [AtLeastFive, AtMostZero]);
    assert s'.keywords.allOf.value[0] == entry;
    assert AllOfOk({}, k, s');
    assert PrefixWidens({}, s', k.anyOf.value, s'.keywords.anyOf.value);
    assert PlainOk(k, s'.keywords);
    assert NegationsOk({}, k, s'.keywords);
    assert ThenOk({}, k, s');
    assert ElseOk({}, k, s');
    assert AnyOfOk({}, k, s');
    assert AllOfOk({}, k, s');
    assert PropertyNamesOk({}, k, s');
    assert ContainsOk({}, k, s');
    assert ItemsOk({}, k, s');
    assert PrefixOk({}, k, s');
    assert PropertiesOk({}, k, s');
    assert PatternsOk({}, k, s');
    assert AdditionalOk({}, k, s');
  }

  // A property is added where `additionalProperties` said the same of it;
  // one that asks for something else of its members is refused. Beside
  // `additionalProperties: false` any property may be added: no object with
  // that member was accepted before.
  lemma ExamplePropertyAdded()
    ensures Widens(Lone(Node(EmptyKeywords.(additionalProperties := Some(AtLeastFive)))),
                   Lone(Node(EmptyKeywords.(additionalProperties := Some(AtLeastFive), properties := Properties([("a", AtLeastFive)])))))
    ensures !Widens(Lone(Node(EmptyKeywords.(additionalProperties := Some(AtLeastFive)))),
                    Lone(Node(EmptyKeywords.(additionalProperties := Some(AtLeastFive), properties := Properties([("a", AtMostZero)])))))
    ensures Widens(Lone(Node(EmptyKeywords.(additionalProperties := Some(False)))),
                   Lone(Node(EmptyKeywords.(additionalProperties := Some(False), properties := Properties([("a", AtMostZero)])))))
  {
    var k := EmptyKeywords.(additionalProperties := Some(AtLeastFive));
    var yes := Node(k.(properties := Properties([("a", AtLeastFive)])));
    var no := Node(k.(properties := Properties([("a", AtMostZero)])));
    WidensOfLone(Node(k), yes);
    WidensOfLone(Node(k), no);
    NothingIsHiddenInABound(AtLeastFive);
    assert Entries(k.properties) == [] && PatternEntries(k.patternProperties) == [];
    assert !NamedByProperties(k, "a");
    assert yes.keywords.properties.value[0] == ("a", AtLeastFive);
    assert PlainOk(k, yes.keywords);
    assert NegationsOk({}, k, yes.keywords);
    assert ThenOk({}, k, yes);
    assert ElseOk({}, k, yes);
    assert AnyOfOk({}, k, yes);
    assert AllOfOk({}, k, yes);
    assert PropertyNamesOk({}, k, yes);
    assert ContainsOk({}, k, yes);
    assert ItemsOk({}, k, yes);
    assert PrefixOk({}, k, yes);
    assert PropertiesOk({}, k, yes);
    assert PatternsOk({}, k, yes);
    assert AdditionalOk({}, k, yes);
    assert !UpperOk(None, Some(0.0));
    assert !Walk({}, AtLeastFive, AtMostZero);
    assert no.keywords.properties.value[0] == ("a", AtMostZero);
    assert !FromProperty({}, k, no, no.keywords.properties.value[0]);
    assert !PropertiesOk({}, k, no);

    var closed := EmptyKeywords.(additionalProperties := Some(False));
    var wider := Node(closed.(properties := Properties([("a", AtMostZero)])));
    WidensOfLone(Node(closed), wider);
    assert Entries(closed.properties) == [] && PatternEntries(closed.patternProperties) == [];
    assert !NamedByProperties(closed, "a");
    assert wider.keywords.properties.value[0] == ("a", AtMostZero);
    assert PlainOk(closed, wider.keywords);
    assert NegationsOk({}, closed, wider.keywords);
    assert ThenOk({}, closed, wider);
    assert ElseOk({}, closed, wider);
    assert AnyOfOk({}, closed, wider);
    assert AllOfOk({}, closed, wider);
    assert PropertyNamesOk({}, closed, wider);
    assert ContainsOk({}, closed, wider);
    assert ItemsOk({}, closed, wider);
    assert PrefixOk({}, closed, wider);
    assert PropertiesOk({}, closed, wider);
    assert PatternsOk({}, closed, wider);
    assert AdditionalOk({}, closed, wider);
  }

  // A property added beside a Pattern whose subschema does not walk to the
  // added one is refused: the Pattern may match the name.
  lemma ExamplePropertyAddedBesideAPatternIsRefused()
    ensures !Widens(Lone(Node(EmptyKeywords.(patternProperties := Patterns([(Opaque("^a"), AtLeastFive)])))),
                    Lone(Node(EmptyKeywords.(patternProperties := Patterns([(Opaque("^a"), AtLeastFive)]),
                                             properties := Properties([("a", AtMostZero)])))))
  {
    var k := EmptyKeywords.(patternProperties := Patterns([(Opaque("^a"), AtLeastFive)]));
    var s' := Node(k.(properties := Properties([("a", AtMostZero)])));
    WidensOfLone(Node(k), s');
    assert !UpperOk(None, Some(0.0));
    assert !Walk({}, AtLeastFive, AtMostZero);
    var patterns := PatternEntries(k.patternProperties);
    assert patterns == [(Opaque("^a"), AtLeastFive)] && Entries(k.properties) == [];
    assert s'.keywords.properties.value[0] == ("a", AtMostZero);
    assert !FromProperty({}, k, s', s'.keywords.properties.value[0]);
    assert !FromPattern({}, k, s', (patterns[0].0, AtMostZero));
    assert !PropertiesOk({}, k, s');
  }

  lemma ExamplePrefixItemsExtended()
    ensures Widens(Lone(Node(EmptyKeywords.(items := Some(AtLeastFive)))),
                   Lone(Node(EmptyKeywords.(items := Some(AtLeastFive), prefixItems := Schemas([AtLeastFive])))))
  {
    var k := EmptyKeywords.(items := Some(AtLeastFive));
    var s' := Node(k.(prefixItems := Schemas([AtLeastFive])));
    WidensOfLone(Node(k), s');
    NothingIsHiddenInABound(AtLeastFive);
    assert PrefixLength(k) == 0 && PrefixLength(s'.keywords) == 1;
    assert PlainOk(k, s'.keywords);
    assert NegationsOk({}, k, s'.keywords);
    assert ThenOk({}, k, s');
    assert ElseOk({}, k, s');
    assert AnyOfOk({}, k, s');
    assert AllOfOk({}, k, s');
    assert PropertyNamesOk({}, k, s');
    assert ContainsOk({}, k, s');
    assert ItemsOk({}, k, s');
    assert PrefixOk({}, k, s');
    assert PropertiesOk({}, k, s');
    assert PatternsOk({}, k, s');
    assert AdditionalOk({}, k, s');
  }

  // A removed property hands its members to `additionalProperties`.
  lemma ExampleRemovedProperty()
    ensures !Widens(Lone(Node(EmptyKeywords.(properties := Properties([("a", AtLeastFive)]), additionalProperties := Some(False)))),
                    Lone(Node(EmptyKeywords.(additionalProperties := Some(False)))))
    ensures Widens(Lone(Node(EmptyKeywords.(properties := Properties([("a", False)]), additionalProperties := Some(False)))),
                   Lone(Node(EmptyKeywords.(additionalProperties := Some(False)))))
  {
    var s' := Node(EmptyKeywords.(additionalProperties := Some(False)));
    var no := EmptyKeywords.(properties := Properties([("a", AtLeastFive)]), additionalProperties := Some(False));
    var yes := EmptyKeywords.(properties := Properties([("a", False)]), additionalProperties := Some(False));
    WidensOfLone(Node(no), s');
    WidensOfLone(Node(yes), s');
    assert Entries(no.properties) == [("a", AtLeastFive)] && Entries(yes.properties) == [("a", False)];
    assert !NamedByProperties(s'.keywords, "a");
    assert !FromProperty({}, no, s', (Entries(no.properties)[0].0, False));
    assert !AdditionalOk({}, no, s');
    assert Entries(yes.properties)[0].0 == "a" && Walk({}, Entries(yes.properties)[0].1, False);
    assert FromProperty({}, yes, s', ("a", False));
    assert PatternEntries(yes.patternProperties) == [];
    assert AdditionalOk({}, yes, s');
  }

  // A position removed from the middle of `prefixItems` moves the later
  // subschemas onto other positions.
  lemma ExamplePrefixItemRemovedFromTheMiddleIsRefused()
    ensures !Widens(Lone(Node(EmptyKeywords.(prefixItems := Schemas([True, AtLeastFive, AtMostZero])))),
                    Lone(Node(EmptyKeywords.(prefixItems := Schemas([True, AtMostZero])))))
  {
    var k := EmptyKeywords.(prefixItems := Schemas([True, AtLeastFive, AtMostZero]));
    var s' := Node(EmptyKeywords.(prefixItems := Schemas([True, AtMostZero])));
    WidensOfLone(Node(k), s');
    assert !UpperOk(None, Some(0.0));
    assert !Walk({}, AtLeastFive, AtMostZero);
    assert PrefixLength(k) == 3 && k.prefixItems.value[1] == AtLeastFive && s'.keywords.prefixItems.value[1] == AtMostZero;
    assert !PrefixOk({}, k, s');
  }

  // An entry may be weakened when it is referred to from Monotone_Positions
  // only, and not when a `not` refers to it.
  lemma ExampleWeakenedEntry()
    ensures Widens(Root(Node(EmptyKeywords.(ref := Some("d"))), map["d" := AtLeastFive]),
                   Root(Node(EmptyKeywords.(ref := Some("d"))), map["d" := AtLeastThree]))
    ensures !Widens(Root(Node(EmptyKeywords.(not := Some(Node(EmptyKeywords.(ref := Some("d")))))), map["d" := AtLeastFive]),
                    Root(Node(EmptyKeywords.(not := Some(Node(EmptyKeywords.(ref := Some("d")))))), map["d" := AtLeastThree]))
  {
    var plain := Node(EmptyKeywords.(ref := Some("d")));
    var negated := Node(EmptyKeywords.(not := Some(plain)));
    var d, d' := map["d" := AtLeastFive], map["d" := AtLeastThree];
    assert AtLeastFive != AtLeastThree;
    forall s | s == plain || s == negated
      ensures Unchanged(Root(s, d), Root(s, d')) == {}
    {
      var r, r' := Root(s, d), Root(s, d');
      var none: set<string> := {};
      assert r.defs.Keys * r'.defs.Keys == {"d"};
      assert Keep(r, r', {"d"}) == none;
      assert Keep(r, r', none) == none;
    }
    assert Walk({}, plain, plain);
    assert Walk({}, AtLeastFive, AtLeastThree);
    assert Refs(plain, false) == {"d"};
    assert !NegationsOk({}, negated.keywords, negated.keywords);
  }

  lemma ExampleCounts(a: Schema, b: Schema, c: Schema)
    ensures Count(True) == 0 && Count(Node(EmptyKeywords)) == 0 && Count(False) == 1
    ensures Count(Node(EmptyKeywords.(required := Some(["a", "b", "c"])))) == 3
    ensures Count(Node(EmptyKeywords.(if_ := Some(a), then_ := Some(b), else_ := Some(c)))) == 1 + Count(a) + Count(b) + Count(c)
  {
    reveal One();
    reveal OneList();
    CountOfNode(Node(EmptyKeywords));
    CountOfNode(Node(EmptyKeywords.(required := Some(["a", "b", "c"]))));
    CountOfNode(Node(EmptyKeywords.(if_ := Some(a), then_ := Some(b), else_ := Some(c))));
    NothingTotalsZero();
  }

  // Removing `if` takes `then` and `else` with it, and the count falls by
  // one and by what the three subschemas count.
  lemma ExampleRemovingIf(a: Schema, b: Schema, c: Schema)
    ensures RemoveIn(Node(EmptyKeywords.(if_ := Some(a), then_ := Some(b), else_ := Some(c))), ["if"]) == Some(Node(EmptyKeywords))
    ensures RemoveIn(Node(EmptyKeywords.(if_ := Some(a), then_ := Some(b))), ["then"]) == None
    ensures RemoveIn(Node(EmptyKeywords.(properties := Properties([("a", a)]))), ["properties"]) == None
  {
    assert Named("if") == Some(KIf);
    assert Named("then") == Some(KThen);
    assert Named("properties") == Some(KProperties);
    var k := EmptyKeywords.(if_ := Some(a), then_ := Some(b), else_ := Some(c));
    assert Clear(k, KIf) == EmptyKeywords;
  }

  // A pointer into a `oneOf` branch is not at a Monotone_Position; one
  // under `properties` is.
  lemma ExampleMonotonePositions()
    ensures !IsMonotone(Lone(Node(EmptyKeywords.(oneOf := Schemas([AtLeastFive, False])))), ["oneOf", "0", "minimum"])
    ensures IsMonotone(Lone(Node(EmptyKeywords.(properties := Properties([("a", AtLeastFive)])))), ["properties", "a", "minimum"])
    ensures RemoveAt(Lone(Node(EmptyKeywords.(properties := Properties([("a", AtLeastFive)])))), ["properties", "a", "minimum"])
         == Removed(Lone(Node(EmptyKeywords.(properties := Properties([("a", Node(EmptyKeywords))])))))
    ensures RemoveAt(Lone(Node(EmptyKeywords.(properties := Properties([("a", AtLeastFive)])))), ["properties", "b", "minimum"])
         == NotRemovable
  {
    assert NatToDecimal(0) == "0" && NatToDecimal(1) == "1";
    assert IndexOf("0", 2) == Some(0);
    var one := EmptyKeywords.(oneOf := Schemas([AtLeastFive, False]));
    assert ["oneOf", "0", "minimum"][1..] == ["0", "minimum"];
    assert SlotOf(one, "oneOf", ["0", "minimum"]) == Some((SOneOf(0), ["minimum"]));
    var k := EmptyKeywords.(properties := Properties([("a", AtLeastFive)]));
    assert PropertyNames(k.properties.value) == ["a"];
    assert Find(["a"], "a") == Some(0) && Find(["a"], "b") == None;
    assert ["properties", "a", "minimum"][1..] == ["a", "minimum"] && ["a", "minimum"][1..] == ["minimum"];
    assert ["properties", "b", "minimum"][1..] == ["b", "minimum"];
    assert SlotOf(k, "properties", ["a", "minimum"]) == Some((SProperty(0), ["minimum"]));
    assert SlotOf(k, "properties", ["b", "minimum"]) == None;
    assert Named("minimum") == Some(KMinimum);
    assert Clear(AtLeastFive.keywords, KMinimum) == EmptyKeywords;
    assert RemoveIn(AtLeastFive, ["minimum"]) == Some(Node(EmptyKeywords));
    assert RemoveEntry(k, "properties", ["a", "minimum"]) == None && RemoveEntry(k, "properties", ["b", "minimum"]) == None;
    assert RemoveBelow(k, "properties", ["a", "minimum"])
        == Some(Node(k.(properties := Properties(k.properties.value[0 := ("a", Node(EmptyKeywords))]))));
    assert k.properties.value[0 := ("a", Node(EmptyKeywords))] == [("a", Node(EmptyKeywords))];
    assert RemoveBelow(k, "properties", ["b", "minimum"]) == None;
  }
}
