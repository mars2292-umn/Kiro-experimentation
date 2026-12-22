// The Naive_Merge of the Kernel (Requirement 36.4) and Kernel theorem K2
// (Requirement 37.2).
//
// A Naive_Merge schema is a schema object that uses only `type`,
// `properties`, `required` and `items` (`$schema` is added at emission) and
// holds them in one fixed form (`IsNaive`): `type` in the order null, boolean,
// integer, number, string, array, object, never both `integer` and `number`;
// the keys of `properties` and the names of `required` in code-point order;
// `properties` and `required` present exactly when `object` is a listed type.
// With that, two Naive_Merge schemas that say the same thing are the same
// Dafny value.
//
// `NaiveOf(v)` is the schema of one value. `Join(a, b)` merges two schemas:
// the union of the types, with `integer` absorbed by `number`; `properties`
// joined key by key over the union of the keys; `required` as the
// intersection; `items` joined. Wherever one side lacks a keyword, the other
// side's is kept as it is. `Fold` joins a list, and `MergeAll(docs)` is the
// Naive_Merge of a collection.
//
// K2: `Join` is associative, commutative and idempotent on Naive_Merge schemas
// (`JoinSemilattice`), and a schema that absorbs the schema of a value accepts
// the value (`JoinSound`). Hence the Naive_Merge of a collection accepts each
// of its documents and is the same schema for every order of the documents and
// every split into chunks (`MergeAllAccepts`, `MergeAllIgnoresOrder`,
// `MergeAllIgnoresChunks`).
//
// `Join`, `NaiveOf` and the functions under them are total: outside the
// Naive_Merge schemas they return something, about which nothing is claimed.
// Every function that walks a list has a recursive body, which the lemmas are
// about, and a `by method` body with a loop, which is what is compiled.

module Naive {
  import opened Json
  import opened Schema
  import opened Guard
  import opened Valid

  // ---------------------------------------------------------------------
  // Types
  // ---------------------------------------------------------------------

  // Which of the seven JSON types a `type` list names.
  datatype Types = Types(
    hasNull: bool, hasBoolean: bool, hasInteger: bool, hasNumber: bool,
    hasString: bool, hasArray: bool, hasObject: bool)

  function Opt(present: bool, name: string): seq<string>
  {
    if present then [name] else []
  }

  // The `type` list of a set of types, in the fixed order.
  function TypeNamesOf(t: Types): seq<string>
  {
    Opt(t.hasNull, "null") + Opt(t.hasBoolean, "boolean") + Opt(t.hasInteger, "integer")
    + Opt(t.hasNumber, "number") + Opt(t.hasString, "string") + Opt(t.hasArray, "array")
    + Opt(t.hasObject, "object")
  }

  function ReadTypes(names: seq<string>): Types
  {
    Types("null" in names, "boolean" in names, "integer" in names, "number" in names,
          "string" in names, "array" in names, "object" in names)
  }

  // The union, where `number` absorbs `integer`: every integer is a number.
  function JoinBits(x: Types, y: Types): Types
  {
    var number := x.hasNumber || y.hasNumber;
    Types(x.hasNull || y.hasNull, x.hasBoolean || y.hasBoolean,
          (x.hasInteger || y.hasInteger) && !number, number,
          x.hasString || y.hasString, x.hasArray || y.hasArray, x.hasObject || y.hasObject)
  }

  function JoinTypes(x: seq<string>, y: seq<string>): seq<string>
  {
    TypeNamesOf(JoinBits(ReadTypes(x), ReadTypes(y)))
  }

  function JoinTypeLists(x: Option<seq<string>>, y: Option<seq<string>>): Option<seq<string>>
  {
    if x.None? then y else if y.None? then x else Some(JoinTypes(x.value, y.value))
  }

  // A `type` list in the fixed form: at least one type, in the fixed order,
  // each once, and not both `integer` and `number`.
  predicate IsTypeList(names: seq<string>)
  {
    var t := ReadTypes(names);
    names == TypeNamesOf(t) && |names| > 0 && !(t.hasInteger && t.hasNumber)
  }

  lemma ReadOfNames(t: Types)
    ensures ReadTypes(TypeNamesOf(t)) == t
  {
    var n1 := Opt(t.hasNull, "null");
    var n2 := n1 + Opt(t.hasBoolean, "boolean");
    var n3 := n2 + Opt(t.hasInteger, "integer");
    var n4 := n3 + Opt(t.hasNumber, "number");
    var n5 := n4 + Opt(t.hasString, "string");
    var n6 := n5 + Opt(t.hasArray, "array");
    var n7 := n6 + Opt(t.hasObject, "object");
    assert TypeNamesOf(t) == n7;
    MembersOfTypeNames(t);
  }

  // What a `type` list in the fixed order holds, name by name.
  lemma MembersOfTypeNames(t: Types)
    ensures forall x :: x in TypeNamesOf(t) <==>
                        || (t.hasNull && x == "null") || (t.hasBoolean && x == "boolean")
                        || (t.hasInteger && x == "integer") || (t.hasNumber && x == "number")
                        || (t.hasString && x == "string") || (t.hasArray && x == "array")
                        || (t.hasObject && x == "object")
  {
  }

  lemma AppendKeepsDistinct(xs: seq<string>, present: bool, name: string)
    requires NoDuplicates(xs) && name !in xs
    ensures NoDuplicates(xs + Opt(present, name))
  {
  }

  lemma TypeNamesAreDistinct(t: Types)
    ensures NoDuplicates(TypeNamesOf(t))
  {
    var n1 := Opt(t.hasNull, "null");
    var n2 := n1 + Opt(t.hasBoolean, "boolean");
    var n3 := n2 + Opt(t.hasInteger, "integer");
    var n4 := n3 + Opt(t.hasNumber, "number");
    var n5 := n4 + Opt(t.hasString, "string");
    var n6 := n5 + Opt(t.hasArray, "array");
    var n7 := n6 + Opt(t.hasObject, "object");
    assert NoDuplicates(n1);
    assert "boolean" !in n1;
    AppendKeepsDistinct(n1, t.hasBoolean, "boolean");
    assert "integer" !in n2;
    AppendKeepsDistinct(n2, t.hasInteger, "integer");
    assert "number" !in n3;
    AppendKeepsDistinct(n3, t.hasNumber, "number");
    assert "string" !in n4;
    AppendKeepsDistinct(n4, t.hasString, "string");
    assert "array" !in n5;
    AppendKeepsDistinct(n5, t.hasArray, "array");
    assert "object" !in n6;
    AppendKeepsDistinct(n6, t.hasObject, "object");
    assert TypeNamesOf(t) == n7;
  }

  // A `type` list in the fixed order is what well-formedness asks of `type`.
  lemma TypeNamesAreWellFormed(t: Types)
    ensures AllTypeNames(TypeNamesOf(t)) && NoDuplicates(TypeNamesOf(t))
  {
    TypeNamesAreDistinct(t);
    var names := TypeNamesOf(t);
    MembersOfTypeNames(t);
    ExampleTypeNames();
    forall i | 0 <= i < |names|
      ensures IsTypeName(names[i])
    {
      assert names[i] in names;
    }
  }

  lemma JoinTypesIsATypeList(x: seq<string>, y: seq<string>)
    requires IsTypeList(x) && IsTypeList(y)
    ensures IsTypeList(JoinTypes(x, y))
    ensures ReadTypes(JoinTypes(x, y)) == JoinBits(ReadTypes(x), ReadTypes(y))
  {
    var t := JoinBits(ReadTypes(x), ReadTypes(y));
    ReadOfNames(t);
    MembersOfTypeNames(ReadTypes(x));
    MembersOfTypeNames(t);
    assert x[0] in x;
  }

  lemma JoinTypesLaws(x: seq<string>, y: seq<string>, z: seq<string>)
    requires IsTypeList(x) && IsTypeList(y) && IsTypeList(z)
    ensures JoinTypes(x, x) == x
    ensures JoinTypes(x, y) == JoinTypes(y, x)
    ensures JoinTypes(JoinTypes(x, y), z) == JoinTypes(x, JoinTypes(y, z))
  {
    JoinTypesIsATypeList(x, y);
    JoinTypesIsATypeList(y, z);
    assert JoinBits(ReadTypes(x), ReadTypes(x)) == ReadTypes(x);
    assert JoinBits(ReadTypes(x), ReadTypes(y)) == JoinBits(ReadTypes(y), ReadTypes(x));
    assert JoinBits(JoinBits(ReadTypes(x), ReadTypes(y)), ReadTypes(z))
        == JoinBits(ReadTypes(x), JoinBits(ReadTypes(y), ReadTypes(z)));
  }

  // ---------------------------------------------------------------------
  // Lists of names in code-point order
  // ---------------------------------------------------------------------

  // `Ascending`, stated by recursion on the list.
  ghost predicate SortedKeys(keys: seq<string>)
  {
    |keys| < 2 || (StrLess(keys[0], keys[1]) && SortedKeys(keys[1..]))
  }

  lemma SortedKeysIsAscending(keys: seq<string>)
    ensures SortedKeys(keys) <==> Ascending(keys)
  {
    if |keys| >= 2 {
      var tail := keys[1..];
      SortedKeysIsAscending(tail);
      if Ascending(keys) {
        assert StrLess(keys[0], keys[0 + 1]);
        forall j | 0 <= j < |tail| - 1
          ensures StrLess(tail[j], tail[j + 1])
        {
          assert StrLess(keys[j + 1], keys[j + 1 + 1]);
        }
      }
      if SortedKeys(keys) {
        forall j | 0 <= j < |keys| - 1
          ensures StrLess(keys[j], keys[j + 1])
        {
          if j > 0 {
            assert keys[j] == tail[j - 1] && keys[j + 1] == tail[j - 1 + 1];
          }
        }
      }
    }
  }

