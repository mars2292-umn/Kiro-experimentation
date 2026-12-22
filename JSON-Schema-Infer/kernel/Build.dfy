// Reference constructors for the closing Constraints (Requirement 37.5).
//
// A closing Constraint is one the Inferrer builds from the values it observed
// and that accepts no more than they allow: an `enum`, a bound, a `required`
// list, a closed Record, a Tuple, `uniqueItems`, and the Constraints on the
// keys of a Map. Each function here takes a finite sequence of observed
// values and returns the keywords of that Constraint. Each is total: where a
// Constraint can be built only from suitable arguments (a bound no observed
// quantity violates, subschemas that cover the observed keys), the function
// answers `Violated` for the others.
//
// The subschemas a Constraint holds (the `properties` of a closed Record, the
// positions of a Tuple, the `propertyNames` schema) are arguments. A lemma
// about such a constructor assumes that each of them accepts the values
// observed under it, and concludes that the Constraint accepts every observed
// value.
//
// Theorem K5: one lemma per constructor, `...Sound`, each direct from the
// definition of `Valid`, with the oracles left arbitrary.
//
// Production code does not call these functions. They state the rules the
// Value_Inferrer, the Structure_Analyzer and the Dependency_Miner are tested
// against (the differential test of task 51.1).
//
// Mutation register (verification/mutations.toml, K5). A code mutation,
// `Kept` keeping a key that some observed object holds (the union of the key
// sets for their intersection), makes `Kept` fail: its postcondition, that
// every kept key is in every object, is what `RequiredOfSound` rests on. A
// statement mutation, dropping from `BoundOkSound` the hypothesis
// `BoundOk(b, vs).Built?` (no observed quantity violates the candidate),
// makes that lemma fail.

module Build {

  import opened Json
  import opened Schema
  import opened Guard
  import Valid

  // What a constructor answers: the keywords of the Constraint, or that the
  // arguments allow none.
  datatype Outcome = Built(keywords: Keywords) | Violated

  // ---------------------------------------------------------------------
  // `enum` and `const`
  // ---------------------------------------------------------------------

  // The values, each once, in the order of their first occurrence. Equality
  // is the Kernel's: numbers by Number_Value.
  function Distinct(vs: seq<Json>): seq<Json>
  {
    if |vs| == 0 then []
    else
      var before := Distinct(vs[..|vs| - 1]);
      if vs[|vs| - 1] in before then before else before + [vs[|vs| - 1]]
  } by method {
    var found: seq<Json> := [];
    for i := 0 to |vs|
      invariant found == Distinct(vs[..i])
    {
      assert vs[..i + 1][..i] == vs[..i];
      if vs[i] !in found {
        found := found + [vs[i]];
      }
    }
    assert vs[..|vs|] == vs;
    return found;
  }

  lemma DistinctHoldsEach(vs: seq<Json>, i: nat)
    requires i < |vs|
    ensures vs[i] in Distinct(vs)
  {
    if i < |vs| - 1 {
      assert vs[..|vs| - 1][i] == vs[i];
      DistinctHoldsEach(vs[..|vs| - 1], i);
    }
  }

  // `const` for one distinct value, otherwise `enum` of the distinct values.
  function EnumOf(vs: seq<Json>): Keywords
  {
    var distinct := Distinct(vs);
    if |distinct| == 1 then EmptyKeywords.(const_ := Some(distinct[0]))
    else EmptyKeywords.(enum := Some(distinct))
  }

  lemma EnumOfSound(vs: seq<Json>, i: nat, o: Valid.Oracles)
    requires i < |vs|
    ensures Refs(Node(EnumOf(vs)), false) == {}
    ensures Valid.Accepts(Node(EnumOf(vs)), vs[i], o)
  {
    DistinctHoldsEach(vs, i);
    var distinct := Distinct(vs);
    var j :| 0 <= j < |distinct| && distinct[j] == vs[i];
  }

  // ---------------------------------------------------------------------
  // Bounds
  // ---------------------------------------------------------------------

  // A candidate for one of the bound keywords of Requirement 16 criterion 2.
  datatype Bound =
    | Minimum(r: real) | Maximum(r: real)
    | MinLength(n: int) | MaxLength(n: int)
    | MinItems(n: int) | MaxItems(n: int)
    | MinProperties(n: int) | MaxProperties(n: int)

