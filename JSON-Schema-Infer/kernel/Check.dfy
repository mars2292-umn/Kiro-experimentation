// The checker of the Kernel: the function that decides, by running, whether a
// schema of the Kernel_Fragment accepts a JSON value (Requirement 36.3).
//
// `Check` mirrors `Valid` keyword by keyword. Theorem K1 (`CheckCorrect`) says
// the two agree on every Guarded root, value, and pair of oracles, and that a
// `Reject` names a keyword the value fails (Requirement 37.1). It is what a
// Certificate's claim "every document was checked" means (Requirement 38).
//
// Order. The keywords of a schema object are tried in one fixed order and the
// first failure is the one reported: the keywords that look at the value alone
// (in the order of `CheckValueKeywords`), `$ref`, `allOf`, `anyOf`, `oneOf`,
// `not`, `if` with `then` or `else`, then for an array `prefixItems`, `items`,
// `contains`, and for an object each member in turn (`properties`,
// `patternProperties`, `additionalProperties`) and last `propertyNames`.
//
// What a `Reject` holds. `keyword` is the JSON Pointer of the failed keyword
// in the schema document and `instance` the JSON Pointer of the value that
// fails it.
// - A keyword that looks at the value alone, and `anyOf`, `oneOf`, `not`,
//   `contains` and `propertyNames`, are reported themselves, at the value they
//   were applied to.
// - A failure under `allOf`, `then`, `else`, `prefixItems`, `items`,
//   `properties`, `patternProperties` or `additionalProperties` is reported as
//   the keyword inside that subschema, at the element or member it was applied
//   to.
// - A failure reached through `$ref` is reported inside the `$defs` entry, at
//   `/$defs/<name>/...`, not through the reference.
// - The schema `false` has no keyword: its own location is reported.
//
// Pointers are built only when a check fails, on the way out of the
// recursion, so an accepted value costs none.
//
// Loops. Every function that walks a list is a pair: `...Spec`, a ghost
// recursive definition the proofs use, and the function itself, whose value is
// the `Spec` and whose `by method` body is the loop that runs.

module Check {
  import opened Json
  import opened Schema
  import opened Guard
  import opened Valid

  datatype Verdict = Accept | Reject(keyword: Pointer, instance: Pointer)

  // ---------------------------------------------------------------------
  // Failures on the way out of the recursion
  // ---------------------------------------------------------------------

  // What a check of a subschema returns. In a `Fail`, `instance` is read from
  // the value that was checked. `keyword` is read from the schema that was
  // checked, or, when `anchored`, from the schema document: it then starts
  // with `$defs` and the name of an entry.
  datatype Found = Ok | Fail(keyword: Pointer, anchored: bool, instance: Pointer)

  // The keyword `kw` of the schema object being checked fails the value
  // being checked.
  function Blame(kw: Keyword): Found
  {
    Fail([Name(kw)], false, [])
  }

  // A failure found in a subschema, as the schema object that holds the
  // subschema reports it: `steps` lead from that object to the subschema,
  // `into` from its value to the value the subschema was applied to.
  function Under(f: Found, steps: Pointer, into: Pointer): Found
    requires f.Fail?
  {
    Fail(if f.anchored then f.keyword else steps + f.keyword, f.anchored, into + f.instance)
  }

  // A failure found in the `$defs` entry `name`, read from the document.
  function InEntry(f: Found, name: string): Found
    requires f.Fail?
  {
    if f.anchored then f else Fail(["$defs", name] + f.keyword, true, f.instance)
  }

  // ---------------------------------------------------------------------
  // Keywords that look at the value itself
  // ---------------------------------------------------------------------

  // Whether `v` passes the keyword `kw` of `k`, for the keywords that need no
  // subschema. This is the checker's own code for them; `PassesDecides` says
  // it computes `ValueKeywordHolds`.
  predicate Passes(k: Keywords, kw: Keyword, v: Json, o: Oracles)
  {
    match kw
    case KType => k.type_.None? || exists i :: 0 <= i < |k.type_.value| && HasType(v, k.type_.value[i])
    case KEnum => k.enum.None? || v in k.enum.value
    case KConst => k.const_.None? || k.const_.value == v
    case KFormat => !v.Str? || k.format.None? || o.format(k.format.value, v.s)
    case KPattern => !v.Str? || k.pattern.None? || Matches(o, k.pattern.value, v.s)
    case KMinLength => !v.Str? || k.minLength.None? || k.minLength.value <= |v.s|
    case KMaxLength => !v.Str? || k.maxLength.None? || |v.s| <= k.maxLength.value
    case KMinimum => !v.Num? || k.minimum.None? || k.minimum.value <= v.n
    case KMaximum => !v.Num? || k.maximum.None? || v.n <= k.maximum.value
    case KExclusiveMinimum => !v.Num? || k.exclusiveMinimum.None? || k.exclusiveMinimum.value < v.n
    case KExclusiveMaximum => !v.Num? || k.exclusiveMaximum.None? || v.n < k.exclusiveMaximum.value
    case KMinItems => !v.Arr? || k.minItems.None? || k.minItems.value <= |v.items|
    case KMaxItems => !v.Arr? || k.maxItems.None? || |v.items| <= k.maxItems.value
    case KUniqueItems => !v.Arr? || k.uniqueItems != Some(true) || Distinct(v.items)
    case KMinProperties => !v.Obj? || k.minProperties.None? || k.minProperties.value <= |v.members|
    case KMaxProperties => !v.Obj? || k.maxProperties.None? || |v.members| <= k.maxProperties.value
    case KRequired => !v.Obj? || k.required.None? || HasKeys(v.members, k.required.value)
    case KDependentRequired =>
      !v.Obj? || k.dependentRequired.None?
      || forall d :: 0 <= d < |k.dependentRequired.value| ==>
           !HasKey(v.members, k.dependentRequired.value[d].0)
           || HasKeys(v.members, k.dependentRequired.value[d].1)
    case KRef | KAllOf | KAnyOf | KOneOf | KNot | KIf | KThen | KElse
       | KPrefixItems | KItems | KContains
       | KProperties | KPatternProperties | KAdditionalProperties | KPropertyNames => true
  }

  // Whether no two elements are equal: a pairwise scan, with no hashing.
  predicate Distinct(items: seq<Json>)
  {
    forall i, j :: 0 <= i < j < |items| ==> items[i] != items[j]
  }

  // Whether the members hold every one of the keys.
  predicate HasKeys(members: seq<(string, Json)>, keys: seq<string>)
  {
    forall i :: 0 <= i < |keys| ==> HasKey(members, keys[i])
  }

  // The first keyword, in this order, that the value fails.
  function CheckValueKeywords(k: Keywords, v: Json, o: Oracles): Found
  {
    if !Passes(k, KType, v, o) then Blame(KType)
    else if !Passes(k, KEnum, v, o) then Blame(KEnum)
    else if !Passes(k, KConst, v, o) then Blame(KConst)
    else if !Passes(k, KFormat, v, o) then Blame(KFormat)
    else if !Passes(k, KPattern, v, o) then Blame(KPattern)
    else if !Passes(k, KMinLength, v, o) then Blame(KMinLength)
    else if !Passes(k, KMaxLength, v, o) then Blame(KMaxLength)
    else if !Passes(k, KMinimum, v, o) then Blame(KMinimum)
    else if !Passes(k, KMaximum, v, o) then Blame(KMaximum)
    else if !Passes(k, KExclusiveMinimum, v, o) then Blame(KExclusiveMinimum)
    else if !Passes(k, KExclusiveMaximum, v, o) then Blame(KExclusiveMaximum)
    else if !Passes(k, KMinItems, v, o) then Blame(KMinItems)
    else if !Passes(k, KMaxItems, v, o) then Blame(KMaxItems)
    else if !Passes(k, KUniqueItems, v, o) then Blame(KUniqueItems)
    else if !Passes(k, KMinProperties, v, o) then Blame(KMinProperties)
    else if !Passes(k, KMaxProperties, v, o) then Blame(KMaxProperties)
    else if !Passes(k, KRequired, v, o) then Blame(KRequired)
    else if !Passes(k, KDependentRequired, v, o) then Blame(KDependentRequired)
    else Ok
  }

  // ---------------------------------------------------------------------
  // A schema
  // ---------------------------------------------------------------------

  // Whether the schema `s`, evaluated at `rank` inside `root`, accepts `v`,
  // and if not, where it fails. `ranks` and `rank` are the measure of `Holds`
  // and are not there when the checker runs.
  function CheckAt(root: Root, ghost ranks: map<string, nat>, ghost rank: nat, s: Schema, v: Json, o: Oracles): Found
    requires Evaluable(root, ranks, rank, s)
    decreases Size(v), rank, s, 10
  {
    match s
    case True => Ok
    case False => Fail([], false, [])
    case Node(k) =>
      var a := CheckValueKeywords(k, v, o);
      if a.Fail? then a
      else
        var b := CheckSame(root, ranks, rank, s, v, o);
        if b.Fail? then b
        else if v.Arr? then CheckArray(root, ranks, rank, s, v, o)
        else if v.Obj? then CheckObject(root, ranks, rank, s, v, o)
        else Ok
  }

  // ---------------------------------------------------------------------
  // Keywords that apply a subschema to the same value
  // ---------------------------------------------------------------------

  // The first failure, in this order: `$ref`, `allOf`, `anyOf`, `oneOf`, `not`,
  // `if` with `then` or `else`.
  function CheckSame(root: Root, ghost ranks: map<string, nat>, ghost rank: nat, s: Schema, v: Json, o: Oracles): Found
    requires Evaluable(root, ranks, rank, s) && s.Node?
    decreases Size(v), rank, s, 9
  {
    var a := CheckRef(root, ranks, rank, s, v, o);
    if a.Fail? then a
    else
      var b := CheckAllOf(root, ranks, rank, s, v, o);
      if b.Fail? then b
      else
        var c := CheckAnyOf(root, ranks, rank, s, v, o);
        if c.Fail? then c
        else
          var d := CheckOneOf(root, ranks, rank, s, v, o);
          if d.Fail? then d
          else
            var e := CheckNot(root, ranks, rank, s, v, o);
            if e.Fail? then e else CheckConditional(root, ranks, rank, s, v, o)
  }

  function CheckRef(root: Root, ghost ranks: map<string, nat>, ghost rank: nat, s: Schema, v: Json, o: Oracles): Found
    requires Evaluable(root, ranks, rank, s) && s.Node?
    decreases Size(v), rank, s, 8
  {
    ChildrenWithinRank(root, ranks, s, rank);
    var k := s.keywords;
    if k.ref.None? then Ok
    else
      var a := CheckAt(root, ranks, ranks[k.ref.value], root.defs[k.ref.value], v, o);
      if a.Fail? then InEntry(a, k.ref.value) else Ok
  }

  function CheckAllOf(root: Root, ghost ranks: map<string, nat>, ghost rank: nat, s: Schema, v: Json, o: Oracles): Found
    requires Evaluable(root, ranks, rank, s) && s.Node?
    decreases Size(v), rank, s, 8
  {
    ChildrenWithinRank(root, ranks, s, rank);
    var k := s.keywords;
    if k.allOf.Schemas? then EachOf(root, ranks, rank, s, k.allOf.value, v, o, 0) else Ok
  }

  function CheckAnyOf(root: Root, ghost ranks: map<string, nat>, ghost rank: nat, s: Schema, v: Json, o: Oracles): Found
    requires Evaluable(root, ranks, rank, s) && s.Node?
    decreases Size(v), rank, s, 8
  {
    ChildrenWithinRank(root, ranks, s, rank);
    var k := s.keywords;
    if k.anyOf.Schemas? && !AnyOf(root, ranks, rank, s, k.anyOf.value, v, o, 0) then Blame(KAnyOf) else Ok
  }

  function CheckOneOf(root: Root, ghost ranks: map<string, nat>, ghost rank: nat, s: Schema, v: Json, o: Oracles): Found
    requires Evaluable(root, ranks, rank, s) && s.Node?
    decreases Size(v), rank, s, 8
  {
    ChildrenWithinRank(root, ranks, s, rank);
    var k := s.keywords;
    if k.oneOf.Schemas? && CountOf(root, ranks, rank, s, k.oneOf.value, v, o, 0) != 1 then Blame(KOneOf) else Ok
  }

  function CheckNot(root: Root, ghost ranks: map<string, nat>, ghost rank: nat, s: Schema, v: Json, o: Oracles): Found
    requires Evaluable(root, ranks, rank, s) && s.Node?
    decreases Size(v), rank, s, 8
  {
    ChildrenWithinRank(root, ranks, s, rank);
    var k := s.keywords;
    if k.not.Some? && CheckAt(root, ranks, rank, k.not.value, v, o).Ok? then Blame(KNot) else Ok
  }

  // `then` applies when `if` accepts and `else` when it does not; without `if`
  // neither applies.
  function CheckConditional(root: Root, ghost ranks: map<string, nat>, ghost rank: nat, s: Schema, v: Json, o: Oracles): Found
    requires Evaluable(root, ranks, rank, s) && s.Node?
    decreases Size(v), rank, s, 8
  {
    ChildrenWithinRank(root, ranks, s, rank);
    var k := s.keywords;
    if k.if_.None? then Ok
    else if CheckAt(root, ranks, rank, k.if_.value, v, o).Ok? then
      var c := if k.then_.Some? then CheckAt(root, ranks, rank, k.then_.value, v, o) else Ok;
      if c.Fail? then Under(c, [Name(KThen)], []) else Ok
    else
      var c := if k.else_.Some? then CheckAt(root, ranks, rank, k.else_.value, v, o) else Ok;
      if c.Fail? then Under(c, [Name(KElse)], []) else Ok
  }