  lemma InTail<T>(xs: seq<T>, x: T)
    requires x in xs && xs[0] != x
    ensures x in xs[1..]
  {
    var i :| 0 <= i < |xs| && xs[i] == x;
    assert xs[1..][i - 1] == x;
  }

  lemma InWhole<T>(xs: seq<T>, x: T)
    requires |xs| > 0 && x in xs[1..]
    ensures x in xs
  {
    var i :| 0 <= i < |xs[1..]| && xs[1..][i] == x;
    assert xs[i + 1] == x;
  }

  // The first of a sorted list is smaller than every later one.
  lemma HeadIsLeast(keys: seq<string>, x: string)
    requires SortedKeys(keys) && |keys| > 0 && x in keys[1..]
    ensures StrLess(keys[0], x)
    decreases |keys|
  {
    var tail := keys[1..];
    if tail[0] != x {
      InTail(tail, x);
      HeadIsLeast(tail, x);
      StrLessTransitive(keys[0], tail[0], x);
    }
  }

  // Two sorted lists with the same members are the same list.
  lemma SortedKeysAreUnique(a: seq<string>, b: seq<string>)
    requires SortedKeys(a) && SortedKeys(b)
    requires forall x :: x in a <==> x in b
    ensures a == b
    decreases |a|
  {
    if |a| == 0 {
      if |b| > 0 {
        assert b[0] in b;
      }
    } else {
      assert a[0] in a;
      assert |b| > 0;
      assert b[0] in b;
      if a[0] != b[0] {
        InTail(b, a[0]);
        HeadIsLeast(b, a[0]);
        InTail(a, b[0]);
        HeadIsLeast(a, b[0]);
        StrLessAsymmetric(a[0], b[0]);
      }
      forall x
        ensures x in a[1..] <==> x in b[1..]
      {
        if x in a[1..] {
          HeadIsLeast(a, x);
          StrLessIrreflexive(x);
          InWhole(a, x);
          InTail(b, x);
        }
        if x in b[1..] {
          HeadIsLeast(b, x);
          StrLessIrreflexive(x);
          InWhole(b, x);
          InTail(a, x);
        }
      }
      SortedKeysAreUnique(a[1..], b[1..]);
      assert a == [a[0]] + a[1..] && b == [b[0]] + b[1..];
    }
  }

  // The names two sorted lists share, in order. One pass over both.
  function Inter(a: seq<string>, b: seq<string>): seq<string>
    decreases |a| + |b|
  {
    if |a| == 0 || |b| == 0 then []
    else if a[0] == b[0] then [a[0]] + Inter(a[1..], b[1..])
    else if StrLess(a[0], b[0]) then Inter(a[1..], b)
    else Inter(a, b[1..])
  } by method {
    var i, j := 0, 0;
    var out: seq<string> := [];
    while i < |a| && j < |b|
      invariant 0 <= i <= |a| && 0 <= j <= |b|
      invariant Inter(a, b) == out + Inter(a[i..], b[j..])
      decreases |a| - i + |b| - j
    {
      assert a[i..][1..] == a[i + 1..] && b[j..][1..] == b[j + 1..];
      if a[i] == b[j] {
        out := out + [a[i]];
        i, j := i + 1, j + 1;
      } else if StrLess(a[i], b[j]) {
        i := i + 1;
      } else {
        j := j + 1;
      }
    }
    return out;
  }

  lemma InterMembers(a: seq<string>, b: seq<string>, x: string)
    requires SortedKeys(a) && SortedKeys(b)
    ensures x in Inter(a, b) <==> x in a && x in b
    decreases |a| + |b|
  {
    if |a| == 0 || |b| == 0 {
    } else if a[0] == b[0] {
      InterMembers(a[1..], b[1..], x);
      if x in a && x in b && x != a[0] {
        InTail(a, x);
        InTail(b, x);
      }
      if x in a[1..] && x in b[1..] {
        InWhole(a, x);
        InWhole(b, x);
      }
    } else if StrLess(a[0], b[0]) {
      InterMembers(a[1..], b, x);
      if x in a && x in b && x == a[0] {
        InTail(b, x);
        HeadIsLeast(b, x);
        StrLessAsymmetric(a[0], b[0]);
      }
      if x in a && x != a[0] {
        InTail(a, x);
      }
      if x in a[1..] {
        InWhole(a, x);
      }
    } else {
      StrLessTotal(a[0], b[0]);
      InterMembers(a, b[1..], x);
      if x in a && x in b && x == b[0] {
        InTail(a, x);
        HeadIsLeast(a, x);
        StrLessAsymmetric(a[0], b[0]);
      }
      if x in b && x != b[0] {
        InTail(b, x);
      }
      if x in b[1..] {
        InWhole(b, x);
      }
    }
  }

  lemma InterIsSorted(a: seq<string>, b: seq<string>)
    requires SortedKeys(a) && SortedKeys(b)
    ensures SortedKeys(Inter(a, b))
    decreases |a| + |b|
  {
    if |a| == 0 || |b| == 0 {
    } else if a[0] == b[0] {
      var rest := Inter(a[1..], b[1..]);
      InterIsSorted(a[1..], b[1..]);
      if |rest| > 0 {
        assert rest[0] in rest;
        InterMembers(a[1..], b[1..], rest[0]);
        HeadIsLeast(a, rest[0]);
      }
      var all := [a[0]] + rest;
      assert all[1..] == rest;
    } else if StrLess(a[0], b[0]) {
      InterIsSorted(a[1..], b);
    } else {
      InterIsSorted(a, b[1..]);
    }
  }

  lemma InterLaws(a: seq<string>, b: seq<string>, c: seq<string>)
    requires SortedKeys(a) && SortedKeys(b) && SortedKeys(c)
    ensures Inter(a, a) == a
    ensures Inter(a, b) == Inter(b, a)
    ensures Inter(Inter(a, b), c) == Inter(a, Inter(b, c))
  {
    InterIsSorted(a, a);
    InterIsSorted(a, b);
    InterIsSorted(b, a);
    InterIsSorted(b, c);
    InterIsSorted(Inter(a, b), c);
    InterIsSorted(a, Inter(b, c));
    forall x
      ensures x in Inter(a, a) <==> x in a
      ensures x in Inter(a, b) <==> x in Inter(b, a)
      ensures x in Inter(Inter(a, b), c) <==> x in Inter(a, Inter(b, c))
    {
      InterMembers(a, a, x);
      InterMembers(a, b, x);
      InterMembers(b, a, x);
      InterMembers(b, c, x);
      InterMembers(Inter(a, b), c, x);
      InterMembers(a, Inter(b, c), x);
    }
    SortedKeysAreUnique(Inter(a, a), a);
    SortedKeysAreUnique(Inter(a, b), Inter(b, a));
    SortedKeysAreUnique(Inter(Inter(a, b), c), Inter(a, Inter(b, c)));
  }

  // `required` of a join: the intersection; a side without the keyword
  // leaves the other side's list as it is.
  function JoinRequired(x: Option<seq<string>>, y: Option<seq<string>>): Option<seq<string>>
  {
    if x.None? then y else if y.None? then x else Some(Inter(x.value, y.value))
  }

  // ---------------------------------------------------------------------
  // `properties`: lists of entries in code-point order of their keys
  // ---------------------------------------------------------------------

  // `Ascending(Names(e))`, stated by recursion on the list.
  ghost predicate SortedEntries<V>(e: seq<(string, V)>)
  {
    |e| < 2 || (StrLess(e[0].0, e[1].0) && SortedEntries(e[1..]))
  }

  lemma SortedEntriesIsAscending<V>(e: seq<(string, V)>)
    ensures SortedEntries(e) <==> Ascending(Names(e))
  {
    SortedEntriesIsSortedKeys(e);
    SortedKeysIsAscending(Names(e));
  }

  lemma SortedEntriesIsSortedKeys<V>(e: seq<(string, V)>)
    ensures SortedEntries(e) <==> SortedKeys(Names(e))
  {
    if |e| >= 2 {
      assert Names(e[1..]) == Names(e)[1..];
      SortedEntriesIsSortedKeys(e[1..]);
    }
  }

  // The subschema an entry list gives a key.
  ghost function Find(e: seq<(string, Schema)>, key: string): Option<Schema>
  {
    if |e| == 0 then None else if e[0].0 == key then Some(e[0].1) else Find(e[1..], key)
  }

  lemma FindIsAnEntry(e: seq<(string, Schema)>, key: string) returns (i: nat)
    requires Find(e, key).Some?
    ensures i < |e| && e[i] == (key, Find(e, key).value)
  {
    if e[0].0 == key {
      i := 0;
    } else {
      var j := FindIsAnEntry(e[1..], key);
      i := j + 1;
    }
  }

  lemma EntryHeadIsLeast<V>(e: seq<(string, V)>, i: nat)
    requires SortedEntries(e) && 0 < i < |e|
    ensures StrLess(e[0].0, e[i].0)
  {
    if i > 1 {
      EntryHeadIsLeast(e[1..], i - 1);
      StrLessTransitive(e[0].0, e[1].0, e[i].0);
    }
  }

  // A key below the first key is not in a sorted list.
  lemma FindBelowHead(e: seq<(string, Schema)>, key: string)
    requires SortedEntries(e)
    requires |e| > 0 ==> StrLess(key, e[0].0)
    ensures Find(e, key) == None
  {
    if |e| > 0 {
      StrLessIrreflexive(key);
      if |e| > 1 {
        StrLessTransitive(key, e[0].0, e[1].0);
      }
      FindBelowHead(e[1..], key);
    }
  }