  // The candidate of the keyword a schema document writes as `name`. A bound
  // that counts things has an integer candidate.
  function BoundNamed(name: string, candidate: real): Option<Bound>
  {
    if name == "minimum" then Some(Minimum(candidate))
    else if name == "maximum" then Some(Maximum(candidate))
    else if !IsInteger(candidate) then None
    else if name == "minLength" then Some(MinLength(candidate.Floor))
    else if name == "maxLength" then Some(MaxLength(candidate.Floor))
    else if name == "minItems" then Some(MinItems(candidate.Floor))
    else if name == "maxItems" then Some(MaxItems(candidate.Floor))
    else if name == "minProperties" then Some(MinProperties(candidate.Floor))
    else if name == "maxProperties" then Some(MaxProperties(candidate.Floor))
    else None
  }

  // Whether the quantity of the value the bound speaks of does not violate
  // it. A value of another type has no such quantity.
  predicate Meets(b: Bound, v: Json)
  {
    match b
    case Minimum(r) => v.Num? ==> r <= v.n
    case Maximum(r) => v.Num? ==> v.n <= r
    case MinLength(n) => v.Str? ==> n <= |v.s|
    case MaxLength(n) => v.Str? ==> |v.s| <= n
    case MinItems(n) => v.Arr? ==> n <= |v.items|
    case MaxItems(n) => v.Arr? ==> |v.items| <= n
    case MinProperties(n) => v.Obj? ==> n <= |v.members|
    case MaxProperties(n) => v.Obj? ==> |v.members| <= n
  }

  predicate AllMeet(b: Bound, vs: seq<Json>)
  {
    forall i | 0 <= i < |vs| :: Meets(b, vs[i])
  }

  // A bound that counts things is not negative (Requirement 16 criterion 2).
  predicate IsCandidate(b: Bound)
  {
    match b
    case Minimum(r) => true
    case Maximum(r) => true
    case MinLength(n) => n >= 0
    case MaxLength(n) => n >= 0
    case MinItems(n) => n >= 0
    case MaxItems(n) => n >= 0
    case MinProperties(n) => n >= 0
    case MaxProperties(n) => n >= 0
  }

  function KeywordOf(b: Bound): Keywords
  {
    match b
    case Minimum(r) => EmptyKeywords.(minimum := Some(r))
    case Maximum(r) => EmptyKeywords.(maximum := Some(r))
    case MinLength(n) => EmptyKeywords.(minLength := Some(n))
    case MaxLength(n) => EmptyKeywords.(maxLength := Some(n))
    case MinItems(n) => EmptyKeywords.(minItems := Some(n))
    case MaxItems(n) => EmptyKeywords.(maxItems := Some(n))
    case MinProperties(n) => EmptyKeywords.(minProperties := Some(n))
    case MaxProperties(n) => EmptyKeywords.(maxProperties := Some(n))
  }

  // The candidate as its keyword, when no observed quantity violates it.
  function BoundOk(b: Bound, vs: seq<Json>): Outcome
  {
    if IsCandidate(b) && AllMeet(b, vs) then Built(KeywordOf(b)) else Violated
  }

  lemma BoundOkSound(b: Bound, vs: seq<Json>, i: nat, o: Valid.Oracles)
    requires i < |vs|
    requires BoundOk(b, vs).Built?
    ensures Refs(Node(BoundOk(b, vs).keywords), false) == {}
    ensures Valid.Accepts(Node(BoundOk(b, vs).keywords), vs[i], o)
  {
    assert Meets(b, vs[i]);
  }

  // ---------------------------------------------------------------------
  // `required`
  // ---------------------------------------------------------------------

  // Whether every object among the values holds the key.
  predicate InEvery(vs: seq<Json>, key: string)
  {
    forall j | 0 <= j < |vs| :: vs[j].Obj? ==> Valid.HasKey(vs[j].members, key)
  }

  // The first object among the values.
  function FirstObject(vs: seq<Json>): Option<Json>
    ensures FirstObject(vs).Some? ==> FirstObject(vs).value.Obj?
  {
    if |vs| == 0 then None
    else if vs[0].Obj? then Some(vs[0])
    else FirstObject(vs[1..])
  } by method {
    for i := 0 to |vs|
      invariant FirstObject(vs) == FirstObject(vs[i..])
    {
      if vs[i].Obj? {
        return Some(vs[i]);
      }
      assert vs[i..][1..] == vs[i + 1..];
    }
    return None;
  }