  // `allOf`: the first failure among the branches from `i` on. `owner` is the
  // schema that holds the list; it is there for termination only.
  ghost function EachOfSpec(root: Root, ranks: map<string, nat>, rank: nat, owner: Schema, schemas: seq<Schema>, v: Json, o: Oracles, i: nat): Found
    requires RanksOk(root, ranks) && RanksBelow(ranks, RootRank(root))
    requires forall j | 0 <= j < |schemas| :: schemas[j] < owner && WithinRank(root, ranks, schemas[j], rank)
    requires i <= |schemas|
    decreases Size(v), rank, owner, 6, |schemas| - i
  {
    if i == |schemas| then Ok
    else
      var r := CheckAt(root, ranks, rank, schemas[i], v, o);
      if r.Fail? then Under(r, [Name(KAllOf), NatToDecimal(i)], [])
      else EachOfSpec(root, ranks, rank, owner, schemas, v, o, i + 1)
  }

  function EachOf(root: Root, ghost ranks: map<string, nat>, ghost rank: nat, ghost owner: Schema, schemas: seq<Schema>, v: Json, o: Oracles, i: nat): Found
    requires RanksOk(root, ranks) && RanksBelow(ranks, RootRank(root))
    requires forall j | 0 <= j < |schemas| :: schemas[j] < owner && WithinRank(root, ranks, schemas[j], rank)
    requires i <= |schemas|
    decreases Size(v), rank, owner, 7
  {
    EachOfSpec(root, ranks, rank, owner, schemas, v, o, i)
  } by method {
    for j := i to |schemas|
      invariant EachOfSpec(root, ranks, rank, owner, schemas, v, o, i)
             == EachOfSpec(root, ranks, rank, owner, schemas, v, o, j)
    {
      var r := CheckAt(root, ranks, rank, schemas[j], v, o);
      if r.Fail? {
        return Under(r, [Name(KAllOf), NatToDecimal(j)], []);
      }
    }
    return Ok;
  }

  // `anyOf`: whether a branch from `i` on accepts.
  ghost function AnyOfSpec(root: Root, ranks: map<string, nat>, rank: nat, owner: Schema, schemas: seq<Schema>, v: Json, o: Oracles, i: nat): bool
    requires RanksOk(root, ranks) && RanksBelow(ranks, RootRank(root))
    requires forall j | 0 <= j < |schemas| :: schemas[j] < owner && WithinRank(root, ranks, schemas[j], rank)
    requires i <= |schemas|
    decreases Size(v), rank, owner, 6, |schemas| - i
  {
    if i == |schemas| then false
    else if CheckAt(root, ranks, rank, schemas[i], v, o).Ok? then true
    else AnyOfSpec(root, ranks, rank, owner, schemas, v, o, i + 1)
  }

  function AnyOf(root: Root, ghost ranks: map<string, nat>, ghost rank: nat, ghost owner: Schema, schemas: seq<Schema>, v: Json, o: Oracles, i: nat): bool
    requires RanksOk(root, ranks) && RanksBelow(ranks, RootRank(root))
    requires forall j | 0 <= j < |schemas| :: schemas[j] < owner && WithinRank(root, ranks, schemas[j], rank)
    requires i <= |schemas|
    decreases Size(v), rank, owner, 7
  {
    AnyOfSpec(root, ranks, rank, owner, schemas, v, o, i)
  } by method {
    for j := i to |schemas|
      invariant AnyOfSpec(root, ranks, rank, owner, schemas, v, o, i)
             == AnyOfSpec(root, ranks, rank, owner, schemas, v, o, j)
    {
      var r := CheckAt(root, ranks, rank, schemas[j], v, o);
      if r.Ok? {
        return true;
      }
    }
    return false;
  }

  // `oneOf`: the number of branches from `i` on that accept.
  ghost function CountOfSpec(root: Root, ranks: map<string, nat>, rank: nat, owner: Schema, schemas: seq<Schema>, v: Json, o: Oracles, i: nat): nat
    requires RanksOk(root, ranks) && RanksBelow(ranks, RootRank(root))
    requires forall j | 0 <= j < |schemas| :: schemas[j] < owner && WithinRank(root, ranks, schemas[j], rank)
    requires i <= |schemas|
    decreases Size(v), rank, owner, 6, |schemas| - i
  {
    if i == |schemas| then 0
    else
      (if CheckAt(root, ranks, rank, schemas[i], v, o).Ok? then 1 else 0)
      + CountOfSpec(root, ranks, rank, owner, schemas, v, o, i + 1)
  }

  function CountOf(root: Root, ghost ranks: map<string, nat>, ghost rank: nat, ghost owner: Schema, schemas: seq<Schema>, v: Json, o: Oracles, i: nat): nat
    requires RanksOk(root, ranks) && RanksBelow(ranks, RootRank(root))
    requires forall j | 0 <= j < |schemas| :: schemas[j] < owner && WithinRank(root, ranks, schemas[j], rank)
    requires i <= |schemas|
    decreases Size(v), rank, owner, 7
  {
    CountOfSpec(root, ranks, rank, owner, schemas, v, o, i)
  } by method {
    var count: nat := 0;
    var j := |schemas|;
    while j > i
      invariant i <= j <= |schemas|
      invariant count == CountOfSpec(root, ranks, rank, owner, schemas, v, o, j)
      decreases j
    {
      j := j - 1;
      var r := CheckAt(root, ranks, rank, schemas[j], v, o);
      if r.Ok? {
        count := count + 1;
      }
    }
    return count;
  }

  // ---------------------------------------------------------------------
  // Arrays
  // ---------------------------------------------------------------------

  function CheckArray(root: Root, ghost ranks: map<string, nat>, ghost rank: nat, s: Schema, v: Json, o: Oracles): Found
    requires Evaluable(root, ranks, rank, s) && s.Node? && v.Arr?
    decreases Size(v), rank, s, 9
  {
    var k := s.keywords;
    var a := if k.prefixItems.Schemas? then Prefix(root, ranks, rank, s, v, o, 0) else Ok;
    if a.Fail? then a
    else
      var start := if PrefixLength(k) < |v.items| then PrefixLength(k) else |v.items|;
      var b := if k.items.Some? then Items(root, ranks, rank, s, v, o, start) else Ok;
      if b.Fail? then b
      else if k.contains.Some? && !AnyItem(root, ranks, rank, s, v, o, 0) then Blame(KContains)
      else Ok
  }

  // `prefixItems`: the first failure among the positions from `i` on that both
  // the tuple prefix and the array have.
  ghost function PrefixSpec(root: Root, ranks: map<string, nat>, rank: nat, s: Schema, v: Json, o: Oracles, i: nat): Found
    requires Evaluable(root, ranks, rank, s) && s.Node? && v.Arr? && s.keywords.prefixItems.Schemas?
    decreases Size(v), rank, s, 6, |v.items| - i
  {
    var schemas := s.keywords.prefixItems.value;
    if i >= |schemas| || i >= |v.items| then Ok
    else
      ChildrenWithinRank(root, ranks, s, rank);
      ElementIsSmaller(v, i);
      var r := CheckAt(root, ranks, RootRank(root), schemas[i], v.items[i], o);
      if r.Fail? then Under(r, [Name(KPrefixItems), NatToDecimal(i)], [NatToDecimal(i)])
      else PrefixSpec(root, ranks, rank, s, v, o, i + 1)
  }

  function Prefix(root: Root, ghost ranks: map<string, nat>, ghost rank: nat, s: Schema, v: Json, o: Oracles, i: nat): Found
    requires Evaluable(root, ranks, rank, s) && s.Node? && v.Arr? && s.keywords.prefixItems.Schemas?
    decreases Size(v), rank, s, 8
  {
    PrefixSpec(root, ranks, rank, s, v, o, i)
  } by method {
    var schemas := s.keywords.prefixItems.value;
    var end := if |schemas| < |v.items| then |schemas| else |v.items|;
    ChildrenWithinRank(root, ranks, s, rank);
    PartsAreSmaller(v);
    var j := i;
    while j < end
      invariant PrefixSpec(root, ranks, rank, s, v, o, i) == PrefixSpec(root, ranks, rank, s, v, o, j)
      decreases end - j
    {
      var r := CheckAt(root, ranks, RootRank(root), schemas[j], v.items[j], o);
      if r.Fail? {
        return Under(r, [Name(KPrefixItems), NatToDecimal(j)], [NatToDecimal(j)]);
      }
      j := j + 1;
    }
    return Ok;
  }

  // `items`: the first failure among the elements from `i` on.
  ghost function ItemsSpec(root: Root, ranks: map<string, nat>, rank: nat, s: Schema, v: Json, o: Oracles, i: nat): Found
    requires Evaluable(root, ranks, rank, s) && s.Node? && v.Arr? && s.keywords.items.Some? && i <= |v.items|
    decreases Size(v), rank, s, 6, |v.items| - i
  {
    if i == |v.items| then Ok
    else
      ChildrenWithinRank(root, ranks, s, rank);
      ElementIsSmaller(v, i);
      var r := CheckAt(root, ranks, RootRank(root), s.keywords.items.value, v.items[i], o);
      if r.Fail? then Under(r, [Name(KItems)], [NatToDecimal(i)])
      else ItemsSpec(root, ranks, rank, s, v, o, i + 1)
  }

  function Items(root: Root, ghost ranks: map<string, nat>, ghost rank: nat, s: Schema, v: Json, o: Oracles, i: nat): Found
    requires Evaluable(root, ranks, rank, s) && s.Node? && v.Arr? && s.keywords.items.Some? && i <= |v.items|
    decreases Size(v), rank, s, 8
  {
    ItemsSpec(root, ranks, rank, s, v, o, i)
  } by method {
    ChildrenWithinRank(root, ranks, s, rank);
    PartsAreSmaller(v);
    for j := i to |v.items|
      invariant ItemsSpec(root, ranks, rank, s, v, o, i) == ItemsSpec(root, ranks, rank, s, v, o, j)
    {
      var r := CheckAt(root, ranks, RootRank(root), s.keywords.items.value, v.items[j], o);
      if r.Fail? {
        return Under(r, [Name(KItems)], [NatToDecimal(j)]);
      }
    }
    return Ok;
  }

  // `contains`: whether an element from `i` on is accepted.
  ghost function AnyItemSpec(root: Root, ranks: map<string, nat>, rank: nat, s: Schema, v: Json, o: Oracles, i: nat): bool
    requires Evaluable(root, ranks, rank, s) && s.Node? && v.Arr? && s.keywords.contains.Some? && i <= |v.items|
    decreases Size(v), rank, s, 6, |v.items| - i
  {
    if i == |v.items| then false
    else
      ChildrenWithinRank(root, ranks, s, rank);
      ElementIsSmaller(v, i);
      if CheckAt(root, ranks, RootRank(root), s.keywords.contains.value, v.items[i], o).Ok? then true
      else AnyItemSpec(root, ranks, rank, s, v, o, i + 1)
  }

  function AnyItem(root: Root, ghost ranks: map<string, nat>, ghost rank: nat, s: Schema, v: Json, o: Oracles, i: nat): bool
    requires Evaluable(root, ranks, rank, s) && s.Node? && v.Arr? && s.keywords.contains.Some? && i <= |v.items|
    decreases Size(v), rank, s, 8
  {
    AnyItemSpec(root, ranks, rank, s, v, o, i)
  } by method {
    ChildrenWithinRank(root, ranks, s, rank);
    PartsAreSmaller(v);
    for j := i to |v.items|
      invariant AnyItemSpec(root, ranks, rank, s, v, o, i) == AnyItemSpec(root, ranks, rank, s, v, o, j)
    {
      var r := CheckAt(root, ranks, RootRank(root), s.keywords.contains.value, v.items[j], o);
      if r.Ok? {
        return true;
      }
    }
    return false;
  }

  // ---------------------------------------------------------------------
  // Objects
  // ---------------------------------------------------------------------

  function CheckObject(root: Root, ghost ranks: map<string, nat>, ghost rank: nat, s: Schema, v: Json, o: Oracles): Found
    requires Evaluable(root, ranks, rank, s) && s.Node? && v.Obj?
    decreases Size(v), rank, s, 9
  {
    var k := s.keywords;
    var a := if k.properties.Properties? || k.patternProperties.Patterns? || k.additionalProperties.Some?
             then Members(root, ranks, rank, s, v, o, 0) else Ok;
    if a.Fail? then a
    else if k.propertyNames.Some? && !AllKeys(root, ranks, rank, s, v, o, 0) then Blame(KPropertyNames)
    else Ok
  }

  // The first failure among the members from `m` on.
  ghost function MembersSpec(root: Root, ranks: map<string, nat>, rank: nat, s: Schema, v: Json, o: Oracles, m: nat): Found
    requires Evaluable(root, ranks, rank, s) && s.Node? && v.Obj? && m <= |v.members|
    decreases Size(v), rank, s, 6, |v.members| - m
  {
    if m == |v.members| then Ok
    else
      var r := CheckMember(root, ranks, rank, s, v, o, m);
      if r.Fail? then r else MembersSpec(root, ranks, rank, s, v, o, m + 1)
  }

