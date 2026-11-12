// JSON values of the Kernel.
//
// A JSON value is a `Json`. Numbers are exact (`real`, compiled to a rational);
// strings are sequences of Unicode scalar values (the Kernel is always built
// with --unicode-char:true). No floating-point type appears here.
//
// An object is a sequence of members. A well-formed value keeps the keys of
// every object, at every depth, distinct and in strictly increasing code-point
// order. With that, Dafny equality on `Json` is JSON equality with numbers
// compared by Number_Value: `SortedMembersAreUnique` proves that two
// well-formed objects holding the same members are the same value.
//
// Every function that walks a sequence has a recursive (or quantified) body,
// which the lemmas are about, and a `by method` body with loops, which is what
// is compiled. The compiled code recurses only as deep as a value is nested.

module Json {

  datatype Json =
    | Null
    | Bool(b: bool)
    | Num(n: real)
    | Str(s: string)
    | Arr(items: seq<Json>)
    | Obj(members: seq<(string, Json)>)

  // ---------------------------------------------------------------------
  // Code-point order on strings
  // ---------------------------------------------------------------------

  // Lexicographic order by Unicode scalar value; a proper prefix comes first.
  predicate StrLess(a: string, b: string)
    decreases |a|
  {
    if |b| == 0 then false
    else if |a| == 0 then true
    else if a[0] != b[0] then a[0] < b[0]
    else StrLess(a[1..], b[1..])
  } by method {
    var i := 0;
    while i < |a| && i < |b|
      invariant 0 <= i <= |a| && i <= |b|
      invariant StrLess(a, b) == StrLess(a[i..], b[i..])
    {
      if a[i] != b[i] {
        return a[i] < b[i];
      }
      assert a[i..][1..] == a[i + 1..];
      assert b[i..][1..] == b[i + 1..];
      i := i + 1;
    }
    return i < |b|;
  }

  // The order stated without recursion: the strings agree up to some position,
  // where the first one ends or holds the smaller scalar value.
  ghost predicate StrLessAt(a: string, b: string, k: nat)
  {
    k <= |a| && k < |b| && a[..k] == b[..k] && (k == |a| || a[k] < b[k])
  }

  lemma StrLessIsFirstDifference(a: string, b: string)
    ensures StrLess(a, b) <==> exists k: nat :: StrLessAt(a, b, k)
    decreases |a|
  {
    if |b| == 0 {
    } else if |a| == 0 {
      assert StrLessAt(a, b, 0);
    } else if a[0] != b[0] {
      if a[0] < b[0] {
        assert StrLessAt(a, b, 0);
      } else {
        forall k: nat | StrLessAt(a, b, k)
          ensures false
        {
          if k > 0 {
            assert a[..k][0] == b[..k][0];
          }
        }
      }
    } else {
      StrLessIsFirstDifference(a[1..], b[1..]);
      if StrLess(a, b) {
        var k: nat :| StrLessAt(a[1..], b[1..], k);
        assert a[..k + 1] == [a[0]] + a[1..][..k];
        assert b[..k + 1] == [b[0]] + b[1..][..k];
        assert StrLessAt(a, b, k + 1);
      } else {
        forall k: nat | StrLessAt(a, b, k)
          ensures false
        {
          assert k > 0;
          assert a[1..][..k - 1] == a[..k][1..];
          assert b[1..][..k - 1] == b[..k][1..];
          assert StrLessAt(a[1..], b[1..], k - 1);
        }
      }
    }
  }

  lemma StrLessIrreflexive(a: string)
    ensures !StrLess(a, a)
    decreases |a|
  {
    if |a| > 0 {
      StrLessIrreflexive(a[1..]);
    }
  }

  lemma StrLessAsymmetric(a: string, b: string)
    requires StrLess(a, b)
    ensures !StrLess(b, a)
    decreases |a|
  {
    if |a| > 0 && |b| > 0 && a[0] == b[0] {
      StrLessAsymmetric(a[1..], b[1..]);
    }
  }

  lemma StrLessTransitive(a: string, b: string, c: string)
    requires StrLess(a, b) && StrLess(b, c)
    ensures StrLess(a, c)
    decreases |a|
  {
    if |a| > 0 && a[0] == b[0] && b[0] == c[0] {
      StrLessTransitive(a[1..], b[1..], c[1..]);
    }
  }