  lemma FindAt(e: seq<(string, Schema)>, i: nat)
    requires SortedEntries(e) && i < |e|
    ensures Find(e, e[i].0) == Some(e[i].1)
  {
    if i > 0 {
      EntryHeadIsLeast(e, i);
      StrLessIrreflexive(e[0].0);
      FindAt(e[1..], i - 1);
    }
  }

  // Two sorted entry lists that give every key the same subschema are the
  // same list.
  lemma SameEntries(a: seq<(string, Schema)>, b: seq<(string, Schema)>)
    requires SortedEntries(a) && SortedEntries(b)
    requires forall key :: Find(a, key) == Find(b, key)
    ensures a == b
    decreases |a|
  {
    if |a| == 0 {
      if |b| > 0 {
        assert Find(b, b[0].0).Some?;
        assert Find(a, b[0].0).None?;
      }
    } else if |b| == 0 {
      assert Find(a, a[0].0).Some?;
      assert Find(b, a[0].0).None?;
    } else {
      if a[0].0 != b[0].0 {
        StrLessTotal(a[0].0, b[0].0);
        if StrLess(a[0].0, b[0].0) {
          FindBelowHead(b, a[0].0);
          assert Find(a, a[0].0).Some?;
        } else {
          FindBelowHead(a, b[0].0);
          assert Find(b, b[0].0).Some?;
        }
      }
      assert Find(a, a[0].0) == Find(b, a[0].0);
      assert a[0] == b[0];
      forall key
        ensures Find(a[1..], key) == Find(b[1..], key)
      {
        if key == a[0].0 {
          FindBelowHead(a[1..], key);
          FindBelowHead(b[1..], key);
        } else {
          assert Find(a, key) == Find(b, key);
        }
      }
      SameEntries(a[1..], b[1..]);
      assert a == [a[0]] + a[1..] && b == [b[0]] + b[1..];
    }
  }

  // ---------------------------------------------------------------------
  // The join
  // ---------------------------------------------------------------------

  // The join of two Naive_Merge schemas.
  opaque function Join(a: Schema, b: Schema): Schema
    decreases a, 2
  {
    if !a.Node? then b
    else if !b.Node? then a
    else
      var ka, kb := a.keywords, b.keywords;
      Node(EmptyKeywords.(
           type_ := JoinTypeLists(ka.type_, kb.type_),
           properties := if ka.properties.NoProperties? then kb.properties
                         else if kb.properties.NoProperties? then ka.properties
                         else Properties(MergeRun(a, ka.properties.value, kb.properties.value)),
           required := JoinRequired(ka.required, kb.required),
           items := if ka.items.None? then kb.items
                    else if kb.items.None? then ka.items
                    else Some(Join(ka.items.value, kb.items.value))))
  }

  // `properties` of a join: the entries of both lists in key order, with the
  // two subschemas of a shared key joined. `owner` is the schema that holds
  // `a`; it is there for termination only. This is the definition the lemmas
  // are about; `MergeRun` is what is compiled.
  ghost function Merge(owner: Schema, a: seq<(string, Schema)>, b: seq<(string, Schema)>): seq<(string, Schema)>
    requires forall i | 0 <= i < |a| :: a[i].1 < owner
    decreases owner, 0, |a| + |b|
  {
    if |a| == 0 then b
    else if |b| == 0 then a
    else if a[0].0 == b[0].0 then [(a[0].0, Join(a[0].1, b[0].1))] + Merge(owner, a[1..], b[1..])
    else if StrLess(a[0].0, b[0].0) then [a[0]] + Merge(owner, a[1..], b)
    else [b[0]] + Merge(owner, a, b[1..])
  }

  // `Merge`, in one pass over both lists.
  function MergeRun(ghost owner: Schema, a: seq<(string, Schema)>, b: seq<(string, Schema)>): seq<(string, Schema)>
    requires forall i | 0 <= i < |a| :: a[i].1 < owner
    decreases owner, 1
  {
    Merge(owner, a, b)
  } by method {
    var i, j := 0, 0;
    var out: seq<(string, Schema)> := [];
    while i < |a| && j < |b|
      invariant 0 <= i <= |a| && 0 <= j <= |b|
      invariant Merge(owner, a, b) == out + Merge(owner, a[i..], b[j..])
      decreases |a| - i + |b| - j
    {
      assert a[i..][1..] == a[i + 1..] && b[j..][1..] == b[j + 1..];
      if a[i].0 == b[j].0 {
        var joined := Join(a[i].1, b[j].1);
        out := out + [(a[i].0, joined)];
        i, j := i + 1, j + 1;
      } else if StrLess(a[i].0, b[j].0) {
        out := out + [a[i]];
        i := i + 1;
      } else {
        out := out + [b[j]];
        j := j + 1;
      }
    }
    return out + a[i..] + b[j..];
  }

  // The join of what two entry lists give a key.
  ghost function JoinOpt(x: Option<Schema>, y: Option<Schema>): Option<Schema>
  {
    if x.None? then y else if y.None? then x else Some(Join(x.value, y.value))
  }

  // The four keywords of a join, one by one; the lemmas below use this in
  // place of unfolding `Join`.
  lemma JoinShape(a: Schema, b: Schema)
    requires a.Node? && b.Node?
    ensures Join(a, b).Node?
    ensures var k, ka, kb := Join(a, b).keywords, a.keywords, b.keywords;
            && OnlyNaiveKeywords(k)
            && k.type_ == JoinTypeLists(ka.type_, kb.type_)
            && k.required == JoinRequired(ka.required, kb.required)
            && k.items == JoinOpt(ka.items, kb.items)
            && (ka.properties.NoProperties? ==> k.properties == kb.properties)
            && (ka.properties.Properties? && kb.properties.NoProperties? ==> k.properties == ka.properties)
            && (ka.properties.Properties? && kb.properties.Properties? ==>
                  k.properties == Properties(Merge(a, ka.properties.value, kb.properties.value)))
  {
    reveal Join();
  }

  // Outside the schema objects the join is the other side.
  lemma JoinOfBooleanSchemas(a: Schema, b: Schema)
    ensures !a.Node? ==> Join(a, b) == b
    ensures a.Node? && !b.Node? ==> Join(a, b) == a
  {
    reveal Join();
  }

  // No keyword other than the four.
  predicate OnlyNaiveKeywords(k: Keywords)
  {
    k == EmptyKeywords.(type_ := k.type_, properties := k.properties, required := k.required, items := k.items)
  }

  lemma SameFourKeywords(x: Keywords, y: Keywords)
    requires OnlyNaiveKeywords(x) && OnlyNaiveKeywords(y)
    requires x.type_ == y.type_ && x.properties == y.properties && x.required == y.required && x.items == y.items
    ensures x == y
  {
  }

  // The owner of `Merge` does not change its result.
  lemma MergeAnyOwner(o1: Schema, o2: Schema, a: seq<(string, Schema)>, b: seq<(string, Schema)>)
    requires forall i | 0 <= i < |a| :: a[i].1 < o1
    requires forall i | 0 <= i < |a| :: a[i].1 < o2
    ensures Merge(o1, a, b) == Merge(o2, a, b)
    decreases |a| + |b|
  {
    if |a| == 0 || |b| == 0 {
    } else if a[0].0 == b[0].0 {
      MergeAnyOwner(o1, o2, a[1..], b[1..]);
    } else if StrLess(a[0].0, b[0].0) {
      MergeAnyOwner(o1, o2, a[1..], b);
    } else {
      MergeAnyOwner(o1, o2, a, b[1..]);
    }
  }

  // A merge of sorted lists is sorted and starts with the smaller first key.
  lemma MergeIsSorted(owner: Schema, a: seq<(string, Schema)>, b: seq<(string, Schema)>)
    requires forall i | 0 <= i < |a| :: a[i].1 < owner
    requires SortedEntries(a) && SortedEntries(b)
    ensures var m := Merge(owner, a, b);
            && SortedEntries(m)
            && (|m| == 0 <==> |a| == 0 && |b| == 0)
            && (|m| > 0 ==> (|a| > 0 && m[0].0 == a[0].0) || (|b| > 0 && m[0].0 == b[0].0))
    decreases |a| + |b|
  {
    if |a| == 0 || |b| == 0 {
    } else if a[0].0 == b[0].0 {
      var rest := Merge(owner, a[1..], b[1..]);
      MergeIsSorted(owner, a[1..], b[1..]);
      var m := [(a[0].0, Join(a[0].1, b[0].1))] + rest;
      assert m[1..] == rest;
    } else if StrLess(a[0].0, b[0].0) {
      var rest := Merge(owner, a[1..], b);
      MergeIsSorted(owner, a[1..], b);
      var m := [a[0]] + rest;
      assert m[1..] == rest;
    } else {
      StrLessTotal(a[0].0, b[0].0);
      var rest := Merge(owner, a, b[1..]);
      MergeIsSorted(owner, a, b[1..]);
      var m := [b[0]] + rest;
      assert m[1..] == rest;
    }
  }