  function Members(root: Root, ghost ranks: map<string, nat>, ghost rank: nat, s: Schema, v: Json, o: Oracles, m: nat): Found
    requires Evaluable(root, ranks, rank, s) && s.Node? && v.Obj? && m <= |v.members|
    decreases Size(v), rank, s, 8
  {
    MembersSpec(root, ranks, rank, s, v, o, m)
  } by method {
    for j := m to |v.members|
      invariant MembersSpec(root, ranks, rank, s, v, o, m) == MembersSpec(root, ranks, rank, s, v, o, j)
    {
      var r := CheckMember(root, ranks, rank, s, v, o, j);
      if r.Fail? {
        return r;
      }
    }
    return Ok;
  }

  // One member: every `properties` entry that names it, every
  // `patternProperties` entry whose Pattern matches its key, and
  // `additionalProperties` when neither kind governs it.
  function CheckMember(root: Root, ghost ranks: map<string, nat>, ghost rank: nat, s: Schema, v: Json, o: Oracles, m: nat): Found
    requires Evaluable(root, ranks, rank, s) && s.Node? && v.Obj? && m < |v.members|
    decreases Size(v), rank, s, 5
  {
    ChildrenWithinRank(root, ranks, s, rank);
    MemberIsSmaller(v, m);
    var k := s.keywords;
    var key := v.members[m].0;
    var a := if k.properties.Properties? then Named(root, ranks, rank, s, v, o, m, 0) else Ok;
    if a.Fail? then a
    else
      var b := if k.patternProperties.Patterns? then Matched(root, ranks, rank, s, v, o, m, 0) else Ok;
      if b.Fail? then b
      else if k.additionalProperties.Some? && IsAdditional(k, key, o) then
        var c := CheckAt(root, ranks, RootRank(root), k.additionalProperties.value, v.members[m].1, o);
        if c.Fail? then Under(c, [Name(KAdditionalProperties)], [key]) else Ok
      else Ok
  }

  // `properties`: the first failure of member `m` among the entries from `p` on
  // that name its key.
  ghost function NamedSpec(root: Root, ranks: map<string, nat>, rank: nat, s: Schema, v: Json, o: Oracles, m: nat, p: nat): Found
    requires Evaluable(root, ranks, rank, s) && s.Node? && v.Obj? && m < |v.members|
    requires s.keywords.properties.Properties? && p <= |s.keywords.properties.value|
    decreases Size(v), rank, s, 3, |s.keywords.properties.value| - p
  {
    var entries := s.keywords.properties.value;
    var key := v.members[m].0;
    if p == |entries| then Ok
    else if entries[p].0 != key then NamedSpec(root, ranks, rank, s, v, o, m, p + 1)
    else
      ChildrenWithinRank(root, ranks, s, rank);
      MemberIsSmaller(v, m);
      var r := CheckAt(root, ranks, RootRank(root), entries[p].1, v.members[m].1, o);
      if r.Fail? then Under(r, [Name(KProperties), key], [key])
      else NamedSpec(root, ranks, rank, s, v, o, m, p + 1)
  }

  function Named(root: Root, ghost ranks: map<string, nat>, ghost rank: nat, s: Schema, v: Json, o: Oracles, m: nat, p: nat): Found
    requires Evaluable(root, ranks, rank, s) && s.Node? && v.Obj? && m < |v.members|
    requires s.keywords.properties.Properties? && p <= |s.keywords.properties.value|
    decreases Size(v), rank, s, 4
  {
    NamedSpec(root, ranks, rank, s, v, o, m, p)
  } by method {
    var entries := s.keywords.properties.value;
    var key := v.members[m].0;
    ChildrenWithinRank(root, ranks, s, rank);
    MemberIsSmaller(v, m);
    for q := p to |entries|
      invariant NamedSpec(root, ranks, rank, s, v, o, m, p) == NamedSpec(root, ranks, rank, s, v, o, m, q)
    {
      if entries[q].0 == key {
        var r := CheckAt(root, ranks, RootRank(root), entries[q].1, v.members[m].1, o);
        if r.Fail? {
          return Under(r, [Name(KProperties), key], [key]);
        }
      }
    }
    return Ok;
  }

  // `patternProperties`: the first failure of member `m` among the entries from
  // `p` on whose Pattern matches its key.
  ghost function MatchedSpec(root: Root, ranks: map<string, nat>, rank: nat, s: Schema, v: Json, o: Oracles, m: nat, p: nat): Found
    requires Evaluable(root, ranks, rank, s) && s.Node? && v.Obj? && m < |v.members|
    requires s.keywords.patternProperties.Patterns? && p <= |s.keywords.patternProperties.value|
    decreases Size(v), rank, s, 3, |s.keywords.patternProperties.value| - p
  {
    var entries := s.keywords.patternProperties.value;
    var key := v.members[m].0;
    if p == |entries| then Ok
    else if !Matches(o, entries[p].0, key) then MatchedSpec(root, ranks, rank, s, v, o, m, p + 1)
    else
      ChildrenWithinRank(root, ranks, s, rank);
      MemberIsSmaller(v, m);
      var r := CheckAt(root, ranks, RootRank(root), entries[p].1, v.members[m].1, o);
      if r.Fail? then Under(r, [Name(KPatternProperties), PatternKey(entries[p].0)], [key])
      else MatchedSpec(root, ranks, rank, s, v, o, m, p + 1)
  }

  function Matched(root: Root, ghost ranks: map<string, nat>, ghost rank: nat, s: Schema, v: Json, o: Oracles, m: nat, p: nat): Found
    requires Evaluable(root, ranks, rank, s) && s.Node? && v.Obj? && m < |v.members|
    requires s.keywords.patternProperties.Patterns? && p <= |s.keywords.patternProperties.value|
    decreases Size(v), rank, s, 4
  {
    MatchedSpec(root, ranks, rank, s, v, o, m, p)
  } by method {
    var entries := s.keywords.patternProperties.value;
    var key := v.members[m].0;
    ChildrenWithinRank(root, ranks, s, rank);
    MemberIsSmaller(v, m);
    for q := p to |entries|
      invariant MatchedSpec(root, ranks, rank, s, v, o, m, p) == MatchedSpec(root, ranks, rank, s, v, o, m, q)
    {
      if Matches(o, entries[q].0, key) {
        var r := CheckAt(root, ranks, RootRank(root), entries[q].1, v.members[m].1, o);
        if r.Fail? {
          return Under(r, [Name(KPatternProperties), PatternKey(entries[q].0)], [key]);
        }
      }
    }
    return Ok;
  }

  // `propertyNames`: whether every key from member `m` on, as a string value,
  // is accepted.
  ghost function AllKeysSpec(root: Root, ranks: map<string, nat>, rank: nat, s: Schema, v: Json, o: Oracles, m: nat): bool
    requires Evaluable(root, ranks, rank, s) && s.Node? && v.Obj? && s.keywords.propertyNames.Some? && m <= |v.members|
    decreases Size(v), rank, s, 6, |v.members| - m
  {
    if m == |v.members| then true
    else
      ChildrenWithinRank(root, ranks, s, rank);
      KeyIsSmaller(v, m);
      if CheckAt(root, ranks, rank, s.keywords.propertyNames.value, Str(v.members[m].0), o).Fail? then false
      else AllKeysSpec(root, ranks, rank, s, v, o, m + 1)
  }

  function AllKeys(root: Root, ghost ranks: map<string, nat>, ghost rank: nat, s: Schema, v: Json, o: Oracles, m: nat): bool
    requires Evaluable(root, ranks, rank, s) && s.Node? && v.Obj? && s.keywords.propertyNames.Some? && m <= |v.members|
    decreases Size(v), rank, s, 8
  {
    AllKeysSpec(root, ranks, rank, s, v, o, m)
  } by method {
    ChildrenWithinRank(root, ranks, s, rank);
    for j := m to |v.members|
      invariant AllKeysSpec(root, ranks, rank, s, v, o, m) == AllKeysSpec(root, ranks, rank, s, v, o, j)
    {
      KeyIsSmaller(v, j);
      var r := CheckAt(root, ranks, rank, s.keywords.propertyNames.value, Str(v.members[j].0), o);
      if r.Fail? {
        return false;
      }
    }
    return true;
  }

  // ---------------------------------------------------------------------
  // A schema document
  // ---------------------------------------------------------------------

  // A failure read from the schema document and from the checked value.
  function Report(f: Found): Verdict
  {
    if f.Fail? then Reject(f.keyword, f.instance) else Accept
  }

  // Whether the schema document `root` accepts `v`, and if not, one keyword
  // that `v` fails and where.
  function Check(root: Root, v: Json, o: Oracles): Verdict
    requires Guarded(root)
  {
    RootIsWithinRank(root, Ranks(root));
    Report(CheckAt(root, Ranks(root), RootRank(root), root.schema, v, o))
  }

  // The same for the `$defs` entry `name` of `root`.
  function CheckEntry(root: Root, name: string, v: Json, o: Oracles): Verdict
    requires Guarded(root) && name in root.defs
  {
    EntryIsWithinRank(root, Ranks(root), name);
    var f := CheckAt(root, Ranks(root), Ranks(root)[name], root.defs[name], v, o);
    Report(if f.Fail? then InEntry(f, name) else Ok)
  }

  // =====================================================================
  // Theorem K1, first half: the checker accepts exactly the values that
  // `Valid` accepts
  // =====================================================================
  //
  // One lemma per function of the checker, by induction on the measure of
  // `Holds`. Each says the function accepts exactly when the keywords it
  // checks hold.

  lemma PassesDecides(k: Keywords, kw: Keyword, v: Json, o: Oracles)
    ensures Passes(k, kw, v, o) <==> ValueKeywordHolds(k, kw, v, o)
  {
  }

  lemma ValueKeywordsDecide(k: Keywords, v: Json, o: Oracles)
    ensures CheckValueKeywords(k, v, o).Ok? <==> ValueKeywordsHold(k, v, o)
  {
    ValueKeywordsHoldByKeyword(k, v, o);
    PassesDecides(k, KType, v, o);
    PassesDecides(k, KEnum, v, o);
    PassesDecides(k, KConst, v, o);
    PassesDecides(k, KFormat, v, o);
    PassesDecides(k, KPattern, v, o);
    PassesDecides(k, KMinLength, v, o);
    PassesDecides(k, KMaxLength, v, o);
    PassesDecides(k, KMinimum, v, o);
    PassesDecides(k, KMaximum, v, o);
    PassesDecides(k, KExclusiveMinimum, v, o);
    PassesDecides(k, KExclusiveMaximum, v, o);
    PassesDecides(k, KMinItems, v, o);
    PassesDecides(k, KMaxItems, v, o);
    PassesDecides(k, KUniqueItems, v, o);
    PassesDecides(k, KMinProperties, v, o);
    PassesDecides(k, KMaxProperties, v, o);
    PassesDecides(k, KRequired, v, o);
    PassesDecides(k, KDependentRequired, v, o);
  }

  lemma CheckAtDecides(root: Root, ranks: map<string, nat>, rank: nat, s: Schema, v: Json, o: Oracles)
    requires Evaluable(root, ranks, rank, s)
    ensures CheckAt(root, ranks, rank, s, v, o).Ok? <==> Holds(root, ranks, rank, s, v, o)
    decreases Size(v), rank, s, 10
  {
    if s.Node? {
      ValueKeywordsDecide(s.keywords, v, o);
      HoldsByGroup(root, ranks, rank, s, v, o);
      SameDecides(root, ranks, rank, s, v, o);
      if v.Arr? {
        ArrayDecides(root, ranks, rank, s, v, o);
      }
      if v.Obj? {
        ObjectDecides(root, ranks, rank, s, v, o);
      }
    }
  }

  lemma {:fuel KeywordHolds, 0} {:fuel Holds, 0} SameDecides(root: Root, ranks: map<string, nat>, rank: nat, s: Schema, v: Json, o: Oracles)
    requires Evaluable(root, ranks, rank, s) && s.Node?
    ensures CheckSame(root, ranks, rank, s, v, o).Ok? <==> SameKeywordsHold(root, ranks, rank, s, v, o)
    decreases Size(v), rank, s, 9
  {
    RefDecides(root, ranks, rank, s, v, o);
    AllOfDecides(root, ranks, rank, s, v, o);
    AnyOfBranchDecides(root, ranks, rank, s, v, o);
    OneOfDecides(root, ranks, rank, s, v, o);
    NotDecides(root, ranks, rank, s, v, o);
    ConditionalDecides(root, ranks, rank, s, v, o);
    IfSaysNothing(root, ranks, rank, s, v, o);
  }

  lemma {:fuel Holds, 0} IfSaysNothing(root: Root, ranks: map<string, nat>, rank: nat, s: Schema, v: Json, o: Oracles)
    requires Evaluable(root, ranks, rank, s) && s.Node?
    ensures KeywordHolds(root, ranks, rank, s, KIf, v, o)
  {
  }

  lemma {:fuel Holds, 0} RefDecides(root: Root, ranks: map<string, nat>, rank: nat, s: Schema, v: Json, o: Oracles)
    requires Evaluable(root, ranks, rank, s) && s.Node?
    ensures CheckRef(root, ranks, rank, s, v, o).Ok? <==> KeywordHolds(root, ranks, rank, s, KRef, v, o)
    decreases Size(v), rank, s, 8
  {
    ChildrenWithinRank(root, ranks, s, rank);
    var k := s.keywords;
    if k.ref.Some? {
      CheckAtDecides(root, ranks, ranks[k.ref.value], root.defs[k.ref.value], v, o);
    }
  }