  // The keys among `keys` that every object of the values holds, in order.
  function Kept(keys: seq<string>, vs: seq<Json>): seq<string>
    ensures forall x | x in Kept(keys, vs) :: InEvery(vs, x)
  {
    if |keys| == 0 then []
    else
      var before := Kept(keys[..|keys| - 1], vs);
      if InEvery(vs, keys[|keys| - 1]) then before + [keys[|keys| - 1]] else before
  } by method {
    var kept: seq<string> := [];
    for i := 0 to |keys|
      invariant kept == Kept(keys[..i], vs)
    {
      assert keys[..i + 1][..i] == keys[..i];
      if InEvery(vs, keys[i]) {
        kept := kept + [keys[i]];
      }
    }
    assert keys[..|keys|] == keys;
    return kept;
  }

  // `required`: the keys present in every observed object.
  function RequiredOf(vs: seq<Json>): Keywords
  {
    var first := FirstObject(vs);
    EmptyKeywords.(required := Some(if first.Some? then Kept(Names(first.value.members), vs) else []))
  }

  lemma RequiredOfSound(vs: seq<Json>, i: nat, o: Valid.Oracles)
    requires i < |vs|
    ensures Refs(Node(RequiredOf(vs)), false) == {}
    ensures Valid.Accepts(Node(RequiredOf(vs)), vs[i], o)
  {
    var needed := RequiredOf(vs).required.value;
    if vs[i].Obj? {
      forall r | 0 <= r < |needed|
        ensures Valid.HasKey(vs[i].members, needed[r])
      {
        assert needed[r] in needed;
        assert InEvery(vs, needed[r]);
      }
    }
  }

  // ---------------------------------------------------------------------
  // A closed Record
  // ---------------------------------------------------------------------

  // Whether `properties` names every key of every object among the values.
  predicate AllNamed(vs: seq<Json>, properties: seq<(string, Schema)>)
  {
    forall j | 0 <= j < |vs| ::
      vs[j].Obj? ==> forall m | 0 <= m < |vs[j].members| ::
                       exists p | 0 <= p < |properties| :: properties[p].0 == vs[j].members[m].0
  }

  // `additionalProperties: false` beside the given `properties`, when they
  // list every observed key.
  function ClosedOver(vs: seq<Json>, properties: seq<(string, Schema)>): Outcome
  {
    if AllNamed(vs, properties) then
      Built(EmptyKeywords.(properties := Properties(properties), additionalProperties := Some(False)))
    else Violated
  }

  // Each subschema of `properties` accepts the values observed under its name.
  ghost predicate PropertiesAccept(root: Root, ranks: map<string, nat>, rank: nat, s: Schema, vs: seq<Json>,
                                   o: Valid.Oracles)
    requires Valid.Evaluable(root, ranks, rank, s) && s.Node? && s.keywords.properties.Properties?
  {
    ChildrenWithinRank(root, ranks, s, rank);
    var properties := s.keywords.properties.value;
    forall j, m, p |
      0 <= j < |vs| && vs[j].Obj? && 0 <= m < |vs[j].members| && 0 <= p < |properties|
      && vs[j].members[m].0 == properties[p].0 ::
      Valid.Holds(root, ranks, RootRank(root), properties[p].1, vs[j].members[m].1, o)
  }

  lemma ClosedOverSound(root: Root, ranks: map<string, nat>, rank: nat, vs: seq<Json>,
                        properties: seq<(string, Schema)>, i: nat, o: Valid.Oracles)
    requires i < |vs|
    requires ClosedOver(vs, properties).Built?
    requires Valid.Evaluable(root, ranks, rank, Node(ClosedOver(vs, properties).keywords))
    requires PropertiesAccept(root, ranks, rank, Node(ClosedOver(vs, properties).keywords), vs, o)
    ensures Valid.Holds(root, ranks, rank, Node(ClosedOver(vs, properties).keywords), vs[i], o)
  {
    var k := ClosedOver(vs, properties).keywords;
    var v := vs[i];
    if v.Obj? {
      forall m | 0 <= m < |v.members|
        ensures !Valid.IsAdditional(k, v.members[m].0, o)
      {
        var p :| 0 <= p < |properties| && properties[p].0 == v.members[m].0;
        assert k.properties.value[p].0 == v.members[m].0;
        assert Valid.NamedByProperties(k, v.members[m].0);
      }
    }
  }

  // ---------------------------------------------------------------------
  // A Tuple
  // ---------------------------------------------------------------------