  // What a merge gives a key: the join of what the two lists give it.
  lemma MergeFind(owner: Schema, a: seq<(string, Schema)>, b: seq<(string, Schema)>, key: string)
    requires forall i | 0 <= i < |a| :: a[i].1 < owner
    requires SortedEntries(a) && SortedEntries(b)
    ensures Find(Merge(owner, a, b), key) == JoinOpt(Find(a, key), Find(b, key))
    decreases |a| + |b|
  {
    if |a| == 0 || |b| == 0 {
    } else if a[0].0 == b[0].0 {
      var rest := Merge(owner, a[1..], b[1..]);
      MergeFind(owner, a[1..], b[1..], key);
      var m := [(a[0].0, Join(a[0].1, b[0].1))] + rest;
      assert m[1..] == rest;
    } else if StrLess(a[0].0, b[0].0) {
      var rest := Merge(owner, a[1..], b);
      MergeFind(owner, a[1..], b, key);
      var m := [a[0]] + rest;
      assert m[1..] == rest;
      if key == a[0].0 {
        FindBelowHead(b, key);
        FindBelowHead(a[1..], key);
      }
    } else {
      StrLessTotal(a[0].0, b[0].0);
      var rest := Merge(owner, a, b[1..]);
      MergeFind(owner, a, b[1..], key);
      var m := [b[0]] + rest;
      assert m[1..] == rest;
      if key == b[0].0 {
        FindBelowHead(a, key);
        FindBelowHead(b[1..], key);
      }
    }
  }

  // ---------------------------------------------------------------------
  // Naive_Merge schemas
  // ---------------------------------------------------------------------

  // A schema object with only the four keywords, in the fixed form.
  predicate IsNaive(s: Schema)
    decreases s
  {
    && s.Node?
    && OnlyNaiveKeywords(s.keywords)
    && s.keywords.type_.Some? && IsTypeList(s.keywords.type_.value)
    && (s.keywords.properties.Properties? <==> "object" in s.keywords.type_.value)
    && (s.keywords.required.Some? <==> "object" in s.keywords.type_.value)
    && (s.keywords.items.Some? ==> "array" in s.keywords.type_.value)
    && (s.keywords.properties.Properties? ==>
          && Ascending(Names(s.keywords.properties.value))
          && forall i | 0 <= i < |s.keywords.properties.value| :: IsNaive(s.keywords.properties.value[i].1))
    && (s.keywords.required.Some? ==> Ascending(s.keywords.required.value))
    && (s.keywords.items.Some? ==> IsNaive(s.keywords.items.value))
  }

  ghost predicate AllNaive(e: seq<(string, Schema)>)
  {
    forall i | 0 <= i < |e| :: IsNaive(e[i].1)
  }

  // `IsNaive` is closed under `Join`.
  lemma JoinIsNaive(a: Schema, b: Schema)
    requires IsNaive(a) && IsNaive(b)
    ensures IsNaive(Join(a, b))
    decreases a, 1
  {
    JoinShape(a, b);
    var ka, kb, k := a.keywords, b.keywords, Join(a, b).keywords;
    JoinTypesIsATypeList(ka.type_.value, kb.type_.value);
    if ka.properties.Properties? && kb.properties.Properties? {
      SortedEntriesIsAscending(ka.properties.value);
      SortedEntriesIsAscending(kb.properties.value);
      MergeIsNaive(a, ka.properties.value, kb.properties.value);
      MergeIsSorted(a, ka.properties.value, kb.properties.value);
      SortedEntriesIsAscending(k.properties.value);
    }
    if ka.required.Some? && kb.required.Some? {
      SortedKeysIsAscending(ka.required.value);
      SortedKeysIsAscending(kb.required.value);
      InterIsSorted(ka.required.value, kb.required.value);
      SortedKeysIsAscending(k.required.value);
    }
    if ka.items.Some? && kb.items.Some? {
      JoinIsNaive(ka.items.value, kb.items.value);
    }
  }

  lemma MergeIsNaive(owner: Schema, a: seq<(string, Schema)>, b: seq<(string, Schema)>)
    requires forall i | 0 <= i < |a| :: a[i].1 < owner
    requires AllNaive(a) && AllNaive(b)
    ensures AllNaive(Merge(owner, a, b))
    decreases owner, 0, |a| + |b|
  {
    if |a| == 0 || |b| == 0 {
    } else if a[0].0 == b[0].0 {
      JoinIsNaive(a[0].1, b[0].1);
      MergeIsNaive(owner, a[1..], b[1..]);
    } else if StrLess(a[0].0, b[0].0) {
      MergeIsNaive(owner, a[1..], b);
    } else {
      MergeIsNaive(owner, a, b[1..]);
    }
  }

  // ---------------------------------------------------------------------
  // The three laws
  // ---------------------------------------------------------------------

  lemma JoinIsIdempotent(a: Schema)
    requires IsNaive(a)
    ensures Join(a, a) == a
    decreases a, 1
  {
    JoinShape(a, a);
    var ka, k := a.keywords, Join(a, a).keywords;
    JoinTypesLaws(ka.type_.value, ka.type_.value, ka.type_.value);
    if ka.properties.Properties? {
      MergeIsIdempotent(a, ka.properties.value);
    }
    if ka.required.Some? {
      SortedKeysIsAscending(ka.required.value);
      InterLaws(ka.required.value, ka.required.value, ka.required.value);
    }
    if ka.items.Some? {
      JoinIsIdempotent(ka.items.value);
    }
    SameFourKeywords(k, ka);
  }

  lemma MergeIsIdempotent(owner: Schema, a: seq<(string, Schema)>)
    requires forall i | 0 <= i < |a| :: a[i].1 < owner
    requires AllNaive(a) && Ascending(Names(a))
    ensures Merge(owner, a, a) == a
    decreases owner, 0
  {
    SortedEntriesIsAscending(a);
    MergeIsSorted(owner, a, a);
    forall key
      ensures Find(Merge(owner, a, a), key) == Find(a, key)
    {
      MergeFind(owner, a, a, key);
      if Find(a, key).Some? {
        var i := FindIsAnEntry(a, key);
        JoinIsIdempotent(a[i].1);
      }
    }
    SameEntries(Merge(owner, a, a), a);
  }

  lemma JoinIsCommutative(a: Schema, b: Schema)
    requires IsNaive(a) && IsNaive(b)
    ensures Join(a, b) == Join(b, a)
    decreases a, 1
  {
    JoinShape(a, b);
    JoinShape(b, a);
    var ka, kb := a.keywords, b.keywords;
    JoinTypesLaws(ka.type_.value, kb.type_.value, kb.type_.value);
    if ka.properties.Properties? && kb.properties.Properties? {
      MergeIsCommutative(a, b, ka.properties.value, kb.properties.value);
    }
    if ka.required.Some? && kb.required.Some? {
      SortedKeysIsAscending(ka.required.value);
      SortedKeysIsAscending(kb.required.value);
      InterLaws(ka.required.value, kb.required.value, kb.required.value);
    }
    if ka.items.Some? && kb.items.Some? {
      JoinIsCommutative(ka.items.value, kb.items.value);
    }
    SameFourKeywords(Join(a, b).keywords, Join(b, a).keywords);
  }

  lemma MergeIsCommutative(oa: Schema, ob: Schema, a: seq<(string, Schema)>, b: seq<(string, Schema)>)
    requires forall i | 0 <= i < |a| :: a[i].1 < oa
    requires forall i | 0 <= i < |b| :: b[i].1 < ob
    requires AllNaive(a) && Ascending(Names(a))
    requires AllNaive(b) && Ascending(Names(b))
    ensures Merge(oa, a, b) == Merge(ob, b, a)
    decreases oa, 0
  {
    SortedEntriesIsAscending(a);
    SortedEntriesIsAscending(b);
    MergeIsSorted(oa, a, b);
    MergeIsSorted(ob, b, a);
    forall key
      ensures Find(Merge(oa, a, b), key) == Find(Merge(ob, b, a), key)
    {
      MergeFind(oa, a, b, key);
      MergeFind(ob, b, a, key);
      if Find(a, key).Some? && Find(b, key).Some? {
        var i := FindIsAnEntry(a, key);
        var j := FindIsAnEntry(b, key);
        JoinIsCommutative(a[i].1, b[j].1);
      }
    }
    SameEntries(Merge(oa, a, b), Merge(ob, b, a));
  }

  lemma JoinIsAssociative(a: Schema, b: Schema, c: Schema)
    requires IsNaive(a) && IsNaive(b) && IsNaive(c)
    ensures Join(Join(a, b), c) == Join(a, Join(b, c))
    decreases a, 1
  {
    var ab, bc := Join(a, b), Join(b, c);
    JoinIsNaive(a, b);
    JoinIsNaive(b, c);
    JoinShape(a, b);
    JoinShape(b, c);
    JoinShape(ab, c);
    JoinShape(a, bc);
    var ka, kb, kc := a.keywords, b.keywords, c.keywords;
    var left, right := Join(ab, c).keywords, Join(a, bc).keywords;
    JoinTypesLaws(ka.type_.value, kb.type_.value, kc.type_.value);
    assert left.type_ == right.type_;
    PropertiesAreAssociative(a, b, c);
    assert left.properties == right.properties;
    if ka.required.Some? && kb.required.Some? && kc.required.Some? {
      SortedKeysIsAscending(ka.required.value);
      SortedKeysIsAscending(kb.required.value);
      SortedKeysIsAscending(kc.required.value);
      InterLaws(ka.required.value, kb.required.value, kc.required.value);
    }
    assert left.required == right.required;
    if ka.items.Some? && kb.items.Some? && kc.items.Some? {
      JoinIsAssociative(ka.items.value, kb.items.value, kc.items.value);
    }
    assert left.items == right.items;
    SameFourKeywords(left, right);
  }