  lemma {:fuel Holds, 0} AllOfDecides(root: Root, ranks: map<string, nat>, rank: nat, s: Schema, v: Json, o: Oracles)
    requires Evaluable(root, ranks, rank, s) && s.Node?
    ensures CheckAllOf(root, ranks, rank, s, v, o).Ok? <==> KeywordHolds(root, ranks, rank, s, KAllOf, v, o)
    decreases Size(v), rank, s, 8
  {
    ChildrenWithinRank(root, ranks, s, rank);
    var k := s.keywords;
    if k.allOf.Schemas? {
      EachOfDecides(root, ranks, rank, s, k.allOf.value, v, o, 0);
    }
  }

  lemma {:fuel Holds, 0} AnyOfBranchDecides(root: Root, ranks: map<string, nat>, rank: nat, s: Schema, v: Json, o: Oracles)
    requires Evaluable(root, ranks, rank, s) && s.Node?
    ensures CheckAnyOf(root, ranks, rank, s, v, o).Ok? <==> KeywordHolds(root, ranks, rank, s, KAnyOf, v, o)
    decreases Size(v), rank, s, 8
  {
    ChildrenWithinRank(root, ranks, s, rank);
    var k := s.keywords;
    if k.anyOf.Schemas? {
      AnyOfDecides(root, ranks, rank, s, k.anyOf.value, v, o, 0);
    }
  }

  lemma {:fuel Holds, 0} OneOfDecides(root: Root, ranks: map<string, nat>, rank: nat, s: Schema, v: Json, o: Oracles)
    requires Evaluable(root, ranks, rank, s) && s.Node?
    ensures CheckOneOf(root, ranks, rank, s, v, o).Ok? <==> KeywordHolds(root, ranks, rank, s, KOneOf, v, o)
    decreases Size(v), rank, s, 8
  {
    ChildrenWithinRank(root, ranks, s, rank);
    var k := s.keywords;
    if k.oneOf.Schemas? {
      var schemas := k.oneOf.value;
      CountOfDecides(root, ranks, rank, s, schemas, v, o, 0);
      if CountOfSpec(root, ranks, rank, s, schemas, v, o, 0) == 1 {
        var a :| OnlyFrom(root, ranks, rank, s, schemas, v, o, 0, a);
        OnlyGivesOneOf(root, ranks, rank, s, v, o, a);
      }
      if KeywordHolds(root, ranks, rank, s, KOneOf, v, o) {
        var a := OneOfGivesOnly(root, ranks, rank, s, v, o);
      }
    }
  }

  lemma {:fuel Holds, 0} OnlyGivesOneOf(root: Root, ranks: map<string, nat>, rank: nat, s: Schema, v: Json, o: Oracles, a: nat)
    requires Evaluable(root, ranks, rank, s) && s.Node? && s.keywords.oneOf.Schemas?
    requires (ChildrenWithinRank(root, ranks, s, rank);
              OnlyFrom(root, ranks, rank, s, s.keywords.oneOf.value, v, o, 0, a))
    ensures KeywordHolds(root, ranks, rank, s, KOneOf, v, o)
  {
  }

  lemma {:fuel Holds, 0} OneOfGivesOnly(root: Root, ranks: map<string, nat>, rank: nat, s: Schema, v: Json, o: Oracles) returns (a: nat)
    requires Evaluable(root, ranks, rank, s) && s.Node? && s.keywords.oneOf.Schemas?
    requires KeywordHolds(root, ranks, rank, s, KOneOf, v, o)
    ensures (ChildrenWithinRank(root, ranks, s, rank);
             OnlyFrom(root, ranks, rank, s, s.keywords.oneOf.value, v, o, 0, a))
  {
    ChildrenWithinRank(root, ranks, s, rank);
    var schemas := s.keywords.oneOf.value;
    a :| && 0 <= a < |schemas|
         && Holds(root, ranks, rank, schemas[a], v, o)
         && forall b :: 0 <= b < |schemas| && b != a ==> !Holds(root, ranks, rank, schemas[b], v, o);
  }

  lemma {:fuel Holds, 0} NotDecides(root: Root, ranks: map<string, nat>, rank: nat, s: Schema, v: Json, o: Oracles)
    requires Evaluable(root, ranks, rank, s) && s.Node?
    ensures CheckNot(root, ranks, rank, s, v, o).Ok? <==> KeywordHolds(root, ranks, rank, s, KNot, v, o)
    decreases Size(v), rank, s, 8
  {
    ChildrenWithinRank(root, ranks, s, rank);
    var k := s.keywords;
    if k.not.Some? {
      CheckAtDecides(root, ranks, rank, k.not.value, v, o);
    }
  }

  lemma {:fuel Holds, 0} ConditionalDecides(root: Root, ranks: map<string, nat>, rank: nat, s: Schema, v: Json, o: Oracles)
    requires Evaluable(root, ranks, rank, s) && s.Node?
    ensures CheckConditional(root, ranks, rank, s, v, o).Ok? <==> KeywordHolds(root, ranks, rank, s, KThen, v, o)
                                                                   && KeywordHolds(root, ranks, rank, s, KElse, v, o)
    decreases Size(v), rank, s, 8
  {
    ChildrenWithinRank(root, ranks, s, rank);
    var k := s.keywords;
    if k.if_.Some? {
      CheckAtDecides(root, ranks, rank, k.if_.value, v, o);
      if k.then_.Some? {
        CheckAtDecides(root, ranks, rank, k.then_.value, v, o);
      }
      if k.else_.Some? {
        CheckAtDecides(root, ranks, rank, k.else_.value, v, o);
      }
    }
  }

  lemma {:fuel Holds, 0} EachOfDecides(root: Root, ranks: map<string, nat>, rank: nat, owner: Schema, schemas: seq<Schema>, v: Json, o: Oracles, i: nat)
    requires RanksOk(root, ranks) && RanksBelow(ranks, RootRank(root))
    requires forall j | 0 <= j < |schemas| :: schemas[j] < owner && WithinRank(root, ranks, schemas[j], rank)
    requires i <= |schemas|
    ensures EachOfSpec(root, ranks, rank, owner, schemas, v, o, i).Ok? <==>
              forall j :: i <= j < |schemas| ==> Holds(root, ranks, rank, schemas[j], v, o)
    decreases Size(v), rank, owner, 6, |schemas| - i
  {
    if i < |schemas| {
      CheckAtDecides(root, ranks, rank, schemas[i], v, o);
      EachOfDecides(root, ranks, rank, owner, schemas, v, o, i + 1);
    }
  }

  lemma {:fuel Holds, 0} AnyOfDecides(root: Root, ranks: map<string, nat>, rank: nat, owner: Schema, schemas: seq<Schema>, v: Json, o: Oracles, i: nat)
    requires RanksOk(root, ranks) && RanksBelow(ranks, RootRank(root))
    requires forall j | 0 <= j < |schemas| :: schemas[j] < owner && WithinRank(root, ranks, schemas[j], rank)
    requires i <= |schemas|
    ensures AnyOfSpec(root, ranks, rank, owner, schemas, v, o, i) <==>
              exists j :: i <= j < |schemas| && Holds(root, ranks, rank, schemas[j], v, o)
    decreases Size(v), rank, owner, 6, |schemas| - i
  {
    if i < |schemas| {
      CheckAtDecides(root, ranks, rank, schemas[i], v, o);
      AnyOfDecides(root, ranks, rank, owner, schemas, v, o, i + 1);
    }
  }

  // No branch from `i` on accepts.
  ghost predicate NoneFrom(root: Root, ranks: map<string, nat>, rank: nat, owner: Schema, schemas: seq<Schema>, v: Json, o: Oracles, i: nat)
    requires RanksOk(root, ranks) && RanksBelow(ranks, RootRank(root))
    requires forall j | 0 <= j < |schemas| :: schemas[j] < owner && WithinRank(root, ranks, schemas[j], rank)
    requires i <= |schemas|
  {
    forall j :: i <= j < |schemas| ==> !Holds(root, ranks, rank, schemas[j], v, o)
  }

  // Of the branches from `i` on, branch `a` accepts and no other does.
  ghost predicate OnlyFrom(root: Root, ranks: map<string, nat>, rank: nat, owner: Schema, schemas: seq<Schema>, v: Json, o: Oracles, i: nat, a: nat)
    requires RanksOk(root, ranks) && RanksBelow(ranks, RootRank(root))
    requires forall j | 0 <= j < |schemas| :: schemas[j] < owner && WithinRank(root, ranks, schemas[j], rank)
    requires i <= |schemas|
  {
    && i <= a < |schemas|
    && Holds(root, ranks, rank, schemas[a], v, o)
    && forall b :: i <= b < |schemas| && b != a ==> !Holds(root, ranks, rank, schemas[b], v, o)
  }

  // The count is zero when no branch accepts, and one when exactly one does.
  lemma {:fuel Holds, 0} CountOfDecides(root: Root, ranks: map<string, nat>, rank: nat, owner: Schema, schemas: seq<Schema>, v: Json, o: Oracles, i: nat)
    requires RanksOk(root, ranks) && RanksBelow(ranks, RootRank(root))
    requires forall j | 0 <= j < |schemas| :: schemas[j] < owner && WithinRank(root, ranks, schemas[j], rank)
    requires i <= |schemas|
    ensures CountOfSpec(root, ranks, rank, owner, schemas, v, o, i) == 0 <==> NoneFrom(root, ranks, rank, owner, schemas, v, o, i)
    ensures CountOfSpec(root, ranks, rank, owner, schemas, v, o, i) == 1 <==> exists a :: OnlyFrom(root, ranks, rank, owner, schemas, v, o, i, a)
    decreases Size(v), rank, owner, 6, |schemas| - i
  {
    if i < |schemas| {
      CheckAtDecides(root, ranks, rank, schemas[i], v, o);
      CountOfDecides(root, ranks, rank, owner, schemas, v, o, i + 1);
      var here := Holds(root, ranks, rank, schemas[i], v, o);
      var rest := CountOfSpec(root, ranks, rank, owner, schemas, v, o, i + 1);
      assert CountOfSpec(root, ranks, rank, owner, schemas, v, o, i) == (if here then 1 else 0) + rest;
      assert NoneFrom(root, ranks, rank, owner, schemas, v, o, i) <==> !here && NoneFrom(root, ranks, rank, owner, schemas, v, o, i + 1);
      if CountOfSpec(root, ranks, rank, owner, schemas, v, o, i) == 1 {
        if here {
          assert NoneFrom(root, ranks, rank, owner, schemas, v, o, i + 1);
          assert OnlyFrom(root, ranks, rank, owner, schemas, v, o, i, i);
        } else {
          var a :| OnlyFrom(root, ranks, rank, owner, schemas, v, o, i + 1, a);
          assert OnlyFrom(root, ranks, rank, owner, schemas, v, o, i, a);
        }
      }
      if exists a :: OnlyFrom(root, ranks, rank, owner, schemas, v, o, i, a) {
        var a :| OnlyFrom(root, ranks, rank, owner, schemas, v, o, i, a);
        if a == i {
          assert NoneFrom(root, ranks, rank, owner, schemas, v, o, i + 1);
        } else {
          assert !here;
          assert OnlyFrom(root, ranks, rank, owner, schemas, v, o, i + 1, a);
        }
      }
    } else {
      assert forall a :: !OnlyFrom(root, ranks, rank, owner, schemas, v, o, i, a);
    }
  }

  // ----- arrays

  ghost predicate PrefixFrom(root: Root, ranks: map<string, nat>, rank: nat, s: Schema, v: Json, o: Oracles, i: nat)
    requires Evaluable(root, ranks, rank, s) && s.Node? && v.Arr? && s.keywords.prefixItems.Schemas?
  {
    ChildrenWithinRank(root, ranks, s, rank);
    forall j :: i <= j < |s.keywords.prefixItems.value| && j < |v.items|
                ==> Holds(root, ranks, RootRank(root), s.keywords.prefixItems.value[j], v.items[j], o)
  }

  ghost predicate ItemsFrom(root: Root, ranks: map<string, nat>, rank: nat, s: Schema, v: Json, o: Oracles, i: nat)
    requires Evaluable(root, ranks, rank, s) && s.Node? && v.Arr? && s.keywords.items.Some?
  {
    ChildrenWithinRank(root, ranks, s, rank);
    forall j :: i <= j < |v.items| ==> Holds(root, ranks, RootRank(root), s.keywords.items.value, v.items[j], o)
  }

  ghost predicate ContainsFrom(root: Root, ranks: map<string, nat>, rank: nat, s: Schema, v: Json, o: Oracles, i: nat)
    requires Evaluable(root, ranks, rank, s) && s.Node? && v.Arr? && s.keywords.contains.Some?
  {
    ChildrenWithinRank(root, ranks, s, rank);
    exists j :: i <= j < |v.items| && Holds(root, ranks, RootRank(root), s.keywords.contains.value, v.items[j], o)
  }

  lemma {:fuel Holds, 0} ArrayDecides(root: Root, ranks: map<string, nat>, rank: nat, s: Schema, v: Json, o: Oracles)
    requires Evaluable(root, ranks, rank, s) && s.Node? && v.Arr?
    ensures CheckArray(root, ranks, rank, s, v, o).Ok? <==> ArrayKeywordsHold(root, ranks, rank, s, v, o)
    decreases Size(v), rank, s, 9
  {
    var k := s.keywords;
    if k.prefixItems.Schemas? {
      PrefixDecides(root, ranks, rank, s, v, o, 0);
    }
    if k.items.Some? {
      var start := if PrefixLength(k) < |v.items| then PrefixLength(k) else |v.items|;
      ItemsDecides(root, ranks, rank, s, v, o, start);
      assert ItemsFrom(root, ranks, rank, s, v, o, start) <==> KeywordHolds(root, ranks, rank, s, KItems, v, o);
    }
    if k.contains.Some? {
      AnyItemDecides(root, ranks, rank, s, v, o, 0);
    }
  }