  // Any two different strings are ordered one way or the other.
  lemma StrLessTotal(a: string, b: string)
    ensures a == b || StrLess(a, b) || StrLess(b, a)
    decreases |a|
  {
    if |a| > 0 && |b| > 0 && a[0] == b[0] {
      StrLessTotal(a[1..], b[1..]);
      assert a == [a[0]] + a[1..];
      assert b == [b[0]] + b[1..];
    }
  }

  // Exactly one of a < b, a == b, b < a holds.
  lemma StrLessTrichotomy(a: string, b: string)
    ensures (if StrLess(a, b) then 1 else 0) + (if a == b then 1 else 0) + (if StrLess(b, a) then 1 else 0) == 1
  {
    StrLessTotal(a, b);
    StrLessIrreflexive(a);
    if StrLess(a, b) {
      StrLessAsymmetric(a, b);
    }
  }

  // ---------------------------------------------------------------------
  // Well-formedness
  // ---------------------------------------------------------------------

  // Each key is smaller than the next one.
  predicate KeysIncreasing(members: seq<(string, Json)>)
    decreases |members|
  {
    |members| < 2 || (StrLess(members[0].0, members[1].0) && KeysIncreasing(members[1..]))
  } by method {
    KeysIncreasingIsAdjacent(members);
    var i := 1;
    while i < |members|
      invariant 1 <= i
      invariant forall j | 0 <= j < i - 1 && j < |members| - 1 :: StrLess(members[j].0, members[j + 1].0)
    {
      if !StrLess(members[i - 1].0, members[i].0) {
        return false;
      }
      i := i + 1;
    }
    return true;
  }

  lemma KeysIncreasingIsAdjacent(members: seq<(string, Json)>)
    ensures KeysIncreasing(members) <==>
            forall j | 0 <= j < |members| - 1 :: StrLess(members[j].0, members[j + 1].0)
    decreases |members|
  {
    if |members| >= 2 {
      var tail := members[1..];
      KeysIncreasingIsAdjacent(tail);
      if KeysIncreasing(members) {
        forall j | 0 <= j < |members| - 1
          ensures StrLess(members[j].0, members[j + 1].0)
        {
          if j > 0 {
            assert members[j] == tail[j - 1] && members[j + 1] == tail[j];
          }
        }
      } else if StrLess(members[0].0, members[1].0) {
        var j :| 0 <= j < |tail| - 1 && !StrLess(tail[j].0, tail[j + 1].0);
        assert members[j + 1] == tail[j] && members[j + 2] == tail[j + 1];
      }
    }
  }

  // Increasing keys are increasing between any two positions, not only neighbours.
  lemma KeysIncreasingIsSorted(members: seq<(string, Json)>, i: nat, j: nat)
    requires KeysIncreasing(members)
    requires i < j < |members|
    ensures StrLess(members[i].0, members[j].0)
    decreases j - i
  {
    KeysIncreasingIsAdjacent(members);
    if i + 1 < j {
      KeysIncreasingIsSorted(members, i, j - 1);
      StrLessTransitive(members[i].0, members[j - 1].0, members[j].0);
    }
  }

  lemma KeysIncreasingAreDistinct(members: seq<(string, Json)>, i: nat, j: nat)
    requires KeysIncreasing(members)
    requires i < |members| && j < |members| && i != j
    ensures members[i].0 != members[j].0
  {
    if i < j {
      KeysIncreasingIsSorted(members, i, j);
      StrLessIrreflexive(members[i].0);
    } else {
      KeysIncreasingIsSorted(members, j, i);
      StrLessIrreflexive(members[j].0);
    }
  }

  // Every object in the value, at every depth, has distinct keys in strictly
  // increasing code-point order.
  predicate WellFormed(v: Json)
    decreases v
  {
    match v
    case Arr(items) => forall i | 0 <= i < |items| :: WellFormed(items[i])
    case Obj(members) =>
      KeysIncreasing(members) && forall i | 0 <= i < |members| :: WellFormed(members[i].1)
    case _ => true
  } by method {
    match v {
      case Arr(items) =>
        for i := 0 to |items|
          invariant forall j | 0 <= j < i :: WellFormed(items[j])
        {
          if !WellFormed(items[i]) {
            return false;
          }
        }
        return true;
      case Obj(members) =>
        if !KeysIncreasing(members) {
          return false;
        }
        for i := 0 to |members|
          invariant forall j | 0 <= j < i :: WellFormed(members[j].1)
        {
          if !WellFormed(members[i].1) {
            return false;
          }
        }
        return true;
      case _ =>
        return true;
    }
  }