  // `properties` of the two groupings, by which of the three sides hold the
  // keyword.
  lemma PropertiesAreAssociative(a: Schema, b: Schema, c: Schema)
    requires IsNaive(a) && IsNaive(b) && IsNaive(c)
    ensures (JoinShape(a, b); JoinShape(b, c); JoinShape(Join(a, b), c); JoinShape(a, Join(b, c));
             Join(Join(a, b), c).keywords.properties == Join(a, Join(b, c)).keywords.properties)
    decreases a, 0, 1
  {
    var ab, bc := Join(a, b), Join(b, c);
    JoinShape(a, b);
    JoinShape(b, c);
    JoinShape(ab, c);
    JoinShape(a, bc);
    var pa, pb, pc := a.keywords.properties, b.keywords.properties, c.keywords.properties;
    if pa.Properties? && pb.Properties? && pc.Properties? {
      assert Join(a, b).keywords.properties == Properties(Merge(a, pa.value, pb.value));
      MergeIsAssociative(a, ab, b, pa.value, pb.value, pc.value);
    } else if pa.NoProperties? && pb.Properties? && pc.Properties? {
      // (b c) under the owner `ab` on the left and under `b` on the right
      MergeAnyOwner(ab, b, pb.value, pc.value);
    } else if pa.Properties? && pb.NoProperties? && pc.Properties? {
      // (a c) under the owner `ab` on the left and under `a` on the right
      MergeAnyOwner(ab, a, pa.value, pc.value);
    } else {
    }
  }

  lemma MergeIsAssociative(oa: Schema, oab: Schema, ob: Schema,
                           a: seq<(string, Schema)>, b: seq<(string, Schema)>, c: seq<(string, Schema)>)
    requires forall i | 0 <= i < |a| :: a[i].1 < oa
    requires forall i | 0 <= i < |b| :: b[i].1 < ob
    requires forall i | 0 <= i < |Merge(oa, a, b)| :: Merge(oa, a, b)[i].1 < oab
    requires AllNaive(a) && Ascending(Names(a))
    requires AllNaive(b) && Ascending(Names(b))
    requires AllNaive(c) && Ascending(Names(c))
    ensures Merge(oab, Merge(oa, a, b), c) == Merge(oa, a, Merge(ob, b, c))
    decreases oa, 0, 0
  {
    SortedEntriesIsAscending(a);
    SortedEntriesIsAscending(b);
    SortedEntriesIsAscending(c);
    var ab, bc := Merge(oa, a, b), Merge(ob, b, c);
    MergeIsSorted(oa, a, b);
    MergeIsSorted(ob, b, c);
    MergeIsSorted(oab, ab, c);
    MergeIsSorted(oa, a, bc);
    forall key
      ensures Find(Merge(oab, ab, c), key) == Find(Merge(oa, a, bc), key)
    {
      MergeFind(oa, a, b, key);
      MergeFind(ob, b, c, key);
      MergeFind(oab, ab, c, key);
      MergeFind(oa, a, bc, key);
      if Find(a, key).Some? && Find(b, key).Some? && Find(c, key).Some? {
        var i := FindIsAnEntry(a, key);
        var j := FindIsAnEntry(b, key);
        var l := FindIsAnEntry(c, key);
        JoinIsAssociative(a[i].1, b[j].1, c[l].1);
      }
    }
    SameEntries(Merge(oab, ab, c), Merge(oa, a, bc));
  }

  // Kernel theorem K2, first half (Requirement 37.2): on Naive_Merge schemas
  // the join stays among them and is idempotent, commutative and associative.
  lemma JoinSemilattice(a: Schema, b: Schema, c: Schema)
    requires IsNaive(a) && IsNaive(b) && IsNaive(c)
    ensures IsNaive(Join(a, b))
    ensures Join(a, a) == a
    ensures Join(a, b) == Join(b, a)
    ensures Join(Join(a, b), c) == Join(a, Join(b, c))
  {
    JoinIsNaive(a, b);
    JoinIsIdempotent(a);
    JoinIsCommutative(a, b);
    JoinIsAssociative(a, b, c);
  }

  // ---------------------------------------------------------------------
  // The join of a list
  // ---------------------------------------------------------------------

  // The join of a non-empty list, from the left.
  function Fold(xs: seq<Schema>): Schema
    requires |xs| > 0
  {
    if |xs| == 1 then xs[0] else Join(Fold(xs[..|xs| - 1]), xs[|xs| - 1])
  } by method {
    var acc := xs[0];
    assert xs[..1] == [xs[0]];
    for i := 1 to |xs|
      invariant acc == Fold(xs[..i])
    {
      assert xs[..i + 1][..i] == xs[..i];
      acc := Join(acc, xs[i]);
    }
    assert xs[..|xs|] == xs;
    return acc;
  }

  ghost predicate EachNaive(xs: seq<Schema>)
  {
    forall i | 0 <= i < |xs| :: IsNaive(xs[i])
  }

  lemma FoldIsNaive(xs: seq<Schema>)
    requires |xs| > 0 && EachNaive(xs)
    ensures IsNaive(Fold(xs))
  {
    if |xs| > 1 {
      FoldIsNaive(xs[..|xs| - 1]);
      JoinIsNaive(Fold(xs[..|xs| - 1]), xs[|xs| - 1]);
    }
  }

  // `u` absorbs `x`: joining `x` into `u` changes nothing.
  ghost predicate Absorbs(u: Schema, x: Schema)
  {
    Join(u, x) == u
  }

  // What absorbs a schema absorbs everything that schema absorbs.
  lemma AbsorbsIsTransitive(u: Schema, x: Schema, y: Schema)
    requires IsNaive(u) && IsNaive(x) && IsNaive(y)
    requires Absorbs(u, x) && Absorbs(x, y)
    ensures Absorbs(u, y)
  {
    JoinIsAssociative(u, x, y);
  }

  // Two schemas that absorb each other are the same schema.
  lemma AbsorbsIsAntisymmetric(u: Schema, w: Schema)
    requires IsNaive(u) && IsNaive(w)
    requires Absorbs(u, w) && Absorbs(w, u)
    ensures u == w
  {
    JoinIsCommutative(u, w);
  }

  // The join of a list absorbs each of its members.
  lemma FoldAbsorbsEach(xs: seq<Schema>, i: nat)
    requires EachNaive(xs) && i < |xs|
    ensures Absorbs(Fold(xs), xs[i])
  {
    if |xs| == 1 {
      JoinIsIdempotent(xs[0]);
    } else {
      var front, last := xs[..|xs| - 1], xs[|xs| - 1];
      FoldIsNaive(front);
      if i == |xs| - 1 {
        JoinIsAssociative(Fold(front), last, last);
        JoinIsIdempotent(last);
      } else {
        assert front[i] == xs[i];
        FoldAbsorbsEach(front, i);
        // (front last) x = front (last x) = front (x last) = (front x) last
        JoinIsAssociative(Fold(front), last, xs[i]);
        JoinIsCommutative(last, xs[i]);
        JoinIsAssociative(Fold(front), xs[i], last);
      }
    }
  }

  // What absorbs every member of a list absorbs its join.
  lemma FoldIsLeast(xs: seq<Schema>, u: Schema)
    requires |xs| > 0 && EachNaive(xs) && IsNaive(u)
    requires forall i | 0 <= i < |xs| :: Absorbs(u, xs[i])
    ensures Absorbs(u, Fold(xs))
  {
    if |xs| > 1 {
      var front, last := xs[..|xs| - 1], xs[|xs| - 1];
      FoldIsNaive(front);
      forall i | 0 <= i < |front|
        ensures Absorbs(u, front[i])
      {
        assert front[i] == xs[i];
      }
      FoldIsLeast(front, u);
      JoinIsAssociative(u, Fold(front), last);
    }
  }

  // Two lists whose joins absorb each other's members have the same join.
  lemma FoldsAgree(xs: seq<Schema>, ys: seq<Schema>)
    requires |xs| > 0 && EachNaive(xs)
    requires |ys| > 0 && EachNaive(ys)
    requires forall i | 0 <= i < |xs| :: Absorbs(Fold(ys), xs[i])
    requires forall j | 0 <= j < |ys| :: Absorbs(Fold(xs), ys[j])
    ensures Fold(xs) == Fold(ys)
  {
    FoldIsNaive(xs);
    FoldIsNaive(ys);
    FoldIsLeast(xs, Fold(ys));
    FoldIsLeast(ys, Fold(xs));
    AbsorbsIsAntisymmetric(Fold(xs), Fold(ys));
  }

  // The join of a list depends only on which schemas the list holds: not on
  // their order and not on how often each occurs.
  lemma FoldDependsOnMembersOnly(xs: seq<Schema>, ys: seq<Schema>)
    requires |xs| > 0 && EachNaive(xs)
    requires |ys| > 0 && EachNaive(ys)
    requires forall x :: x in xs <==> x in ys
    ensures Fold(xs) == Fold(ys)
  {
    forall i | 0 <= i < |xs|
      ensures Absorbs(Fold(ys), xs[i])
    {
      assert xs[i] in ys;
      var j :| 0 <= j < |ys| && ys[j] == xs[i];
      FoldAbsorbsEach(ys, j);
    }
    forall j | 0 <= j < |ys|
      ensures Absorbs(Fold(xs), ys[j])
    {
      assert ys[j] in xs;
      var i :| 0 <= i < |xs| && xs[i] == ys[j];
      FoldAbsorbsEach(xs, i);
    }
    FoldsAgree(xs, ys);
  }

  // The join of a list with one more schema at the end.
  lemma FoldOfOneMore(xs: seq<Schema>, x: Schema)
    requires |xs| > 0
    ensures Fold(xs + [x]) == Join(Fold(xs), x)
  {
    var all := xs + [x];
    assert all[..|all| - 1] == xs && all[|all| - 1] == x;
  }