  lemma {:fuel Holds, 0} PrefixDecides(root: Root, ranks: map<string, nat>, rank: nat, s: Schema, v: Json, o: Oracles, i: nat)
    requires Evaluable(root, ranks, rank, s) && s.Node? && v.Arr? && s.keywords.prefixItems.Schemas?
    ensures PrefixSpec(root, ranks, rank, s, v, o, i).Ok? <==> PrefixFrom(root, ranks, rank, s, v, o, i)
    decreases Size(v), rank, s, 6, |v.items| - i
  {
    var schemas := s.keywords.prefixItems.value;
    if i < |schemas| && i < |v.items| {
      ChildrenWithinRank(root, ranks, s, rank);
      ElementIsSmaller(v, i);
      CheckAtDecides(root, ranks, RootRank(root), schemas[i], v.items[i], o);
      PrefixDecides(root, ranks, rank, s, v, o, i + 1);
    }
  }

  lemma {:fuel Holds, 0} ItemsDecides(root: Root, ranks: map<string, nat>, rank: nat, s: Schema, v: Json, o: Oracles, i: nat)
    requires Evaluable(root, ranks, rank, s) && s.Node? && v.Arr? && s.keywords.items.Some? && i <= |v.items|
    ensures ItemsSpec(root, ranks, rank, s, v, o, i).Ok? <==> ItemsFrom(root, ranks, rank, s, v, o, i)
    decreases Size(v), rank, s, 6, |v.items| - i
  {
    if i < |v.items| {
      ChildrenWithinRank(root, ranks, s, rank);
      ElementIsSmaller(v, i);
      CheckAtDecides(root, ranks, RootRank(root), s.keywords.items.value, v.items[i], o);
      ItemsDecides(root, ranks, rank, s, v, o, i + 1);
    }
  }

  lemma {:fuel Holds, 0} AnyItemDecides(root: Root, ranks: map<string, nat>, rank: nat, s: Schema, v: Json, o: Oracles, i: nat)
    requires Evaluable(root, ranks, rank, s) && s.Node? && v.Arr? && s.keywords.contains.Some? && i <= |v.items|
    ensures AnyItemSpec(root, ranks, rank, s, v, o, i) <==> ContainsFrom(root, ranks, rank, s, v, o, i)
    decreases Size(v), rank, s, 6, |v.items| - i
  {
    if i < |v.items| {
      ChildrenWithinRank(root, ranks, s, rank);
      ElementIsSmaller(v, i);
      CheckAtDecides(root, ranks, RootRank(root), s.keywords.contains.value, v.items[i], o);
      AnyItemDecides(root, ranks, rank, s, v, o, i + 1);
    }
  }

  // ----- objects

  // What `properties` says about member `m`, from entry `p` on.
  ghost predicate NamedFrom(root: Root, ranks: map<string, nat>, rank: nat, s: Schema, v: Json, o: Oracles, m: nat, p: nat)
    requires Evaluable(root, ranks, rank, s) && s.Node? && v.Obj? && m < |v.members| && s.keywords.properties.Properties?
  {
    ChildrenWithinRank(root, ranks, s, rank);
    MemberIsSmaller(v, m);
    forall q :: p <= q < |s.keywords.properties.value| && s.keywords.properties.value[q].0 == v.members[m].0
                ==> Holds(root, ranks, RootRank(root), s.keywords.properties.value[q].1, v.members[m].1, o)
  }

  // What `patternProperties` says about member `m`, from entry `p` on.
  ghost predicate MatchedFrom(root: Root, ranks: map<string, nat>, rank: nat, s: Schema, v: Json, o: Oracles, m: nat, p: nat)
    requires Evaluable(root, ranks, rank, s) && s.Node? && v.Obj? && m < |v.members| && s.keywords.patternProperties.Patterns?
  {
    ChildrenWithinRank(root, ranks, s, rank);
    MemberIsSmaller(v, m);
    forall q :: p <= q < |s.keywords.patternProperties.value|
                && Matches(o, s.keywords.patternProperties.value[q].0, v.members[m].0)
                ==> Holds(root, ranks, RootRank(root), s.keywords.patternProperties.value[q].1, v.members[m].1, o)
  }

  // What `properties`, `patternProperties` and `additionalProperties` say
  // about member `m`.
  ghost predicate MemberHolds(root: Root, ranks: map<string, nat>, rank: nat, s: Schema, v: Json, o: Oracles, m: nat)
    requires Evaluable(root, ranks, rank, s) && s.Node? && v.Obj? && m < |v.members|
  {
    ChildrenWithinRank(root, ranks, s, rank);
    MemberIsSmaller(v, m);
    var k := s.keywords;
    && (k.properties.Properties? ==> NamedFrom(root, ranks, rank, s, v, o, m, 0))
    && (k.patternProperties.Patterns? ==> MatchedFrom(root, ranks, rank, s, v, o, m, 0))
    && (k.additionalProperties.Some? && IsAdditional(k, v.members[m].0, o)
        ==> Holds(root, ranks, RootRank(root), k.additionalProperties.value, v.members[m].1, o))
  }

  ghost predicate MembersFrom(root: Root, ranks: map<string, nat>, rank: nat, s: Schema, v: Json, o: Oracles, m: nat)
    requires Evaluable(root, ranks, rank, s) && s.Node? && v.Obj?
  {
    forall j :: m <= j < |v.members| ==> MemberHolds(root, ranks, rank, s, v, o, j)
  }

  ghost predicate KeysFrom(root: Root, ranks: map<string, nat>, rank: nat, s: Schema, v: Json, o: Oracles, m: nat)
    requires Evaluable(root, ranks, rank, s) && s.Node? && v.Obj? && s.keywords.propertyNames.Some?
  {
    ChildrenWithinRank(root, ranks, s, rank);
    forall j :: m <= j < |v.members|
                ==> (KeyIsSmaller(v, j);
                     Holds(root, ranks, rank, s.keywords.propertyNames.value, Str(v.members[j].0), o))
  }

  // The three keywords that govern members, member by member.
  lemma {:fuel Holds, 0} MembersFromIsTheKeywords(root: Root, ranks: map<string, nat>, rank: nat, s: Schema, v: Json, o: Oracles)
    requires Evaluable(root, ranks, rank, s) && s.Node? && v.Obj?
    ensures MembersFrom(root, ranks, rank, s, v, o, 0) <==>
              && KeywordHolds(root, ranks, rank, s, KProperties, v, o)
              && KeywordHolds(root, ranks, rank, s, KPatternProperties, v, o)
              && KeywordHolds(root, ranks, rank, s, KAdditionalProperties, v, o)
  {
    if MembersFrom(root, ranks, rank, s, v, o, 0) {
      MembersGiveKeywords(root, ranks, rank, s, v, o);
    }
    if && KeywordHolds(root, ranks, rank, s, KProperties, v, o)
      && KeywordHolds(root, ranks, rank, s, KPatternProperties, v, o)
      && KeywordHolds(root, ranks, rank, s, KAdditionalProperties, v, o) {
      KeywordsGiveMembers(root, ranks, rank, s, v, o);
    }
  }

  lemma {:fuel Holds, 0} MembersGiveKeywords(root: Root, ranks: map<string, nat>, rank: nat, s: Schema, v: Json, o: Oracles)
    requires Evaluable(root, ranks, rank, s) && s.Node? && v.Obj?
    requires MembersFrom(root, ranks, rank, s, v, o, 0)
    ensures && KeywordHolds(root, ranks, rank, s, KProperties, v, o)
           && KeywordHolds(root, ranks, rank, s, KPatternProperties, v, o)
           && KeywordHolds(root, ranks, rank, s, KAdditionalProperties, v, o)
  {
    ChildrenWithinRank(root, ranks, s, rank);
    PartsAreSmaller(v);
    var k := s.keywords;
    if k.properties.Properties? {
      forall m, p | 0 <= m < |v.members| && 0 <= p < |k.properties.value|
                    && v.members[m].0 == k.properties.value[p].0
        ensures Holds(root, ranks, RootRank(root), k.properties.value[p].1, v.members[m].1, o)
      {
        assert MemberHolds(root, ranks, rank, s, v, o, m);
        assert NamedFrom(root, ranks, rank, s, v, o, m, 0);
      }
    }
    if k.patternProperties.Patterns? {
      forall m, p | 0 <= m < |v.members| && 0 <= p < |k.patternProperties.value|
                    && Matches(o, k.patternProperties.value[p].0, v.members[m].0)
        ensures Holds(root, ranks, RootRank(root), k.patternProperties.value[p].1, v.members[m].1, o)
      {
        assert MemberHolds(root, ranks, rank, s, v, o, m);
        assert MatchedFrom(root, ranks, rank, s, v, o, m, 0);
      }
    }
    if k.additionalProperties.Some? {
      forall m | 0 <= m < |v.members| && IsAdditional(k, v.members[m].0, o)
        ensures Holds(root, ranks, RootRank(root), k.additionalProperties.value, v.members[m].1, o)
      {
        assert MemberHolds(root, ranks, rank, s, v, o, m);
      }
    }
  }

  lemma {:fuel Holds, 0} KeywordsGiveMembers(root: Root, ranks: map<string, nat>, rank: nat, s: Schema, v: Json, o: Oracles)
    requires Evaluable(root, ranks, rank, s) && s.Node? && v.Obj?
    requires && KeywordHolds(root, ranks, rank, s, KProperties, v, o)
            && KeywordHolds(root, ranks, rank, s, KPatternProperties, v, o)
            && KeywordHolds(root, ranks, rank, s, KAdditionalProperties, v, o)
    ensures MembersFrom(root, ranks, rank, s, v, o, 0)
  {
    ChildrenWithinRank(root, ranks, s, rank);
    PartsAreSmaller(v);
    var k := s.keywords;
    forall m | 0 <= m < |v.members|
      ensures MemberHolds(root, ranks, rank, s, v, o, m)
    {
      if k.properties.Properties? {
        assert NamedFrom(root, ranks, rank, s, v, o, m, 0);
      }
      if k.patternProperties.Patterns? {
        assert MatchedFrom(root, ranks, rank, s, v, o, m, 0);
      }
    }
  }

  lemma {:fuel Holds, 0} ObjectDecides(root: Root, ranks: map<string, nat>, rank: nat, s: Schema, v: Json, o: Oracles)
    requires Evaluable(root, ranks, rank, s) && s.Node? && v.Obj?
    ensures CheckObject(root, ranks, rank, s, v, o).Ok? <==> ObjectKeywordsHold(root, ranks, rank, s, v, o)
    decreases Size(v), rank, s, 9
  {
    var k := s.keywords;
    MembersFromIsTheKeywords(root, ranks, rank, s, v, o);
    if k.properties.Properties? || k.patternProperties.Patterns? || k.additionalProperties.Some? {
      MembersDecide(root, ranks, rank, s, v, o, 0);
    }
    if k.propertyNames.Some? {
      AllKeysDecides(root, ranks, rank, s, v, o, 0);
    }
  }

  lemma {:fuel Holds, 0} MembersDecide(root: Root, ranks: map<string, nat>, rank: nat, s: Schema, v: Json, o: Oracles, m: nat)
    requires Evaluable(root, ranks, rank, s) && s.Node? && v.Obj? && m <= |v.members|
    ensures MembersSpec(root, ranks, rank, s, v, o, m).Ok? <==> MembersFrom(root, ranks, rank, s, v, o, m)
    decreases Size(v), rank, s, 6, |v.members| - m
  {
    if m < |v.members| {
      MemberDecides(root, ranks, rank, s, v, o, m);
      MembersDecide(root, ranks, rank, s, v, o, m + 1);
    }
  }

  lemma {:fuel Holds, 0} MemberDecides(root: Root, ranks: map<string, nat>, rank: nat, s: Schema, v: Json, o: Oracles, m: nat)
    requires Evaluable(root, ranks, rank, s) && s.Node? && v.Obj? && m < |v.members|
    ensures CheckMember(root, ranks, rank, s, v, o, m).Ok? <==> MemberHolds(root, ranks, rank, s, v, o, m)
    decreases Size(v), rank, s, 5
  {
    ChildrenWithinRank(root, ranks, s, rank);
    MemberIsSmaller(v, m);
    var k := s.keywords;
    if k.properties.Properties? {
      NamedDecides(root, ranks, rank, s, v, o, m, 0);
    }
    if k.patternProperties.Patterns? {
      MatchedDecides(root, ranks, rank, s, v, o, m, 0);
    }
    if k.additionalProperties.Some? {
      CheckAtDecides(root, ranks, RootRank(root), k.additionalProperties.value, v.members[m].1, o);
    }
  }

  lemma {:fuel Holds, 0} NamedDecides(root: Root, ranks: map<string, nat>, rank: nat, s: Schema, v: Json, o: Oracles, m: nat, p: nat)
    requires Evaluable(root, ranks, rank, s) && s.Node? && v.Obj? && m < |v.members|
    requires s.keywords.properties.Properties? && p <= |s.keywords.properties.value|
    ensures NamedSpec(root, ranks, rank, s, v, o, m, p).Ok? <==> NamedFrom(root, ranks, rank, s, v, o, m, p)
    decreases Size(v), rank, s, 3, |s.keywords.properties.value| - p
  {
    var entries := s.keywords.properties.value;
    if p < |entries| {
      ChildrenWithinRank(root, ranks, s, rank);
      MemberIsSmaller(v, m);
      CheckAtDecides(root, ranks, RootRank(root), entries[p].1, v.members[m].1, o);
      NamedDecides(root, ranks, rank, s, v, o, m, p + 1);
    }
  }