  // Two key-sorted member lists that hold the same members are the same list.
  // So a well-formed object is determined by its set of members, which is what
  // makes Dafny equality on well-formed values JSON equality.
  lemma SortedMembersAreUnique(a: seq<(string, Json)>, b: seq<(string, Json)>)
    requires KeysIncreasing(a) && KeysIncreasing(b)
    requires forall m :: m in a <==> m in b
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
      var i :| 0 <= i < |a| && a[i] == b[0];
      var j :| 0 <= j < |b| && b[j] == a[0];
      if i > 0 {
        // a[0] < a[i] = b[0] <= b[j] = a[0]
        KeysIncreasingIsSorted(a, 0, i);
        if j > 0 {
          KeysIncreasingIsSorted(b, 0, j);
          StrLessTransitive(a[0].0, b[0].0, a[0].0);
        }
        StrLessIrreflexive(a[0].0);
      }
      assert a[0] == b[0];
      var ta, tb := a[1..], b[1..];
      forall m
        ensures m in ta <==> m in tb
      {
        if m in ta {
          var k :| 0 <= k < |ta| && ta[k] == m;
          assert a[k + 1] == m;
          KeysIncreasingAreDistinct(a, 0, k + 1);
          assert m in b;
          var l :| 0 <= l < |b| && b[l] == m;
          assert l > 0;
          assert tb[l - 1] == m;
        }
        if m in tb {
          var k :| 0 <= k < |tb| && tb[k] == m;
          assert b[k + 1] == m;
          KeysIncreasingAreDistinct(b, 0, k + 1);
          assert m in a;
          var l :| 0 <= l < |a| && a[l] == m;
          assert l > 0;
          assert ta[l - 1] == m;
        }
      }
      SortedMembersAreUnique(ta, tb);
      assert a == [a[0]] + ta;
      assert b == [b[0]] + tb;
    }
  }

  // ---------------------------------------------------------------------
  // Size
  // ---------------------------------------------------------------------

  // The number of nodes of a value: itself plus every element and member
  // value, at every depth. Strictly larger than the size of each of them.
  function Size(v: Json): nat
    decreases v, 1
  {
    match v
    case Arr(items) => 1 + SizeOfItems(v, 0)
    case Obj(members) => 1 + SizeOfMembers(v, 0)
    case _ => 1
  } by method {
    var total: nat := 1;
    match v {
      case Arr(items) =>
        var i := |items|;
        while i > 0
          invariant 0 <= i <= |items|
          invariant total == 1 + SizeOfItems(v, i)
          decreases i
        {
          i := i - 1;
          var part := Size(items[i]);
          total := total + part;
        }
      case Obj(members) =>
        var i := |members|;
        while i > 0
          invariant 0 <= i <= |members|
          invariant total == 1 + SizeOfMembers(v, i)
          decreases i
        {
          i := i - 1;
          var part := Size(members[i].1);
          total := total + part;
        }
      case _ =>
    }
    return total;
  }

  // The summed size of the elements of the array v from position k on.
  ghost function SizeOfItems(v: Json, k: nat): nat
    requires v.Arr? && k <= |v.items|
    decreases v, 0, |v.items| - k
  {
    if k == |v.items| then 0 else Size(v.items[k]) + SizeOfItems(v, k + 1)
  }

  // The summed size of the member values of the object v from position k on.
  ghost function SizeOfMembers(v: Json, k: nat): nat
    requires v.Obj? && k <= |v.members|
    decreases v, 0, |v.members| - k
  {
    if k == |v.members| then 0 else Size(v.members[k].1) + SizeOfMembers(v, k + 1)
  }

  lemma SizeIsPositive(v: Json)
    ensures Size(v) >= 1
  {
  }

  lemma ItemIsWithinSum(v: Json, k: nat, i: nat)
    requires v.Arr? && k <= i < |v.items|
    ensures Size(v.items[i]) <= SizeOfItems(v, k)
    decreases i - k
  {
    if k < i {
      ItemIsWithinSum(v, k + 1, i);
    }
  }

  lemma MemberIsWithinSum(v: Json, k: nat, i: nat)
    requires v.Obj? && k <= i < |v.members|
    ensures Size(v.members[i].1) <= SizeOfMembers(v, k)
    decreases i - k
  {
    if k < i {
      MemberIsWithinSum(v, k + 1, i);
    }
  }

  // Termination measure for a walk into an array: each element is smaller.
  lemma ElementIsSmaller(v: Json, i: nat)
    requires v.Arr? && i < |v.items|
    ensures Size(v.items[i]) < Size(v)
  {
    ItemIsWithinSum(v, 0, i);
  }

  // Termination measure for a walk into an object: each member value is smaller.
  lemma MemberIsSmaller(v: Json, i: nat)
    requires v.Obj? && i < |v.members|
    ensures Size(v.members[i].1) < Size(v)
  {
    MemberIsWithinSum(v, 0, i);
  }

  // The same two facts for every position at once, for use in quantified bodies.
  lemma PartsAreSmaller(v: Json)
    ensures v.Arr? ==> forall i | 0 <= i < |v.items| :: Size(v.items[i]) < Size(v)
    ensures v.Obj? ==> forall i | 0 <= i < |v.members| :: Size(v.members[i].1) < Size(v)
  {
    if v.Arr? {
      forall i | 0 <= i < |v.items|
        ensures Size(v.items[i]) < Size(v)
      {
        ElementIsSmaller(v, i);
      }
    } else if v.Obj? {
      forall i | 0 <= i < |v.members|
        ensures Size(v.members[i].1) < Size(v)
      {
        MemberIsSmaller(v, i);
      }
    }
  }

  // A value found as a member (by membership rather than by position) is smaller.
  lemma MemberInIsSmaller(v: Json, k: string, w: Json)
    requires v.Obj? && (k, w) in v.members
    ensures Size(w) < Size(v)
  {
    var i :| 0 <= i < |v.members| && v.members[i] == (k, w);
    MemberIsSmaller(v, i);
  }

  lemma SuffixSum(items: seq<Json>, k: nat, j: nat)
    requires k + j <= |items|
    ensures SizeOfItems(Arr(items[k..]), j) == SizeOfItems(Arr(items), k + j)
    decreases |items| - k - j
  {
    if k + j < |items| {
      SuffixSum(items, k, j + 1);
    }
  }

  lemma SumIsMonotone(v: Json, k: nat)
    requires v.Arr? && k <= |v.items|
    ensures SizeOfItems(v, k) <= SizeOfItems(v, 0)
    decreases k
  {
    if k > 0 {
      SumIsMonotone(v, k - 1);
    }
  }

  // The elements from position k on (those past a tuple prefix) are no larger
  // together than the whole array, and strictly smaller when k > 0.
  lemma SuffixIsNoLarger(items: seq<Json>, k: nat)
    requires k <= |items|
    ensures Size(Arr(items[k..])) <= Size(Arr(items))
    ensures k > 0 ==> Size(Arr(items[k..])) < Size(Arr(items))
  {
    SuffixSum(items, k, 0);
    SumIsMonotone(Arr(items), k);
    if k > 0 {
      SumIsMonotone(Arr(items), k - 1);
      SizeIsPositive(items[k - 1]);
    }
  }

  // ---------------------------------------------------------------------
  // Numbers
  // ---------------------------------------------------------------------

  // A number with a zero fractional part; 1, 1.0 and 1e3 are all integers.
  predicate IsInteger(n: real)
  {
    n.Floor as real == n
  }

  lemma IntValuesAreIntegers(k: int)
    ensures IsInteger(k as real)
  {
    assert (k as real).Floor == k;
  }

  // ---------------------------------------------------------------------
  // Pointers
  // ---------------------------------------------------------------------

  // A JSON Pointer as its reference tokens, unescaped, outermost first.
  type Pointer = seq<string>

  function DigitChar(d: nat): char
    requires d < 10
  {
    ('0' as int + d) as char
  }

  predicate IsDigit(c: char)
  {
    '0' <= c <= '9'
  }

  // The decimal numeral of n: digits only, no sign, no leading zero except "0".
  function NatToDecimal(n: nat): string
    decreases n
  {
    if n < 10 then [DigitChar(n)] else NatToDecimal(n / 10) + [DigitChar(n % 10)]
  } by method {
    var digits: string := [DigitChar(n % 10)];
    var rest: nat := n / 10;
    while rest > 0
      invariant NatToDecimal(n) == if rest == 0 then digits else NatToDecimal(rest) + digits
      decreases rest
    {
      digits := [DigitChar(rest % 10)] + digits;
      rest := rest / 10;
    }
    return digits;
  }

  // The number a string of decimal digits denotes; the inverse of NatToDecimal.
  ghost function DecimalToNat(s: string): nat
    requires forall i | 0 <= i < |s| :: IsDigit(s[i])
    decreases |s|
  {
    if |s| == 0 then 0
    else
      var last := s[|s| - 1];
      assert IsDigit(last);
      DecimalToNat(s[..|s| - 1]) * 10 + (last as int - '0' as int)
  }

  lemma NatToDecimalIsANumeral(n: nat)
    ensures var s := NatToDecimal(n);
            |s| >= 1
            && (forall i | 0 <= i < |s| :: IsDigit(s[i]))
            && (s[0] == '0' ==> n == 0 && |s| == 1)
    decreases n
  {
    if n >= 10 {
      NatToDecimalIsANumeral(n / 10);
    }
  }

  lemma NatToDecimalRoundTrips(n: nat)
    ensures forall i | 0 <= i < |NatToDecimal(n)| :: IsDigit(NatToDecimal(n)[i])
    ensures DecimalToNat(NatToDecimal(n)) == n
    decreases n
  {
    NatToDecimalIsANumeral(n);
    var s := NatToDecimal(n);
    if n < 10 {
      assert s[..0] == [];
    } else {
      NatToDecimalRoundTrips(n / 10);
      assert s[..|s| - 1] == NatToDecimal(n / 10);
    }
  }

  // Different indices have different tokens.
  lemma NatToDecimalIsInjective(m: nat, n: nat)
    requires NatToDecimal(m) == NatToDecimal(n)
    ensures m == n
  {
    NatToDecimalRoundTrips(m);
    NatToDecimalRoundTrips(n);
  }

  // The pointer of the member `key` of the object at `p`.
  function AppendKey(p: Pointer, key: string): Pointer
  {
    p + [key]
  }

  // The pointer of the element at `index` of the array at `p`.
  function AppendIndex(p: Pointer, index: nat): Pointer
  {
    p + [NatToDecimal(index)]
  }

  lemma AppendIndexIsInjective(p: Pointer, i: nat, q: Pointer, j: nat)
    requires AppendIndex(p, i) == AppendIndex(q, j)
    ensures p == q && i == j
  {
    var a, b := AppendIndex(p, i), AppendIndex(q, j);
    assert a[..|p|] == p && b[..|q|] == q;
    assert a[|p|] == NatToDecimal(i) && b[|q|] == NatToDecimal(j);
    NatToDecimalIsInjective(i, j);
  }

  lemma AppendKeyIsInjective(p: Pointer, k: string, q: Pointer, l: string)
    requires AppendKey(p, k) == AppendKey(q, l)
    ensures p == q && k == l
  {
    var a, b := AppendKey(p, k), AppendKey(q, l);
    assert a[..|p|] == p && b[..|q|] == q;
    assert a[|p|] == k && b[|q|] == l;
  }

  // ---------------------------------------------------------------------
  // Examples that pin the definitions
  // ---------------------------------------------------------------------

  lemma ExampleSameMembersSameOrderAreEqual()
    // Built in two different ways, with the number written two different ways.
    ensures Obj([("a", Num(1.0)), ("b", Null)]) == Obj([("a", Num(2.0 / 2.0))] + [("b", Null)])
    ensures WellFormed(Obj([("a", Num(1.0)), ("b", Null)]))
    // A member that differs in key or in value makes a different object.
    ensures Obj([("a", Num(1.0)), ("b", Null)]) != Obj([("a", Num(1.5)), ("b", Null)])
    ensures Obj([("a", Num(1.0)), ("b", Null)]) != Obj([("a", Num(1.0)), ("c", Null)])
    ensures Obj([("a", Num(1.0)), ("b", Null)]) != Obj([("a", Num(1.0))])
  {
    var members := [("a", Num(1.0)), ("b", Null)];
    assert members == [("a", Num(2.0 / 2.0))] + [("b", Null)];
    assert members[0] != [("a", Num(1.5)), ("b", Null)][0];
    assert members[1] != [("a", Num(1.0)), ("c", Null)][1];
    assert |members| != |[("a", Num(1.0))]|;
    assert StrLess("a", "b");
    assert KeysIncreasing(members[1..]);
    assert KeysIncreasing(members);
  }

  // The same members in another order are a different, ill-formed, value: the
  // adapter must sort.
  lemma ExampleNonIncreasingKeysAreNotWellFormed()
    ensures !WellFormed(Obj([("b", Null), ("a", Null)]))
    ensures !WellFormed(Obj([("a", Null), ("a", Null)]))
    ensures !WellFormed(Arr([Obj([("a", Null), ("a", Bool(true))])]))
    ensures Obj([("b", Null), ("a", Null)]) != Obj([("a", Null), ("b", Null)])
  {
    assert !StrLess("b", "a");
    assert !StrLess("a", "a");
    var inner := Obj([("a", Null), ("a", Bool(true))]);
    assert !WellFormed(inner);
    assert Arr([inner]).items[0] == inner;
    assert [("b", Null), ("a", Null)][0] != [("a", Null), ("b", Null)][0];
  }

  lemma ExampleNumbersCompareByValue()
    ensures Num(1.0) == Num(2.0 / 2.0)
    ensures Num(1.0) == Num(1 as real)
    ensures Num(0.0) == Num(-0.0)
    ensures Num(0.1 + 0.2) == Num(0.3)
    ensures Num(1.0) != Str("1") && Num(0.0) != Bool(false) && Num(0.0) != Null
  {
  }

  lemma ExampleIsInteger()
    ensures IsInteger(1.0)
    ensures IsInteger(0.0)
    ensures IsInteger(-3.0)
    ensures IsInteger(1000.0)
    ensures !IsInteger(0.5)
    ensures !IsInteger(-1.5)
  {
  }

  lemma ExampleCodePointOrder()
    ensures StrLess("", "a")
    ensures StrLess("a", "ab")
    ensures StrLess("Z", "a")
    ensures StrLess("a10", "a9")
    ensures !StrLess("ab", "a")
    ensures !StrLess("", "")
    // By scalar value, not by UTF-16 code unit: U+FF5E sorts before U+1F600,
    // although the surrogate pair of U+1F600 begins with the smaller D83D.
    ensures StrLess("\U{FF5E}", "\U{1F600}")
  {
    assert StrLessAt("", "a", 0);
    assert StrLessAt("a", "ab", 1);
    assert StrLessAt("Z", "a", 0);
    assert "a10"[..1] == "a9"[..1];
    assert StrLessAt("a10", "a9", 1);
    assert StrLessAt("\U{FF5E}", "\U{1F600}", 0);
    StrLessIsFirstDifference("", "a");
    StrLessIsFirstDifference("a", "ab");
    StrLessIsFirstDifference("Z", "a");
    StrLessIsFirstDifference("a10", "a9");
    StrLessIsFirstDifference("\U{FF5E}", "\U{1F600}");
    StrLessAsymmetric("a", "ab");
  }

  lemma ExampleSize()
    ensures Size(Null) == 1
    ensures Size(Arr([])) == 1
    ensures Size(Obj([])) == 1
    ensures Size(Arr([Null, Str("x")])) == 3
    ensures Size(Obj([("a", Arr([Num(1.0)]))])) == 3
  {
    var two := Arr([Null, Str("x")]);
    assert SizeOfItems(two, 2) == 0;
    assert SizeOfItems(two, 1) == 1;
    assert SizeOfItems(two, 0) == 2;
    var one := Arr([Num(1.0)]);
    assert SizeOfItems(one, 1) == 0;
    assert Size(one) == 2;
    var obj := Obj([("a", one)]);
    assert SizeOfMembers(obj, 1) == 0;
    assert SizeOfMembers(obj, 0) == Size(obj.members[0].1) + SizeOfMembers(obj, 1);
  }

  lemma ExamplePointers()
    ensures NatToDecimal(0) == "0"
    ensures NatToDecimal(7) == "7"
    ensures NatToDecimal(10) == "10"
    ensures NatToDecimal(1203) == "1203"
    ensures AppendKey([], "a") == ["a"]
    ensures AppendIndex(AppendKey([], "items"), 12) == ["items", "12"]
    // A key is kept as it is, with no escaping: "a/b" is one token.
    ensures AppendKey(["x"], "a/b") == ["x", "a/b"]
  {
    assert NatToDecimal(1) == "1";
    assert NatToDecimal(12) == "12";
    assert NatToDecimal(120) == "120";
    assert NatToDecimal(1203) == NatToDecimal(120) + [DigitChar(3)];
  }
}