  // No array among the values has more than `n` elements.
  predicate NoLonger(vs: seq<Json>, n: nat)
  {
    forall j | 0 <= j < |vs| :: vs[j].Arr? ==> |vs[j].items| <= n
  }

  // An array among the values has `n` elements, or `n` is zero.
  predicate Reached(vs: seq<Json>, n: nat)
  {
    n == 0 || exists j | 0 <= j < |vs| :: vs[j].Arr? && |vs[j].items| == n
  }

  // `prefixItems` with `items: false`, given one position per index up to the
  // longest observed array. Without a position there is no `prefixItems`,
  // which a schema document may not hold empty.
  function TupleOver(vs: seq<Json>, positions: seq<Schema>): Outcome
  {
    if NoLonger(vs, |positions|) && Reached(vs, |positions|) then
      Built(EmptyKeywords.(prefixItems := if |positions| == 0 then NoSchemas else Schemas(positions),
                           items := Some(False)))
    else Violated
  }

  // Each position accepts the elements observed at it.
  ghost predicate PositionsAccept(root: Root, ranks: map<string, nat>, rank: nat, s: Schema, vs: seq<Json>,
                                  o: Valid.Oracles)
    requires Valid.Evaluable(root, ranks, rank, s) && s.Node?
  {
    ChildrenWithinRank(root, ranks, s, rank);
    s.keywords.prefixItems.Schemas? ==>
      var positions := s.keywords.prefixItems.value;
      forall j, x | 0 <= j < |vs| && vs[j].Arr? && 0 <= x < |vs[j].items| && x < |positions| ::
        Valid.Holds(root, ranks, RootRank(root), positions[x], vs[j].items[x], o)
  }

  lemma TupleOverSound(root: Root, ranks: map<string, nat>, rank: nat, vs: seq<Json>, positions: seq<Schema>,
                       i: nat, o: Valid.Oracles)
    requires i < |vs|
    requires TupleOver(vs, positions).Built?
    requires Valid.Evaluable(root, ranks, rank, Node(TupleOver(vs, positions).keywords))
    requires PositionsAccept(root, ranks, rank, Node(TupleOver(vs, positions).keywords), vs, o)
    ensures Valid.Holds(root, ranks, rank, Node(TupleOver(vs, positions).keywords), vs[i], o)
  {
    var k := TupleOver(vs, positions).keywords;
    assert Valid.PrefixLength(k) == |positions|;
  }

  // ---------------------------------------------------------------------
  // `uniqueItems`
  // ---------------------------------------------------------------------

  // No array among the values holds two equal elements.
  predicate AllUnique(vs: seq<Json>)
  {
    forall j | 0 <= j < |vs| :: vs[j].Arr? ==> NoDuplicates(vs[j].items)
  }

  function UniqueOk(vs: seq<Json>): Outcome
  {
    if AllUnique(vs) then Built(EmptyKeywords.(uniqueItems := Some(true))) else Violated
  }

  lemma UniqueOkSound(vs: seq<Json>, i: nat, o: Valid.Oracles)
    requires i < |vs|
    requires UniqueOk(vs).Built?
    ensures Refs(Node(UniqueOk(vs).keywords), false) == {}
    ensures Valid.Accepts(Node(UniqueOk(vs).keywords), vs[i], o)
  {
    if vs[i].Arr? {
      assert NoDuplicates(vs[i].items);
    }
  }

  // ---------------------------------------------------------------------
  // The keys of a Map
  // ---------------------------------------------------------------------

  // The smallest and the largest number of members of an object among the
  // values; nothing when there is no object.
  function Counts(vs: seq<Json>): Option<(nat, nat)>
  {
    if |vs| == 0 then None
    else
      var before := Counts(vs[..|vs| - 1]);
      var last := vs[|vs| - 1];
      if !last.Obj? then before
      else if before.None? then Some((|last.members|, |last.members|))
      else Some((if |last.members| < before.value.0 then |last.members| else before.value.0,
                 if |last.members| > before.value.1 then |last.members| else before.value.1))
  } by method {
    var counts: Option<(nat, nat)> := None;
    for i := 0 to |vs|
      invariant counts == Counts(vs[..i])
    {
      assert vs[..i + 1][..i] == vs[..i];
      if vs[i].Obj? {
        var n: nat := |vs[i].members|;
        if counts.None? {
          counts := Some((n, n));
        } else {
          counts := Some((if n < counts.value.0 then n else counts.value.0,
                          if n > counts.value.1 then n else counts.value.1));
        }
      }
    }
    assert vs[..|vs|] == vs;
    return counts;
  }