  lemma {:fuel Holds, 0} MatchedDecides(root: Root, ranks: map<string, nat>, rank: nat, s: Schema, v: Json, o: Oracles, m: nat, p: nat)
    requires Evaluable(root, ranks, rank, s) && s.Node? && v.Obj? && m < |v.members|
    requires s.keywords.patternProperties.Patterns? && p <= |s.keywords.patternProperties.value|
    ensures MatchedSpec(root, ranks, rank, s, v, o, m, p).Ok? <==> MatchedFrom(root, ranks, rank, s, v, o, m, p)
    decreases Size(v), rank, s, 3, |s.keywords.patternProperties.value| - p
  {
    var entries := s.keywords.patternProperties.value;
    if p < |entries| {
      ChildrenWithinRank(root, ranks, s, rank);
      MemberIsSmaller(v, m);
      CheckAtDecides(root, ranks, RootRank(root), entries[p].1, v.members[m].1, o);
      MatchedDecides(root, ranks, rank, s, v, o, m, p + 1);
    }
  }

  lemma {:fuel Holds, 0} AllKeysDecides(root: Root, ranks: map<string, nat>, rank: nat, s: Schema, v: Json, o: Oracles, m: nat)
    requires Evaluable(root, ranks, rank, s) && s.Node? && v.Obj? && s.keywords.propertyNames.Some? && m <= |v.members|
    ensures AllKeysSpec(root, ranks, rank, s, v, o, m) <==> KeysFrom(root, ranks, rank, s, v, o, m)
    decreases Size(v), rank, s, 6, |v.members| - m
  {
    if m < |v.members| {
      ChildrenWithinRank(root, ranks, s, rank);
      KeyIsSmaller(v, m);
      CheckAtDecides(root, ranks, rank, s.keywords.propertyNames.value, Str(v.members[m].0), o);
      AllKeysDecides(root, ranks, rank, s, v, o, m + 1);
    }
  }

  // =====================================================================
  // Theorem K1, second half: a rejection names a keyword the value fails
  // =====================================================================

  // ----- what a reported pointer means

  // `c` is the subschema of `s` under the keyword `kw`, for the keywords that
  // hold one subschema.
  ghost predicate Single(s: Schema, kw: Keyword, c: Schema)
  {
    s.Node? &&
    var k := s.keywords;
    match kw
    case KAdditionalProperties => k.additionalProperties == Some(c)
    case KPropertyNames => k.propertyNames == Some(c)
    case KItems => k.items == Some(c)
    case KContains => k.contains == Some(c)
    case KNot => k.not == Some(c)
    case KIf => k.if_ == Some(c)
    case KThen => k.then_ == Some(c)
    case KElse => k.else_ == Some(c)
    case _ => false
  }

  // `c` is the schema at the position that `token` writes in decimal.
  ghost predicate Indexed(list: SchemaList, token: string, c: Schema)
  {
    list.Schemas? && exists i :: 0 <= i < |list.value| && NatToDecimal(i) == token && list.value[i] == c
  }

  // `c` is the subschema of `s` under the keyword `kw` and then `token`, for
  // the keywords that hold subschemas by name, by Pattern, or by position.
  ghost predicate Keyed(s: Schema, kw: Keyword, token: string, c: Schema)
  {
    s.Node? &&
    var k := s.keywords;
    match kw
    case KProperties =>
      k.properties.Properties? && exists i :: 0 <= i < |k.properties.value| && k.properties.value[i] == (token, c)
    case KPatternProperties =>
      k.patternProperties.Patterns?
      && exists i :: && 0 <= i < |k.patternProperties.value|
                     && PatternKey(k.patternProperties.value[i].0) == token
                     && k.patternProperties.value[i].1 == c
    case KPrefixItems => Indexed(k.prefixItems, token, c)
    case KAnyOf => Indexed(k.anyOf, token, c)
    case KOneOf => Indexed(k.oneOf, token, c)
    case KAllOf => Indexed(k.allOf, token, c)
    case _ => false
  }

  // The JSON Pointer `p`, read from the schema `s`, ends at a keyword that the
  // value `w` fails, or at the schema `false`.
  //
  // The last token is the name of a keyword of a schema object, and what that
  // keyword says (`KeywordHolds`) is false of `w`. The tokens before it walk
  // from `s` into that schema object through keywords that hold subschemas.
  ghost predicate Blames(root: Root, ranks: map<string, nat>, o: Oracles, s: Schema, p: Pointer, w: Json)
    decreases |p|
  {
    if |p| == 0 then s == False
    else
      || (&& |p| == 1 && s.Node?
          && exists kw, rank :: && p[0] == Name(kw) && Evaluable(root, ranks, rank, s)
                                && !KeywordHolds(root, ranks, rank, s, kw, w, o))
      || (exists kw, c :: p[0] == Name(kw) && Single(s, kw, c) && Blames(root, ranks, o, c, p[1..], w))
      || (|p| >= 2 && exists kw, c :: && p[0] == Name(kw) && Keyed(s, kw, p[1], c)
                                      && Blames(root, ranks, o, c, p[2..], w))
  }

  // The same for a pointer that starts at a `$defs` entry of the document.
  ghost predicate EntryBlames(root: Root, ranks: map<string, nat>, o: Oracles, p: Pointer, w: Json)
  {
    |p| >= 2 && p[0] == "$defs" && p[1] in root.defs && Blames(root, ranks, o, root.defs[p[1]], p[2..], w)
  }

  // `c` is the element or member value of `v` that `token` names.
  ghost predicate Part(v: Json, token: string, c: Json)
  {
    || (v.Arr? && exists i :: 0 <= i < |v.items| && NatToDecimal(i) == token && v.items[i] == c)
    || (v.Obj? && exists m :: 0 <= m < |v.members| && v.members[m] == (token, c))
  }

  // The JSON Pointer `p`, read from the value `v`, ends at the value `w`.
  ghost predicate ValueAt(v: Json, p: Pointer, w: Json)
    decreases |p|
  {
    if |p| == 0 then v == w
    else exists c :: Part(v, p[0], c) && ValueAt(c, p[1..], w)
  }

  // What a `Fail` from a check of the schema `s` on the value `v` says: its
  // instance pointer ends at a value inside `v`, and its keyword pointer ends
  // at a keyword which that value fails.
  ghost predicate Explains(root: Root, ranks: map<string, nat>, o: Oracles, s: Schema, v: Json, f: Found)
    requires f.Fail?
  {
    exists w :: && ValueAt(v, f.instance, w)
                && (if f.anchored then EntryBlames(root, ranks, o, f.keyword, w)
                    else Blames(root, ranks, o, s, f.keyword, w))
  }

  // A keyword that fails a value refutes the schema object that holds it.
  lemma KeywordFailureRefutes(root: Root, ranks: map<string, nat>, rank: nat, s: Schema, v: Json, o: Oracles, kw: Keyword)
    requires Evaluable(root, ranks, rank, s) && s.Node?
    requires !KeywordHolds(root, ranks, rank, s, kw, v, o)
    ensures !Holds(root, ranks, rank, s, v, o)
  {
    HoldsByKeyword(root, ranks, rank, s, v, o);
  }

  // ----- the three ways a failure is reported

  lemma {:fuel Holds, 0} {:fuel KeywordHolds, 0} BlameExplains(root: Root, ranks: map<string, nat>, rank: nat, s: Schema, v: Json, o: Oracles, kw: Keyword)
    requires Evaluable(root, ranks, rank, s) && s.Node?
    requires !KeywordHolds(root, ranks, rank, s, kw, v, o)
    ensures Explains(root, ranks, o, s, v, Blame(kw))
  {
    assert ValueAt(v, [], v);
    assert Blames(root, ranks, o, s, [Name(kw)], v);
  }

  // `steps` lead from the schema `s` to its subschema `c`.
  ghost predicate Steps(s: Schema, steps: Pointer, c: Schema)
  {
    || (|steps| == 1 && exists kw :: steps[0] == Name(kw) && Single(s, kw, c))
    || (|steps| == 2 && exists kw :: steps[0] == Name(kw) && Keyed(s, kw, steps[1], c))
  }

  // `into` leads from the value `v` to `part`: nowhere, or to one element or
  // member value.
  ghost predicate Into(v: Json, into: Pointer, part: Json)
  {
    (into == [] && part == v) || (|into| == 1 && Part(v, into[0], part))
  }

  lemma {:fuel Holds, 0} {:fuel KeywordHolds, 0} UnderExplains(
    root: Root, ranks: map<string, nat>, o: Oracles, s: Schema, v: Json, c: Schema, part: Json, f: Found,
    steps: Pointer, into: Pointer)
    requires f.Fail? && Explains(root, ranks, o, c, part, f)
    requires Steps(s, steps, c) && Into(v, into, part)
    ensures Explains(root, ranks, o, s, v, Under(f, steps, into))
  {
    var w :| && ValueAt(part, f.instance, w)
             && (if f.anchored then EntryBlames(root, ranks, o, f.keyword, w) else Blames(root, ranks, o, c, f.keyword, w));
    var instance := into + f.instance;
    if into == [] {
      assert instance == f.instance;
    } else {
      assert instance[0] == into[0] && instance[1..] == f.instance;
      assert Part(v, instance[0], part) && ValueAt(part, instance[1..], w);
    }
    assert ValueAt(v, instance, w);
    if !f.anchored {
      var p := steps + f.keyword;
      if |steps| == 1 {
        var kw :| steps[0] == Name(kw) && Single(s, kw, c);
        assert p[0] == Name(kw) && p[1..] == f.keyword;
        assert Single(s, kw, c) && Blames(root, ranks, o, c, p[1..], w);
      } else {
        var kw :| steps[0] == Name(kw) && Keyed(s, kw, steps[1], c);
        assert p[0] == Name(kw) && p[1] == steps[1] && p[2..] == f.keyword;
        assert Keyed(s, kw, p[1], c) && Blames(root, ranks, o, c, p[2..], w);
      }
      assert Blames(root, ranks, o, s, p, w);
    }
  }

  lemma {:fuel Holds, 0} {:fuel KeywordHolds, 0} InEntryExplains(
    root: Root, ranks: map<string, nat>, o: Oracles, name: string, s: Schema, v: Json, f: Found)
    requires f.Fail? && name in root.defs && Explains(root, ranks, o, root.defs[name], v, f)
    ensures Explains(root, ranks, o, s, v, InEntry(f, name))
  {
    var w :| && ValueAt(v, f.instance, w)
             && (if f.anchored then EntryBlames(root, ranks, o, f.keyword, w)
                 else Blames(root, ranks, o, root.defs[name], f.keyword, w));
    if !f.anchored {
      var p := ["$defs", name] + f.keyword;
      assert p[0] == "$defs" && p[1] == name && p[2..] == f.keyword;
      assert EntryBlames(root, ranks, o, p, w);
    }
  }

  // ----- one lemma per function of the checker

  lemma {:fuel Holds, 0} CheckAtExplains(root: Root, ranks: map<string, nat>, rank: nat, s: Schema, v: Json, o: Oracles)
    requires Evaluable(root, ranks, rank, s)
    ensures CheckAt(root, ranks, rank, s, v, o).Fail? ==> Explains(root, ranks, o, s, v, CheckAt(root, ranks, rank, s, v, o))
    decreases Size(v), rank, s, 10
  {
    if s.False? {
      assert ValueAt(v, [], v);
      assert Blames(root, ranks, o, s, [], v);
    } else if s.Node? {
      if CheckValueKeywords(s.keywords, v, o).Fail? {
        ValueKeywordsExplain(root, ranks, rank, s, v, o);
      } else if CheckSame(root, ranks, rank, s, v, o).Fail? {
        SameExplains(root, ranks, rank, s, v, o);
      } else if v.Arr? {
        ArrayExplains(root, ranks, rank, s, v, o);
      } else if v.Obj? {
        ObjectExplains(root, ranks, rank, s, v, o);
      }
    }
  }