  // The join of two lists put end to end is the join of their joins.
  lemma {:fuel Fold, 0} FoldOfAppend(xs: seq<Schema>, ys: seq<Schema>)
    requires |xs| > 0 && EachNaive(xs)
    requires |ys| > 0 && EachNaive(ys)
    ensures Fold(xs + ys) == Join(Fold(xs), Fold(ys))
    decreases |ys|
  {
    var front, last := ys[..|ys| - 1], ys[|ys| - 1];
    assert ys == front + [last];
    assert xs + ys == (xs + front) + [last];
    FoldOfOneMore(xs + front, last);
    if |front| == 0 {
      assert xs + front == xs;
      assert ys == [last];
      FoldOfSingle(last);
    } else {
      FoldOfOneMore(front, last);
      FoldOfAppend(xs, front);
      FoldIsNaive(xs);
      FoldIsNaive(front);
      JoinIsAssociative(Fold(xs), Fold(front), last);
    }
  }

  lemma FoldOfSingle(x: Schema)
    ensures Fold([x]) == x
  {
  }

  // ---------------------------------------------------------------------
  // The schema of one value
  // ---------------------------------------------------------------------

  // The one JSON type of a value: `integer` for a number with a zero
  // fractional part, `number` for any other number.
  function TypeOf(v: Json): Types
  {
    Types(v.Null?, v.Bool?, v.Num? && IsInteger(v.n), v.Num? && !IsInteger(v.n), v.Str?, v.Arr?, v.Obj?)
  }

  // The Naive_Merge schema of one value.
  function NaiveOf(v: Json): Schema
    decreases v, 1
  {
    var type_ := Some(TypeNamesOf(TypeOf(v)));
    match v
    case Arr(items) =>
      Node(EmptyKeywords.(
           type_ := type_,
           items := if |items| == 0 then None else Some(Fold(ItemSchemas(v)))))
    case Obj(members) =>
      Node(EmptyKeywords.(
           type_ := type_,
           properties := Properties(MemberSchemas(v)),
           required := Some(Names(members))))
    case _ =>
      Node(EmptyKeywords.(type_ := type_))
  }

  // The schema of each element of an array.
  function ItemSchemas(v: Json): seq<Schema>
    requires v.Arr?
    decreases v, 0
  {
    seq(|v.items|, i requires 0 <= i < |v.items| => NaiveOf(v.items[i]))
  }

  // The schema of each member of an object, under its key.
  function MemberSchemas(v: Json): seq<(string, Schema)>
    requires v.Obj?
    decreases v, 0
  {
    seq(|v.members|, i requires 0 <= i < |v.members| => (v.members[i].0, NaiveOf(v.members[i].1)))
  }

  // The schema of a well-formed value is a Naive_Merge schema.
  lemma NaiveOfIsNaive(v: Json)
    requires WellFormed(v)
    ensures IsNaive(NaiveOf(v))
    decreases v
  {
    var t := TypeOf(v);
    ReadOfNames(t);
    MembersOfTypeNames(t);
    var names := TypeNamesOf(t);
    assert |names| > 0 by {
      if v.Null? { assert "null" in names; }
      else if v.Bool? { assert "boolean" in names; }
      else if v.Num? && IsInteger(v.n) { assert "integer" in names; }
      else if v.Num? { assert "number" in names; }
      else if v.Str? { assert "string" in names; }
      else if v.Arr? { assert "array" in names; }
      else { assert "object" in names; }
    }
    assert IsTypeList(names);
    match v
    case Arr(items) =>
      if |items| > 0 {
        var schemas := ItemSchemas(v);
        forall i | 0 <= i < |schemas|
          ensures IsNaive(schemas[i])
        {
          NaiveOfIsNaive(items[i]);
        }
        FoldIsNaive(schemas);
      }
    case Obj(members) =>
      var entries := MemberSchemas(v);
      forall i | 0 <= i < |entries|
        ensures IsNaive(entries[i].1)
      {
        NaiveOfIsNaive(members[i].1);
      }
      KeysIncreasingIsAdjacent(members);
      assert Names(entries) == Names(members);
      assert Ascending(Names(members));
    case _ =>
  }

  // ---------------------------------------------------------------------
  // A Naive_Merge schema as a schema document
  // ---------------------------------------------------------------------

  // The schema document of a Naive_Merge schema: no `$defs`.
  function NaiveRoot(s: Schema): Root
  {
    Root(s, map[])
  }

  lemma NaiveHasNoReferences(s: Schema)
    requires IsNaive(s)
    ensures Refs(s, false) == {} && Refs(s, true) == {}
    decreases s
  {
    var k := s.keywords;
    if k.properties.Properties? {
      forall i | 0 <= i < |k.properties.value|
        ensures Refs(k.properties.value[i].1, false) == {}
      {
        NaiveHasNoReferences(k.properties.value[i].1);
      }
      assert RefsOfEntries(s, k.properties.value, false) == {};
    }
    if k.items.Some? {
      NaiveHasNoReferences(k.items.value);
    }
    UnguardedRefsAreRefs(s);
  }

  lemma NaiveIsWellFormed(s: Schema)
    requires IsNaive(s)
    ensures WellFormedSchema(s)
    decreases s
  {
    var k := s.keywords;
    TypeNamesAreWellFormed(ReadTypes(k.type_.value));
    if k.required.Some? {
      AscendingHasNoDuplicates(k.required.value);
    }
    if k.properties.Properties? {
      forall i | 0 <= i < |k.properties.value|
        ensures WellFormedSchema(k.properties.value[i].1)
      {
        NaiveIsWellFormed(k.properties.value[i].1);
      }
    }
    if k.items.Some? {
      NaiveIsWellFormed(k.items.value);
    }
    assert KeywordsWellFormed(k);
  }

  // The document of a Naive_Merge schema is well-formed and Guarded, and its
  // ranks are those of a document without `$defs`.
  lemma NaiveRootIsGuarded(s: Schema)
    requires IsNaive(s)
    ensures WellFormedRoot(NaiveRoot(s)) && Guarded(NaiveRoot(s))
    ensures Ranks(NaiveRoot(s)) == map[] && RootRank(NaiveRoot(s)) == 0
  {
    NaiveIsWellFormed(s);
    NaiveHasNoReferences(s);
    var root := NaiveRoot(s);
    assert RanksOk(root, map[]);
    assert Ranks(root).Keys == {};
    assert Ranks(root) == map[];
  }

  // `Join` and `NaiveOf` return well-formed, Guarded documents without `$defs`.
  lemma JoinAndNaiveOfGiveDocuments(a: Schema, b: Schema, v: Json)
    requires IsNaive(a) && IsNaive(b) && WellFormed(v)
    ensures WellFormedRoot(NaiveRoot(Join(a, b))) && Guarded(NaiveRoot(Join(a, b)))
    ensures WellFormedRoot(NaiveRoot(NaiveOf(v))) && Guarded(NaiveRoot(NaiveOf(v)))
    ensures NaiveRoot(Join(a, b)).defs == map[] && NaiveRoot(NaiveOf(v)).defs == map[]
  {
    JoinIsNaive(a, b);
    NaiveOfIsNaive(v);
    NaiveRootIsGuarded(Join(a, b));
    NaiveRootIsGuarded(NaiveOf(v));
  }

  // ---------------------------------------------------------------------
  // Soundness
  // ---------------------------------------------------------------------

  // A document without `$defs` and without references.
  ghost predicate Plain(root: Root)
  {
    root.defs == map[] && Refs(root.schema, false) == {}
  }

  lemma NaiveIsEvaluable(root: Root, s: Schema)
    requires Plain(root) && IsNaive(s)
    ensures Evaluable(root, map[], 0, s) && RootRank(root) == 0
  {
    NaiveHasNoReferences(s);
    assert RanksOk(root, map[]);
  }

  // A schema that absorbs the schema of a value lists a type of the value.
  lemma AbsorbingListsTheType(a: Schema, v: Json)
    requires IsNaive(a) && WellFormed(v) && Absorbs(a, NaiveOf(v))
    ensures exists i :: 0 <= i < |a.keywords.type_.value| && HasType(v, a.keywords.type_.value[i])
  {
    NaiveOfIsNaive(v);
    JoinShape(a, NaiveOf(v));
    var names := a.keywords.type_.value;
    var t := ReadTypes(names);
    ReadOfNames(TypeOf(v));
    assert NaiveOf(v).keywords.type_ == Some(TypeNamesOf(TypeOf(v)));
    ReadOfNames(JoinBits(t, TypeOf(v)));
    assert t == JoinBits(t, TypeOf(v));
    var name := if v.Null? then "null" else if v.Bool? then "boolean"
                else if v.Str? then "string" else if v.Arr? then "array" else if v.Obj? then "object"
                else if t.hasNumber then "number" else "integer";
    assert name in names;
    var i :| 0 <= i < |names| && names[i] == name;
    assert HasType(v, names[i]);
  }

  // A schema that absorbs the schema of an object requires only keys the
  // object holds.
  lemma AbsorbingRequiresHeldKeys(a: Schema, v: Json)
    requires IsNaive(a) && WellFormed(v) && v.Obj? && Absorbs(a, NaiveOf(v))
    ensures a.keywords.required.Some?
    ensures forall i :: 0 <= i < |a.keywords.required.value| ==> HasKey(v.members, a.keywords.required.value[i])
  {
    NaiveOfIsNaive(v);
    JoinShape(a, NaiveOf(v));
    var keys := Names(v.members);
    assert NaiveOf(v).keywords.required == Some(keys);
    var required := a.keywords.required.value;
    SortedKeysIsAscending(required);
    SortedKeysIsAscending(keys);
    forall i | 0 <= i < |required|
      ensures HasKey(v.members, required[i])
    {
      assert required[i] in Inter(required, keys);
      InterMembers(required, keys, required[i]);
      var j :| 0 <= j < |keys| && keys[j] == required[i];
      assert v.members[j].0 == required[i];
    }
  }