  lemma CountsBound(vs: seq<Json>, i: nat)
    requires i < |vs| && vs[i].Obj?
    ensures Counts(vs).Some?
    ensures Counts(vs).value.0 <= |vs[i].members| <= Counts(vs).value.1
  {
    if i < |vs| - 1 {
      assert vs[..|vs| - 1][i] == vs[i];
      CountsBound(vs[..|vs| - 1], i);
    }
  }

  // `propertyNames` with the given schema, and `minProperties` and
  // `maxProperties` from the observed key sets.
  function NamesOver(vs: seq<Json>, names: Schema): Keywords
  {
    var counts := Counts(vs);
    if counts.None? then EmptyKeywords.(propertyNames := Some(names))
    else EmptyKeywords.(propertyNames := Some(names),
                        minProperties := Some(counts.value.0 as int),
                        maxProperties := Some(counts.value.1 as int))
  }

  // The `propertyNames` schema accepts every observed key.
  ghost predicate NamesAccept(root: Root, ranks: map<string, nat>, rank: nat, s: Schema, vs: seq<Json>,
                              o: Valid.Oracles)
    requires Valid.Evaluable(root, ranks, rank, s) && s.Node? && s.keywords.propertyNames.Some?
  {
    ChildrenWithinRank(root, ranks, s, rank);
    forall j, m | 0 <= j < |vs| && vs[j].Obj? && 0 <= m < |vs[j].members| ::
      Valid.Holds(root, ranks, rank, s.keywords.propertyNames.value, Str(vs[j].members[m].0), o)
  }

  lemma NamesOverSound(root: Root, ranks: map<string, nat>, rank: nat, vs: seq<Json>, names: Schema, i: nat,
                       o: Valid.Oracles)
    requires i < |vs|
    requires Valid.Evaluable(root, ranks, rank, Node(NamesOver(vs, names)))
    requires NamesAccept(root, ranks, rank, Node(NamesOver(vs, names)), vs, o)
    ensures Valid.Holds(root, ranks, rank, Node(NamesOver(vs, names)), vs[i], o)
  {
    if vs[i].Obj? {
      CountsBound(vs, i);
    }
  }

  // ---------------------------------------------------------------------
  // Examples
  // ---------------------------------------------------------------------

  // `1` and `1.0` are one value, so they give a `const`; a second value gives
  // an `enum` in the order of first occurrence.
  lemma ExampleEnumOf()
    ensures EnumOf([Num(1.0), Num(2.0 / 2.0)]) == EmptyKeywords.(const_ := Some(Num(1.0)))
    ensures EnumOf([Str("b"), Num(1.0), Str("b")]) == EmptyKeywords.(enum := Some([Str("b"), Num(1.0)]))
    ensures EnumOf([]) == EmptyKeywords.(enum := Some([]))
  {
    var same := [Num(1.0), Num(2.0 / 2.0)];
    assert same[..1] == [Num(1.0)];
    assert same[..1][..0] == [];
    assert Distinct(same[..1]) == [Num(1.0)];
    assert Distinct(same) == [Num(1.0)];
    var three := [Str("b"), Num(1.0), Str("b")];
    assert three[..2] == [Str("b"), Num(1.0)];
    assert three[..2][..1] == [Str("b")];
    assert three[..2][..1][..0] == [];
    assert Distinct(three[..2][..1]) == [Str("b")];
    assert Distinct(three[..2]) == [Str("b"), Num(1.0)];
    assert Distinct(three) == [Str("b"), Num(1.0)];
  }

  // A candidate an observed quantity violates, and a negative count, give no
  // bound; a value of another type violates nothing.
  lemma ExampleBoundOk()
    ensures BoundOk(Maximum(2.0), [Num(1.0), Str("x"), Num(2.0)]) == Built(EmptyKeywords.(maximum := Some(2.0)))
    ensures BoundOk(Maximum(2.0), [Num(1.0), Num(2.5)]) == Violated
    ensures BoundOk(MinLength(-1), []) == Violated
    ensures BoundNamed("minItems", 1.5) == None && BoundNamed("minimum", 1.5) == Some(Minimum(1.5))
    ensures BoundNamed("multipleOf", 1.0) == None
  {
    var over := [Num(1.0), Num(2.5)];
    assert !Meets(Maximum(2.0), over[1]);
  }
}