  lemma {:fuel Holds, 0} ValueKeywordsExplain(root: Root, ranks: map<string, nat>, rank: nat, s: Schema, v: Json, o: Oracles)
    requires Evaluable(root, ranks, rank, s) && s.Node?
    ensures CheckValueKeywords(s.keywords, v, o).Fail? ==>
              Explains(root, ranks, o, s, v, CheckValueKeywords(s.keywords, v, o))
  {
    var k := s.keywords;
    if !Passes(k, KType, v, o) {
      PassesDecides(k, KType, v, o);
      BlameExplains(root, ranks, rank, s, v, o, KType);
    } else if !Passes(k, KEnum, v, o) {
      PassesDecides(k, KEnum, v, o);
      BlameExplains(root, ranks, rank, s, v, o, KEnum);
    } else if !Passes(k, KConst, v, o) {
      PassesDecides(k, KConst, v, o);
      BlameExplains(root, ranks, rank, s, v, o, KConst);
    } else if !Passes(k, KFormat, v, o) {
      PassesDecides(k, KFormat, v, o);
      BlameExplains(root, ranks, rank, s, v, o, KFormat);
    } else if !Passes(k, KPattern, v, o) {
      PassesDecides(k, KPattern, v, o);
      BlameExplains(root, ranks, rank, s, v, o, KPattern);
    } else if !Passes(k, KMinLength, v, o) {
      PassesDecides(k, KMinLength, v, o);
      BlameExplains(root, ranks, rank, s, v, o, KMinLength);
    } else if !Passes(k, KMaxLength, v, o) {
      PassesDecides(k, KMaxLength, v, o);
      BlameExplains(root, ranks, rank, s, v, o, KMaxLength);
    } else if !Passes(k, KMinimum, v, o) {
      PassesDecides(k, KMinimum, v, o);
      BlameExplains(root, ranks, rank, s, v, o, KMinimum);
    } else if !Passes(k, KMaximum, v, o) {
      PassesDecides(k, KMaximum, v, o);
      BlameExplains(root, ranks, rank, s, v, o, KMaximum);
    } else if !Passes(k, KExclusiveMinimum, v, o) {
      PassesDecides(k, KExclusiveMinimum, v, o);
      BlameExplains(root, ranks, rank, s, v, o, KExclusiveMinimum);
    } else if !Passes(k, KExclusiveMaximum, v, o) {
      PassesDecides(k, KExclusiveMaximum, v, o);
      BlameExplains(root, ranks, rank, s, v, o, KExclusiveMaximum);
    } else if !Passes(k, KMinItems, v, o) {
      PassesDecides(k, KMinItems, v, o);
      BlameExplains(root, ranks, rank, s, v, o, KMinItems);
    } else if !Passes(k, KMaxItems, v, o) {
      PassesDecides(k, KMaxItems, v, o);
      BlameExplains(root, ranks, rank, s, v, o, KMaxItems);
    } else if !Passes(k, KUniqueItems, v, o) {
      PassesDecides(k, KUniqueItems, v, o);
      BlameExplains(root, ranks, rank, s, v, o, KUniqueItems);
    } else if !Passes(k, KMinProperties, v, o) {
      PassesDecides(k, KMinProperties, v, o);
      BlameExplains(root, ranks, rank, s, v, o, KMinProperties);
    } else if !Passes(k, KMaxProperties, v, o) {
      PassesDecides(k, KMaxProperties, v, o);
      BlameExplains(root, ranks, rank, s, v, o, KMaxProperties);
    } else if !Passes(k, KRequired, v, o) {
      PassesDecides(k, KRequired, v, o);
      BlameExplains(root, ranks, rank, s, v, o, KRequired);
    } else if !Passes(k, KDependentRequired, v, o) {
      PassesDecides(k, KDependentRequired, v, o);
      BlameExplains(root, ranks, rank, s, v, o, KDependentRequired);
    }
  }

  lemma {:fuel Holds, 0} SameExplains(root: Root, ranks: map<string, nat>, rank: nat, s: Schema, v: Json, o: Oracles)
    requires Evaluable(root, ranks, rank, s) && s.Node?
    ensures CheckSame(root, ranks, rank, s, v, o).Fail? ==> Explains(root, ranks, o, s, v, CheckSame(root, ranks, rank, s, v, o))
    decreases Size(v), rank, s, 9
  {
    if CheckRef(root, ranks, rank, s, v, o).Fail? {
      RefExplains(root, ranks, rank, s, v, o);
    } else if CheckAllOf(root, ranks, rank, s, v, o).Fail? {
      AllOfExplains(root, ranks, rank, s, v, o);
    } else if CheckAnyOf(root, ranks, rank, s, v, o).Fail? {
      AnyOfExplains(root, ranks, rank, s, v, o);
    } else if CheckOneOf(root, ranks, rank, s, v, o).Fail? {
      OneOfExplains(root, ranks, rank, s, v, o);
    } else if CheckNot(root, ranks, rank, s, v, o).Fail? {
      NotExplains(root, ranks, rank, s, v, o);
    } else {
      ConditionalExplains(root, ranks, rank, s, v, o);
    }
  }

  lemma {:fuel Holds, 0} RefExplains(root: Root, ranks: map<string, nat>, rank: nat, s: Schema, v: Json, o: Oracles)
    requires Evaluable(root, ranks, rank, s) && s.Node?
    ensures CheckRef(root, ranks, rank, s, v, o).Fail? ==> Explains(root, ranks, o, s, v, CheckRef(root, ranks, rank, s, v, o))
    decreases Size(v), rank, s, 8
  {
    ChildrenWithinRank(root, ranks, s, rank);
    var k := s.keywords;
    if k.ref.Some? {
      var name := k.ref.value;
      var a := CheckAt(root, ranks, ranks[name], root.defs[name], v, o);
      if a.Fail? {
        CheckAtExplains(root, ranks, ranks[name], root.defs[name], v, o);
        InEntryExplains(root, ranks, o, name, s, v, a);
      }
    }
  }

  lemma {:fuel Holds, 0} AllOfExplains(root: Root, ranks: map<string, nat>, rank: nat, s: Schema, v: Json, o: Oracles)
    requires Evaluable(root, ranks, rank, s) && s.Node?
    ensures CheckAllOf(root, ranks, rank, s, v, o).Fail? ==> Explains(root, ranks, o, s, v, CheckAllOf(root, ranks, rank, s, v, o))
    decreases Size(v), rank, s, 8
  {
    ChildrenWithinRank(root, ranks, s, rank);
    if s.keywords.allOf.Schemas? {
      EachOfExplains(root, ranks, rank, s, v, o, 0);
      assert CheckAllOf(root, ranks, rank, s, v, o)
          == EachOfSpec(root, ranks, rank, s, s.keywords.allOf.value, v, o, 0);
    }
  }

  lemma {:fuel Holds, 0} EachOfExplains(root: Root, ranks: map<string, nat>, rank: nat, s: Schema, v: Json, o: Oracles, i: nat)
    requires Evaluable(root, ranks, rank, s) && s.Node? && s.keywords.allOf.Schemas? && i <= |s.keywords.allOf.value|
    ensures (ChildrenWithinRank(root, ranks, s, rank);
             var f := EachOfSpec(root, ranks, rank, s, s.keywords.allOf.value, v, o, i);
             f.Fail? ==> Explains(root, ranks, o, s, v, f))
    decreases Size(v), rank, s, 6, |s.keywords.allOf.value| - i
  {
    ChildrenWithinRank(root, ranks, s, rank);
    var schemas := s.keywords.allOf.value;
    if i < |schemas| {
      var r := CheckAt(root, ranks, rank, schemas[i], v, o);
      if r.Fail? {
        CheckAtExplains(root, ranks, rank, schemas[i], v, o);
        var steps := [Name(KAllOf), NatToDecimal(i)];
        assert Keyed(s, KAllOf, steps[1], schemas[i]);
        UnderExplains(root, ranks, o, s, v, schemas[i], v, r, steps, []);
      } else {
        EachOfExplains(root, ranks, rank, s, v, o, i + 1);
      }
    }
  }

  lemma {:fuel Holds, 0} AnyOfExplains(root: Root, ranks: map<string, nat>, rank: nat, s: Schema, v: Json, o: Oracles)
    requires Evaluable(root, ranks, rank, s) && s.Node?
    ensures CheckAnyOf(root, ranks, rank, s, v, o).Fail? ==> Explains(root, ranks, o, s, v, CheckAnyOf(root, ranks, rank, s, v, o))
    decreases Size(v), rank, s, 8
  {
    if CheckAnyOf(root, ranks, rank, s, v, o).Fail? {
      AnyOfBranchDecides(root, ranks, rank, s, v, o);
      BlameExplains(root, ranks, rank, s, v, o, KAnyOf);
    }
  }

  lemma {:fuel Holds, 0} OneOfExplains(root: Root, ranks: map<string, nat>, rank: nat, s: Schema, v: Json, o: Oracles)
    requires Evaluable(root, ranks, rank, s) && s.Node?
    ensures CheckOneOf(root, ranks, rank, s, v, o).Fail? ==> Explains(root, ranks, o, s, v, CheckOneOf(root, ranks, rank, s, v, o))
    decreases Size(v), rank, s, 8
  {
    if CheckOneOf(root, ranks, rank, s, v, o).Fail? {
      OneOfDecides(root, ranks, rank, s, v, o);
      BlameExplains(root, ranks, rank, s, v, o, KOneOf);
    }
  }

  lemma {:fuel Holds, 0} NotExplains(root: Root, ranks: map<string, nat>, rank: nat, s: Schema, v: Json, o: Oracles)
    requires Evaluable(root, ranks, rank, s) && s.Node?
    ensures CheckNot(root, ranks, rank, s, v, o).Fail? ==> Explains(root, ranks, o, s, v, CheckNot(root, ranks, rank, s, v, o))
    decreases Size(v), rank, s, 8
  {
    if CheckNot(root, ranks, rank, s, v, o).Fail? {
      NotDecides(root, ranks, rank, s, v, o);
      BlameExplains(root, ranks, rank, s, v, o, KNot);
    }
  }

  lemma {:fuel Holds, 0} ConditionalExplains(root: Root, ranks: map<string, nat>, rank: nat, s: Schema, v: Json, o: Oracles)
    requires Evaluable(root, ranks, rank, s) && s.Node?
    ensures CheckConditional(root, ranks, rank, s, v, o).Fail? ==> Explains(root, ranks, o, s, v, CheckConditional(root, ranks, rank, s, v, o))
    decreases Size(v), rank, s, 8
  {
    ChildrenWithinRank(root, ranks, s, rank);
    var k := s.keywords;
    if k.if_.Some? {
      if CheckAt(root, ranks, rank, k.if_.value, v, o).Ok? {
        if k.then_.Some? {
          var c := CheckAt(root, ranks, rank, k.then_.value, v, o);
          if c.Fail? {
            CheckAtExplains(root, ranks, rank, k.then_.value, v, o);
            var steps := [Name(KThen)];
            assert Single(s, KThen, k.then_.value);
            UnderExplains(root, ranks, o, s, v, k.then_.value, v, c, steps, []);
          }
        }
      } else if k.else_.Some? {
        var c := CheckAt(root, ranks, rank, k.else_.value, v, o);
        if c.Fail? {
          CheckAtExplains(root, ranks, rank, k.else_.value, v, o);
          var steps := [Name(KElse)];
          assert Single(s, KElse, k.else_.value);
          UnderExplains(root, ranks, o, s, v, k.else_.value, v, c, steps, []);
        }
      }
    }
  }

  // ----- arrays

  lemma {:fuel Holds, 0} ArrayExplains(root: Root, ranks: map<string, nat>, rank: nat, s: Schema, v: Json, o: Oracles)
    requires Evaluable(root, ranks, rank, s) && s.Node? && v.Arr?
    ensures CheckArray(root, ranks, rank, s, v, o).Fail? ==> Explains(root, ranks, o, s, v, CheckArray(root, ranks, rank, s, v, o))
    decreases Size(v), rank, s, 9
  {
    var k := s.keywords;
    var start := if PrefixLength(k) < |v.items| then PrefixLength(k) else |v.items|;
    if k.prefixItems.Schemas? && Prefix(root, ranks, rank, s, v, o, 0).Fail? {
      PrefixExplains(root, ranks, rank, s, v, o, 0);
    } else if k.items.Some? && Items(root, ranks, rank, s, v, o, start).Fail? {
      ItemsExplains(root, ranks, rank, s, v, o, start);
    } else if k.contains.Some? && !AnyItem(root, ranks, rank, s, v, o, 0) {
      AnyItemDecides(root, ranks, rank, s, v, o, 0);
      assert !ContainsFrom(root, ranks, rank, s, v, o, 0);
      assert !KeywordHolds(root, ranks, rank, s, KContains, v, o);
      BlameExplains(root, ranks, rank, s, v, o, KContains);
    }
  }

  lemma {:fuel Holds, 0} PrefixExplains(root: Root, ranks: map<string, nat>, rank: nat, s: Schema, v: Json, o: Oracles, i: nat)
    requires Evaluable(root, ranks, rank, s) && s.Node? && v.Arr? && s.keywords.prefixItems.Schemas?
    ensures PrefixSpec(root, ranks, rank, s, v, o, i).Fail? ==> Explains(root, ranks, o, s, v, PrefixSpec(root, ranks, rank, s, v, o, i))
    decreases Size(v), rank, s, 6, |v.items| - i
  {
    var schemas := s.keywords.prefixItems.value;
    if i < |schemas| && i < |v.items| {
      ChildrenWithinRank(root, ranks, s, rank);
      ElementIsSmaller(v, i);
      var r := CheckAt(root, ranks, RootRank(root), schemas[i], v.items[i], o);
      if r.Fail? {
        CheckAtExplains(root, ranks, RootRank(root), schemas[i], v.items[i], o);
        var steps := [Name(KPrefixItems), NatToDecimal(i)];
        var into := [NatToDecimal(i)];
        assert Keyed(s, KPrefixItems, steps[1], schemas[i]);
        assert Part(v, into[0], v.items[i]);
        UnderExplains(root, ranks, o, s, v, schemas[i], v.items[i], r, steps, into);
      } else {
        PrefixExplains(root, ranks, rank, s, v, o, i + 1);
      }
    }
  }

  lemma {:fuel Holds, 0} ItemsExplains(root: Root, ranks: map<string, nat>, rank: nat, s: Schema, v: Json, o: Oracles, i: nat)
    requires Evaluable(root, ranks, rank, s) && s.Node? && v.Arr? && s.keywords.items.Some? && i <= |v.items|
    ensures ItemsSpec(root, ranks, rank, s, v, o, i).Fail? ==> Explains(root, ranks, o, s, v, ItemsSpec(root, ranks, rank, s, v, o, i))
    decreases Size(v), rank, s, 6, |v.items| - i
  {
    if i < |v.items| {
      ChildrenWithinRank(root, ranks, s, rank);
      ElementIsSmaller(v, i);
      var c := s.keywords.items.value;
      var r := CheckAt(root, ranks, RootRank(root), c, v.items[i], o);
      if r.Fail? {
        CheckAtExplains(root, ranks, RootRank(root), c, v.items[i], o);
        var steps := [Name(KItems)];
        var into := [NatToDecimal(i)];
        assert Single(s, KItems, c);
        assert Part(v, into[0], v.items[i]);
        UnderExplains(root, ranks, o, s, v, c, v.items[i], r, steps, into);
      } else {
        ItemsExplains(root, ranks, rank, s, v, o, i + 1);
      }
    }
  }