  // A schema that absorbs the schema of an object holds, for each member, a
  // subschema that absorbs the schema of the member's value.
  lemma AbsorbingCoversMembers(a: Schema, v: Json, m: nat, p: nat)
    requires IsNaive(a) && WellFormed(v) && v.Obj? && Absorbs(a, NaiveOf(v))
    requires a.keywords.properties.Properties?
    requires m < |v.members| && p < |a.keywords.properties.value|
    requires v.members[m].0 == a.keywords.properties.value[p].0
    ensures Absorbs(a.keywords.properties.value[p].1, NaiveOf(v.members[m].1))
  {
    NaiveOfIsNaive(v);
    JoinShape(a, NaiveOf(v));
    var mine := a.keywords.properties.value;
    var theirs := MemberSchemas(v);
    assert NaiveOf(v).keywords.properties == Properties(theirs);
    SortedEntriesIsAscending(mine);
    SortedEntriesIsAscending(theirs);
    assert Merge(a, mine, theirs) == mine;
    var key := mine[p].0;
    MergeFind(a, mine, theirs, key);
    FindAt(mine, p);
    assert theirs[m].0 == key;
    FindAt(theirs, m);
  }

  // A schema that absorbs the schema of a non-empty array holds `items`, and
  // that absorbs the schema of each element.
  lemma AbsorbingCoversElements(a: Schema, v: Json, i: nat)
    requires IsNaive(a) && WellFormed(v) && v.Arr? && Absorbs(a, NaiveOf(v))
    requires i < |v.items|
    ensures a.keywords.items.Some?
    ensures Absorbs(a.keywords.items.value, NaiveOf(v.items[i]))
  {
    NaiveOfIsNaive(v);
    JoinShape(a, NaiveOf(v));
    var schemas := ItemSchemas(v);
    assert NaiveOf(v).keywords.items == Some(Fold(schemas));
    forall j | 0 <= j < |schemas|
      ensures IsNaive(schemas[j])
    {
      NaiveOfIsNaive(v.items[j]);
    }
    FoldIsNaive(schemas);
    FoldAbsorbsEach(schemas, i);
    AbsorbsIsTransitive(a.keywords.items.value, Fold(schemas), schemas[i]);
  }

  // A Naive_Merge schema that absorbs the schema of a value accepts the
  // value, inside any document without `$defs`. By induction on the value.
  lemma {:fuel Holds, 1} AbsorbingAccepts(root: Root, a: Schema, v: Json, o: Oracles)
    requires Plain(root) && IsNaive(a) && WellFormed(v) && Absorbs(a, NaiveOf(v))
    ensures (NaiveIsEvaluable(root, a);
             Holds(root, map[], 0, a, v, o))
    decreases v
  {
    NaiveIsEvaluable(root, a);
    var k := a.keywords;
    AbsorbingListsTheType(a, v);
    if v.Obj? {
      AbsorbingRequiresHeldKeys(a, v);
    }
    assert ValueKeywordsHold(k, v, o);
    if v.Arr? && k.items.Some? {
      forall i | 0 <= i < |v.items|
        ensures (NaiveIsEvaluable(root, k.items.value);
                 Holds(root, map[], 0, k.items.value, v.items[i], o))
      {
        AbsorbingCoversElements(a, v, i);
        AbsorbingAccepts(root, k.items.value, v.items[i], o);
      }
    }
    if v.Obj? && k.properties.Properties? {
      forall m, p | 0 <= m < |v.members| && 0 <= p < |k.properties.value|
                    && v.members[m].0 == k.properties.value[p].0
        ensures (NaiveIsEvaluable(root, k.properties.value[p].1);
                 Holds(root, map[], 0, k.properties.value[p].1, v.members[m].1, o))
      {
        AbsorbingCoversMembers(a, v, m, p);
        AbsorbingAccepts(root, k.properties.value[p].1, v.members[m].1, o);
      }
    }
  }

  // Kernel theorem K2, second half (Requirement 37.2): a Naive_Merge schema
  // that absorbs the schema of a value accepts the value.
  //
  // Mutation register (verification/mutations.toml, K2). A code mutation, `JoinRequired` taking the
  // union of the two lists, makes `AbsorbingRequiresHeldKeys` fail, on which
  // this lemma rests. A statement mutation, dropping the hypothesis
  // `Join(a, NaiveOf(v)) == a`, makes this lemma fail.
  lemma JoinSound(a: Schema, v: Json, o: Oracles)
    requires IsNaive(a) && WellFormed(v)
    requires Join(a, NaiveOf(v)) == a
    ensures Guarded(NaiveRoot(a))
    ensures Valid.Valid(NaiveRoot(a), v, o)
  {
    NaiveRootIsGuarded(a);
    NaiveHasNoReferences(a);
    AbsorbingAccepts(NaiveRoot(a), a, v, o);
  }

  // The schema of a value accepts the value.
  lemma NaiveOfAccepts(v: Json, o: Oracles)
    requires WellFormed(v)
    ensures Guarded(NaiveRoot(NaiveOf(v)))
    ensures Valid.Valid(NaiveRoot(NaiveOf(v)), v, o)
  {
    NaiveOfIsNaive(v);
    JoinIsIdempotent(NaiveOf(v));
    JoinSound(NaiveOf(v), v, o);
  }

  // ---------------------------------------------------------------------
  // The Naive_Merge of a collection
  // ---------------------------------------------------------------------

  // The schema of each document.
  function SchemasOf(docs: seq<Json>): seq<Schema>
  {
    seq(|docs|, i requires 0 <= i < |docs| => NaiveOf(docs[i]))
  }

  // The Naive_Merge of a non-empty collection.
  function MergeAll(docs: seq<Json>): Schema
    requires |docs| > 0
  {
    Fold(SchemasOf(docs))
  }

  ghost predicate EachWellFormed(docs: seq<Json>)
  {
    forall i | 0 <= i < |docs| :: WellFormed(docs[i])
  }

  lemma SchemasOfAreNaive(docs: seq<Json>)
    requires EachWellFormed(docs)
    ensures EachNaive(SchemasOf(docs))
  {
    forall i | 0 <= i < |docs|
      ensures IsNaive(SchemasOf(docs)[i])
    {
      NaiveOfIsNaive(docs[i]);
    }
  }

  lemma MergeAllIsNaive(docs: seq<Json>)
    requires |docs| > 0 && EachWellFormed(docs)
    ensures IsNaive(MergeAll(docs))
  {
    SchemasOfAreNaive(docs);
    FoldIsNaive(SchemasOf(docs));
  }

  // The Naive_Merge of a collection accepts each of its documents
  // (Requirement 3.1 for the Baseline_Rules).
  lemma MergeAllAccepts(docs: seq<Json>, i: nat, o: Oracles)
    requires EachWellFormed(docs) && i < |docs|
    ensures Guarded(NaiveRoot(MergeAll(docs)))
    ensures Valid.Valid(NaiveRoot(MergeAll(docs)), docs[i], o)
  {
    MergeAllIsNaive(docs);
    SchemasOfAreNaive(docs);
    FoldAbsorbsEach(SchemasOf(docs), i);
    JoinSound(MergeAll(docs), docs[i], o);
  }

  // The Naive_Merge is the same schema for every order of the documents
  // (Requirements 27.5 and 27.6 for the Baseline_Rules).
  lemma MergeAllIgnoresOrder(docs: seq<Json>, others: seq<Json>)
    requires |docs| > 0 && EachWellFormed(docs) && EachWellFormed(others)
    requires multiset(docs) == multiset(others)
    ensures |others| > 0
    ensures MergeAll(docs) == MergeAll(others)
  {
    assert docs[0] in multiset(docs);
    assert docs[0] in others;
    SchemasOfAreNaive(docs);
    SchemasOfAreNaive(others);
    var xs, ys := SchemasOf(docs), SchemasOf(others);
    forall x
      ensures x in xs <==> x in ys
    {
      if x in xs {
        var i :| 0 <= i < |xs| && xs[i] == x;
        assert docs[i] in multiset(docs);
        assert docs[i] in others;
        var j :| 0 <= j < |others| && others[j] == docs[i];
        assert ys[j] == x;
      }
      if x in ys {
        var j :| 0 <= j < |ys| && ys[j] == x;
        assert others[j] in multiset(others);
        assert others[j] in docs;
        var i :| 0 <= i < |docs| && docs[i] == others[j];
        assert xs[i] == x;
      }
    }
    FoldDependsOnMembersOnly(xs, ys);
  }

  // The documents of every chunk, in order.
  ghost function Flatten(chunks: seq<seq<Json>>): seq<Json>
  {
    if |chunks| == 0 then [] else Flatten(chunks[..|chunks| - 1]) + chunks[|chunks| - 1]
  }

  // Where a document of a chunk is in the flattened list.
  lemma FlattenHolds(chunks: seq<seq<Json>>, c: nat, d: nat) returns (p: nat)
    requires c < |chunks| && d < |chunks[c]|
    ensures p < |Flatten(chunks)| && Flatten(chunks)[p] == chunks[c][d]
  {
    var front := chunks[..|chunks| - 1];
    if c == |chunks| - 1 {
      p := |Flatten(front)| + d;
    } else {
      assert front[c] == chunks[c];
      p := FlattenHolds(front, c, d);
    }
  }

  // Which chunk a document of the flattened list came from.
  lemma FlattenCameFrom(chunks: seq<seq<Json>>, p: nat) returns (c: nat, d: nat)
    requires p < |Flatten(chunks)|
    ensures c < |chunks| && d < |chunks[c]| && Flatten(chunks)[p] == chunks[c][d]
  {
    var front := chunks[..|chunks| - 1];
    if p < |Flatten(front)| {
      c, d := FlattenCameFrom(front, p);
      assert front[c] == chunks[c];
    } else {
      c, d := |chunks| - 1, p - |Flatten(front)|;
    }
  }

  ghost predicate ChunksOk(chunks: seq<seq<Json>>)
  {
    |chunks| > 0 && forall c | 0 <= c < |chunks| :: |chunks[c]| > 0 && EachWellFormed(chunks[c])
  }

  // The Naive_Merge of each chunk.
  ghost function ChunkMerges(chunks: seq<seq<Json>>): seq<Schema>
    requires ChunksOk(chunks)
  {
    seq(|chunks|, c requires 0 <= c < |chunks| => MergeAll(chunks[c]))
  }

  // The Naive_Merge is the same schema for every split of the documents into
  // chunks: joining the Naive_Merge of each chunk gives the Naive_Merge of all
  // the documents (Requirements 27.5 and 27.6 for the Baseline_Rules).
  lemma MergeAllIgnoresChunks(chunks: seq<seq<Json>>)
    requires ChunksOk(chunks)
    ensures |Flatten(chunks)| > 0
    ensures Fold(ChunkMerges(chunks)) == MergeAll(Flatten(chunks))
  {
    var docs := Flatten(chunks);
    var first := FlattenHolds(chunks, 0, 0);
    forall p | 0 <= p < |docs|
      ensures WellFormed(docs[p])
    {
      var c, d := FlattenCameFrom(chunks, p);
    }
    var merges, schemas := ChunkMerges(chunks), SchemasOf(docs);
    SchemasOfAreNaive(docs);
    forall c | 0 <= c < |chunks|
      ensures IsNaive(merges[c])
    {
      MergeAllIsNaive(chunks[c]);
    }
    FoldIsNaive(merges);
    FoldIsNaive(schemas);
    // the merge of all the documents absorbs the merge of each chunk
    forall c | 0 <= c < |merges|
      ensures Absorbs(Fold(schemas), merges[c])
    {
      var chunk := SchemasOf(chunks[c]);
      SchemasOfAreNaive(chunks[c]);
      forall d | 0 <= d < |chunk|
        ensures Absorbs(Fold(schemas), chunk[d])
      {
        var p := FlattenHolds(chunks, c, d);
        assert schemas[p] == chunk[d];
        FoldAbsorbsEach(schemas, p);
      }
      FoldIsLeast(chunk, Fold(schemas));
    }
    // the join of the chunks' merges absorbs the schema of each document
    forall p | 0 <= p < |schemas|
      ensures Absorbs(Fold(merges), schemas[p])
    {
      var c, d := FlattenCameFrom(chunks, p);
      var chunk := SchemasOf(chunks[c]);
      SchemasOfAreNaive(chunks[c]);
      assert chunk[d] == schemas[p];
      FoldAbsorbsEach(merges, c);
      FoldAbsorbsEach(chunk, d);
      AbsorbsIsTransitive(Fold(merges), merges[c], schemas[p]);
    }
    FoldsAgree(merges, schemas);
  }

  // ---------------------------------------------------------------------
  // Examples
  // ---------------------------------------------------------------------

  // {"type": [name]}
  ghost function OfType(name: string): Schema
  {
    Node(EmptyKeywords.(type_ := Some([name])))
  }

  // The schema of a scalar: its one type; 1.0 is an integer, 1.5 is not.
  lemma ExampleNaiveOfScalars()
    ensures NaiveOf(Null) == OfType("null")
    ensures NaiveOf(Bool(true)) == OfType("boolean")
    ensures NaiveOf(Num(1.0)) == OfType("integer")
    ensures NaiveOf(Num(1.5)) == OfType("number")
    ensures NaiveOf(Str("a")) == OfType("string")
    ensures NaiveOf(Arr([])) == OfType("array")
  {
    assert TypeNamesOf(TypeOf(Null)) == ["null"];
    assert TypeNamesOf(TypeOf(Bool(true))) == ["boolean"];
    assert IsInteger(1.0) && !IsInteger(1.5);
    assert TypeNamesOf(TypeOf(Num(1.0))) == ["integer"];
    assert TypeNamesOf(TypeOf(Num(1.5))) == ["number"];
    assert TypeNamesOf(TypeOf(Str("a"))) == ["string"];
    assert TypeNamesOf(TypeOf(Arr([]))) == ["array"];
  }

  // `number` absorbs `integer`, and the types come out in the fixed order.
  lemma ExampleJoinOfTypes()
    ensures Join(OfType("integer"), OfType("number")) == OfType("number")
    ensures Join(OfType("string"), OfType("null")) == Node(EmptyKeywords.(type_ := Some(["null", "string"])))
  {
    JoinShape(OfType("integer"), OfType("number"));
    JoinShape(OfType("string"), OfType("null"));
    assert ReadTypes(["integer"]) == Types(false, false, true, false, false, false, false);
    assert ReadTypes(["number"]) == Types(false, false, false, true, false, false, false);
    assert ReadTypes(["string"]) == Types(false, false, false, false, true, false, false);
    assert ReadTypes(["null"]) == Types(true, false, false, false, false, false, false);
    assert JoinTypes(["integer"], ["number"]) == ["number"];
    assert JoinTypes(["string"], ["null"]) == ["null", "string"];
    SameFourKeywords(Join(OfType("integer"), OfType("number")).keywords, OfType("number").keywords);
    SameFourKeywords(Join(OfType("string"), OfType("null")).keywords,
                     EmptyKeywords.(type_ := Some(["null", "string"])));
  }

  // {"type": ["object"], "properties": {}, "required": []}
  ghost function ExampleEmptyObject(): Schema
  {
    Node(EmptyKeywords.(type_ := Some(["object"]), properties := Properties([]), required := Some([])))
  }

  // {"type": ["object"], "properties": {"k": {"type": ["string"]}}, "required": required}
  ghost function ExampleKeyed(required: seq<string>): Schema
  {
    Node(EmptyKeywords.(type_ := Some(["object"]), properties := Properties([("k", OfType("string"))]),
         required := Some(required)))
  }

  // The schemas of {} and of {"k": "x"}, and their join: `k` is kept under
  // `properties` and is no longer required.
  lemma ExampleJoinOfObjects()
    ensures NaiveOf(Obj([])) == ExampleEmptyObject()
    ensures NaiveOf(Obj([("k", Str("x"))])) == ExampleKeyed(["k"])
    ensures Join(ExampleEmptyObject(), ExampleKeyed(["k"])) == ExampleKeyed([])
  {
    var empty, keyed := Obj([]), Obj([("k", Str("x"))]);
    assert MemberSchemas(empty) == [];
    assert Names(empty.members) == [];
    assert TypeNamesOf(TypeOf(Str("x"))) == ["string"];
    assert NaiveOf(Str("x")) == OfType("string");
    assert |MemberSchemas(keyed)| == 1 && MemberSchemas(keyed)[0] == ("k", OfType("string"));
    assert MemberSchemas(keyed) == [("k", OfType("string"))];
    assert Names(keyed.members) == ["k"];
    assert TypeNamesOf(TypeOf(empty)) == ["object"] && TypeNamesOf(TypeOf(keyed)) == ["object"];
    JoinShape(ExampleEmptyObject(), ExampleKeyed(["k"]));
    assert ReadTypes(["object"]) == Types(false, false, false, false, false, false, true);
    assert JoinTypes(["object"], ["object"]) == ["object"];
    assert Merge(ExampleEmptyObject(), [], [("k", OfType("string"))]) == [("k", OfType("string"))];
    assert Inter([], ["k"]) == [];
    SameFourKeywords(Join(ExampleEmptyObject(), ExampleKeyed(["k"])).keywords, ExampleKeyed([]).keywords);
  }

  // The stronger-looking law `Valid(a, v) ==> Valid(Join(a, b), v)` is false,
  // and is not claimed: the schema of {} accepts {"k": 1}, and its join with
  // the schema of {"k": "x"} does not.
  lemma ExampleJoinDoesNotKeepEveryAcceptedValue(o: Oracles)
    ensures var a, b := NaiveOf(Obj([])), NaiveOf(Obj([("k", Str("x"))]));
            var v := Obj([("k", Num(1.0))]);
            && Guarded(NaiveRoot(a)) && Guarded(NaiveRoot(Join(a, b)))
            && Valid.Valid(NaiveRoot(a), v, o)
            && !Valid.Valid(NaiveRoot(Join(a, b)), v, o)
  {
    ExampleJoinOfObjects();
    var a, joined := ExampleEmptyObject(), ExampleKeyed([]);
    var v := Obj([("k", Num(1.0))]);
    assert Refs(OfType("string"), false) == {};
    assert Refs(a, false) == {} by {
      assert RefsOfEntries(a, a.keywords.properties.value, false) == {};
    }
    assert Refs(joined, false) == {} by {
      assert RefsOfEntries(joined, joined.keywords.properties.value, false) == {};
    }
    NoReferencesIsEvaluable(a);
    NoReferencesIsEvaluable(joined);
    assert Ranks(NaiveRoot(a)) == map[] by { assert Ranks(NaiveRoot(a)).Keys == {}; }
    assert Ranks(NaiveRoot(joined)) == map[] by { assert Ranks(NaiveRoot(joined)).Keys == {}; }
    // {} : `type` holds, nothing is required, and no property is named
    assert HasType(v, a.keywords.type_.value[0]);
    assert Valid.Valid(NaiveRoot(a), v, o);
    // the join: the member `k` is a number, and `k` must be a string
    var k := joined.keywords;
    assert v.members[0].0 == k.properties.value[0].0;
    assert !Holds(NaiveRoot(joined), map[], 0, k.properties.value[0].1, v.members[0].1, o);
    assert !Valid.Valid(NaiveRoot(joined), v, o);
  }
}