  // ----- objects

  lemma {:fuel Holds, 0} ObjectExplains(root: Root, ranks: map<string, nat>, rank: nat, s: Schema, v: Json, o: Oracles)
    requires Evaluable(root, ranks, rank, s) && s.Node? && v.Obj?
    ensures CheckObject(root, ranks, rank, s, v, o).Fail? ==> Explains(root, ranks, o, s, v, CheckObject(root, ranks, rank, s, v, o))
    decreases Size(v), rank, s, 9
  {
    var k := s.keywords;
    if (k.properties.Properties? || k.patternProperties.Patterns? || k.additionalProperties.Some?)
       && Members(root, ranks, rank, s, v, o, 0).Fail? {
      MembersExplain(root, ranks, rank, s, v, o, 0);
    } else if k.propertyNames.Some? && !AllKeys(root, ranks, rank, s, v, o, 0) {
      AllKeysDecides(root, ranks, rank, s, v, o, 0);
      assert !KeysFrom(root, ranks, rank, s, v, o, 0);
      assert !KeywordHolds(root, ranks, rank, s, KPropertyNames, v, o);
      BlameExplains(root, ranks, rank, s, v, o, KPropertyNames);
    }
  }

  lemma {:fuel Holds, 0} MembersExplain(root: Root, ranks: map<string, nat>, rank: nat, s: Schema, v: Json, o: Oracles, m: nat)
    requires Evaluable(root, ranks, rank, s) && s.Node? && v.Obj? && m <= |v.members|
    ensures MembersSpec(root, ranks, rank, s, v, o, m).Fail? ==> Explains(root, ranks, o, s, v, MembersSpec(root, ranks, rank, s, v, o, m))
    decreases Size(v), rank, s, 6, |v.members| - m
  {
    if m < |v.members| {
      if CheckMember(root, ranks, rank, s, v, o, m).Fail? {
        MemberExplains(root, ranks, rank, s, v, o, m);
      } else {
        MembersExplain(root, ranks, rank, s, v, o, m + 1);
      }
    }
  }

  lemma {:fuel Holds, 0} MemberExplains(root: Root, ranks: map<string, nat>, rank: nat, s: Schema, v: Json, o: Oracles, m: nat)
    requires Evaluable(root, ranks, rank, s) && s.Node? && v.Obj? && m < |v.members|
    ensures CheckMember(root, ranks, rank, s, v, o, m).Fail? ==> Explains(root, ranks, o, s, v, CheckMember(root, ranks, rank, s, v, o, m))
    decreases Size(v), rank, s, 5
  {
    ChildrenWithinRank(root, ranks, s, rank);
    MemberIsSmaller(v, m);
    var k := s.keywords;
    var key := v.members[m].0;
    if k.properties.Properties? && Named(root, ranks, rank, s, v, o, m, 0).Fail? {
      NamedExplains(root, ranks, rank, s, v, o, m, 0);
    } else if k.patternProperties.Patterns? && Matched(root, ranks, rank, s, v, o, m, 0).Fail? {
      MatchedExplains(root, ranks, rank, s, v, o, m, 0);
    } else if k.additionalProperties.Some? && IsAdditional(k, key, o) {
      var c := k.additionalProperties.value;
      var r := CheckAt(root, ranks, RootRank(root), c, v.members[m].1, o);
      if r.Fail? {
        CheckAtExplains(root, ranks, RootRank(root), c, v.members[m].1, o);
        var steps := [Name(KAdditionalProperties)];
        var into := [key];
        assert Single(s, KAdditionalProperties, c);
        assert v.members[m] == (into[0], v.members[m].1);
        assert Part(v, into[0], v.members[m].1);
        UnderExplains(root, ranks, o, s, v, c, v.members[m].1, r, steps, into);
      }
    }
  }

  lemma {:fuel Holds, 0} NamedExplains(root: Root, ranks: map<string, nat>, rank: nat, s: Schema, v: Json, o: Oracles, m: nat, p: nat)
    requires Evaluable(root, ranks, rank, s) && s.Node? && v.Obj? && m < |v.members|
    requires s.keywords.properties.Properties? && p <= |s.keywords.properties.value|
    ensures NamedSpec(root, ranks, rank, s, v, o, m, p).Fail? ==> Explains(root, ranks, o, s, v, NamedSpec(root, ranks, rank, s, v, o, m, p))
    decreases Size(v), rank, s, 3, |s.keywords.properties.value| - p
  {
    var entries := s.keywords.properties.value;
    var key := v.members[m].0;
    if p < |entries| {
      if entries[p].0 != key {
        NamedExplains(root, ranks, rank, s, v, o, m, p + 1);
      } else {
        ChildrenWithinRank(root, ranks, s, rank);
        MemberIsSmaller(v, m);
        var r := CheckAt(root, ranks, RootRank(root), entries[p].1, v.members[m].1, o);
        if r.Fail? {
          CheckAtExplains(root, ranks, RootRank(root), entries[p].1, v.members[m].1, o);
          var steps := [Name(KProperties), key];
          var into := [key];
          assert entries[p] == (steps[1], entries[p].1);
          assert Keyed(s, KProperties, steps[1], entries[p].1);
          assert v.members[m] == (into[0], v.members[m].1);
          assert Part(v, into[0], v.members[m].1);
          UnderExplains(root, ranks, o, s, v, entries[p].1, v.members[m].1, r, steps, into);
        } else {
          NamedExplains(root, ranks, rank, s, v, o, m, p + 1);
        }
      }
    }
  }

  lemma {:fuel Holds, 0} MatchedExplains(root: Root, ranks: map<string, nat>, rank: nat, s: Schema, v: Json, o: Oracles, m: nat, p: nat)
    requires Evaluable(root, ranks, rank, s) && s.Node? && v.Obj? && m < |v.members|
    requires s.keywords.patternProperties.Patterns? && p <= |s.keywords.patternProperties.value|
    ensures MatchedSpec(root, ranks, rank, s, v, o, m, p).Fail? ==> Explains(root, ranks, o, s, v, MatchedSpec(root, ranks, rank, s, v, o, m, p))
    decreases Size(v), rank, s, 3, |s.keywords.patternProperties.value| - p
  {
    var entries := s.keywords.patternProperties.value;
    var key := v.members[m].0;
    if p < |entries| {
      if !Matches(o, entries[p].0, key) {
        MatchedExplains(root, ranks, rank, s, v, o, m, p + 1);
      } else {
        ChildrenWithinRank(root, ranks, s, rank);
        MemberIsSmaller(v, m);
        var r := CheckAt(root, ranks, RootRank(root), entries[p].1, v.members[m].1, o);
        if r.Fail? {
          CheckAtExplains(root, ranks, RootRank(root), entries[p].1, v.members[m].1, o);
          var steps := [Name(KPatternProperties), PatternKey(entries[p].0)];
          var into := [key];
          assert Keyed(s, KPatternProperties, steps[1], entries[p].1);
          assert v.members[m] == (into[0], v.members[m].1);
          assert Part(v, into[0], v.members[m].1);
          UnderExplains(root, ranks, o, s, v, entries[p].1, v.members[m].1, r, steps, into);
        } else {
          MatchedExplains(root, ranks, rank, s, v, o, m, p + 1);
        }
      }
    }
  }

  // =====================================================================
  // Theorem K1
  // =====================================================================

  // What a `Reject` of a check of the document `root` on the value `v` says:
  // `instance`, read from `v`, ends at a value inside `v`; `keyword`, read from
  // the root schema or from `/$defs/<name>`, ends at a keyword of the document
  // which that value fails (or at a schema `false`).
  ghost predicate NamesFailure(root: Root, v: Json, o: Oracles, keyword: Pointer, instance: Pointer)
    requires Guarded(root)
  {
    exists w :: && ValueAt(v, instance, w)
                && (|| Blames(root, Ranks(root), o, root.schema, keyword, w)
                    || EntryBlames(root, Ranks(root), o, keyword, w))
  }

  // Kernel theorem K1 (Requirements 37.1 and 36.3). For every Guarded schema
  // document, every value, and whatever the oracles answer: the checker accepts
  // exactly the values `Valid` accepts, and what it rejects it rejects with a
  // keyword the value fails.
  //
  // Mutation register (verification/mutations.toml, K1). A code mutation,
  // `Passes` comparing `maxLength` with the length of a string in UTF-16
  // code units, makes `PassesDecides` fail, on which this
  // lemma rests. A statement mutation, dropping `requires Guarded(root)`, makes
  // this lemma fail: `Check` and `Valid` are not defined without it.
  lemma CheckCorrect(root: Root, v: Json, o: Oracles)
    requires Guarded(root)
    ensures Check(root, v, o).Accept? <==> Valid.Valid(root, v, o)
    ensures Check(root, v, o).Reject? ==>
              NamesFailure(root, v, o, Check(root, v, o).keyword, Check(root, v, o).instance)
  {
    var ranks := Ranks(root);
    RootIsWithinRank(root, ranks);
    CheckAtDecides(root, ranks, RootRank(root), root.schema, v, o);
    CheckAtExplains(root, ranks, RootRank(root), root.schema, v, o);
  }

  // The same for a `$defs` entry.
  lemma CheckEntryCorrect(root: Root, name: string, v: Json, o: Oracles)
    requires Guarded(root) && name in root.defs
    ensures CheckEntry(root, name, v, o).Accept? <==> ValidEntry(root, name, v, o)
    ensures CheckEntry(root, name, v, o).Reject? ==>
              NamesFailure(root, v, o, CheckEntry(root, name, v, o).keyword, CheckEntry(root, name, v, o).instance)
  {
    var ranks := Ranks(root);
    EntryIsWithinRank(root, ranks, name);
    CheckAtDecides(root, ranks, ranks[name], root.defs[name], v, o);
    CheckAtExplains(root, ranks, ranks[name], root.defs[name], v, o);
    var f := CheckAt(root, ranks, ranks[name], root.defs[name], v, o);
    if f.Fail? {
      InEntryExplains(root, ranks, o, name, root.defs[name], v, f);
    }
  }

  // ---------------------------------------------------------------------
  // Examples: each pins one point of what a `Reject` holds
  // ---------------------------------------------------------------------

  // The verdict on a schema without references, for the examples.
  ghost function VerdictOf(s: Schema, v: Json, o: Oracles): Verdict
    requires Refs(s, false) == {}
  {
    NoReferencesIsEvaluable(s);
    Check(Alone(s), v, o)
  }

  // {"type": [name]}
  ghost function OfTypeNamed(name: string): Schema
  {
    Node(EmptyKeywords.(type_ := Some([name])))
  }

  // A keyword that looks at the value is reported by name at the value; the
  // schema `false` is reported as itself.
  lemma ExampleRejectNamesTheKeyword(o: Oracles)
    ensures VerdictOf(OfTypeNamed("integer"), Num(1.0), o) == Accept
    ensures VerdictOf(OfTypeNamed("integer"), Str("a"), o) == Reject(["type"], [])
    ensures VerdictOf(False, Null, o) == Reject([], [])
  {
    var integer := OfTypeNamed("integer");
    assert HasType(Num(1.0), integer.keywords.type_.value[0]);
  }

  // Of two failed keywords the first in the checker's order is reported.
  lemma ExampleFirstFailureInOrder(o: Oracles)
    ensures VerdictOf(Node(EmptyKeywords.(type_ := Some(["string"]), const_ := Some(Num(1.0)))), Null, o)
         == Reject(["type"], [])
    ensures VerdictOf(Node(EmptyKeywords.(const_ := Some(Num(1.0)), minimum := Some(5.0))), Num(2.0), o)
         == Reject(["const"], [])
  {
  }

  // A failure inside a member is reported as the keyword inside the subschema,
  // at the member.
  lemma ExampleRejectInsideAMember(o: Oracles)
    ensures VerdictOf(Node(EmptyKeywords.(properties := Properties([("a", OfTypeNamed("null"))]))),
                      Obj([("a", Bool(true))]), o)
         == Reject(["properties", "a", "type"], ["a"])
  {
    var s := Node(EmptyKeywords.(properties := Properties([("a", OfTypeNamed("null"))])));
    assert s.keywords.properties.value[0].1 == OfTypeNamed("null");
    assert Refs(OfTypeNamed("null"), false) == {};
    assert Refs(s, false) == {};
    var v := Obj([("a", Bool(true))]);
    NoReferencesIsEvaluable(s);
    var ranks: map<string, nat> := map[];
    var member := CheckAt(Alone(s), ranks, 0, OfTypeNamed("null"), Bool(true), o);
    assert member == Fail(["type"], false, []);
    assert NamedSpec(Alone(s), ranks, 0, s, v, o, 0, 1) == Ok;
    assert NamedSpec(Alone(s), ranks, 0, s, v, o, 0, 0) == Under(member, ["properties", "a"], ["a"]);
    assert ["properties", "a"] + ["type"] == ["properties", "a", "type"];
    assert CheckMember(Alone(s), ranks, 0, s, v, o, 0) == Fail(["properties", "a", "type"], false, ["a"]);
    assert MembersSpec(Alone(s), ranks, 0, s, v, o, 0) == Fail(["properties", "a", "type"], false, ["a"]);
  }
}
