// The inclusion check of the Kernel: a function that answers yes only when
// every value one schema document accepts, the other accepts too, and the
// proof of that (Requirement 36.11; Kernel theorem K11, `IncludesSound`).
//
// The question the check works on is whether a value that a list of schemas
// all accept, one more schema accepts as well. Each schema is an `Item`: a
// subschema of either document, with the document its references belong to.
// Starting from the two roots, `Start` turns such a question into a `Goal`, a
// small formula over questions about the same value (`Same`) and about the
// elements, members and keys of the value (`Part`). `Start` does not recurse.
// `Ask` and `Eval` do, and hold everything that bounds the work.
//
// A list on the left is what makes the rules short. An `allOf` adds its
// entries to the list, a reference the entry it names, an `anyOf` on the left
// one branch at a time. A member of an object is governed by what every
// schema of the list says of it. `not u` on the right asks whether the list
// with `u` added accepts nothing, and `oneOf` whether its branches exclude
// each other on the values of the list.
//
// No-answer. The check does not decide inclusion. A question no rule settles,
// and a question past one of the two limits, gets the answer no-answer
// (`false`), which says nothing. `depth` bounds the length of a chain of
// questions, and with it the recursion of the compiled code; `comparisons`
// bounds the number of questions altogether, which nested `anyOf` and `allOf`
// would otherwise make exponential. Neither bound appears in the theorem.
//
// Recursive schemas. A question whose right side is a reference, or that asks
// whether the list accepts nothing, is remembered. When it comes up again
// about a part of the value, it is taken as answered: by induction on the size
// of the value it holds for every smaller value.
// `Assumed.open` holds the questions asked about the value at hand, which may
// not be used yet; a step into a part moves them to `Assumed.usable`.
//
// Oracles. Formats and Patterns are compared by equality. A listed value is
// run through the checker only against a schema that asks no oracle
// (`NeedsNoOracle`), so every answer holds for all oracles.
//
// Mutation register (verification/mutations.toml, K11).
//   Code: in `OneBranch`, the check of the other branches dropped (`Yes` for
//   each) makes `OneBranchSound` fail.
//   Statement: without the hypothesis `Includes(depth, comparisons, a, b)`,
//   `IncludesSound` fails.
// Other code mutations, for a check by hand and not in the register: in
// `SplitAt`, one branch of a left `anyOf` being enough (`Any` for `All`)
// makes `SplitAnySound` fail. In `Beyond`, an array taken to be one element
// shorter (`MostItems(K(ls[j])).value <= i + 1`) makes `BeyondSound` fail. In
// `CertainOf`, taking `additionalProperties` to govern a member whatever the
// Patterns of the schema makes `CertainOfSound` fail.

module Include {

  import opened Json
  import opened Schema
  import opened Guard
  import opened Valid
  import C = Check
  import W = Widen

  // ---------------------------------------------------------------------
  // Questions and goals
  // ---------------------------------------------------------------------

  // A schema and the document its references belong to: the one on the left
  // of the question the check was asked, or the one on the right.
  datatype Item = Item(left: bool, schema: Schema)

  // `Same(items, right, first)` asks whether the value at hand, if every item
  // accepts it, is accepted by `right`. `Part` asks it of every smaller value.
  // `first` is false when the same items were already in question with a
  // schema that says more, so that what concerns the items alone is not tried
  // again.
  datatype Goal =
    | Yes
    | No
    | All(goals: seq<Goal>)
    | Any(goals: seq<Goal>)
    | Same(items: seq<Item>, right: Item, first: bool)
    | Part(items: seq<Item>, right: Item)

  datatype Question = Question(items: seq<Item>, right: Item)

  datatype Assumed = Assumed(open: seq<Question>, usable: seq<Question>)

  // An answer and the number of comparisons that remain.
  datatype Answer = Answer(yes: bool, rest: nat)

  function If(b: bool): Goal { if b then Yes else No }

  // Whether the goal holds without asking anything.
  predicate Settled(g: Goal)
  {
    match g
    case Yes => true
    case All(goals) => forall i | 0 <= i < |goals| :: Settled(goals[i])
    case Any(goals) => exists i | 0 <= i < |goals| :: Settled(goals[i])
    case _ => false
  }

  // ---------------------------------------------------------------------
  // Lists
  // ---------------------------------------------------------------------

  // The first `n` lists, one after the other.
  function Flatten<T>(lists: seq<seq<T>>, n: nat): seq<T>
    requires n <= |lists|
  {
    if n == 0 then [] else Flatten(lists, n - 1) + lists[n - 1]
  } by method {
    var all: seq<T> := [];
    for i := 0 to n
      invariant all == Flatten(lists, i)
    {
      all := all + lists[i];
    }
    return all;
  }

  function Concat<T>(lists: seq<seq<T>>): seq<T> { Flatten(lists, |lists|) }

  // The subschemas of the first `n` entries whose key is one of `keys`.
  function PickFirst<K(==)>(entries: seq<(K, Schema)>, keys: seq<K>, n: nat): seq<Schema>
    requires n <= |entries|
  {
    if n == 0 then []
    else PickFirst(entries, keys, n - 1) + if entries[n - 1].0 in keys then [entries[n - 1].1] else []
  } by method {
    var found: seq<Schema> := [];
    for i := 0 to n
      invariant found == PickFirst(entries, keys, i)
    {
      found := found + if entries[i].0 in keys then [entries[i].1] else [];
    }
    return found;
  }

  function Pick<K(==)>(entries: seq<(K, Schema)>, keys: seq<K>): seq<Schema>
  {
    PickFirst(entries, keys, |entries|)
  }

  function Items(left: bool, schemas: seq<Schema>): seq<Item>
  {
    seq(|schemas|, i requires 0 <= i < |schemas| => Item(left, schemas[i]))
  }

  // ---------------------------------------------------------------------
  // Keywords of an item
  // ---------------------------------------------------------------------

  // The keywords of an item; a boolean schema holds none.
  function K(it: Item): Keywords
  {
    if it.schema.Node? then it.schema.keywords else EmptyKeywords
  }

  const Nothing: Item := Item(true, False)

  function OfType(name: string): Item { Item(true, Node(EmptyKeywords.(type_ := Some([name])))) }
  function Constant(v: Json): Item { Item(true, Node(EmptyKeywords.(const_ := Some(v)))) }
  function Negated(left: bool, s: Schema): Item { Item(left, Node(EmptyKeywords.(not := Some(s)))) }

  // ---------------------------------------------------------------------
  // Kinds of values
  // ---------------------------------------------------------------------

  // Every value has exactly one kind. The numbers are two kinds, so that
  // `integer` and `number` are sets of kinds like the other type names.
  datatype Kind = NullKind | BoolKind | IntegerKind | FractionKind | StringKind | ArrayKind | ObjectKind

  const Kinds: seq<Kind> := [NullKind, BoolKind, IntegerKind, FractionKind, StringKind, ArrayKind, ObjectKind]

  // Type names that share no value and cover all of them.
  const Classes: seq<string> := ["null", "boolean", "number", "string", "array", "object"]

  function KindOf(v: Json): Kind
  {
    match v
    case Null => NullKind
    case Bool(_) => BoolKind
    case Num(n) => if IsInteger(n) then IntegerKind else FractionKind
    case Str(_) => StringKind
    case Arr(_) => ArrayKind
    case Obj(_) => ObjectKind
  }

  predicate Admits(name: string, kind: Kind)
  {
    match kind
    case NullKind => name == "null"
    case BoolKind => name == "boolean"
    case IntegerKind => name == "integer" || name == "number"
    case FractionKind => name == "number"
    case StringKind => name == "string"
    case ArrayKind => name == "array"
    case ObjectKind => name == "object"
  }

  predicate Listed(names: seq<string>, kind: Kind) { exists i | 0 <= i < |names| :: Admits(names[i], kind) }

  // A schema that says nothing but which types it accepts.
  predicate OnlyTypes(s: Schema)
  {
    s.True? || (s.Node? && s.keywords.(type_ := None, annotations := map[]) == EmptyKeywords)
  }

  predicate TakesKind(s: Schema, kind: Kind)
  {
    s.True? || (s.Node? && (s.keywords.type_.None? || Listed(s.keywords.type_.value, kind)))
  }

  // ---------------------------------------------------------------------
  // Bounds
  // ---------------------------------------------------------------------

  function Ceiling(x: real): int { -((-x).Floor) }

  function Larger(a: Option<int>, b: Option<int>): Option<int>
  {
    if a.None? then b else if b.None? || a.value >= b.value then a else b
  }

  function Smaller(a: Option<int>, b: Option<int>): Option<int>
  {
    if a.None? then b else if b.None? || a.value <= b.value then a else b
  }

  // The least and the greatest integer the numeric bounds leave.
  function LeastInteger(k: Keywords): Option<int>
  {
    Larger(if k.minimum.Some? then Some(Ceiling(k.minimum.value)) else None,
           if k.exclusiveMinimum.Some? then Some(k.exclusiveMinimum.value.Floor + 1) else None)
  }

  function GreatestInteger(k: Keywords): Option<int>
  {
    Smaller(if k.maximum.Some? then Some(k.maximum.value.Floor) else None,
            if k.exclusiveMaximum.Some? then Some(Ceiling(k.exclusiveMaximum.value) - 1) else None)
  }

  // The most elements an array can have: a closed tuple bounds it too.
  function MostItems(k: Keywords): Option<int>
  {
    Smaller(k.maxItems, if k.items == Some(False) then Some(PrefixLength(k)) else None)
  }

  predicate NoInteger(k: Keywords, k2: Keywords)
  {
    LeastInteger(k).Some? && GreatestInteger(k2).Some? && GreatestInteger(k2).value < LeastInteger(k).value
  }

  predicate NoFraction(k: Keywords, k2: Keywords)
  {
    || (k.minimum.Some? && k2.maximum.Some?
        && (k2.maximum.value < k.minimum.value || (k.minimum.value == k2.maximum.value && IsInteger(k.minimum.value))))
    || (k.minimum.Some? && k2.exclusiveMaximum.Some? && k2.exclusiveMaximum.value <= k.minimum.value)
    || (k.exclusiveMinimum.Some? && k2.maximum.Some? && k2.maximum.value <= k.exclusiveMinimum.value)
    || (k.exclusiveMinimum.Some? && k2.exclusiveMaximum.Some? && k2.exclusiveMaximum.value <= k.exclusiveMinimum.value)
  }

  // A lower bound of `k` lies above an upper bound of `k2`.
  predicate Crossed(k: Keywords, k2: Keywords, kind: Kind)
  {
    match kind
    case IntegerKind => NoInteger(k, k2)
    case FractionKind => NoFraction(k, k2)
    case StringKind => k.minLength.Some? && k2.maxLength.Some? && k2.maxLength.value < k.minLength.value
    case ArrayKind => k.minItems.Some? && MostItems(k2).Some? && MostItems(k2).value < k.minItems.value
    case ObjectKind => k2.maxProperties.Some? && (
      || (k.minProperties.Some? && k2.maxProperties.value < k.minProperties.value)
      || (k.required.Some? && k2.maxProperties.value < |NameSet(k.required.value)|))
    case _ => false
  }

  predicate HasLower(k: Keywords, kind: Kind)
  {
    match kind
    case IntegerKind => k.minimum.Some? || k.exclusiveMinimum.Some?
    case FractionKind => k.minimum.Some? || k.exclusiveMinimum.Some?
    case StringKind => k.minLength.Some?
    case ArrayKind => k.minItems.Some?
    case ObjectKind => k.minProperties.Some? || k.required.Some?
    case _ => false
  }

  // No value of the kind passes the keywords that list types or values.
  predicate Unlisted(k: Keywords, kind: Kind)
  {
    || (k.type_.Some? && !Listed(k.type_.value, kind))
    || (k.const_.Some? && KindOf(k.const_.value) != kind)
    || (k.enum.Some? && forall i | 0 <= i < |k.enum.value| :: KindOf(k.enum.value[i]) != kind)
    || (k.not.Some? && OnlyTypes(k.not.value) && TakesKind(k.not.value, kind))
  }

  // No value of the kind is accepted by every item, as far as the keywords
  // show that hold no subschema.
  predicate KindOut(ls: seq<Item>, kind: Kind)
  {
    exists i | 0 <= i < |ls| ::
      || ls[i].schema.False?
      || Unlisted(K(ls[i]), kind)
      || (HasLower(K(ls[i]), kind) && exists j | 0 <= j < |ls| :: Crossed(K(ls[i]), K(ls[j]), kind))
  }

  predicate AllOut(ls: seq<Item>) { forall i | 0 <= i < |Kinds| :: KindOut(ls, Kinds[i]) }

  predicate ClassOut(ls: seq<Item>, name: string)
  {
    forall i | 0 <= i < |Kinds| :: Admits(name, Kinds[i]) ==> KindOut(ls, Kinds[i])
  }

  // ---------------------------------------------------------------------
  // The keywords of the right side that hold no subschema
  // ---------------------------------------------------------------------

  predicate TypesFollow(ls: seq<Item>, k: Keywords)
  {
    k.type_.None? || forall i | 0 <= i < |Kinds| :: Listed(k.type_.value, Kinds[i]) || KindOut(ls, Kinds[i])
  }

  // Every value of the kind that the items accept is one of `values`.
  predicate KindWithin(ls: seq<Item>, kind: Kind, values: seq<Json>)
  {
    || (kind.NullKind? && Null in values)
    || (kind.BoolKind? && Bool(false) in values && Bool(true) in values)
    || KindOut(ls, kind)
    || exists i | 0 <= i < |ls| ::
         || (K(ls[i]).const_.Some? && K(ls[i]).const_.value in values)
         || (K(ls[i]).enum.Some? && forall j | 0 <= j < |K(ls[i]).enum.value| ::
               KindOf(K(ls[i]).enum.value[j]) == kind ==> K(ls[i]).enum.value[j] in values)
  }

  predicate ValuesFollow(ls: seq<Item>, values: seq<Json>)
  {
    forall i | 0 <= i < |Kinds| :: KindWithin(ls, Kinds[i], values)
  }

  predicate StringsFollow(ls: seq<Item>, k: Keywords)
  {
    && (k.format.None? || exists i | 0 <= i < |ls| :: K(ls[i]).format == k.format)
    && (k.pattern.None? || exists i | 0 <= i < |ls| :: K(ls[i]).pattern == k.pattern)
    && (k.minLength.None? || k.minLength.value <= 0
        || exists i | 0 <= i < |ls| :: W.LowerCountOk(K(ls[i]).minLength, k.minLength))
    && (k.maxLength.None? || exists i | 0 <= i < |ls| :: W.UpperCountOk(K(ls[i]).maxLength, k.maxLength))
  }

  // A bound follows from a bound of one item, or, for integers, from the
  // least or greatest integer the bounds of one item leave.
  predicate MinimumFollows(k: Keywords, m: real, integers: bool)
  {
    || (k.minimum.Some? && m <= k.minimum.value)
    || (k.exclusiveMinimum.Some? && m <= k.exclusiveMinimum.value)
    || (integers && LeastInteger(k).Some? && m <= LeastInteger(k).value as real)
  }

  predicate AboveFollows(k: Keywords, m: real, integers: bool)
  {
    || (k.minimum.Some? && m < k.minimum.value)
    || (k.exclusiveMinimum.Some? && m <= k.exclusiveMinimum.value)
    || (integers && LeastInteger(k).Some? && m < LeastInteger(k).value as real)
  }

  predicate MaximumFollows(k: Keywords, m: real, integers: bool)
  {
    || (k.maximum.Some? && k.maximum.value <= m)
    || (k.exclusiveMaximum.Some? && k.exclusiveMaximum.value <= m)
    || (integers && GreatestInteger(k).Some? && GreatestInteger(k).value as real <= m)
  }

  predicate BelowFollows(k: Keywords, m: real, integers: bool)
  {
    || (k.maximum.Some? && k.maximum.value < m)
    || (k.exclusiveMaximum.Some? && k.exclusiveMaximum.value <= m)
    || (integers && GreatestInteger(k).Some? && (GreatestInteger(k).value as real) < m)
  }

  predicate NumbersFollow(ls: seq<Item>, k: Keywords)
  {
    var integers := KindOut(ls, FractionKind);
    && (k.minimum.None? || exists i | 0 <= i < |ls| :: MinimumFollows(K(ls[i]), k.minimum.value, integers))
    && (k.exclusiveMinimum.None? || exists i | 0 <= i < |ls| :: AboveFollows(K(ls[i]), k.exclusiveMinimum.value, integers))
    && (k.maximum.None? || exists i | 0 <= i < |ls| :: MaximumFollows(K(ls[i]), k.maximum.value, integers))
    && (k.exclusiveMaximum.None? || exists i | 0 <= i < |ls| :: BelowFollows(K(ls[i]), k.exclusiveMaximum.value, integers))
  }

  predicate AtMostItems(ls: seq<Item>, n: int)
  {
    exists i | 0 <= i < |ls| :: MostItems(K(ls[i])).Some? && MostItems(K(ls[i])).value <= n
  }

  predicate AtLeastItems(ls: seq<Item>, n: int)
  {
    || n <= 0
    || exists i | 0 <= i < |ls| ::
         || (K(ls[i]).minItems.Some? && n <= K(ls[i]).minItems.value)
         || (n == 1 && K(ls[i]).contains.Some?)
  }

  predicate LengthsFollow(ls: seq<Item>, k: Keywords)
  {
    && (k.minItems.None? || AtLeastItems(ls, k.minItems.value))
    && (k.maxItems.None? || AtMostItems(ls, k.maxItems.value))
    && (k.uniqueItems == Some(true) ==>
          AtMostItems(ls, 1) || exists i | 0 <= i < |ls| :: K(ls[i]).uniqueItems == Some(true))
  }

  predicate RequiredBy(ls: seq<Item>, name: string)
  {
    exists i | 0 <= i < |ls| :: K(ls[i]).required.Some? && name in K(ls[i]).required.value
  }

  function NameSet(names: seq<string>): set<string> { set x | x in names }

  predicate NamesFollow(ls: seq<Item>, k: Keywords)
  {
    && (k.minProperties.None? || k.minProperties.value <= 0 || exists i | 0 <= i < |ls| ::
          || W.LowerCountOk(K(ls[i]).minProperties, k.minProperties)
          || (K(ls[i]).required.Some? && k.minProperties.value <= |NameSet(K(ls[i]).required.value)|))
    && (k.maxProperties.None? || (k.maxProperties.value >= 0 && NoMembers(ls))
        || exists i | 0 <= i < |ls| :: W.UpperCountOk(K(ls[i]).maxProperties, k.maxProperties))
    && (k.required.None? || forall j | 0 <= j < |k.required.value| :: RequiredBy(ls, k.required.value[j]))
    && (k.dependentRequired.None? || forall d | 0 <= d < |k.dependentRequired.value| ::
          forall j | 0 <= j < |k.dependentRequired.value[d].1| ::
            DependentFollows(ls, k.dependentRequired.value[d].0, k.dependentRequired.value[d].1[j]))
  }

  predicate DependentFollows(ls: seq<Item>, key: string, name: string)
  {
    || key == name
    || RequiredBy(ls, name)
    || exists i | 0 <= i < |ls| :: K(ls[i]).dependentRequired.Some? && W.Depends(K(ls[i]).dependentRequired.value, key, name)
  }

  // All of them together.
  predicate PlainFollows(ls: seq<Item>, k: Keywords)
  {
    && TypesFollow(ls, k)
    && (k.enum.None? || ValuesFollow(ls, k.enum.value))
    && (k.const_.None? || ValuesFollow(ls, [k.const_.value]))
    && (StringsFollow(ls, k) || KindOut(ls, StringKind))
    && (NumbersFollow(ls, k) || (KindOut(ls, IntegerKind) && KindOut(ls, FractionKind)))
    && (LengthsFollow(ls, k) || KindOut(ls, ArrayKind))
    && (NamesFollow(ls, k) || KindOut(ls, ObjectKind))
  }

  // ---------------------------------------------------------------------
  // Arrays
  // ---------------------------------------------------------------------

  // What an item says of the element at a position.
  function ElementOf(it: Item, i: nat): seq<Item>
  {
    if i < PrefixLength(K(it)) then [Item(it.left, K(it).prefixItems.value[i])]
    else if K(it).items.Some? then [Item(it.left, K(it).items.value)]
    else []
  }

  function Element(ls: seq<Item>, i: nat): seq<Item>
  {
    Concat(seq(|ls|, j requires 0 <= j < |ls| => ElementOf(ls[j], i)))
  }

  // What the items say of every element, whatever its position.
  function AnyElement(ls: seq<Item>): seq<Item>
  {
    Concat(seq(|ls|, j requires 0 <= j < |ls| => if PrefixLength(K(ls[j])) == 0 then ElementOf(ls[j], 0) else []))
  }

  // No array the items accept has an element at the position or after it.
  predicate Beyond(ls: seq<Item>, i: nat)
  {
    exists j | 0 <= j < |ls| :: MostItems(K(ls[j])).Some? && MostItems(K(ls[j])).value <= i
  }

  // The length of the longest tuple prefix of the first `n` items.
  function LongestOf(ls: seq<Item>, n: nat): nat
    requires n <= |ls|
  {
    if n == 0 then 0
    else if LongestOf(ls, n - 1) < PrefixLength(K(ls[n - 1])) then PrefixLength(K(ls[n - 1]))
    else LongestOf(ls, n - 1)
  } by method {
    var most: nat := 0;
    for i := 0 to n
      invariant most == LongestOf(ls, i)
    {
      if most < PrefixLength(K(ls[i])) { most := PrefixLength(K(ls[i])); }
    }
    return most;
  }

  function Longest(ls: seq<Item>): nat { LongestOf(ls, |ls|) }

  function ElementGoal(ls: seq<Item>, i: nat, right: Item): Goal
  {
    if right.schema.True? || Beyond(ls, i) then Yes else Part(Element(ls, i), right)
  }

  function PrefixGoal(ls: seq<Item>, t: Item): Goal
  {
    var k := K(t);
    if k.prefixItems.NoSchemas? then Yes
    else All(seq(|k.prefixItems.value|, i requires 0 <= i < |k.prefixItems.value| =>
                   ElementGoal(ls, i, Item(t.left, k.prefixItems.value[i]))))
  }

  // The positions past the prefix of the right side: one by one as far as a
  // prefix of the left side goes, and then all at once.
  function ItemsGoal(ls: seq<Item>, t: Item): Goal
  {
    var k := K(t);
    if k.items.None? then Yes
    else
      var start := PrefixLength(k);
      var stop := if Longest(ls) < start then start else Longest(ls);
      All(seq(stop - start + 1, i requires 0 <= i < stop - start + 1 =>
                ElementGoal(ls, start + i, Item(t.left, k.items.value))))
  }

  function ContainsGoal(ls: seq<Item>, t: Item): Goal
  {
    var k := K(t);
    if k.contains.None? then Yes
    else Any(Witnesses(ls, Item(t.left, k.contains.value)))
  }

  // An element every array of the items has, and what is known of it: one
  // that an item's `contains` names, or one at a position below `minItems`.
  function Witnesses(ls: seq<Item>, right: Item): seq<Goal>
  {
    seq(|ls|, j requires 0 <= j < |ls| =>
          if K(ls[j]).contains.Some?
          then Part([Item(ls[j].left, K(ls[j]).contains.value)] + AnyElement(ls), right) else No)
    + seq(Longest(ls) + 1, i requires 0 <= i < Longest(ls) + 1 =>
            if AtLeastItems(ls, i + 1) then Part(Element(ls, i), right) else No)
  }

  // ---------------------------------------------------------------------
  // Objects
  // ---------------------------------------------------------------------

  // What is known of a key: its name, or that no item names it.
  datatype Key = Named(name: string) | Unnamed

  predicate KeyNamed(k: Keywords, key: Key) { key.Named? && NamedByProperties(k, key.name) }

  // Whether every Pattern of the schema is one of `patterns`.
  predicate PatternsWithin(k: Keywords, patterns: seq<Pattern>)
  {
    forall q | 0 <= q < |W.PatternEntries(k.patternProperties)| :: W.PatternEntries(k.patternProperties)[q].0 in patterns
  }

  function Additional(it: Item): seq<Item>
  {
    if K(it).additionalProperties.Some? then [Item(it.left, K(it).additionalProperties.value)] else []
  }

  // What an item says of the value of a member, given its key, Patterns the
  // key matches (`yes`), and Patterns it does not match (`no`).
  function CertainOf(it: Item, key: Key, yes: seq<Pattern>, no: seq<Pattern>): seq<Item>
  {
    var k := K(it);
    (if key.Named? then Items(it.left, Pick(W.Entries(k.properties), [key.name])) else [])
    + Items(it.left, Pick(W.PatternEntries(k.patternProperties), yes))
    + (if !KeyNamed(k, key) && PatternsWithin(k, no) then Additional(it) else [])
  }

  function Certain(ls: seq<Item>, key: Key, yes: seq<Pattern>, no: seq<Pattern>): seq<Item>
  {
    Concat(seq(|ls|, j requires 0 <= j < |ls| => CertainOf(ls[j], key, yes, no)))
  }

  // Whether the value of every such member is accepted by `right`. Where it
  // is open whether a Pattern of one item matches the key, each case is asked:
  // none matches, and then `additionalProperties` governs the member; or the
  // Pattern does.
  function MemberGoal(ls: seq<Item>, key: Key, yes: seq<Pattern>, no: seq<Pattern>, right: Item): Goal
  {
    if right.schema.True? then Yes
    else
      var certain := Certain(ls, key, yes, no);
      Any([Part(certain, right)] + seq(|ls|, j requires 0 <= j < |ls| => CasesOf(ls[j], certain, key, no, right)))
  }

  function CasesOf(it: Item, certain: seq<Item>, key: Key, no: seq<Pattern>, right: Item): Goal
  {
    var k := K(it);
    var entries := W.PatternEntries(k.patternProperties);
    if KeyNamed(k, key) || PatternsWithin(k, no) then No
    else All([Part(certain + Additional(it), right)]
             + seq(|entries|, q requires 0 <= q < |entries| =>
                     if entries[q].0 in no then Yes else Part(certain + [Item(it.left, entries[q].1)], right)))
  }

  function KeysOf(ls: seq<Item>): seq<string>
  {
    Concat(seq(|ls|, j requires 0 <= j < |ls| => Names(W.Entries(K(ls[j]).properties))))
  }

  function PatternsOf(k: Keywords): seq<Pattern>
  {
    var entries := W.PatternEntries(k.patternProperties);
    seq(|entries|, q requires 0 <= q < |entries| => entries[q].0)
  }

  function PropertiesGoal(ls: seq<Item>, t: Item): Goal
  {
    var entries := W.Entries(K(t).properties);
    All(seq(|entries|, p requires 0 <= p < |entries| =>
              MemberGoal(ls, Named(entries[p].0), [], [], Item(t.left, entries[p].1))))
  }

  // Every key: those an item names, and the others.
  function EveryKey(ls: seq<Item>, k: Keywords, skipNamed: bool, yes: seq<Pattern>, no: seq<Pattern>, right: Item): Goal
  {
    var keys := KeysOf(ls);
    All([MemberGoal(ls, Unnamed, yes, no, right)]
        + seq(|keys|, j requires 0 <= j < |keys| =>
                if skipNamed && NamedByProperties(k, keys[j]) then Yes else MemberGoal(ls, Named(keys[j]), yes, no, right)))
  }

  function PatternsGoal(ls: seq<Item>, t: Item): Goal
  {
    var entries := W.PatternEntries(K(t).patternProperties);
    All(seq(|entries|, q requires 0 <= q < |entries| =>
              EveryKey(ls, K(t), false, [entries[q].0], [], Item(t.left, entries[q].1))))
  }

  function AdditionalGoal(ls: seq<Item>, t: Item): Goal
  {
    var k := K(t);
    if k.additionalProperties.None? || k.additionalProperties.value.True? then Yes
    else EveryKey(ls, k, true, [], PatternsOf(k), Item(t.left, k.additionalProperties.value))
  }

  // What the items say of every key, taken as a string.
  function KeyItems(ls: seq<Item>): seq<Item>
  {
    [OfType("string")]
    + Concat(seq(|ls|, j requires 0 <= j < |ls| =>
                   if K(ls[j]).propertyNames.Some? then [Item(ls[j].left, K(ls[j]).propertyNames.value)] else []))
  }

  // Only the names `properties` lists can be keys.
  predicate Closed(k: Keywords)
  {
    k.additionalProperties == Some(False) && |W.PatternEntries(k.patternProperties)| == 0
  }

  // The only object the items accept is the one without members.
  predicate NoMembers(ls: seq<Item>)
  {
    exists i | 0 <= i < |ls| ::
      || (K(ls[i]).maxProperties.Some? && K(ls[i]).maxProperties.value <= 0)
      || (Closed(K(ls[i])) && (K(ls[i]).properties.NoProperties? || |K(ls[i]).properties.value| == 0))
  }

  function PropertyNamesGoal(ls: seq<Item>, t: Item): Goal
  {
    var k := K(t);
    if k.propertyNames.None? then Yes
    else
      var right := Item(t.left, k.propertyNames.value);
      Any([Part(KeyItems(ls), right)]
          + seq(|ls|, j requires 0 <= j < |ls| => if Closed(K(ls[j])) then NamesGoal(ls, K(ls[j]), right) else No))
  }

  function NamesGoal(ls: seq<Item>, k: Keywords, right: Item): Goal
  {
    var entries := W.Entries(k.properties);
    All(seq(|entries|, p requires 0 <= p < |entries| => Part(KeyItems(ls) + [Constant(Str(entries[p].0))], right)))
  }

  // ---------------------------------------------------------------------
  // The keywords of the right side that look at the same value
  // ---------------------------------------------------------------------

  function Branches(x: SchemaList): seq<Schema> { if x.Schemas? then x.value else [] }

  function Bare(it: Item): Item
  {
    Item(it.left, Node(EmptyKeywords.(anyOf := K(it).anyOf, oneOf := K(it).oneOf)))
  }

  // `anyOf` and `oneOf`. Values of several types are taken type by type, so
  // that different branches can accept them, and so are the two booleans.
  function ChoiceGoal(ls: seq<Item>, t: Item): Goal
  {
    var k := K(t);
    if k.anyOf.NoSchemas? && k.oneOf.NoSchemas? then Yes
    else
      var open := seq(|Classes|, i requires 0 <= i < |Classes| => !ClassOut(ls, Classes[i]));
      if exists i | 0 <= i < |open| :: open[i] && exists j | i < j < |open| :: open[j] then
        All(seq(|Classes|, i requires 0 <= i < |Classes| =>
                  if !open[i] then Yes else Same(ls + [OfType(Classes[i])], Bare(t), true)))
      else if open[1] && !(exists i | 0 <= i < |ls| :: K(ls[i]).const_.Some?) then
        All([Same(ls + [Constant(Bool(false))], Bare(t), true), Same(ls + [Constant(Bool(true))], Bare(t), true)])
      else
        All([if k.anyOf.NoSchemas? then Yes else SomeBranch(ls, t.left, k.anyOf.value),
             if k.oneOf.NoSchemas? then Yes else OneBranch(ls, t.left, k.oneOf.value)])
  }

  function SomeBranch(ls: seq<Item>, left: bool, branches: seq<Schema>): Goal
  {
    Any(seq(|branches|, i requires 0 <= i < |branches| => Same(ls, Item(left, branches[i]), false)))
  }

  // One branch accepts the value and every other one excludes it.
  function OneBranch(ls: seq<Item>, left: bool, branches: seq<Schema>): Goal
  {
    Any(seq(|branches|, i requires 0 <= i < |branches| =>
              All([Same(ls, Item(left, branches[i]), false)]
                  + seq(|branches|, j requires 0 <= j < |branches| =>
                          if j == i then Yes else Same(ls + [Item(left, branches[j])], Nothing, true)))))
  }

  function RefGoal(a: Root, b: Root, ls: seq<Item>, t: Item): Goal
  {
    var k := K(t);
    var defs := (if t.left then a else b).defs;
    if k.ref.None? then Yes
    else if k.ref.value !in defs then No
    else Same(ls, Item(t.left, defs[k.ref.value]), false)
  }

  function AllOfGoal(ls: seq<Item>, t: Item): Goal
  {
    var entries := Branches(K(t).allOf);
    All(seq(|entries|, i requires 0 <= i < |entries| => Same(ls, Item(t.left, entries[i]), false)))
  }

  function NotGoal(ls: seq<Item>, t: Item): Goal
  {
    var k := K(t);
    if k.not.None? then Yes else Same(ls + [Item(t.left, k.not.value)], Nothing, true)
  }

  function ThenGoal(ls: seq<Item>, t: Item): Goal
  {
    var k := K(t);
    if k.if_.None? || k.then_.None? then Yes
    else Same(ls + [Item(t.left, k.if_.value)], Item(t.left, k.then_.value), true)
  }

  function ElseGoal(ls: seq<Item>, t: Item): Goal
  {
    var k := K(t);
    if k.if_.None? || k.else_.None? then Yes
    else Same(ls + [Negated(t.left, k.if_.value)], Item(t.left, k.else_.value), true)
  }

  // Every keyword of the right side.
  function KeywordsGoal(a: Root, b: Root, ls: seq<Item>, t: Item): Goal
  {
    if t.schema.True? then Yes
    else if t.schema.False? then No
    else if !PlainFollows(ls, K(t)) then No
    else All([RefGoal(a, b, ls, t), AllOfGoal(ls, t), ChoiceGoal(ls, t), NotGoal(ls, t), ThenGoal(ls, t), ElseGoal(ls, t),
              ArraysGoal(ls, t), ObjectsGoal(ls, t)])
  }

  function ArraysGoal(ls: seq<Item>, t: Item): Goal
  {
    if KindOut(ls, ArrayKind) then Yes else All([PrefixGoal(ls, t), ItemsGoal(ls, t), ContainsGoal(ls, t)])
  }

  function ObjectsGoal(ls: seq<Item>, t: Item): Goal
  {
    if KindOut(ls, ObjectKind) || NoMembers(ls) then Yes
    else All([PropertiesGoal(ls, t), PatternsGoal(ls, t), AdditionalGoal(ls, t), PropertyNamesGoal(ls, t)])
  }

  // ---------------------------------------------------------------------
  // The left side
  // ---------------------------------------------------------------------

  // `if` without `then` and `else` says nothing.
  predicate IdleIf(k: Keywords) { k.if_.Some? && k.then_.None? && k.else_.None? }

  // An item that others can stand for: a reference, an `allOf`, a list of
  // branches with one member.
  predicate Opens(a: Root, b: Root, it: Item)
  {
    var k := K(it);
    || (k.ref.Some? && k.ref.value in (if it.left then a else b).defs)
    || k.allOf.Schemas? || |Branches(k.anyOf)| == 1 || |Branches(k.oneOf)| == 1 || IdleIf(k)
  }

  function OpenItem(a: Root, b: Root, it: Item): seq<Item>
  {
    if !Opens(a, b, it) then [it]
    else
      var k := K(it);
      var defs := (if it.left then a else b).defs;
      var one, only := |Branches(k.anyOf)| == 1, |Branches(k.oneOf)| == 1;
      [Item(it.left, Node(k.(ref := None, allOf := NoSchemas,
                             anyOf := if one then NoSchemas else k.anyOf, oneOf := if only then NoSchemas else k.oneOf,
                             if_ := if IdleIf(k) then None else k.if_)))]
      + (if k.ref.Some? && k.ref.value in defs then [Item(it.left, defs[k.ref.value])] else [])
      + Items(it.left, Branches(k.allOf))
      + (if one then Items(it.left, Branches(k.anyOf)) else [])
      + (if only then Items(it.left, Branches(k.oneOf)) else [])
  }

  function Open(a: Root, b: Root, ls: seq<Item>): seq<Item>
  {
    Concat(seq(|ls|, j requires 0 <= j < |ls| => OpenItem(a, b, ls[j])))
  }

  predicate Splits(it: Item) { K(it).anyOf.Schemas? || K(it).oneOf.Schemas? || K(it).if_.Some? }

  // The items with the one at `j` replaced by what it says case by case.
  function SplitAt(ls: seq<Item>, j: nat, t: Item): Goal
    requires j < |ls|
  {
    var left, k, others := ls[j].left, K(ls[j]), ls[..j] + ls[j + 1..];
    if k.anyOf.Schemas? then
      var rest := others + [Item(left, Node(k.(anyOf := NoSchemas)))];
      All(seq(|k.anyOf.value|, i requires 0 <= i < |k.anyOf.value| => Same(rest + [Item(left, k.anyOf.value[i])], t, true)))
    else if k.oneOf.Schemas? then
      var rest := others + [Item(left, Node(k.(oneOf := NoSchemas)))];
      All(seq(|k.oneOf.value|, i requires 0 <= i < |k.oneOf.value| =>
                Same(rest + [Item(left, k.oneOf.value[i]), NoneBut(left, k.oneOf.value, i)], t, true)))
    else if k.if_.Some? then
      var rest := others + [Item(left, Node(k.(if_ := None, then_ := None, else_ := None)))];
      All([Same(rest + [Item(left, k.if_.value)] + (if k.then_.Some? then [Item(left, k.then_.value)] else []), t, true),
           Same(rest + [Negated(left, k.if_.value)] + (if k.else_.Some? then [Item(left, k.else_.value)] else []), t, true)])
    else No
  }

  // No branch but the one at `i` accepts the value.
  function NoneBut(left: bool, branches: seq<Schema>, i: nat): Item
    requires i < |branches|
  {
    if |branches| == 1 then Item(left, True)
    else Negated(left, Node(EmptyKeywords.(anyOf := Schemas(branches[..i] + branches[i + 1..]))))
  }

  function FirstSplit(ls: seq<Item>, j: nat): Option<nat>
    requires j <= |ls|
    ensures FirstSplit(ls, j).Some? ==> FirstSplit(ls, j).value < |ls|
    decreases |ls| - j
  {
    if j == |ls| then None else if Splits(ls[j]) then Some(j) else FirstSplit(ls, j + 1)
  } by method {
    for i := j to |ls|
      invariant FirstSplit(ls, j) == FirstSplit(ls, i)
    {
      if Splits(ls[i]) { return Some(i); }
    }
    return None;
  }

  // ---------------------------------------------------------------------
  // Listed values
  // ---------------------------------------------------------------------

  // The schema and everything in it asks neither oracle.
  predicate AsksNothing(s: Schema)
    decreases s
  {
    match s
    case True => true
    case False => true
    case Node(k) =>
      && k.format.None? && k.pattern.None? && k.patternProperties.NoPatterns?
      && (k.properties.Properties? ==> forall i | 0 <= i < |k.properties.value| :: AsksNothing(k.properties.value[i].1))
      && (k.additionalProperties.Some? ==> AsksNothing(k.additionalProperties.value))
      && (k.propertyNames.Some? ==> AsksNothing(k.propertyNames.value))
      && (k.items.Some? ==> AsksNothing(k.items.value))
      && (k.prefixItems.Schemas? ==> forall i | 0 <= i < |k.prefixItems.value| :: AsksNothing(k.prefixItems.value[i]))
      && (k.contains.Some? ==> AsksNothing(k.contains.value))
      && (k.anyOf.Schemas? ==> forall i | 0 <= i < |k.anyOf.value| :: AsksNothing(k.anyOf.value[i]))
      && (k.oneOf.Schemas? ==> forall i | 0 <= i < |k.oneOf.value| :: AsksNothing(k.oneOf.value[i]))
      && (k.allOf.Schemas? ==> forall i | 0 <= i < |k.allOf.value| :: AsksNothing(k.allOf.value[i]))
      && (k.not.Some? ==> AsksNothing(k.not.value))
      && (k.if_.Some? ==> AsksNothing(k.if_.value))
      && (k.then_.Some? ==> AsksNothing(k.then_.value))
      && (k.else_.Some? ==> AsksNothing(k.else_.value))
  }

  // The same with the entries its references can reach: all of them, when it
  // has a reference at all. Every reference names an entry.
  predicate NeedsNoOracle(root: Root, s: Schema)
  {
    AsksNothing(s)
    && (Refs(s, false) == {}
        || (Refs(s, false) <= root.defs.Keys && forall name | name in root.defs :: AsksNothing(root.defs[name])))
  }

  const NoOracle: Oracles := Oracles((_, _) => false, (_, _) => false)

  // The checker's answer, when no oracle has a part in it.
  function Judge(root: Root, s: Schema, v: Json): Option<bool>
    requires Guarded(root)
  {
    if !NeedsNoOracle(root, s) then None
    else
      ResolvingIsEvaluable(root, s);
      Some(C.CheckAt(root, Ranks(root), RootRank(root), s, v, NoOracle) == C.Ok)
  }

  lemma ResolvingIsEvaluable(root: Root, s: Schema)
    requires Guarded(root) && Refs(s, false) <= root.defs.Keys
    ensures Evaluable(root, Ranks(root), RootRank(root), s)
  {
    ResolvingIsWithinRootRank(root, Ranks(root), s);
  }

  function JudgeItem(a: Root, b: Root, it: Item, v: Json): Option<bool>
    requires Guarded(a) && Guarded(b)
  {
    Judge(if it.left then a else b, it.schema, v)
  }

  // One of the items lists a single value, which the right side accepts or
  // another item rejects.
  predicate Judged(a: Root, b: Root, ls: seq<Item>, t: Item)
    requires Guarded(a) && Guarded(b)
  {
    exists i | 0 <= i < |ls| :: K(ls[i]).const_.Some?
      && (|| JudgeItem(a, b, t, K(ls[i]).const_.value) == Some(true)
          || exists j | 0 <= j < |ls| :: JudgeItem(a, b, ls[j], K(ls[i]).const_.value) == Some(false))
  }

  function FirstEnum(ls: seq<Item>, j: nat): Option<nat>
    requires j <= |ls|
    ensures FirstEnum(ls, j).Some? ==> FirstEnum(ls, j).value < |ls| && K(ls[FirstEnum(ls, j).value]).enum.Some?
    decreases |ls| - j
  {
    if j == |ls| then None else if K(ls[j]).enum.Some? then Some(j) else FirstEnum(ls, j + 1)
  } by method {
    for i := j to |ls|
      invariant FirstEnum(ls, j) == FirstEnum(ls, i)
    {
      if K(ls[i]).enum.Some? { return Some(i); }
    }
    return None;
  }

  // The values of an `enum`, one at a time.
  function EnumGoal(ls: seq<Item>, t: Item): Goal
  {
    var j := FirstEnum(ls, 0);
    if j.None? || exists i | 0 <= i < |ls| :: K(ls[i]).const_.Some? then No
    else
      var k := K(ls[j.value]);
      var rest := ls[..j.value] + ls[j.value + 1..] + [Item(ls[j.value].left, Node(k.(enum := None)))];
      All(seq(|k.enum.value|, i requires 0 <= i < |k.enum.value| => Same(rest + [Constant(k.enum.value[i])], t, true)))
  }

  // ---------------------------------------------------------------------
  // Items that accept nothing together
  // ---------------------------------------------------------------------

  // Whether a `not` is left for `NotsGoal`: one over types only is read by
  // `KindOut`.
  predicate Excludes(k: Keywords) { k.not.Some? && !OnlyTypes(k.not.value) }

  function WithoutNot(it: Item): Item
  {
    if Excludes(K(it)) then Item(it.left, Node(K(it).(not := None))) else it
  }

  // The items accept no value: they reject every kind, for an array because
  // of an element it must have, for an object because of a required member;
  // or what they accept is what the `not` of one of them excludes.
  function EmptyGoal(ls: seq<Item>): Goal
  {
    var plain := seq(|ls|, j requires 0 <= j < |ls| => WithoutNot(ls[j]));
    Any([All([if OtherKindsOut(ls) then Yes else No,
              if KindOut(ls, ArrayKind) then Yes else Any(Witnesses(ls, Nothing)),
              if KindOut(ls, ObjectKind) then Yes else MissingMember(ls)])]
        + seq(|ls|, j requires 0 <= j < |ls| =>
                if Excludes(K(ls[j])) then Same(plain, Item(ls[j].left, K(ls[j]).not.value), true) else No))
  }

  predicate OtherKindsOut(ls: seq<Item>)
  {
    KindOut(ls, NullKind) && KindOut(ls, BoolKind) && KindOut(ls, IntegerKind) && KindOut(ls, FractionKind) && KindOut(ls, StringKind)
  }

  // Some required member can have no value.
  function MissingMember(ls: seq<Item>): Goal
  {
    var names := Concat(seq(|ls|, j requires 0 <= j < |ls| => if K(ls[j]).required.Some? then K(ls[j]).required.value else []));
    Any(seq(|names|, i requires 0 <= i < |names| => MemberGoal(ls, Named(names[i]), [], [], Nothing)))
  }

  // ---------------------------------------------------------------------
  // The check
  // ---------------------------------------------------------------------

  // The same schema, in the same document or without a reference.
  predicate SaysSame(x: Item, y: Item)
  {
    x.schema == y.schema && (x.left == y.left || Refs(x.schema, false) == {})
  }

  // What a question is turned into before the right side is looked at, if
  // anything: an answer that is plain to see, or the items taken apart.
  function Start(a: Root, b: Root, ls: seq<Item>, t: Item, first: bool): Option<Goal>
    requires Guarded(a) && Guarded(b)
  {
    if t.schema.True? || (exists i | 0 <= i < |ls| :: SaysSame(ls[i], t)) || AllOut(ls) || Judged(a, b, ls, t) then Some(Yes)
    else if exists i | 0 <= i < |ls| :: Opens(a, b, ls[i]) then Some(Same(Open(a, b, ls), t, first))
    else
      var j := FirstSplit(ls, 0);
      if j.None? then None
      else if Settled(KeywordsGoal(a, b, ls, t)) then Some(Yes)
      else Some(SplitAt(ls, j.value, t))
  }

  // The questions that can come up again about a part of the value: those
  // about a reference, and whether the items accept nothing.
  predicate Remembered(t: Item) { K(t).ref.Some? || t.schema.False? }

  function Ask(a: Root, b: Root, depth: nat, rest: nat, known: Assumed, part: bool, ls: seq<Item>, t: Item, first: bool): Answer
    requires Guarded(a) && Guarded(b)
    decreases depth, 0
  {
    if depth == 0 || rest == 0 then Answer(false, rest)
    else
      var usable := if part then known.open + known.usable else known.usable;
      var question := Question(ls, t);
      if Remembered(t) && question in usable then Answer(true, rest - 1)
      else
        var open := (if part then [] else known.open) + (if Remembered(t) then [question] else []);
        var next := Assumed(open, usable);
        var start := Start(a, b, ls, t, first);
        if start.Some? then Eval(a, b, depth - 1, rest - 1, next, start.value)
        else
          var direct := Eval(a, b, depth - 1, rest - 1, next, KeywordsGoal(a, b, ls, t));
          if direct.yes || !first then direct
          else
            var listed := Eval(a, b, depth - 1, direct.rest, next, EnumGoal(ls, t));
            if listed.yes then listed else Eval(a, b, depth - 1, listed.rest, next, EmptyGoal(ls))
  }

  function Eval(a: Root, b: Root, depth: nat, rest: nat, known: Assumed, g: Goal): Answer
    requires Guarded(a) && Guarded(b)
    decreases depth, 1, g, 1, 0
  {
    match g
    case Yes => Answer(true, rest)
    case No => Answer(false, rest)
    case All(goals) => EvalAll(a, b, depth, rest, known, g, goals, |goals|)
    case Any(goals) => EvalAny(a, b, depth, rest, known, g, goals, |goals|)
    case Same(items, right, first) => Ask(a, b, depth, rest, known, false, items, right, first)
    case Part(items, right) => Ask(a, b, depth, rest, known, true, items, right, true)
  }

  // The first `n` goals, up to one that does not hold.
  ghost function EvalAllSpec(a: Root, b: Root, depth: nat, rest: nat, known: Assumed, owner: Goal, goals: seq<Goal>, n: nat): Answer
    requires Guarded(a) && Guarded(b)
    requires n <= |goals| && forall i | 0 <= i < |goals| :: goals[i] < owner
    decreases depth, 1, owner, 0, n
  {
    if n == 0 then Answer(true, rest)
    else
      var before := EvalAllSpec(a, b, depth, rest, known, owner, goals, n - 1);
      if before.yes then Eval(a, b, depth, before.rest, known, goals[n - 1]) else before
  }

  function EvalAll(a: Root, b: Root, depth: nat, rest: nat, known: Assumed, ghost owner: Goal, goals: seq<Goal>, n: nat): Answer
    requires Guarded(a) && Guarded(b)
    requires n <= |goals| && forall i | 0 <= i < |goals| :: goals[i] < owner
    decreases depth, 1, owner, 0, |goals| + 1
  {
    EvalAllSpec(a, b, depth, rest, known, owner, goals, n)
  } by method {
    var all := Answer(true, rest);
    for i := 0 to n
      invariant all == EvalAllSpec(a, b, depth, rest, known, owner, goals, i)
    {
      if all.yes { all := Eval(a, b, depth, all.rest, known, goals[i]); }
    }
    return all;
  }

  // The first `n` goals, up to one that holds.
  ghost function EvalAnySpec(a: Root, b: Root, depth: nat, rest: nat, known: Assumed, owner: Goal, goals: seq<Goal>, n: nat): Answer
    requires Guarded(a) && Guarded(b)
    requires n <= |goals| && forall i | 0 <= i < |goals| :: goals[i] < owner
    decreases depth, 1, owner, 0, n
  {
    if n == 0 then Answer(false, rest)
    else
      var before := EvalAnySpec(a, b, depth, rest, known, owner, goals, n - 1);
      if before.yes then before else Eval(a, b, depth, before.rest, known, goals[n - 1])
  }

  function EvalAny(a: Root, b: Root, depth: nat, rest: nat, known: Assumed, ghost owner: Goal, goals: seq<Goal>, n: nat): Answer
    requires Guarded(a) && Guarded(b)
    requires n <= |goals| && forall i | 0 <= i < |goals| :: goals[i] < owner
    decreases depth, 1, owner, 0, |goals| + 1
  {
    EvalAnySpec(a, b, depth, rest, known, owner, goals, n)
  } by method {
    var any := Answer(false, rest);
    for i := 0 to n
      invariant any == EvalAnySpec(a, b, depth, rest, known, owner, goals, i)
    {
      if !any.yes { any := Eval(a, b, depth, any.rest, known, goals[i]); }
    }
    return any;
  }

  // Whether the check finds that every value `a` accepts, `b` accepts. It
  // finds it whenever `Widens` does.
  predicate Includes(depth: nat, comparisons: nat, a: Root, b: Root)
    requires Guarded(a) && Guarded(b)
  {
    W.Widens(a, b)
    || Ask(a, b, depth, comparisons, Assumed([], []), false, [Item(true, a.schema)], Item(false, b.schema), true).yes
  }

  // =====================================================================
  // What a goal means
  // =====================================================================

  // The two documents and the oracles, the same for both.
  datatype World = World(a: Root, b: Root, o: Oracles)

  ghost function Doc(w: World, left: bool): Root { if left then w.a else w.b }

  // The item's references all resolve in its document.
  ghost predicate Fits(w: World, it: Item)
  {
    var r := Doc(w, it.left);
    Guarded(r) && Evaluable(r, Ranks(r), RootRank(r), it.schema)
  }

  // Every item is evaluated at the rank of the root (`RankIsFree`).
  ghost predicate Accepts(w: World, it: Item, v: Json)
  {
    Fits(w, it) && (var r := Doc(w, it.left); Holds(r, Ranks(r), RootRank(r), it.schema, v, w.o))
  }

  ghost predicate AllAccept(w: World, ls: seq<Item>, v: Json) { forall it | it in ls :: Accepts(w, it, v) }

  ghost predicate Follows(w: World, ls: seq<Item>, t: Item, v: Json)
  {
    AllAccept(w, ls, v) && Fits(w, t) ==> Accepts(w, t, v)
  }

  // The same for every value smaller than `n`.
  ghost predicate FollowsBelow(w: World, ls: seq<Item>, t: Item, n: nat)
  {
    forall v {:trigger Follows(w, ls, t, v)} | Size(v) < n :: Follows(w, ls, t, v)
  }

  ghost predicate Means(w: World, g: Goal, v: Json)
  {
    match g
    case Yes => true
    case No => false
    case All(goals) => forall i | 0 <= i < |goals| :: Means(w, goals[i], v)
    case Any(goals) => exists i | 0 <= i < |goals| :: Means(w, goals[i], v)
    case Same(items, right, _) => Follows(w, items, right, v)
    case Part(items, right) => FollowsBelow(w, items, right, Size(v))
  }

  lemma SettledMeans(w: World, g: Goal, v: Json)
    requires Settled(g)
    ensures Means(w, g, v)
  {
  }

  // ---------------------------------------------------------------------
  // Evaluation does not depend on what cannot matter
  // ---------------------------------------------------------------------

  // Where two evaluations of a schema may differ: in the rank; in the
  // document, when the schema has no reference; in the oracles, when nothing
  // it can reach asks them.
  opaque ghost predicate Alike(r1: Root, r2: Root, s: Schema, o1: Oracles, o2: Oracles)
  {
    && Guarded(r1) && Guarded(r2)
    && (r1 == r2 || Refs(s, false) == {})
    && (o1 == o2 || (AsksNothing(s) && (Refs(s, false) == {} || forall name | name in r1.defs :: AsksNothing(r1.defs[name]))))
  }

  lemma RankIsFree(r1: Root, r2: Root, rank1: nat, rank2: nat, s: Schema, v: Json, o1: Oracles, o2: Oracles)
    requires Guarded(r1) && Guarded(r2) && Alike(r1, r2, s, o1, o2)
    requires Evaluable(r1, Ranks(r1), rank1, s) && Evaluable(r2, Ranks(r2), rank2, s)
    ensures Holds(r1, Ranks(r1), rank1, s, v, o1) <==> Holds(r2, Ranks(r2), rank2, s, v, o2)
    decreases Size(v), rank1 + rank2, s, 1
  {
    if s.Node? {
      AlikeIsMutual(r1, r2, s, o1, o2);
      if Holds(r1, Ranks(r1), rank1, s, v, o1) { HoldsAlike(r1, r2, rank1, rank2, s, v, o1, o2); }
      if Holds(r2, Ranks(r2), rank2, s, v, o2) { HoldsAlike(r2, r1, rank2, rank1, s, v, o2, o1); }
    }
  }

  lemma AlikeIsMutual(r1: Root, r2: Root, s: Schema, o1: Oracles, o2: Oracles)
    requires Alike(r1, r2, s, o1, o2)
    ensures Alike(r2, r1, s, o2, o1)
  {
    reveal Alike();
  }

  // Both evaluations, one of which accepts.
  ghost predicate Twice(r1: Root, r2: Root, rank1: nat, rank2: nat, s: Schema, v: Json, o1: Oracles, o2: Oracles)
  {
    && Alike(r1, r2, s, o1, o2) && s.Node? && Guarded(r1) && Guarded(r2)
    && Evaluable(r1, Ranks(r1), rank1, s) && Evaluable(r2, Ranks(r2), rank2, s)
    && Holds(r1, Ranks(r1), rank1, s, v, o1)
  }

  lemma {:fuel Holds, 0} HoldsAlike(r1: Root, r2: Root, rank1: nat, rank2: nat, s: Schema, v: Json, o1: Oracles, o2: Oracles)
    requires Twice(r1, r2, rank1, rank2, s, v, o1, o2)
    ensures Holds(r2, Ranks(r2), rank2, s, v, o2)
    decreases Size(v), rank1 + rank2, s, 0, 2
  {
    HoldsByGroup(r1, Ranks(r1), rank1, s, v, o1);
    ValuesAlike(r1, r2, s, v, o1, o2);
    SameAlike(r1, r2, rank1, rank2, s, v, o1, o2);
    ArrayAlike(r1, r2, rank1, rank2, s, v, o1, o2);
    ObjectAlike(r1, r2, rank1, rank2, s, v, o1, o2);
    GroupsGiveHolds(r2, Ranks(r2), rank2, s, v, o2);
  }

  lemma ValuesAlike(r1: Root, r2: Root, s: Schema, v: Json, o1: Oracles, o2: Oracles)
    requires Alike(r1, r2, s, o1, o2) && s.Node? && ValueKeywordsHold(s.keywords, v, o1)
    ensures ValueKeywordsHold(s.keywords, v, o2)
  {
    reveal Alike();
    ValueKeywordsHoldByKeyword(s.keywords, v, o1);
    ValueKeywordsHoldByKeyword(s.keywords, v, o2);
  }

  lemma ChildrenAlike(r1: Root, r2: Root, s: Schema, o1: Oracles, o2: Oracles)
    requires Alike(r1, r2, s, o1, o2) && s.Node?
    ensures var k := s.keywords;
      && (k.ref.Some? && k.ref.value in r1.defs ==> r1 == r2 && Alike(r1, r2, r1.defs[k.ref.value], o1, o2))
      && (k.allOf.Schemas? ==> forall i | 0 <= i < |k.allOf.value| :: Alike(r1, r2, k.allOf.value[i], o1, o2))
      && (k.anyOf.Schemas? ==> forall i | 0 <= i < |k.anyOf.value| :: Alike(r1, r2, k.anyOf.value[i], o1, o2))
      && (k.oneOf.Schemas? ==> forall i | 0 <= i < |k.oneOf.value| :: Alike(r1, r2, k.oneOf.value[i], o1, o2))
      && (k.not.Some? ==> Alike(r1, r2, k.not.value, o1, o2))
      && (k.if_.Some? ==> Alike(r1, r2, k.if_.value, o1, o2))
      && (k.then_.Some? ==> Alike(r1, r2, k.then_.value, o1, o2))
      && (k.else_.Some? ==> Alike(r1, r2, k.else_.value, o1, o2))
      && (k.propertyNames.Some? ==> Alike(r1, r2, k.propertyNames.value, o1, o2))
      && (k.prefixItems.Schemas? ==> forall i | 0 <= i < |k.prefixItems.value| :: Alike(r1, r2, k.prefixItems.value[i], o1, o2))
      && (k.items.Some? ==> Alike(r1, r2, k.items.value, o1, o2))
      && (k.contains.Some? ==> Alike(r1, r2, k.contains.value, o1, o2))
      && (k.properties.Properties? ==> forall i | 0 <= i < |k.properties.value| :: Alike(r1, r2, k.properties.value[i].1, o1, o2))
      && (k.additionalProperties.Some? ==> Alike(r1, r2, k.additionalProperties.value, o1, o2))
      && (k.patternProperties.Patterns? ==> forall i | 0 <= i < |k.patternProperties.value| :: Alike(r1, r2, k.patternProperties.value[i].1, o1, o2))
  {
    reveal Alike();
    SameValueChildRefs(s, false);
    PartChildRefs(s);
  }

  lemma {:fuel Holds, 0} SameAlike(r1: Root, r2: Root, rank1: nat, rank2: nat, s: Schema, v: Json, o1: Oracles, o2: Oracles)
    requires Twice(r1, r2, rank1, rank2, s, v, o1, o2)
    ensures SameKeywordsHold(r2, Ranks(r2), rank2, s, v, o2)
    decreases Size(v), rank1 + rank2, s, 0, 1
  {
    RefAlike(r1, r2, rank1, rank2, s, v, o1, o2);
    AllOfAlike(r1, r2, rank1, rank2, s, v, o1, o2);
    AnyOfAlike(r1, r2, rank1, rank2, s, v, o1, o2);
    OneOfAlike(r1, r2, rank1, rank2, s, v, o1, o2);
    NotAlike(r1, r2, rank1, rank2, s, v, o1, o2);
    IfAlike(r1, r2, rank1, rank2, s, v, o1, o2);
  }

  lemma {:fuel Holds, 0} ArrayAlike(r1: Root, r2: Root, rank1: nat, rank2: nat, s: Schema, v: Json, o1: Oracles, o2: Oracles)
    requires Twice(r1, r2, rank1, rank2, s, v, o1, o2)
    ensures ArrayKeywordsHold(r2, Ranks(r2), rank2, s, v, o2)
    decreases Size(v), rank1 + rank2, s, 0, 1
  {
    ElementsAlike(r1, r2, rank1, rank2, s, v, o1, o2);
    ContainsAlike(r1, r2, rank1, rank2, s, v, o1, o2);
  }

  lemma {:fuel Holds, 0} ObjectAlike(r1: Root, r2: Root, rank1: nat, rank2: nat, s: Schema, v: Json, o1: Oracles, o2: Oracles)
    requires Twice(r1, r2, rank1, rank2, s, v, o1, o2)
    ensures ObjectKeywordsHold(r2, Ranks(r2), rank2, s, v, o2)
    decreases Size(v), rank1 + rank2, s, 0, 1
  {
    PropertiesAlike(r1, r2, rank1, rank2, s, v, o1, o2);
    PatternsAlike(r1, r2, rank1, rank2, s, v, o1, o2);
    AdditionalAlike(r1, r2, rank1, rank2, s, v, o1, o2);
    KeysAlike(r1, r2, rank1, rank2, s, v, o1, o2);
  }

  lemma {:fuel Holds, 0} {:fuel Refs, 0} {:fuel AsksNothing, 0} RefAlike(r1: Root, r2: Root, rank1: nat, rank2: nat, s: Schema, v: Json, o1: Oracles, o2: Oracles)
    requires Twice(r1, r2, rank1, rank2, s, v, o1, o2)
    ensures KeywordHolds(r2, Ranks(r2), rank2, s, KRef, v, o2)
    decreases Size(v), rank1 + rank2, s, 0, 0
  {
    var k, m1, m2 := s.keywords, Ranks(r1), Ranks(r2);
    ChildrenWithinRank(r1, m1, s, rank1);
    ChildrenWithinRank(r2, m2, s, rank2);
    ChildrenAlike(r1, r2, s, o1, o2);
    HoldsGivesSame(r1, m1, rank1, s, v, o1);
    assert KeywordHolds(r1, m1, rank1, s, KRef, v, o1);
    if k.ref.Some? { RankIsFree(r1, r2, m1[k.ref.value], m2[k.ref.value], r1.defs[k.ref.value], v, o1, o2); }
  }

  lemma {:fuel Holds, 0} {:fuel Refs, 0} {:fuel AsksNothing, 0} AllOfAlike(r1: Root, r2: Root, rank1: nat, rank2: nat, s: Schema, v: Json, o1: Oracles, o2: Oracles)
    requires Twice(r1, r2, rank1, rank2, s, v, o1, o2)
    ensures KeywordHolds(r2, Ranks(r2), rank2, s, KAllOf, v, o2)
    decreases Size(v), rank1 + rank2, s, 0, 0
  {
    var k, m1, m2 := s.keywords, Ranks(r1), Ranks(r2);
    ChildrenWithinRank(r1, m1, s, rank1);
    ChildrenWithinRank(r2, m2, s, rank2);
    ChildrenAlike(r1, r2, s, o1, o2);
    HoldsGivesSame(r1, m1, rank1, s, v, o1);
    assert KeywordHolds(r1, m1, rank1, s, KAllOf, v, o1);
    if k.allOf.Schemas? {
      forall i | 0 <= i < |k.allOf.value| ensures Holds(r2, m2, rank2, k.allOf.value[i], v, o2) {
        RankIsFree(r1, r2, rank1, rank2, k.allOf.value[i], v, o1, o2);
      }
    }
  }

  lemma {:fuel Holds, 0} {:fuel Refs, 0} {:fuel AsksNothing, 0} AnyOfAlike(r1: Root, r2: Root, rank1: nat, rank2: nat, s: Schema, v: Json, o1: Oracles, o2: Oracles)
    requires Twice(r1, r2, rank1, rank2, s, v, o1, o2)
    ensures KeywordHolds(r2, Ranks(r2), rank2, s, KAnyOf, v, o2)
    decreases Size(v), rank1 + rank2, s, 0, 0
  {
    var k, m1, m2 := s.keywords, Ranks(r1), Ranks(r2);
    ChildrenWithinRank(r1, m1, s, rank1);
    ChildrenWithinRank(r2, m2, s, rank2);
    ChildrenAlike(r1, r2, s, o1, o2);
    HoldsGivesSame(r1, m1, rank1, s, v, o1);
    assert KeywordHolds(r1, m1, rank1, s, KAnyOf, v, o1);
    if k.anyOf.Schemas? {
      var i :| 0 <= i < |k.anyOf.value| && Holds(r1, m1, rank1, k.anyOf.value[i], v, o1);
      RankIsFree(r1, r2, rank1, rank2, k.anyOf.value[i], v, o1, o2);
    }
  }

  lemma {:fuel Holds, 0} {:fuel Refs, 0} {:fuel AsksNothing, 0} OneOfAlike(r1: Root, r2: Root, rank1: nat, rank2: nat, s: Schema, v: Json, o1: Oracles, o2: Oracles)
    requires Twice(r1, r2, rank1, rank2, s, v, o1, o2)
    ensures KeywordHolds(r2, Ranks(r2), rank2, s, KOneOf, v, o2)
    decreases Size(v), rank1 + rank2, s, 0, 0
  {
    var k, m1, m2 := s.keywords, Ranks(r1), Ranks(r2);
    ChildrenWithinRank(r1, m1, s, rank1);
    ChildrenWithinRank(r2, m2, s, rank2);
    ChildrenAlike(r1, r2, s, o1, o2);
    HoldsGivesSame(r1, m1, rank1, s, v, o1);
    assert KeywordHolds(r1, m1, rank1, s, KOneOf, v, o1);
    if k.oneOf.Schemas? {
      var i :| && 0 <= i < |k.oneOf.value| && Holds(r1, m1, rank1, k.oneOf.value[i], v, o1)
               && forall j | 0 <= j < |k.oneOf.value| && j != i :: !Holds(r1, m1, rank1, k.oneOf.value[j], v, o1);
      RankIsFree(r1, r2, rank1, rank2, k.oneOf.value[i], v, o1, o2);
      forall j | 0 <= j < |k.oneOf.value| && j != i ensures !Holds(r2, m2, rank2, k.oneOf.value[j], v, o2) {
        RankIsFree(r1, r2, rank1, rank2, k.oneOf.value[j], v, o1, o2);
      }
    }
  }

  lemma {:fuel Holds, 0} {:fuel Refs, 0} {:fuel AsksNothing, 0} NotAlike(r1: Root, r2: Root, rank1: nat, rank2: nat, s: Schema, v: Json, o1: Oracles, o2: Oracles)
    requires Twice(r1, r2, rank1, rank2, s, v, o1, o2)
    ensures KeywordHolds(r2, Ranks(r2), rank2, s, KNot, v, o2)
    decreases Size(v), rank1 + rank2, s, 0, 0
  {
    var k, m1, m2 := s.keywords, Ranks(r1), Ranks(r2);
    ChildrenWithinRank(r1, m1, s, rank1);
    ChildrenWithinRank(r2, m2, s, rank2);
    ChildrenAlike(r1, r2, s, o1, o2);
    HoldsGivesSame(r1, m1, rank1, s, v, o1);
    assert KeywordHolds(r1, m1, rank1, s, KNot, v, o1);
    if k.not.Some? { RankIsFree(r1, r2, rank1, rank2, k.not.value, v, o1, o2); }
  }

  lemma {:fuel Holds, 0} {:fuel Refs, 0} {:fuel AsksNothing, 0} IfAlike(r1: Root, r2: Root, rank1: nat, rank2: nat, s: Schema, v: Json, o1: Oracles, o2: Oracles)
    requires Twice(r1, r2, rank1, rank2, s, v, o1, o2)
    ensures KeywordHolds(r2, Ranks(r2), rank2, s, KIf, v, o2) && KeywordHolds(r2, Ranks(r2), rank2, s, KThen, v, o2) && KeywordHolds(r2, Ranks(r2), rank2, s, KElse, v, o2)
    decreases Size(v), rank1 + rank2, s, 0, 0
  {
    var k, m1, m2 := s.keywords, Ranks(r1), Ranks(r2);
    ChildrenWithinRank(r1, m1, s, rank1);
    ChildrenWithinRank(r2, m2, s, rank2);
    ChildrenAlike(r1, r2, s, o1, o2);
    HoldsGivesSame(r1, m1, rank1, s, v, o1);
    assert KeywordHolds(r1, m1, rank1, s, KIf, v, o1);
    assert KeywordHolds(r1, m1, rank1, s, KThen, v, o1);
    assert KeywordHolds(r1, m1, rank1, s, KElse, v, o1);
    if k.if_.Some? {
      RankIsFree(r1, r2, rank1, rank2, k.if_.value, v, o1, o2);
      if k.then_.Some? { RankIsFree(r1, r2, rank1, rank2, k.then_.value, v, o1, o2); }
      if k.else_.Some? { RankIsFree(r1, r2, rank1, rank2, k.else_.value, v, o1, o2); }
    }
  }

  lemma {:fuel Holds, 0} {:fuel Refs, 0} {:fuel AsksNothing, 0} ElementsAlike(r1: Root, r2: Root, rank1: nat, rank2: nat, s: Schema, v: Json, o1: Oracles, o2: Oracles)
    requires Twice(r1, r2, rank1, rank2, s, v, o1, o2)
    ensures KeywordHolds(r2, Ranks(r2), rank2, s, KPrefixItems, v, o2) && KeywordHolds(r2, Ranks(r2), rank2, s, KItems, v, o2)
    decreases Size(v), rank1 + rank2, s, 0, 0
  {
    var k, m1, m2 := s.keywords, Ranks(r1), Ranks(r2);
    ChildrenWithinRank(r1, m1, s, rank1);
    ChildrenWithinRank(r2, m2, s, rank2);
    ChildrenAlike(r1, r2, s, o1, o2);
    HoldsGivesArray(r1, m1, rank1, s, v, o1);
    assert KeywordHolds(r1, m1, rank1, s, KPrefixItems, v, o1);
    assert KeywordHolds(r1, m1, rank1, s, KItems, v, o1);
    var top1, top2 := RootRank(r1), RootRank(r2);
    PartsAreSmaller(v);
    if v.Arr? && k.prefixItems.Schemas? {
      forall i | 0 <= i < |k.prefixItems.value| && i < |v.items| ensures Holds(r2, m2, top2, k.prefixItems.value[i], v.items[i], o2) {
        RankIsFree(r1, r2, top1, top2, k.prefixItems.value[i], v.items[i], o1, o2);
      }
    }
    if v.Arr? && k.items.Some? {
      forall i | PrefixLength(k) <= i < |v.items| ensures Holds(r2, m2, top2, k.items.value, v.items[i], o2) {
        RankIsFree(r1, r2, top1, top2, k.items.value, v.items[i], o1, o2);
      }
    }
  }

  lemma {:fuel Holds, 0} {:fuel Refs, 0} {:fuel AsksNothing, 0} ContainsAlike(r1: Root, r2: Root, rank1: nat, rank2: nat, s: Schema, v: Json, o1: Oracles, o2: Oracles)
    requires Twice(r1, r2, rank1, rank2, s, v, o1, o2)
    ensures KeywordHolds(r2, Ranks(r2), rank2, s, KContains, v, o2)
    decreases Size(v), rank1 + rank2, s, 0, 0
  {
    var k, m1, m2 := s.keywords, Ranks(r1), Ranks(r2);
    ChildrenWithinRank(r1, m1, s, rank1);
    ChildrenWithinRank(r2, m2, s, rank2);
    ChildrenAlike(r1, r2, s, o1, o2);
    HoldsGivesArray(r1, m1, rank1, s, v, o1);
    assert KeywordHolds(r1, m1, rank1, s, KContains, v, o1);
    var top1, top2 := RootRank(r1), RootRank(r2);
    PartsAreSmaller(v);
    if v.Arr? && k.contains.Some? {
      var i :| 0 <= i < |v.items| && Holds(r1, m1, top1, k.contains.value, v.items[i], o1);
      RankIsFree(r1, r2, top1, top2, k.contains.value, v.items[i], o1, o2);
    }
  }

  lemma {:fuel Holds, 0} {:fuel Refs, 0} {:fuel AsksNothing, 0} PropertiesAlike(r1: Root, r2: Root, rank1: nat, rank2: nat, s: Schema, v: Json, o1: Oracles, o2: Oracles)
    requires Twice(r1, r2, rank1, rank2, s, v, o1, o2)
    ensures KeywordHolds(r2, Ranks(r2), rank2, s, KProperties, v, o2)
    decreases Size(v), rank1 + rank2, s, 0, 0
  {
    var k, m1, m2 := s.keywords, Ranks(r1), Ranks(r2);
    ChildrenWithinRank(r1, m1, s, rank1);
    ChildrenWithinRank(r2, m2, s, rank2);
    ChildrenAlike(r1, r2, s, o1, o2);
    HoldsGivesObject(r1, m1, rank1, s, v, o1);
    assert KeywordHolds(r1, m1, rank1, s, KProperties, v, o1);
    var top1, top2 := RootRank(r1), RootRank(r2);
    PartsAreSmaller(v);
    if v.Obj? && k.properties.Properties? {
      forall m, p | 0 <= m < |v.members| && 0 <= p < |k.properties.value| && v.members[m].0 == k.properties.value[p].0
        ensures Holds(r2, m2, top2, k.properties.value[p].1, v.members[m].1, o2)
      {
        RankIsFree(r1, r2, top1, top2, k.properties.value[p].1, v.members[m].1, o1, o2);
      }
    }
  }

  lemma {:fuel Holds, 0} {:fuel Refs, 0} {:fuel AsksNothing, 0} PatternsAlike(r1: Root, r2: Root, rank1: nat, rank2: nat, s: Schema, v: Json, o1: Oracles, o2: Oracles)
    requires Twice(r1, r2, rank1, rank2, s, v, o1, o2)
    ensures KeywordHolds(r2, Ranks(r2), rank2, s, KPatternProperties, v, o2)
    decreases Size(v), rank1 + rank2, s, 0, 0
  {
    var k, m1, m2 := s.keywords, Ranks(r1), Ranks(r2);
    ChildrenWithinRank(r1, m1, s, rank1);
    ChildrenWithinRank(r2, m2, s, rank2);
    ChildrenAlike(r1, r2, s, o1, o2);
    HoldsGivesObject(r1, m1, rank1, s, v, o1);
    assert KeywordHolds(r1, m1, rank1, s, KPatternProperties, v, o1);
    var top1, top2 := RootRank(r1), RootRank(r2);
    PartsAreSmaller(v);
    if v.Obj? && k.patternProperties.Patterns? {
      PatternsNeedOneOracle(r1, r2, s, o1, o2);
      forall m, p | 0 <= m < |v.members| && 0 <= p < |k.patternProperties.value| && Matches(o2, k.patternProperties.value[p].0, v.members[m].0)
        ensures Holds(r2, m2, top2, k.patternProperties.value[p].1, v.members[m].1, o2)
      {
        RankIsFree(r1, r2, top1, top2, k.patternProperties.value[p].1, v.members[m].1, o1, o2);
      }
    }
  }

  lemma {:fuel Holds, 0} {:fuel Refs, 0} {:fuel AsksNothing, 0} AdditionalAlike(r1: Root, r2: Root, rank1: nat, rank2: nat, s: Schema, v: Json, o1: Oracles, o2: Oracles)
    requires Twice(r1, r2, rank1, rank2, s, v, o1, o2)
    ensures KeywordHolds(r2, Ranks(r2), rank2, s, KAdditionalProperties, v, o2)
    decreases Size(v), rank1 + rank2, s, 0, 0
  {
    var k, m1, m2 := s.keywords, Ranks(r1), Ranks(r2);
    ChildrenWithinRank(r1, m1, s, rank1);
    ChildrenWithinRank(r2, m2, s, rank2);
    ChildrenAlike(r1, r2, s, o1, o2);
    HoldsGivesObject(r1, m1, rank1, s, v, o1);
    assert KeywordHolds(r1, m1, rank1, s, KAdditionalProperties, v, o1);
    var top1, top2 := RootRank(r1), RootRank(r2);
    PartsAreSmaller(v);
    if v.Obj? && k.additionalProperties.Some? {
      PatternsNeedOneOracle(r1, r2, s, o1, o2);
      forall m | 0 <= m < |v.members| && IsAdditional(k, v.members[m].0, o2)
        ensures Holds(r2, m2, top2, k.additionalProperties.value, v.members[m].1, o2)
      {
        assert IsAdditional(k, v.members[m].0, o1);
        RankIsFree(r1, r2, top1, top2, k.additionalProperties.value, v.members[m].1, o1, o2);
      }
    }
  }

  lemma {:fuel Holds, 0} {:fuel Refs, 0} {:fuel AsksNothing, 0} KeysAlike(r1: Root, r2: Root, rank1: nat, rank2: nat, s: Schema, v: Json, o1: Oracles, o2: Oracles)
    requires Twice(r1, r2, rank1, rank2, s, v, o1, o2)
    ensures KeywordHolds(r2, Ranks(r2), rank2, s, KPropertyNames, v, o2)
    decreases Size(v), rank1 + rank2, s, 0, 0
  {
    var k, m1, m2 := s.keywords, Ranks(r1), Ranks(r2);
    ChildrenWithinRank(r1, m1, s, rank1);
    ChildrenWithinRank(r2, m2, s, rank2);
    ChildrenAlike(r1, r2, s, o1, o2);
    HoldsGivesObject(r1, m1, rank1, s, v, o1);
    assert KeywordHolds(r1, m1, rank1, s, KPropertyNames, v, o1);
    if v.Obj? && k.propertyNames.Some? {
      forall m | 0 <= m < |v.members|
        ensures (KeyIsSmaller(v, m); Holds(r2, m2, rank2, k.propertyNames.value, Str(v.members[m].0), o2))
      {
        KeyIsSmaller(v, m);
        RankIsFree(r1, r2, rank1, rank2, k.propertyNames.value, Str(v.members[m].0), o1, o2);
      }
    }
  }

  lemma PatternsNeedOneOracle(r1: Root, r2: Root, s: Schema, o1: Oracles, o2: Oracles)
    requires Alike(r1, r2, s, o1, o2) && s.Node?
    ensures o1 == o2 || s.keywords.patternProperties.NoPatterns?
  {
    reveal Alike();
  }

  // ---------------------------------------------------------------------
  // What an item says, keyword by keyword, in terms of items
  // ---------------------------------------------------------------------

  ghost predicate RefFact(w: World, l: bool, k: Keywords, v: Json)
  {
    k.ref.Some? ==> k.ref.value in Doc(w, l).defs && Accepts(w, Item(l, Doc(w, l).defs[k.ref.value]), v)
  }

  ghost predicate AllOfFact(w: World, l: bool, k: Keywords, v: Json)
  {
    k.allOf.Schemas? ==> forall i | 0 <= i < |k.allOf.value| :: Accepts(w, Item(l, k.allOf.value[i]), v)
  }

  ghost predicate AnyOfFact(w: World, l: bool, k: Keywords, v: Json)
  {
    k.anyOf.Schemas? ==> exists i | 0 <= i < |k.anyOf.value| :: Accepts(w, Item(l, k.anyOf.value[i]), v)
  }

  ghost predicate OneOfFact(w: World, l: bool, k: Keywords, v: Json)
  {
    k.oneOf.Schemas? ==> exists i | 0 <= i < |k.oneOf.value| :: OnlyBranch(w, l, k.oneOf.value, i, v)
  }

  ghost predicate NotFact(w: World, l: bool, k: Keywords, v: Json)
  {
    k.not.Some? ==> !Accepts(w, Item(l, k.not.value), v)
  }

  ghost predicate ThenFact(w: World, l: bool, k: Keywords, v: Json)
  {
    k.if_.Some? && k.then_.Some? && Accepts(w, Item(l, k.if_.value), v) ==> Accepts(w, Item(l, k.then_.value), v)
  }

  ghost predicate ElseFact(w: World, l: bool, k: Keywords, v: Json)
  {
    k.if_.Some? && k.else_.Some? && !Accepts(w, Item(l, k.if_.value), v) ==> Accepts(w, Item(l, k.else_.value), v)
  }

  ghost predicate SameFacts(w: World, l: bool, k: Keywords, v: Json)
  {
    RefFact(w, l, k, v) && AllOfFact(w, l, k, v) && AnyOfFact(w, l, k, v) && OneOfFact(w, l, k, v) && NotFact(w, l, k, v) && ThenFact(w, l, k, v) && ElseFact(w, l, k, v)
  }

  ghost predicate OnlyBranch(w: World, l: bool, branches: seq<Schema>, i: nat, v: Json)
    requires i < |branches|
  {
    Accepts(w, Item(l, branches[i]), v) && forall j | 0 <= j < |branches| && j != i :: !Accepts(w, Item(l, branches[j]), v)
  }

  ghost predicate ArrayFacts(w: World, l: bool, k: Keywords, v: Json)
  {
    v.Arr? ==>
      && (k.prefixItems.Schemas? ==>
            forall i | 0 <= i < |k.prefixItems.value| && i < |v.items| :: Accepts(w, Item(l, k.prefixItems.value[i]), v.items[i]))
      && (k.items.Some? ==> forall i | PrefixLength(k) <= i < |v.items| :: Accepts(w, Item(l, k.items.value), v.items[i]))
      && (k.contains.Some? ==> exists i | 0 <= i < |v.items| :: Accepts(w, Item(l, k.contains.value), v.items[i]))
  }

  ghost predicate PropertiesFact(w: World, l: bool, k: Keywords, v: Json)
  {
    v.Obj? && k.properties.Properties? ==>
      forall m, p | 0 <= m < |v.members| && 0 <= p < |k.properties.value| && v.members[m].0 == k.properties.value[p].0 ::
        Accepts(w, Item(l, k.properties.value[p].1), v.members[m].1)
  }

  ghost predicate PatternsFact(w: World, l: bool, k: Keywords, v: Json)
  {
    v.Obj? && k.patternProperties.Patterns? ==>
      forall m, p | 0 <= m < |v.members| && 0 <= p < |k.patternProperties.value|
                    && Matches(w.o, k.patternProperties.value[p].0, v.members[m].0) ::
        Accepts(w, Item(l, k.patternProperties.value[p].1), v.members[m].1)
  }

  ghost predicate AdditionalFact(w: World, l: bool, k: Keywords, v: Json)
  {
    v.Obj? && k.additionalProperties.Some? ==>
      forall m | 0 <= m < |v.members| && IsAdditional(k, v.members[m].0, w.o) ::
        Accepts(w, Item(l, k.additionalProperties.value), v.members[m].1)
  }

  ghost predicate KeysFact(w: World, l: bool, k: Keywords, v: Json)
  {
    v.Obj? && k.propertyNames.Some? ==>
      forall m | 0 <= m < |v.members| :: Accepts(w, Item(l, k.propertyNames.value), Str(v.members[m].0))
  }

  ghost predicate ObjectFacts(w: World, l: bool, k: Keywords, v: Json)
  {
    PropertiesFact(w, l, k, v) && PatternsFact(w, l, k, v) && AdditionalFact(w, l, k, v) && KeysFact(w, l, k, v)
  }

  // Every subschema of the item fits, and so does the entry it refers to.
  ghost predicate SameFit(w: World, l: bool, k: Keywords)
  {
    && (k.ref.Some? ==> k.ref.value in Doc(w, l).defs && Fits(w, Item(l, Doc(w, l).defs[k.ref.value])))
    && (k.allOf.Schemas? ==> forall i | 0 <= i < |k.allOf.value| :: Fits(w, Item(l, k.allOf.value[i])))
    && (k.anyOf.Schemas? ==> forall i | 0 <= i < |k.anyOf.value| :: Fits(w, Item(l, k.anyOf.value[i])))
    && (k.oneOf.Schemas? ==> forall i | 0 <= i < |k.oneOf.value| :: Fits(w, Item(l, k.oneOf.value[i])))
    && (k.not.Some? ==> Fits(w, Item(l, k.not.value)))
    && (k.if_.Some? ==> Fits(w, Item(l, k.if_.value)))
    && (k.then_.Some? ==> Fits(w, Item(l, k.then_.value)))
    && (k.else_.Some? ==> Fits(w, Item(l, k.else_.value)))
    && (k.propertyNames.Some? ==> Fits(w, Item(l, k.propertyNames.value)))
  }

  ghost predicate PartsFit(w: World, l: bool, k: Keywords)
  {
    && (k.prefixItems.Schemas? ==> forall i | 0 <= i < |k.prefixItems.value| :: Fits(w, Item(l, k.prefixItems.value[i])))
    && (k.items.Some? ==> Fits(w, Item(l, k.items.value)))
    && (k.contains.Some? ==> Fits(w, Item(l, k.contains.value)))
    && (k.properties.Properties? ==> forall i | 0 <= i < |k.properties.value| :: Fits(w, Item(l, k.properties.value[i].1)))
    && (k.patternProperties.Patterns? ==> forall i | 0 <= i < |k.patternProperties.value| :: Fits(w, Item(l, k.patternProperties.value[i].1)))
    && (k.additionalProperties.Some? ==> Fits(w, Item(l, k.additionalProperties.value)))
  }

  lemma RootRankIsAbove(r: Root)
    requires Guarded(r)
    ensures RanksOk(r, Ranks(r)) && RanksBelow(Ranks(r), RootRank(r))
  {
  }

  lemma ChildrenFit(w: World, it: Item)
    requires Fits(w, it)
    ensures SameFit(w, it.left, K(it)) && PartsFit(w, it.left, K(it))
  {
    if it.schema.Node? {
      var r := Doc(w, it.left);
      ChildrenWithinRank(r, Ranks(r), it.schema, RootRank(r));
      if K(it).ref.Some? {
        var e := r.defs[K(it).ref.value];
        ResolvingIsWithinRootRank(r, Ranks(r), e);
      }
    }
  }

  lemma RefMoves(w: World, it: Item, v: Json)
    requires Fits(w, it) && it.schema.Node? && K(it).ref.Some?
    ensures var r := Doc(w, it.left); var f := K(it).ref.value;
      && f in r.defs && f in Ranks(r) && Evaluable(r, Ranks(r), Ranks(r)[f], r.defs[f])
      && (Holds(r, Ranks(r), Ranks(r)[f], r.defs[f], v, w.o) <==> Accepts(w, Item(it.left, r.defs[f]), v))
  {
    var r := Doc(w, it.left);
    var f := K(it).ref.value;
    ChildrenWithinRank(r, Ranks(r), it.schema, RootRank(r));
    ChildrenFit(w, it);
    assert Alike(r, r, r.defs[f], w.o, w.o) by { reveal Alike(); }
    RankIsFree(r, r, Ranks(r)[f], RootRank(r), r.defs[f], v, w.o, w.o);
  }

  // What an accepting item says.
  lemma SaysValues(w: World, it: Item, v: Json)
    requires Accepts(w, it, v)
    ensures ValueKeywordsHold(K(it), v, w.o)
  {
  }

  lemma {:fuel Holds, 0} {:fuel Refs, 0} RefMatches(w: World, it: Item, v: Json)
    requires Fits(w, it) && it.schema.Node?
    ensures var r := Doc(w, it.left); KeywordHolds(r, Ranks(r), RootRank(r), it.schema, KRef, v, w.o) <==> RefFact(w, it.left, K(it), v)
  {
    var r, k, l := Doc(w, it.left), K(it), it.left;
    ChildrenWithinRank(r, Ranks(r), it.schema, RootRank(r));
    ChildrenFit(w, it);
    if k.ref.Some? { RefMoves(w, it, v); }
  }

  lemma {:fuel Holds, 0} {:fuel Refs, 0} AllOfMatches(w: World, it: Item, v: Json)
    requires Fits(w, it) && it.schema.Node?
    ensures var r := Doc(w, it.left); KeywordHolds(r, Ranks(r), RootRank(r), it.schema, KAllOf, v, w.o) <==> AllOfFact(w, it.left, K(it), v)
  {
    var r, k, l := Doc(w, it.left), K(it), it.left;
    ChildrenWithinRank(r, Ranks(r), it.schema, RootRank(r));
    ChildrenFit(w, it);
  }

  lemma {:fuel Holds, 0} {:fuel Refs, 0} AnyOfMatches(w: World, it: Item, v: Json)
    requires Fits(w, it) && it.schema.Node?
    ensures var r := Doc(w, it.left); KeywordHolds(r, Ranks(r), RootRank(r), it.schema, KAnyOf, v, w.o) <==> AnyOfFact(w, it.left, K(it), v)
  {
    var r, k, l := Doc(w, it.left), K(it), it.left;
    ChildrenWithinRank(r, Ranks(r), it.schema, RootRank(r));
    ChildrenFit(w, it);
  }

  lemma {:fuel Holds, 0} {:fuel Refs, 0} OneOfMatches(w: World, it: Item, v: Json)
    requires Fits(w, it) && it.schema.Node?
    ensures var r := Doc(w, it.left); KeywordHolds(r, Ranks(r), RootRank(r), it.schema, KOneOf, v, w.o) <==> OneOfFact(w, it.left, K(it), v)
  {
    var r, k, l := Doc(w, it.left), K(it), it.left;
    ChildrenWithinRank(r, Ranks(r), it.schema, RootRank(r));
    ChildrenFit(w, it);
    if k.oneOf.Schemas? {
      var bs, ranks, top := k.oneOf.value, Ranks(r), RootRank(r);
      forall i | 0 <= i < |bs| ensures Accepts(w, Item(l, bs[i]), v) == Holds(r, ranks, top, bs[i], v, w.o) {}
      if i :| 0 <= i < |bs| && OnlyBranch(w, l, bs, i, v) {
        assert Holds(r, ranks, top, bs[i], v, w.o);
        assert forall j | 0 <= j < |bs| && j != i :: !Holds(r, ranks, top, bs[j], v, w.o);
      }
      if KeywordHolds(r, ranks, top, it.schema, KOneOf, v, w.o) {
        var i :| && 0 <= i < |bs| && Holds(r, ranks, top, bs[i], v, w.o)
                 && forall j | 0 <= j < |bs| && j != i :: !Holds(r, ranks, top, bs[j], v, w.o);
        assert OnlyBranch(w, l, bs, i, v);
      }
    }
  }

  lemma {:fuel Holds, 0} {:fuel Refs, 0} NotMatches(w: World, it: Item, v: Json)
    requires Fits(w, it) && it.schema.Node?
    ensures var r := Doc(w, it.left); KeywordHolds(r, Ranks(r), RootRank(r), it.schema, KNot, v, w.o) <==> NotFact(w, it.left, K(it), v)
  {
    var r, k, l := Doc(w, it.left), K(it), it.left;
    ChildrenWithinRank(r, Ranks(r), it.schema, RootRank(r));
    ChildrenFit(w, it);
  }

  lemma {:fuel Holds, 0} {:fuel Refs, 0} ThenMatches(w: World, it: Item, v: Json)
    requires Fits(w, it) && it.schema.Node?
    ensures var r := Doc(w, it.left); KeywordHolds(r, Ranks(r), RootRank(r), it.schema, KThen, v, w.o) <==> ThenFact(w, it.left, K(it), v)
  {
    var r, k, l := Doc(w, it.left), K(it), it.left;
    ChildrenWithinRank(r, Ranks(r), it.schema, RootRank(r));
    ChildrenFit(w, it);
  }

  lemma {:fuel Holds, 0} {:fuel Refs, 0} ElseMatches(w: World, it: Item, v: Json)
    requires Fits(w, it) && it.schema.Node?
    ensures var r := Doc(w, it.left); KeywordHolds(r, Ranks(r), RootRank(r), it.schema, KElse, v, w.o) <==> ElseFact(w, it.left, K(it), v)
  {
    var r, k, l := Doc(w, it.left), K(it), it.left;
    ChildrenWithinRank(r, Ranks(r), it.schema, RootRank(r));
    ChildrenFit(w, it);
  }

  lemma {:fuel Holds, 0} {:fuel Refs, 0} SameMatches(w: World, it: Item, v: Json)
    requires Fits(w, it) && it.schema.Node?
    ensures var r := Doc(w, it.left); SameKeywordsHold(r, Ranks(r), RootRank(r), it.schema, v, w.o) <==> SameFacts(w, it.left, K(it), v)
  {
    RefMatches(w, it, v);
    AllOfMatches(w, it, v);
    AnyOfMatches(w, it, v);
    OneOfMatches(w, it, v);
    NotMatches(w, it, v);
    ThenMatches(w, it, v);
    ElseMatches(w, it, v);
  }

  lemma {:fuel Holds, 0} {:fuel Refs, 0} ArrayMatches(w: World, it: Item, v: Json)
    requires Fits(w, it) && it.schema.Node?
    ensures var r := Doc(w, it.left); ArrayKeywordsHold(r, Ranks(r), RootRank(r), it.schema, v, w.o) <==> ArrayFacts(w, it.left, K(it), v)
  {
    var r := Doc(w, it.left);
    ChildrenWithinRank(r, Ranks(r), it.schema, RootRank(r));
    ChildrenFit(w, it);
    PartsAreSmaller(v);
  }

  lemma {:fuel Holds, 0} {:fuel Refs, 0} PropertiesMatches(w: World, it: Item, v: Json)
    requires Fits(w, it) && it.schema.Node?
    ensures var r := Doc(w, it.left); KeywordHolds(r, Ranks(r), RootRank(r), it.schema, KProperties, v, w.o) <==> PropertiesFact(w, it.left, K(it), v)
  {
    var r, k, l := Doc(w, it.left), K(it), it.left;
    ChildrenWithinRank(r, Ranks(r), it.schema, RootRank(r));
    ChildrenFit(w, it);
    PartsAreSmaller(v);
  }

  lemma {:fuel Holds, 0} {:fuel Refs, 0} PatternsMatches(w: World, it: Item, v: Json)
    requires Fits(w, it) && it.schema.Node?
    ensures var r := Doc(w, it.left); KeywordHolds(r, Ranks(r), RootRank(r), it.schema, KPatternProperties, v, w.o) <==> PatternsFact(w, it.left, K(it), v)
  {
    var r, k, l := Doc(w, it.left), K(it), it.left;
    ChildrenWithinRank(r, Ranks(r), it.schema, RootRank(r));
    ChildrenFit(w, it);
    PartsAreSmaller(v);
  }

  lemma {:fuel Holds, 0} {:fuel Refs, 0} AdditionalMatches(w: World, it: Item, v: Json)
    requires Fits(w, it) && it.schema.Node?
    ensures var r := Doc(w, it.left); KeywordHolds(r, Ranks(r), RootRank(r), it.schema, KAdditionalProperties, v, w.o) <==> AdditionalFact(w, it.left, K(it), v)
  {
    var r, k, l := Doc(w, it.left), K(it), it.left;
    ChildrenWithinRank(r, Ranks(r), it.schema, RootRank(r));
    ChildrenFit(w, it);
    PartsAreSmaller(v);
  }

  lemma {:fuel Holds, 0} {:fuel Refs, 0} KeysMatches(w: World, it: Item, v: Json)
    requires Fits(w, it) && it.schema.Node?
    ensures var r := Doc(w, it.left); KeywordHolds(r, Ranks(r), RootRank(r), it.schema, KPropertyNames, v, w.o) <==> KeysFact(w, it.left, K(it), v)
  {
    var r, k, l := Doc(w, it.left), K(it), it.left;
    ChildrenWithinRank(r, Ranks(r), it.schema, RootRank(r));
    ChildrenFit(w, it);
    if v.Obj? && k.propertyNames.Some? {
      // Member by member: the key is smaller than the object, and the item
      // made of `propertyNames` accepts it exactly when the keyword's own
      // clause holds of it.
      var p := k.propertyNames.value;
      assert Fits(w, Item(l, p));
      forall m | 0 <= m < |v.members|
        ensures Size(Str(v.members[m].0)) < Size(v)
        ensures Accepts(w, Item(l, p), Str(v.members[m].0)) <==> Holds(r, Ranks(r), RootRank(r), p, Str(v.members[m].0), w.o)
      {
        KeyIsSmaller(v, m);
      }
    }
  }

  lemma {:fuel Holds, 0} {:fuel Refs, 0} ObjectMatches(w: World, it: Item, v: Json)
    requires Fits(w, it) && it.schema.Node?
    ensures var r := Doc(w, it.left); ObjectKeywordsHold(r, Ranks(r), RootRank(r), it.schema, v, w.o) <==> ObjectFacts(w, it.left, K(it), v)
  {
    PropertiesMatches(w, it, v);
    PatternsMatches(w, it, v);
    AdditionalMatches(w, it, v);
    KeysMatches(w, it, v);
  }

  lemma Says(w: World, it: Item, v: Json)
    requires Accepts(w, it, v)
    ensures !it.schema.False?
    ensures ValueKeywordsHold(K(it), v, w.o)
    ensures SameFacts(w, it.left, K(it), v) && ArrayFacts(w, it.left, K(it), v) && ObjectFacts(w, it.left, K(it), v)
  {
    if it.schema.Node? {
      var r := Doc(w, it.left);
      HoldsByGroup(r, Ranks(r), RootRank(r), it.schema, v, w.o);
      SameMatches(w, it, v);
      ArrayMatches(w, it, v);
      ObjectMatches(w, it, v);
    }
  }

  lemma Said(w: World, it: Item, v: Json)
    requires Fits(w, it) && it.schema.Node?
    requires ValueKeywordsHold(K(it), v, w.o)
    requires SameFacts(w, it.left, K(it), v) && ArrayFacts(w, it.left, K(it), v) && ObjectFacts(w, it.left, K(it), v)
    ensures Accepts(w, it, v)
  {
    var r := Doc(w, it.left);
    HoldsByGroup(r, Ranks(r), RootRank(r), it.schema, v, w.o);
    SameMatches(w, it, v);
    ArrayMatches(w, it, v);
    ObjectMatches(w, it, v);
  }

  // ---------------------------------------------------------------------
  // Lists of items
  // ---------------------------------------------------------------------

  lemma InFlatten<T>(lists: seq<seq<T>>, n: nat, x: T)
    requires n <= |lists| && x in Flatten(lists, n)
    ensures exists i | 0 <= i < n :: x in lists[i]
  {
    if x !in lists[n - 1] { InFlatten(lists, n - 1, x); }
  }

  lemma FlattenHolds<T>(lists: seq<seq<T>>, n: nat, i: nat)
    requires i < n <= |lists|
    ensures forall x | x in lists[i] :: x in Flatten(lists, n)
  {
    if i < n - 1 { FlattenHolds(lists, n - 1, i); }
  }

  lemma AllAcceptConcat(w: World, lists: seq<seq<Item>>, v: Json)
    requires forall i | 0 <= i < |lists| :: AllAccept(w, lists[i], v)
    ensures AllAccept(w, Concat(lists), v)
  {
    forall x | x in Concat(lists) ensures Accepts(w, x, v) {
      InFlatten(lists, |lists|, x);
    }
  }

  lemma InPick<K>(entries: seq<(K, Schema)>, keys: seq<K>, n: nat, s: Schema)
    requires n <= |entries| && s in PickFirst(entries, keys, n)
    ensures exists i | 0 <= i < n :: entries[i].0 in keys && entries[i].1 == s
  {
    if s in PickFirst(entries, keys, n - 1) { InPick(entries, keys, n - 1, s); }
  }

  // ---------------------------------------------------------------------
  // Kinds and bounds
  // ---------------------------------------------------------------------

  lemma TypeIsKind(v: Json, name: string)
    ensures HasType(v, name) <==> Admits(name, KindOf(v))
  {
  }

  lemma KindsAreAll(kind: Kind)
    ensures exists i | 0 <= i < |Kinds| :: Kinds[i] == kind
  {
    assert Kinds[0] == NullKind && Kinds[1] == BoolKind && Kinds[2] == IntegerKind && Kinds[3] == FractionKind;
    assert Kinds[4] == StringKind && Kinds[5] == ArrayKind && Kinds[6] == ObjectKind;
  }

  lemma ListedHolds(names: seq<string>, v: Json)
    ensures Listed(names, KindOf(v)) <==> exists i :: 0 <= i < |names| && HasType(v, names[i])
  {
    forall i | 0 <= i < |names| ensures HasType(v, names[i]) <==> Admits(names[i], KindOf(v)) { TypeIsKind(v, names[i]); }
  }

  lemma EmptySays(w: World, l: bool, v: Json)
    ensures SameFacts(w, l, EmptyKeywords, v) && ArrayFacts(w, l, EmptyKeywords, v) && ObjectFacts(w, l, EmptyKeywords, v)
    ensures ValueKeywordsHold(EmptyKeywords, v, w.o)
  {
  }

  lemma OnlyTypesAccepts(w: World, it: Item, v: Json)
    requires Fits(w, it) && OnlyTypes(it.schema) && TakesKind(it.schema, KindOf(v))
    ensures Accepts(w, it, v)
  {
    if it.schema.Node? {
      var k := K(it);
      assert k == EmptyKeywords.(type_ := k.type_, annotations := k.annotations) by {
        assert k.(type_ := None, annotations := map[]) == EmptyKeywords;
      }
      if k.type_.Some? { ListedHolds(k.type_.value, v); }
      Said(w, it, v);
    }
  }

  lemma MostItemsHolds(w: World, it: Item, v: Json)
    requires Accepts(w, it, v) && v.Arr? && MostItems(K(it)).Some?
    ensures |v.items| <= MostItems(K(it)).value
  {
    Says(w, it, v);
    if K(it).items == Some(False) && PrefixLength(K(it)) < |v.items| {
      assert Accepts(w, Item(it.left, False), v.items[PrefixLength(K(it))]);
    }
  }

  lemma FloorIsMonotone(x: real, y: real)
    requires x <= y
    ensures x.Floor <= y.Floor
  {
  }

  lemma IntegerBounds(k: Keywords, v: Json, o: Oracles)
    requires ValueKeywordsHold(k, v, o) && v.Num? && IsInteger(v.n)
    ensures LeastInteger(k).Some? ==> LeastInteger(k).value <= v.n.Floor
    ensures GreatestInteger(k).Some? ==> v.n.Floor <= GreatestInteger(k).value
  {
    if k.minimum.Some? { FloorIsMonotone(-v.n, -k.minimum.value); assert (-v.n).Floor == -(v.n.Floor); }
    if k.exclusiveMinimum.Some? { FloorIsMonotone(k.exclusiveMinimum.value, v.n); }
    if k.maximum.Some? { FloorIsMonotone(v.n, k.maximum.value); }
    if k.exclusiveMaximum.Some? { FloorIsMonotone(-k.exclusiveMaximum.value, -v.n); assert (-v.n).Floor == -(v.n.Floor); }
  }

  lemma CrossedExcludes(w: World, x: Item, y: Item, v: Json)
    requires Accepts(w, x, v) && Accepts(w, y, v)
    ensures !Crossed(K(x), K(y), KindOf(v))
  {
    SaysValues(w, x, v);
    SaysValues(w, y, v);
    match v {
      case Num(n) =>
        if IsInteger(n) { IntegerBounds(K(x), v, w.o); IntegerBounds(K(y), v, w.o); }
      case Arr(_) =>
        if MostItems(K(y)).Some? { MostItemsHolds(w, y, v); }
      case Obj(members) =>
        if K(x).required.Some? { RequiredNeedMembers(w, x, v); }
      case _ =>
    }
  }

  // An object has as many members as it must have names, or more.
  lemma RequiredNeedMembers(w: World, it: Item, v: Json)
    requires Accepts(w, it, v) && v.Obj? && K(it).required.Some?
    ensures |NameSet(K(it).required.value)| <= |v.members|
  {
    SaysValues(w, it, v);
    var names := K(it).required.value;
    forall x | x in NameSet(names) ensures HasKey(v.members, x) {
      var j :| 0 <= j < |names| && names[j] == x;
    }
    KeysNeedMembers(v.members, NameSet(names));
  }

  lemma UnlistedExcludes(w: World, it: Item, v: Json)
    requires Accepts(w, it, v)
    ensures !Unlisted(K(it), KindOf(v))
  {
    Says(w, it, v);
    ChildrenFit(w, it);
    var k := K(it);
    if k.type_.Some? { ListedHolds(k.type_.value, v); }
    if k.enum.Some? {
      var i :| 0 <= i < |k.enum.value| && k.enum.value[i] == v;
      assert KindOf(k.enum.value[i]) == KindOf(v);
    }
    if k.not.Some? && OnlyTypes(k.not.value) && TakesKind(k.not.value, KindOf(v)) {
      OnlyTypesAccepts(w, Item(it.left, k.not.value), v);
    }
  }

  lemma KindOutExcludes(w: World, ls: seq<Item>, kind: Kind, v: Json)
    requires AllAccept(w, ls, v) && KindOut(ls, kind)
    ensures KindOf(v) != kind
  {
    if KindOf(v) == kind {
      var i :| && 0 <= i < |ls| && (
        || ls[i].schema.False?
        || Unlisted(K(ls[i]), kind)
        || (HasLower(K(ls[i]), kind) && exists j | 0 <= j < |ls| :: Crossed(K(ls[i]), K(ls[j]), kind)));
      assert Accepts(w, ls[i], v);
      UnlistedExcludes(w, ls[i], v);
      var j :| 0 <= j < |ls| && Crossed(K(ls[i]), K(ls[j]), kind);
      CrossedExcludes(w, ls[i], ls[j], v);
    }
  }

  // ---------------------------------------------------------------------
  // The keywords of the right side that hold no subschema
  // ---------------------------------------------------------------------

  lemma TypesSound(w: World, ls: seq<Item>, k: Keywords, v: Json)
    requires AllAccept(w, ls, v) && TypesFollow(ls, k)
    ensures ValueKeywordHolds(k, KType, v, w.o)
  {
    if k.type_.Some? {
      KindsAreAll(KindOf(v));
      var i :| 0 <= i < |Kinds| && Kinds[i] == KindOf(v);
      if KindOut(ls, Kinds[i]) { KindOutExcludes(w, ls, Kinds[i], v); }
      ListedHolds(k.type_.value, v);
    }
  }

  lemma ValuesSound(w: World, ls: seq<Item>, values: seq<Json>, v: Json)
    requires AllAccept(w, ls, v) && ValuesFollow(ls, values)
    ensures v in values
  {
    var kind := KindOf(v);
    KindsAreAll(kind);
    var n :| 0 <= n < |Kinds| && Kinds[n] == kind;
    assert KindWithin(ls, kind, values);
    if KindOut(ls, kind) {
      KindOutExcludes(w, ls, kind, v);
    } else if kind.NullKind? && Null in values {
    } else if kind.BoolKind? && Bool(false) in values && Bool(true) in values {
      assert v == Bool(v.b);
    } else {
      var i :| && 0 <= i < |ls| && (
        || (K(ls[i]).const_.Some? && K(ls[i]).const_.value in values)
        || (K(ls[i]).enum.Some? && forall j | 0 <= j < |K(ls[i]).enum.value| ::
              KindOf(K(ls[i]).enum.value[j]) == kind ==> K(ls[i]).enum.value[j] in values));
      SaysValues(w, ls[i], v);
    }
  }

  lemma StringsSound(w: World, ls: seq<Item>, k: Keywords, v: Json)
    requires AllAccept(w, ls, v) && StringsFollow(ls, k)
    ensures ValueKeywordHolds(k, KFormat, v, w.o) && ValueKeywordHolds(k, KPattern, v, w.o)
    ensures ValueKeywordHolds(k, KMinLength, v, w.o) && ValueKeywordHolds(k, KMaxLength, v, w.o)
  {
    forall i | 0 <= i < |ls| ensures ValueKeywordsHold(K(ls[i]), v, w.o) { SaysValues(w, ls[i], v); }
  }

  lemma NumbersSound(w: World, ls: seq<Item>, k: Keywords, v: Json)
    requires AllAccept(w, ls, v) && NumbersFollow(ls, k)
    ensures ValueKeywordHolds(k, KMinimum, v, w.o) && ValueKeywordHolds(k, KExclusiveMinimum, v, w.o)
    ensures ValueKeywordHolds(k, KMaximum, v, w.o) && ValueKeywordHolds(k, KExclusiveMaximum, v, w.o)
  {
    if v.Num? {
      var integers := KindOut(ls, FractionKind);
      if integers { KindOutExcludes(w, ls, FractionKind, v); }
      if k.minimum.Some? {
        var i :| 0 <= i < |ls| && MinimumFollows(K(ls[i]), k.minimum.value, integers);
        SaysValues(w, ls[i], v);
        if integers { IntegerBounds(K(ls[i]), v, w.o); }
      }
      if k.exclusiveMinimum.Some? {
        var i :| 0 <= i < |ls| && AboveFollows(K(ls[i]), k.exclusiveMinimum.value, integers);
        SaysValues(w, ls[i], v);
        if integers { IntegerBounds(K(ls[i]), v, w.o); }
      }
      if k.maximum.Some? {
        var i :| 0 <= i < |ls| && MaximumFollows(K(ls[i]), k.maximum.value, integers);
        SaysValues(w, ls[i], v);
        if integers { IntegerBounds(K(ls[i]), v, w.o); }
      }
      if k.exclusiveMaximum.Some? {
        var i :| 0 <= i < |ls| && BelowFollows(K(ls[i]), k.exclusiveMaximum.value, integers);
        SaysValues(w, ls[i], v);
        if integers { IntegerBounds(K(ls[i]), v, w.o); }
      }
    }
  }

  lemma AtMostItemsSound(w: World, ls: seq<Item>, n: int, v: Json)
    requires AllAccept(w, ls, v) && v.Arr? && AtMostItems(ls, n)
    ensures |v.items| <= n
  {
    var i :| 0 <= i < |ls| && MostItems(K(ls[i])).Some? && MostItems(K(ls[i])).value <= n;
    MostItemsHolds(w, ls[i], v);
  }

  lemma AtLeastItemsSound(w: World, ls: seq<Item>, n: int, v: Json)
    requires AllAccept(w, ls, v) && v.Arr? && AtLeastItems(ls, n)
    ensures n <= |v.items|
  {
    if n > 0 {
      var i :| && 0 <= i < |ls| && (
        || (K(ls[i]).minItems.Some? && n <= K(ls[i]).minItems.value)
        || (n == 1 && K(ls[i]).contains.Some?));
      Says(w, ls[i], v);
    }
  }

  lemma LengthsSound(w: World, ls: seq<Item>, k: Keywords, v: Json)
    requires AllAccept(w, ls, v) && LengthsFollow(ls, k)
    ensures ValueKeywordHolds(k, KMinItems, v, w.o) && ValueKeywordHolds(k, KMaxItems, v, w.o) && ValueKeywordHolds(k, KUniqueItems, v, w.o)
  {
    if v.Arr? {
      if k.minItems.Some? { AtLeastItemsSound(w, ls, k.minItems.value, v); }
      if k.maxItems.Some? { AtMostItemsSound(w, ls, k.maxItems.value, v); }
      if k.uniqueItems == Some(true) {
        if AtMostItems(ls, 1) {
          AtMostItemsSound(w, ls, 1, v);
        } else {
          var i :| 0 <= i < |ls| && K(ls[i]).uniqueItems == Some(true);
          SaysValues(w, ls[i], v);
        }
      }
    }
  }

  lemma RequiredSound(w: World, ls: seq<Item>, name: string, v: Json)
    requires AllAccept(w, ls, v) && v.Obj? && RequiredBy(ls, name)
    ensures HasKey(v.members, name)
  {
    var i :| 0 <= i < |ls| && K(ls[i]).required.Some? && name in K(ls[i]).required.value;
    SaysValues(w, ls[i], v);
    var j :| 0 <= j < |K(ls[i]).required.value| && K(ls[i]).required.value[j] == name;
  }

  // An object that has every key of a set has at least as many members.
  lemma KeysNeedMembers(members: seq<(string, Json)>, names: set<string>)
    requires forall x | x in names :: HasKey(members, x)
    ensures |names| <= |members|
    decreases |members|
  {
    if names != {} {
      var any :| any in names;
      assert HasKey(members, any);
      var last := members[|members| - 1].0;
      var rest := members[..|members| - 1];
      forall x | x in names - {last} ensures HasKey(rest, x) {
        var i :| 0 <= i < |members| && members[i].0 == x;
        assert rest[i].0 == x;
      }
      KeysNeedMembers(rest, names - {last});
      assert names <= (names - {last}) + {last};
      if last in names { assert |names - {last}| == |names| - 1; } else { assert names - {last} == names; }
    }
  }

  lemma DependentSound(w: World, ls: seq<Item>, key: string, name: string, v: Json)
    requires AllAccept(w, ls, v) && v.Obj? && DependentFollows(ls, key, name) && HasKey(v.members, key)
    ensures HasKey(v.members, name)
  {
    if key == name {
    } else if RequiredBy(ls, name) {
      RequiredSound(w, ls, name, v);
    } else {
      var i :| 0 <= i < |ls| && K(ls[i]).dependentRequired.Some? && W.Depends(K(ls[i]).dependentRequired.value, key, name);
      SaysValues(w, ls[i], v);
      var entries := K(ls[i]).dependentRequired.value;
      var e :| 0 <= e < |entries| && entries[e].0 == key && name in entries[e].1;
      var j :| 0 <= j < |entries[e].1| && entries[e].1[j] == name;
    }
  }

  lemma NamesSound(w: World, ls: seq<Item>, k: Keywords, v: Json)
    requires AllAccept(w, ls, v) && NamesFollow(ls, k)
    ensures ValueKeywordHolds(k, KMinProperties, v, w.o) && ValueKeywordHolds(k, KMaxProperties, v, w.o)
    ensures ValueKeywordHolds(k, KRequired, v, w.o) && ValueKeywordHolds(k, KDependentRequired, v, w.o)
  {
    if v.Obj? {
      if k.minProperties.Some? && k.minProperties.value > 0 {
        var i :| && 0 <= i < |ls| && (
          || W.LowerCountOk(K(ls[i]).minProperties, k.minProperties)
          || (K(ls[i]).required.Some? && k.minProperties.value <= |NameSet(K(ls[i]).required.value)|));
        SaysValues(w, ls[i], v);
        if !W.LowerCountOk(K(ls[i]).minProperties, k.minProperties) {
          RequiredNeedMembers(w, ls[i], v);
        }
      }
      if k.maxProperties.Some? && NoMembers(ls) {
        NoMembersSound(w, ls, v);
      }
      if k.maxProperties.Some? && !(k.maxProperties.value >= 0 && NoMembers(ls)) {
        var i :| 0 <= i < |ls| && W.UpperCountOk(K(ls[i]).maxProperties, k.maxProperties);
        SaysValues(w, ls[i], v);
      }
      if k.required.Some? {
        forall j | 0 <= j < |k.required.value| ensures HasKey(v.members, k.required.value[j]) {
          RequiredSound(w, ls, k.required.value[j], v);
        }
      }
      if k.dependentRequired.Some? {
        var entries := k.dependentRequired.value;
        forall d, j | 0 <= d < |entries| && 0 <= j < |entries[d].1| && HasKey(v.members, entries[d].0)
          ensures HasKey(v.members, entries[d].1[j])
        {
          DependentSound(w, ls, entries[d].0, entries[d].1[j], v);
        }
      }
    }
  }

  lemma PlainSound(w: World, ls: seq<Item>, k: Keywords, v: Json)
    requires AllAccept(w, ls, v) && PlainFollows(ls, k)
    ensures ValueKeywordsHold(k, v, w.o)
  {
    TypesSound(w, ls, k, v);
    if k.enum.Some? { ValuesSound(w, ls, k.enum.value, v); }
    if k.const_.Some? { ValuesSound(w, ls, [k.const_.value], v); }
    if StringsFollow(ls, k) { StringsSound(w, ls, k, v); } else { KindOutExcludes(w, ls, StringKind, v); }
    if NumbersFollow(ls, k) { NumbersSound(w, ls, k, v); }
    else { KindOutExcludes(w, ls, IntegerKind, v); KindOutExcludes(w, ls, FractionKind, v); }
    if LengthsFollow(ls, k) { LengthsSound(w, ls, k, v); } else { KindOutExcludes(w, ls, ArrayKind, v); }
    if NamesFollow(ls, k) { NamesSound(w, ls, k, v); } else { KindOutExcludes(w, ls, ObjectKind, v); }
    ValueKeywordsHoldByKeyword(k, v, w.o);
  }

  // ---------------------------------------------------------------------
  // Arrays
  // ---------------------------------------------------------------------

  lemma ElementSound(w: World, ls: seq<Item>, i: nat, v: Json)
    requires AllAccept(w, ls, v) && v.Arr? && i < |v.items|
    ensures AllAccept(w, Element(ls, i), v.items[i])
  {
    var lists := seq(|ls|, j requires 0 <= j < |ls| => ElementOf(ls[j], i));
    forall j | 0 <= j < |lists| ensures AllAccept(w, lists[j], v.items[i]) {
      assert Accepts(w, ls[j], v);
      Says(w, ls[j], v);
    }
    AllAcceptConcat(w, lists, v.items[i]);
  }

  lemma AnyElementSound(w: World, ls: seq<Item>, i: nat, v: Json)
    requires AllAccept(w, ls, v) && v.Arr? && i < |v.items|
    ensures AllAccept(w, AnyElement(ls), v.items[i])
  {
    var lists := seq(|ls|, j requires 0 <= j < |ls| => if PrefixLength(K(ls[j])) == 0 then ElementOf(ls[j], 0) else []);
    forall j | 0 <= j < |lists| ensures AllAccept(w, lists[j], v.items[i]) {
      assert Accepts(w, ls[j], v);
      Says(w, ls[j], v);
    }
    AllAcceptConcat(w, lists, v.items[i]);
  }

  lemma BeyondSound(w: World, ls: seq<Item>, i: nat, v: Json)
    requires AllAccept(w, ls, v) && v.Arr? && Beyond(ls, i)
    ensures |v.items| <= i
  {
    var j :| 0 <= j < |ls| && MostItems(K(ls[j])).Some? && MostItems(K(ls[j])).value <= i;
    MostItemsHolds(w, ls[j], v);
  }

  lemma LongestIsLongest(ls: seq<Item>, n: nat, j: nat)
    requires j < n <= |ls|
    ensures PrefixLength(K(ls[j])) <= LongestOf(ls, n)
  {
    if j < n - 1 { LongestIsLongest(ls, n - 1, j); }
  }

  // Past every prefix, the same is known of each element.
  lemma ElementsPastPrefixes(ls: seq<Item>, i: nat, j: nat)
    requires Longest(ls) <= i <= j
    ensures Element(ls, i) == Element(ls, j)
  {
    var at := seq(|ls|, n requires 0 <= n < |ls| => ElementOf(ls[n], i));
    var past := seq(|ls|, n requires 0 <= n < |ls| => ElementOf(ls[n], j));
    forall n | 0 <= n < |ls| ensures at[n] == past[n] {
      LongestIsLongest(ls, |ls|, n);
    }
    assert at == past;
  }

  lemma ElementGoalSound(w: World, ls: seq<Item>, at: nat, i: nat, right: Item, v: Json)
    requires AllAccept(w, ls, v) && v.Arr? && i < |v.items| && Fits(w, right)
    requires at == i || Longest(ls) <= at <= i
    requires Means(w, ElementGoal(ls, at, right), v)
    ensures Accepts(w, right, v.items[i])
  {
    PartsAreSmaller(v);
    if !right.schema.True? {
      if Beyond(ls, at) { BeyondSound(w, ls, at, v); }
      if at != i { ElementsPastPrefixes(ls, at, i); }
      ElementSound(w, ls, i, v);
      assert Follows(w, Element(ls, i), right, v.items[i]);
    }
  }

  lemma PrefixGoalSound(w: World, ls: seq<Item>, t: Item, v: Json, i: nat)
    requires AllAccept(w, ls, v) && Fits(w, t) && v.Arr? && Means(w, PrefixGoal(ls, t), v)
    requires K(t).prefixItems.Schemas? && i < |K(t).prefixItems.value| && i < |v.items|
    ensures Accepts(w, Item(t.left, K(t).prefixItems.value[i]), v.items[i])
  {
    ChildrenFit(w, t);
    var g := PrefixGoal(ls, t);
    assert Means(w, g.goals[i], v);
    ElementGoalSound(w, ls, i, i, Item(t.left, K(t).prefixItems.value[i]), v);
  }

  lemma ItemsGoalSound(w: World, ls: seq<Item>, t: Item, v: Json, i: nat)
    requires AllAccept(w, ls, v) && Fits(w, t) && v.Arr? && Means(w, ItemsGoal(ls, t), v)
    requires K(t).items.Some? && PrefixLength(K(t)) <= i < |v.items|
    ensures Accepts(w, Item(t.left, K(t).items.value), v.items[i])
  {
    ChildrenFit(w, t);
    var g := ItemsGoal(ls, t);
    var start := PrefixLength(K(t));
    var stop := if Longest(ls) < start then start else Longest(ls);
    var at := if i < stop then i else stop;
    assert Means(w, g.goals[at - start], v);
    assert g.goals[at - start] == ElementGoal(ls, start + (at - start), Item(t.left, K(t).items.value));
    ElementGoalSound(w, ls, at, i, Item(t.left, K(t).items.value), v);
  }

  lemma WitnessesSound(w: World, ls: seq<Item>, right: Item, v: Json)
    requires AllAccept(w, ls, v) && v.Arr? && Fits(w, right) && Means(w, Any(Witnesses(ls, right)), v)
    ensures exists i | 0 <= i < |v.items| :: Accepts(w, right, v.items[i])
  {
    PartsAreSmaller(v);
    var goals := Witnesses(ls, right);
    var n :| 0 <= n < |goals| && Means(w, goals[n], v);
    if n < |ls| {
      var it := ls[n];
      assert Accepts(w, it, v) && K(it).contains.Some?;
      Says(w, it, v);
      var i :| 0 <= i < |v.items| && Accepts(w, Item(it.left, K(it).contains.value), v.items[i]);
      AnyElementSound(w, ls, i, v);
      assert Follows(w, [Item(it.left, K(it).contains.value)] + AnyElement(ls), right, v.items[i]);
    } else {
      var i := n - |ls|;
      assert AtLeastItems(ls, i + 1) && goals[n] == Part(Element(ls, i), right);
      AtLeastItemsSound(w, ls, i + 1, v);
      ElementSound(w, ls, i, v);
      assert Follows(w, Element(ls, i), right, v.items[i]);
    }
  }

  lemma ArraysSound(w: World, ls: seq<Item>, t: Item, v: Json)
    requires AllAccept(w, ls, v) && Fits(w, t) && Means(w, ArraysGoal(ls, t), v)
    ensures ArrayFacts(w, t.left, K(t), v)
  {
    if v.Arr? {
      if KindOut(ls, ArrayKind) { KindOutExcludes(w, ls, ArrayKind, v); }
      var k := K(t);
      var g := ArraysGoal(ls, t);
      assert Means(w, g.goals[0], v) && Means(w, g.goals[1], v) && Means(w, g.goals[2], v);
      if k.prefixItems.Schemas? {
        forall i | 0 <= i < |k.prefixItems.value| && i < |v.items| ensures Accepts(w, Item(t.left, k.prefixItems.value[i]), v.items[i]) {
          PrefixGoalSound(w, ls, t, v, i);
        }
      }
      if k.items.Some? {
        forall i | PrefixLength(k) <= i < |v.items| ensures Accepts(w, Item(t.left, k.items.value), v.items[i]) {
          ItemsGoalSound(w, ls, t, v, i);
        }
      }
      if k.contains.Some? {
        ChildrenFit(w, t);
        WitnessesSound(w, ls, Item(t.left, k.contains.value), v);
      }
    }
  }

  // ---------------------------------------------------------------------
  // Objects
  // ---------------------------------------------------------------------

  // What `key`, `yes` and `no` claim is true of the name.
  ghost predicate KeyIs(o: Oracles, it: Item, key: Key, yes: seq<Pattern>, no: seq<Pattern>, name: string)
  {
    && (if key.Named? then name == key.name else !NamedByProperties(K(it), name))
    && (forall p | p in yes :: Matches(o, p, name))
    && (forall p | p in no :: !Matches(o, p, name))
  }

  ghost predicate MemberOf(v: Json, m: nat, name: string) { v.Obj? && m < |v.members| && v.members[m].0 == name }

  lemma PickedAccept<X>(w: World, l: bool, entries: seq<(X, Schema)>, keys: seq<X>, u: Json)
    requires forall i | 0 <= i < |entries| && entries[i].0 in keys :: Accepts(w, Item(l, entries[i].1), u)
    ensures AllAccept(w, Items(l, Pick(entries, keys)), u)
  {
    var found := Pick(entries, keys);
    forall x | x in Items(l, found) ensures Accepts(w, x, u) {
      var n :| 0 <= n < |found| && Items(l, found)[n] == x;
      InPick(entries, keys, |entries|, found[n]);
    }
  }

  lemma AdditionalSays(w: World, it: Item, name: string, v: Json, m: nat)
    requires Accepts(w, it, v) && MemberOf(v, m, name) && IsAdditional(K(it), name, w.o)
    ensures AllAccept(w, Additional(it), v.members[m].1)
  {
    Says(w, it, v);
  }

  lemma CertainOfSound(w: World, it: Item, key: Key, yes: seq<Pattern>, no: seq<Pattern>, name: string, v: Json, m: nat)
    requires Accepts(w, it, v) && MemberOf(v, m, name) && KeyIs(w.o, it, key, yes, no, name)
    ensures AllAccept(w, CertainOf(it, key, yes, no), v.members[m].1)
  {
    var k, u, l := K(it), v.members[m].1, it.left;
    Says(w, it, v);
    if key.Named? {
      forall i | 0 <= i < |W.Entries(k.properties)| && W.Entries(k.properties)[i].0 in [key.name]
        ensures Accepts(w, Item(l, W.Entries(k.properties)[i].1), u)
      {
        assert v.members[m].0 == k.properties.value[i].0;
      }
      PickedAccept(w, l, W.Entries(k.properties), [key.name], u);
    }
    var entries := W.PatternEntries(k.patternProperties);
    forall i | 0 <= i < |entries| && entries[i].0 in yes ensures Accepts(w, Item(l, entries[i].1), u) {
      assert Matches(w.o, k.patternProperties.value[i].0, v.members[m].0);
    }
    PickedAccept(w, l, entries, yes, u);
    if !KeyNamed(k, key) && PatternsWithin(k, no) {
      assert !MatchedByPatternProperties(k, name, w.o);
      AdditionalSays(w, it, name, v, m);
    }
  }

  lemma CertainSound(w: World, ls: seq<Item>, key: Key, yes: seq<Pattern>, no: seq<Pattern>, name: string, v: Json, m: nat)
    requires AllAccept(w, ls, v) && MemberOf(v, m, name) && forall it | it in ls :: KeyIs(w.o, it, key, yes, no, name)
    ensures AllAccept(w, Certain(ls, key, yes, no), v.members[m].1)
  {
    var lists := seq(|ls|, j requires 0 <= j < |ls| => CertainOf(ls[j], key, yes, no));
    forall j | 0 <= j < |lists| ensures AllAccept(w, lists[j], v.members[m].1) {
      assert ls[j] in ls;
      CertainOfSound(w, ls[j], key, yes, no, name, v, m);
    }
    AllAcceptConcat(w, lists, v.members[m].1);
  }

  lemma CasesSound(w: World, it: Item, certain: seq<Item>, key: Key, yes: seq<Pattern>, no: seq<Pattern>, right: Item, name: string, v: Json, m: nat)
    requires Accepts(w, it, v) && MemberOf(v, m, name) && KeyIs(w.o, it, key, yes, no, name)
    requires AllAccept(w, certain, v.members[m].1) && Fits(w, right) && Means(w, CasesOf(it, certain, key, no, right), v)
    ensures Accepts(w, right, v.members[m].1)
  {
    PartsAreSmaller(v);
    var k, u := K(it), v.members[m].1;
    var entries := W.PatternEntries(k.patternProperties);
    var g := CasesOf(it, certain, key, no, right);
    Says(w, it, v);
    if q :| 0 <= q < |entries| && Matches(w.o, entries[q].0, name) {
      assert entries[q].0 !in no;
      assert Means(w, g.goals[q + 1], v);
      assert g.goals[q + 1] == Part(certain + [Item(it.left, entries[q].1)], right);
      assert Accepts(w, Item(it.left, k.patternProperties.value[q].1), v.members[m].1);
      assert Follows(w, certain + [Item(it.left, entries[q].1)], right, u);
    } else {
      assert !MatchedByPatternProperties(k, name, w.o) by {
        if MatchedByPatternProperties(k, name, w.o) {
          var p :| 0 <= p < |k.patternProperties.value| && Matches(w.o, k.patternProperties.value[p].0, name);
          assert Matches(w.o, entries[p].0, name);
        }
      }
      AdditionalSays(w, it, name, v, m);
      assert Means(w, g.goals[0], v);
      assert Follows(w, certain + Additional(it), right, u);
    }
  }

  lemma MemberGoalSound(w: World, ls: seq<Item>, key: Key, yes: seq<Pattern>, no: seq<Pattern>, right: Item, name: string, v: Json, m: nat)
    requires AllAccept(w, ls, v) && MemberOf(v, m, name) && forall it | it in ls :: KeyIs(w.o, it, key, yes, no, name)
    requires Fits(w, right) && Means(w, MemberGoal(ls, key, yes, no, right), v)
    ensures Accepts(w, right, v.members[m].1)
  {
    if !right.schema.True? {
      PartsAreSmaller(v);
      var certain := Certain(ls, key, yes, no);
      CertainSound(w, ls, key, yes, no, name, v, m);
      var goals := MemberGoal(ls, key, yes, no, right).goals;
      var n :| 0 <= n < |goals| && Means(w, goals[n], v);
      if n == 0 {
        assert Follows(w, certain, right, v.members[m].1);
      } else {
        assert goals[n] == CasesOf(ls[n - 1], certain, key, no, right);
        assert ls[n - 1] in ls;
        CasesSound(w, ls[n - 1], certain, key, yes, no, right, name, v, m);
      }
    }
  }

  lemma KeysOfHasEvery(ls: seq<Item>, j: nat, name: string)
    requires j < |ls| && NamedByProperties(K(ls[j]), name)
    ensures name in KeysOf(ls)
  {
    var lists := seq(|ls|, n requires 0 <= n < |ls| => Names(W.Entries(K(ls[n]).properties)));
    var p :| 0 <= p < |K(ls[j]).properties.value| && K(ls[j]).properties.value[p].0 == name;
    assert lists[j][p] == name;
    FlattenHolds(lists, |lists|, j);
  }

  lemma EveryKeySound(w: World, ls: seq<Item>, k: Keywords, skipNamed: bool, yes: seq<Pattern>, no: seq<Pattern>, right: Item, name: string, v: Json, m: nat)
    requires AllAccept(w, ls, v) && MemberOf(v, m, name) && Fits(w, right)
    requires Means(w, EveryKey(ls, k, skipNamed, yes, no, right), v)
    requires skipNamed ==> !NamedByProperties(k, name)
    requires (forall p | p in yes :: Matches(w.o, p, name)) && (forall p | p in no :: !Matches(w.o, p, name))
    ensures Accepts(w, right, v.members[m].1)
  {
    var keys := KeysOf(ls);
    var goals := EveryKey(ls, k, skipNamed, yes, no, right).goals;
    if i :| 0 <= i < |ls| && NamedByProperties(K(ls[i]), name) {
      KeysOfHasEvery(ls, i, name);
      var j :| 0 <= j < |keys| && keys[j] == name;
      assert Means(w, goals[j + 1], v);
      assert goals[j + 1] == MemberGoal(ls, Named(name), yes, no, right);
      MemberGoalSound(w, ls, Named(name), yes, no, right, name, v, m);
    } else {
      assert Means(w, goals[0], v);
      MemberGoalSound(w, ls, Unnamed, yes, no, right, name, v, m);
    }
  }

  lemma PropertiesSound(w: World, ls: seq<Item>, t: Item, v: Json)
    requires AllAccept(w, ls, v) && Fits(w, t) && v.Obj? && Means(w, PropertiesGoal(ls, t), v)
    ensures PropertiesFact(w, t.left, K(t), v)
  {
    var k := K(t);
    ChildrenFit(w, t);
    if k.properties.Properties? {
      var goals := PropertiesGoal(ls, t).goals;
      forall m, p | 0 <= m < |v.members| && 0 <= p < |k.properties.value| && v.members[m].0 == k.properties.value[p].0
        ensures Accepts(w, Item(t.left, k.properties.value[p].1), v.members[m].1)
      {
        assert Means(w, goals[p], v);
        var name := k.properties.value[p].0;
        MemberGoalSound(w, ls, Named(name), [], [], Item(t.left, k.properties.value[p].1), name, v, m);
      }
    }
  }

  lemma PatternsSound(w: World, ls: seq<Item>, t: Item, v: Json)
    requires AllAccept(w, ls, v) && Fits(w, t) && v.Obj? && Means(w, PatternsGoal(ls, t), v)
    ensures PatternsFact(w, t.left, K(t), v)
  {
    var k := K(t);
    ChildrenFit(w, t);
    if k.patternProperties.Patterns? {
      var goals := PatternsGoal(ls, t).goals;
      forall m, p | 0 <= m < |v.members| && 0 <= p < |k.patternProperties.value| && Matches(w.o, k.patternProperties.value[p].0, v.members[m].0)
        ensures Accepts(w, Item(t.left, k.patternProperties.value[p].1), v.members[m].1)
      {
        assert Means(w, goals[p], v);
        EveryKeySound(w, ls, k, false, [k.patternProperties.value[p].0], [], Item(t.left, k.patternProperties.value[p].1), v.members[m].0, v, m);
      }
    }
  }

  lemma AdditionalSound(w: World, ls: seq<Item>, t: Item, v: Json)
    requires AllAccept(w, ls, v) && Fits(w, t) && v.Obj? && Means(w, AdditionalGoal(ls, t), v)
    ensures AdditionalFact(w, t.left, K(t), v)
  {
    var k := K(t);
    ChildrenFit(w, t);
    if k.additionalProperties.Some? && !k.additionalProperties.value.True? {
      forall m | 0 <= m < |v.members| && IsAdditional(k, v.members[m].0, w.o)
        ensures Accepts(w, Item(t.left, k.additionalProperties.value), v.members[m].1)
      {
        forall p | p in PatternsOf(k) ensures !Matches(w.o, p, v.members[m].0) {
          var q :| 0 <= q < |PatternsOf(k)| && PatternsOf(k)[q] == p;
          assert k.patternProperties.value[q].0 == p;
        }
        EveryKeySound(w, ls, k, true, [], PatternsOf(k), Item(t.left, k.additionalProperties.value), v.members[m].0, v, m);
      }
    }
  }

  lemma PlainItemFits(w: World, l: bool, s: Schema)
    requires Guarded(Doc(w, l)) && Refs(s, false) == {}
    ensures Fits(w, Item(l, s))
  {
    ResolvingIsEvaluable(Doc(w, l), s);
  }

  lemma OfTypeSound(w: World, name: string, v: Json)
    requires Guarded(w.a)
    ensures Accepts(w, OfType(name), v) <==> HasType(v, name)
  {
    assert Refs(OfType(name).schema, false) == {};
    PlainItemFits(w, true, OfType(name).schema);
    if HasType(v, name) {
      assert HasType(v, K(OfType(name)).type_.value[0]);
      Said(w, OfType(name), v);
    } else if Accepts(w, OfType(name), v) {
      SaysValues(w, OfType(name), v);
    }
  }

  lemma ConstantSound(w: World, v: Json)
    requires Guarded(w.a)
    ensures Accepts(w, Constant(v), v)
  {
    assert Refs(Constant(v).schema, false) == {};
    PlainItemFits(w, true, Constant(v).schema);
    Said(w, Constant(v), v);
  }

  lemma KeyItemsSound(w: World, ls: seq<Item>, v: Json, m: nat)
    requires Guarded(w.a) && AllAccept(w, ls, v) && v.Obj? && m < |v.members|
    ensures AllAccept(w, KeyItems(ls), Str(v.members[m].0))
  {
    var key := Str(v.members[m].0);
    var lists := seq(|ls|, j requires 0 <= j < |ls| =>
                       if K(ls[j]).propertyNames.Some? then [Item(ls[j].left, K(ls[j]).propertyNames.value)] else []);
    forall j | 0 <= j < |lists| ensures AllAccept(w, lists[j], key) {
      assert Accepts(w, ls[j], v);
      Says(w, ls[j], v);
    }
    AllAcceptConcat(w, lists, key);
    OfTypeSound(w, "string", key);
  }

  lemma PropertyNamesSound(w: World, ls: seq<Item>, t: Item, v: Json)
    requires Guarded(w.a) && AllAccept(w, ls, v) && Fits(w, t) && v.Obj? && Means(w, PropertyNamesGoal(ls, t), v)
    ensures KeysFact(w, t.left, K(t), v)
  {
    var k := K(t);
    ChildrenFit(w, t);
    if k.propertyNames.Some? {
      var right := Item(t.left, k.propertyNames.value);
      var goals := PropertyNamesGoal(ls, t).goals;
      var n :| 0 <= n < |goals| && Means(w, goals[n], v);
      forall m | 0 <= m < |v.members| ensures Accepts(w, right, Str(v.members[m].0)) {
        var key := Str(v.members[m].0);
        KeyIsSmaller(v, m);
        KeyItemsSound(w, ls, v, m);
        if n == 0 {
          assert Follows(w, KeyItems(ls), right, key);
        } else {
          var it := ls[n - 1];
          assert it in ls && Closed(K(it)) && goals[n] == NamesGoal(ls, K(it), right);
          ClosedNames(w, it, v, m);
          var p :| 0 <= p < |K(it).properties.value| && K(it).properties.value[p].0 == v.members[m].0;
          assert Means(w, NamesGoal(ls, K(it), right).goals[p], v);
          ConstantSound(w, key);
          assert Follows(w, KeyItems(ls) + [Constant(key)], right, key);
        }
      }
    }
  }

  lemma ClosedNames(w: World, it: Item, v: Json, m: nat)
    requires Accepts(w, it, v) && Closed(K(it)) && v.Obj? && m < |v.members|
    ensures NamedByProperties(K(it), v.members[m].0)
  {
    Says(w, it, v);
    if !NamedByProperties(K(it), v.members[m].0) {
      assert IsAdditional(K(it), v.members[m].0, w.o);
      assert Accepts(w, Item(it.left, False), v.members[m].1);
    }
  }

  lemma NoMembersSound(w: World, ls: seq<Item>, v: Json)
    requires AllAccept(w, ls, v) && v.Obj? && NoMembers(ls)
    ensures |v.members| == 0
  {
    var i :| 0 <= i < |ls| && (
      || (K(ls[i]).maxProperties.Some? && K(ls[i]).maxProperties.value <= 0)
      || (Closed(K(ls[i])) && (K(ls[i]).properties.NoProperties? || |K(ls[i]).properties.value| == 0)));
    assert ls[i] in ls;
    SaysValues(w, ls[i], v);
    if |v.members| > 0 && Closed(K(ls[i])) { ClosedNames(w, ls[i], v, 0); }
  }

  lemma ObjectsSound(w: World, ls: seq<Item>, t: Item, v: Json)
    requires Guarded(w.a) && AllAccept(w, ls, v) && Fits(w, t) && Means(w, ObjectsGoal(ls, t), v)
    ensures ObjectFacts(w, t.left, K(t), v)
  {
    if v.Obj? {
      if KindOut(ls, ObjectKind) { KindOutExcludes(w, ls, ObjectKind, v); }
      if NoMembers(ls) {
        NoMembersSound(w, ls, v);
      } else {
        var g := ObjectsGoal(ls, t);
        assert Means(w, g.goals[0], v) && Means(w, g.goals[1], v) && Means(w, g.goals[2], v) && Means(w, g.goals[3], v);
        PropertiesSound(w, ls, t, v);
        PatternsSound(w, ls, t, v);
        AdditionalSound(w, ls, t, v);
        PropertyNamesSound(w, ls, t, v);
      }
    }
  }

  // ---------------------------------------------------------------------
  // Items made from others
  // ---------------------------------------------------------------------

  lemma NothingAcceptsNothing(w: World, ls: seq<Item>, v: Json)
    requires Guarded(w.a) && Follows(w, ls, Nothing, v)
    ensures !AllAccept(w, ls, v)
  {
    assert Refs(False, false) == {};
    PlainItemFits(w, true, False);
  }

  lemma NegatedSound(w: World, l: bool, s: Schema, v: Json)
    requires Fits(w, Item(l, s)) && !Accepts(w, Item(l, s), v)
    ensures Accepts(w, Negated(l, s), v)
  {
    var it := Negated(l, s);
    assert Refs(it.schema, false) == Refs(s, false);
    ResolvingIsEvaluable(Doc(w, l), it.schema);
    Said(w, it, v);
  }

  // `k2` is `k` without some of the keywords that look at the same value, or
  // without its `enum`.
  ghost predicate Drops(k2: Keywords, k: Keywords)
  {
    && k2 == k.(ref := k2.ref, allOf := k2.allOf, anyOf := k2.anyOf, oneOf := k2.oneOf, not := k2.not,
                if_ := k2.if_, then_ := k2.then_, else_ := k2.else_, enum := k2.enum)
    && (k2.ref.None? || k2.ref == k.ref) && (k2.allOf.NoSchemas? || k2.allOf == k.allOf)
    && (k2.anyOf.NoSchemas? || k2.anyOf == k.anyOf) && (k2.oneOf.NoSchemas? || k2.oneOf == k.oneOf)
    && (k2.not.None? || k2.not == k.not) && (k2.if_.None? || k2.if_ == k.if_)
    && (k2.then_.None? || k2.then_ == k.then_) && (k2.else_.None? || k2.else_ == k.else_)
    && (k2.enum.None? || k2.enum == k.enum)
  }

  lemma FewerRefs(k2: Keywords, k: Keywords)
    requires Drops(k2, k)
    ensures Refs(Node(k2), false) <= Refs(Node(k), false)
  {
    var s, s2 := Node(k), Node(k2);
    SameValueChildRefs(s, false);
    PartChildRefs(s);
    forall name | name in Refs(s2, false) ensures name in Refs(s, false) {
      OwnRef(s2, name);
    }
  }

  // Where a reference of a schema object comes from.
  lemma OwnRef(s: Schema, name: string)
    requires s.Node? && name in Refs(s, false)
    ensures var k := s.keywords;
      || (k.ref.Some? && name == k.ref.value)
      || (k.anyOf.Schemas? && exists i | 0 <= i < |k.anyOf.value| :: name in Refs(k.anyOf.value[i], false))
      || (k.oneOf.Schemas? && exists i | 0 <= i < |k.oneOf.value| :: name in Refs(k.oneOf.value[i], false))
      || (k.allOf.Schemas? && exists i | 0 <= i < |k.allOf.value| :: name in Refs(k.allOf.value[i], false))
      || (k.not.Some? && name in Refs(k.not.value, false))
      || (k.if_.Some? && name in Refs(k.if_.value, false))
      || (k.then_.Some? && name in Refs(k.then_.value, false))
      || (k.else_.Some? && name in Refs(k.else_.value, false))
      || (k.propertyNames.Some? && name in Refs(k.propertyNames.value, false))
      || (k.properties.Properties? && exists i | 0 <= i < |k.properties.value| :: name in Refs(k.properties.value[i].1, false))
      || (k.patternProperties.Patterns? && exists i | 0 <= i < |k.patternProperties.value| :: name in Refs(k.patternProperties.value[i].1, false))
      || (k.additionalProperties.Some? && name in Refs(k.additionalProperties.value, false))
      || (k.items.Some? && name in Refs(k.items.value, false))
      || (k.prefixItems.Schemas? && exists i | 0 <= i < |k.prefixItems.value| :: name in Refs(k.prefixItems.value[i], false))
      || (k.contains.Some? && name in Refs(k.contains.value, false))
  {
  }

  lemma FitsWithFewerRefs(w: World, l: bool, s: Schema, s2: Schema)
    requires Fits(w, Item(l, s)) && Refs(s2, false) <= Refs(s, false)
    ensures Fits(w, Item(l, s2))
  {
    ResolvingIsEvaluable(Doc(w, l), s2);
  }

  lemma DropSound(w: World, it: Item, k2: Keywords, v: Json)
    requires Accepts(w, it, v) && it.schema.Node? && Drops(k2, K(it))
    ensures Accepts(w, Item(it.left, Node(k2)), v)
  {
    Says(w, it, v);
    FewerRefs(k2, K(it));
    FitsWithFewerRefs(w, it.left, it.schema, Node(k2));
    ValueKeywordsHoldByKeyword(K(it), v, w.o);
    ValueKeywordsHoldByKeyword(k2, v, w.o);
    Said(w, Item(it.left, Node(k2)), v);
  }

  // ---------------------------------------------------------------------
  // The keywords of the right side that look at the same value
  // ---------------------------------------------------------------------

  // What a question about a schema on the right has in hand.
  ghost predicate AskedOf(w: World, ls: seq<Item>, t: Item, v: Json)
  {
    Guarded(w.a) && Guarded(w.b) && AllAccept(w, ls, v) && Fits(w, t) && t.schema.Node?
  }

  lemma RefSound(w: World, ls: seq<Item>, t: Item, v: Json)
    requires AskedOf(w, ls, t, v) && Means(w, RefGoal(w.a, w.b, ls, t), v)
    ensures RefFact(w, t.left, K(t), v)
  {
    ChildrenFit(w, t);
  }

  lemma AllOfSound(w: World, ls: seq<Item>, t: Item, v: Json)
    requires AskedOf(w, ls, t, v) && Means(w, AllOfGoal(ls, t), v)
    ensures AllOfFact(w, t.left, K(t), v)
  {
    ChildrenFit(w, t);
    if K(t).allOf.Schemas? {
      var goals := AllOfGoal(ls, t).goals;
      forall i | 0 <= i < |K(t).allOf.value| ensures Accepts(w, Item(t.left, K(t).allOf.value[i]), v) {
        assert Means(w, goals[i], v);
      }
    }
  }

  lemma NotSound(w: World, ls: seq<Item>, t: Item, v: Json)
    requires AskedOf(w, ls, t, v) && Means(w, NotGoal(ls, t), v)
    ensures NotFact(w, t.left, K(t), v)
  {
    if K(t).not.Some? {
      NothingAcceptsNothing(w, ls + [Item(t.left, K(t).not.value)], v);
    }
  }

  lemma ThenSound(w: World, ls: seq<Item>, t: Item, v: Json)
    requires AskedOf(w, ls, t, v) && Means(w, ThenGoal(ls, t), v)
    ensures ThenFact(w, t.left, K(t), v)
  {
    ChildrenFit(w, t);
  }

  lemma ElseSound(w: World, ls: seq<Item>, t: Item, v: Json)
    requires AskedOf(w, ls, t, v) && Means(w, ElseGoal(ls, t), v)
    ensures ElseFact(w, t.left, K(t), v)
  {
    ChildrenFit(w, t);
    var k := K(t);
    if k.if_.Some? && k.else_.Some? && !Accepts(w, Item(t.left, k.if_.value), v) {
      NegatedSound(w, t.left, k.if_.value, v);
      assert AllAccept(w, ls + [Negated(t.left, k.if_.value)], v);
    }
  }

  lemma SomeBranchSound(w: World, ls: seq<Item>, l: bool, branches: seq<Schema>, v: Json)
    requires AllAccept(w, ls, v) && forall i | 0 <= i < |branches| :: Fits(w, Item(l, branches[i]))
    requires Means(w, SomeBranch(ls, l, branches), v)
    ensures exists i | 0 <= i < |branches| :: Accepts(w, Item(l, branches[i]), v)
  {
    var goals := SomeBranch(ls, l, branches).goals;
    var i :| 0 <= i < |goals| && Means(w, goals[i], v);
    assert Accepts(w, Item(l, branches[i]), v);
  }

  lemma OneBranchSound(w: World, ls: seq<Item>, l: bool, branches: seq<Schema>, v: Json)
    requires Guarded(w.a) && AllAccept(w, ls, v) && forall i | 0 <= i < |branches| :: Fits(w, Item(l, branches[i]))
    requires Means(w, OneBranch(ls, l, branches), v)
    ensures exists i | 0 <= i < |branches| :: OnlyBranch(w, l, branches, i, v)
  {
    var goals := OneBranch(ls, l, branches).goals;
    var i :| 0 <= i < |goals| && Means(w, goals[i], v);
    var parts := goals[i].goals;
    assert Means(w, parts[0], v);
    forall j | 0 <= j < |branches| && j != i ensures !Accepts(w, Item(l, branches[j]), v) {
      assert Means(w, parts[j + 1], v);
      assert parts[j + 1] == Same(ls + [Item(l, branches[j])], Nothing, true);
      NothingAcceptsNothing(w, ls + [Item(l, branches[j])], v);
    }
    assert OnlyBranch(w, l, branches, i, v);
  }

  lemma BareSound(w: World, t: Item, v: Json)
    requires Fits(w, t) && t.schema.Node?
    ensures Fits(w, Bare(t))
    ensures Accepts(w, Bare(t), v) ==> AnyOfFact(w, t.left, K(t), v) && OneOfFact(w, t.left, K(t), v)
  {
    var k2 := K(Bare(t));
    SameValueChildRefs(t.schema, false);
    forall name | name in Refs(Bare(t).schema, false) ensures name in Refs(t.schema, false) { OwnRef(Bare(t).schema, name); }
    FitsWithFewerRefs(w, t.left, t.schema, Bare(t).schema);
    if Accepts(w, Bare(t), v) {
      Says(w, Bare(t), v);
      assert k2.anyOf == K(t).anyOf && k2.oneOf == K(t).oneOf;
      assert AnyOfFact(w, t.left, k2, v) && OneOfFact(w, t.left, k2, v);
    }
  }

  lemma ClassesAreAll(v: Json)
    ensures exists i | 0 <= i < |Classes| :: HasType(v, Classes[i])
    ensures Classes[1] == "boolean"
  {
    assert Classes[0] == "null" && Classes[1] == "boolean" && Classes[2] == "number" && Classes[3] == "string";
    assert Classes[4] == "array" && Classes[5] == "object";
  }

  lemma ClassOutExcludes(w: World, ls: seq<Item>, name: string, v: Json)
    requires AllAccept(w, ls, v) && ClassOut(ls, name)
    ensures !HasType(v, name)
  {
    if HasType(v, name) {
      TypeIsKind(v, name);
      KindsAreAll(KindOf(v));
      var i :| 0 <= i < |Kinds| && Kinds[i] == KindOf(v);
      KindOutExcludes(w, ls, Kinds[i], v);
    }
  }

  lemma ChoiceSound(w: World, ls: seq<Item>, t: Item, v: Json)
    requires AskedOf(w, ls, t, v) && Means(w, ChoiceGoal(ls, t), v)
    ensures AnyOfFact(w, t.left, K(t), v) && OneOfFact(w, t.left, K(t), v)
  {
    var k := K(t);
    if k.anyOf.Schemas? || k.oneOf.Schemas? {
      ChildrenFit(w, t);
      BareSound(w, t, v);
      ClassesAreAll(v);
      var c :| 0 <= c < |Classes| && HasType(v, Classes[c]);
      if ClassOut(ls, Classes[c]) { ClassOutExcludes(w, ls, Classes[c], v); }
      var open := seq(|Classes|, i requires 0 <= i < |Classes| => !ClassOut(ls, Classes[i]));
      var goals := ChoiceGoal(ls, t).goals;
      if exists i | 0 <= i < |open| :: open[i] && exists j | i < j < |open| :: open[j] {
        assert Means(w, goals[c], v) && goals[c] == Same(ls + [OfType(Classes[c])], Bare(t), true);
        OfTypeSound(w, Classes[c], v);
        assert AllAccept(w, ls + [OfType(Classes[c])], v);
      } else if open[1] && !(exists i | 0 <= i < |ls| :: K(ls[i]).const_.Some?) {
        assert c == 1 by { if c < 1 { assert open[c] && open[1]; } else if 1 < c { assert open[1] && open[c]; } }
        assert v.Bool?;
        assert Means(w, goals[0], v) && Means(w, goals[1], v);
        ConstantSound(w, v);
        assert AllAccept(w, ls + [Constant(v)], v);
        assert v == Bool(false) || v == Bool(true);
      } else {
        assert Means(w, goals[0], v) && Means(w, goals[1], v);
        if k.anyOf.Schemas? { SomeBranchSound(w, ls, t.left, k.anyOf.value, v); }
        if k.oneOf.Schemas? { OneBranchSound(w, ls, t.left, k.oneOf.value, v); }
      }
    }
  }

  lemma KeywordsSound(w: World, ls: seq<Item>, t: Item, v: Json)
    requires Guarded(w.a) && Guarded(w.b)
    requires Means(w, KeywordsGoal(w.a, w.b, ls, t), v)
    ensures Follows(w, ls, t, v)
  {
    if AllAccept(w, ls, v) && Fits(w, t) && !t.schema.True? {
      var g := KeywordsGoal(w.a, w.b, ls, t).goals;
      assert Means(w, g[0], v) && Means(w, g[1], v) && Means(w, g[2], v) && Means(w, g[3], v);
      assert Means(w, g[4], v) && Means(w, g[5], v) && Means(w, g[6], v) && Means(w, g[7], v);
      PlainSound(w, ls, K(t), v);
      RefSound(w, ls, t, v);
      AllOfSound(w, ls, t, v);
      ChoiceSound(w, ls, t, v);
      NotSound(w, ls, t, v);
      ThenSound(w, ls, t, v);
      ElseSound(w, ls, t, v);
      ArraysSound(w, ls, t, v);
      ObjectsSound(w, ls, t, v);
      Said(w, t, v);
    }
  }

  // ---------------------------------------------------------------------
  // The left side
  // ---------------------------------------------------------------------

  lemma OpenItemSound(w: World, it: Item, v: Json)
    requires Accepts(w, it, v)
    ensures AllAccept(w, OpenItem(w.a, w.b, it), v)
  {
    if Opens(w.a, w.b, it) {
      var k, l := K(it), it.left;
      Says(w, it, v);
      var one, only := |Branches(k.anyOf)| == 1, |Branches(k.oneOf)| == 1;
      var k2 := k.(ref := None, allOf := NoSchemas,
                   anyOf := if one then NoSchemas else k.anyOf, oneOf := if only then NoSchemas else k.oneOf,
                   if_ := if IdleIf(k) then None else k.if_);
      DropSound(w, it, k2, v);
      forall x | x in Items(l, Branches(k.allOf)) ensures Accepts(w, x, v) {
        var i :| 0 <= i < |Branches(k.allOf)| && Items(l, Branches(k.allOf))[i] == x;
      }
      if one { assert AllAccept(w, Items(l, Branches(k.anyOf)), v); }
      if only {
        var i :| 0 <= i < |k.oneOf.value| && OnlyBranch(w, l, k.oneOf.value, i, v);
        assert AllAccept(w, Items(l, Branches(k.oneOf)), v);
      }
    }
  }

  lemma OpenSound(w: World, ls: seq<Item>, v: Json)
    requires AllAccept(w, ls, v)
    ensures AllAccept(w, Open(w.a, w.b, ls), v)
  {
    var lists := seq(|ls|, j requires 0 <= j < |ls| => OpenItem(w.a, w.b, ls[j]));
    forall j | 0 <= j < |lists| ensures AllAccept(w, lists[j], v) { OpenItemSound(w, ls[j], v); }
    AllAcceptConcat(w, lists, v);
  }

  // Where member `j` of a list without its member `i` was in the list.
  lemma WithoutAt<T>(xs: seq<T>, i: nat, j: nat) returns (b: nat)
    requires i < |xs| && j < |xs[..i] + xs[i + 1..]|
    ensures b < |xs| && b != i && (xs[..i] + xs[i + 1..])[j] == xs[b]
  {
    b := if j < i then j else j + 1;
  }

  lemma NoneButSound(w: World, l: bool, branches: seq<Schema>, owner: Schema, i: nat, v: Json)
    requires i < |branches| && OnlyBranch(w, l, branches, i, v) && Fits(w, Item(l, owner))
    requires forall j | 0 <= j < |branches| :: Refs(branches[j], false) <= Refs(owner, false)
    ensures Accepts(w, NoneBut(l, branches, i), v)
  {
    if |branches| == 1 {
      assert Refs(True, false) == {};
      PlainItemFits(w, l, True);
    } else {
      var rest := branches[..i] + branches[i + 1..];
      var s := Node(EmptyKeywords.(anyOf := Schemas(rest)));
      forall name | name in Refs(s, false) ensures name in Refs(owner, false) {
        OwnRef(s, name);
        var j :| 0 <= j < |rest| && name in Refs(rest[j], false);
        var b := WithoutAt(branches, i, j);
        assert name in Refs(branches[b], false);
      }
      FitsWithFewerRefs(w, l, owner, s);
      if Accepts(w, Item(l, s), v) {
        Says(w, Item(l, s), v);
        assert AnyOfFact(w, l, s.keywords, v);
        var j :| 0 <= j < |rest| && Accepts(w, Item(l, rest[j]), v);
        var b := WithoutAt(branches, i, j);
        assert Accepts(w, Item(l, branches[b]), v) && b != i;
        assert false;
      }
      NegatedSound(w, l, s, v);
    }
  }

  // What is left of the left side when item `j` is taken out.
  lemma OthersAccept(w: World, ls: seq<Item>, j: nat, v: Json)
    requires j < |ls| && AllAccept(w, ls, v)
    ensures AllAccept(w, ls[..j] + ls[j + 1..], v) && Accepts(w, ls[j], v)
  {
    assert ls[j] in ls;
    forall x | x in ls[..j] + ls[j + 1..] ensures Accepts(w, x, v) { assert x in ls; }
  }

  lemma SplitAnySound(w: World, ls: seq<Item>, j: nat, t: Item, v: Json)
    requires j < |ls| && AllAccept(w, ls, v) && Fits(w, t) && Means(w, SplitAt(ls, j, t), v)
    requires K(ls[j]).anyOf.Schemas?
    ensures Accepts(w, t, v)
  {
    var it := ls[j];
    var l, k, others := it.left, K(it), ls[..j] + ls[j + 1..];
    OthersAccept(w, ls, j, v);
    Says(w, it, v);
    var i :| 0 <= i < |k.anyOf.value| && Accepts(w, Item(l, k.anyOf.value[i]), v);
    DropSound(w, it, k.(anyOf := NoSchemas), v);
    assert Means(w, SplitAt(ls, j, t).goals[i], v);
    assert AllAccept(w, others + [Item(l, Node(k.(anyOf := NoSchemas)))] + [Item(l, k.anyOf.value[i])], v);
  }

  lemma SplitOneSound(w: World, ls: seq<Item>, j: nat, t: Item, v: Json)
    requires j < |ls| && AllAccept(w, ls, v) && Fits(w, t) && Means(w, SplitAt(ls, j, t), v)
    requires K(ls[j]).anyOf.NoSchemas? && K(ls[j]).oneOf.Schemas?
    ensures Accepts(w, t, v)
  {
    var it := ls[j];
    var l, k, others := it.left, K(it), ls[..j] + ls[j + 1..];
    OthersAccept(w, ls, j, v);
    Says(w, it, v);
    var i :| 0 <= i < |k.oneOf.value| && OnlyBranch(w, l, k.oneOf.value, i, v);
    DropSound(w, it, k.(oneOf := NoSchemas), v);
    SameValueChildRefs(it.schema, false);
    NoneButSound(w, l, k.oneOf.value, it.schema, i, v);
    assert Means(w, SplitAt(ls, j, t).goals[i], v);
    assert AllAccept(w, others + [Item(l, Node(k.(oneOf := NoSchemas)))] + [Item(l, k.oneOf.value[i]), NoneBut(l, k.oneOf.value, i)], v);
  }

  lemma SplitIfSound(w: World, ls: seq<Item>, j: nat, t: Item, v: Json)
    requires j < |ls| && AllAccept(w, ls, v) && Fits(w, t) && Means(w, SplitAt(ls, j, t), v)
    requires K(ls[j]).anyOf.NoSchemas? && K(ls[j]).oneOf.NoSchemas? && K(ls[j]).if_.Some?
    ensures Accepts(w, t, v)
  {
    var it := ls[j];
    var l, k := it.left, K(it);
    OthersAccept(w, ls, j, v);
    Says(w, it, v);
    ChildrenFit(w, it);
    DropSound(w, it, k.(if_ := None, then_ := None, else_ := None), v);
    var g := SplitAt(ls, j, t).goals;
    assert Means(w, g[0], v) && Means(w, g[1], v);
    if !Accepts(w, Item(l, k.if_.value), v) { NegatedSound(w, l, k.if_.value, v); }
  }

  lemma SplitSound(w: World, ls: seq<Item>, j: nat, t: Item, v: Json)
    requires j < |ls| && AllAccept(w, ls, v) && Fits(w, t) && Means(w, SplitAt(ls, j, t), v)
    ensures Accepts(w, t, v)
  {
    if K(ls[j]).anyOf.Schemas? {
      SplitAnySound(w, ls, j, t, v);
    } else if K(ls[j]).oneOf.Schemas? {
      SplitOneSound(w, ls, j, t, v);
    } else if K(ls[j]).if_.Some? {
      SplitIfSound(w, ls, j, t, v);
    }
  }

  // ---------------------------------------------------------------------
  // Listed values
  // ---------------------------------------------------------------------

  lemma JudgeSound(w: World, it: Item, v: Json)
    requires Guarded(w.a) && Guarded(w.b) && JudgeItem(w.a, w.b, it, v).Some? && Fits(w, it)
    ensures JudgeItem(w.a, w.b, it, v).value <==> Accepts(w, it, v)
  {
    var r := Doc(w, it.left);
    ResolvingIsEvaluable(r, it.schema);
    C.CheckAtDecides(r, Ranks(r), RootRank(r), it.schema, v, NoOracle);
    assert Alike(r, r, it.schema, NoOracle, w.o) by { reveal Alike(); }
    RankIsFree(r, r, RootRank(r), RootRank(r), it.schema, v, NoOracle, w.o);
  }

  lemma JudgedAt(w: World, ls: seq<Item>, t: Item, i: nat, v: Json)
    requires Guarded(w.a) && Guarded(w.b) && AllAccept(w, ls, v) && Fits(w, t)
    requires i < |ls| && K(ls[i]).const_.Some?
    requires || JudgeItem(w.a, w.b, t, K(ls[i]).const_.value) == Some(true)
             || exists j | 0 <= j < |ls| :: JudgeItem(w.a, w.b, ls[j], K(ls[i]).const_.value) == Some(false)
    ensures Accepts(w, t, v)
  {
    assert ls[i] in ls;
    SaysValues(w, ls[i], v);
    assert K(ls[i]).const_.value == v;
    if JudgeItem(w.a, w.b, t, v) == Some(true) {
      JudgeSound(w, t, v);
    } else {
      var j :| 0 <= j < |ls| && JudgeItem(w.a, w.b, ls[j], v) == Some(false);
      assert ls[j] in ls;
      JudgeSound(w, ls[j], v);
    }
  }

  lemma JudgedSound(w: World, ls: seq<Item>, t: Item, v: Json)
    requires Guarded(w.a) && Guarded(w.b) && Judged(w.a, w.b, ls, t) && AllAccept(w, ls, v) && Fits(w, t)
    ensures Accepts(w, t, v)
  {
    var i :| && 0 <= i < |ls| && K(ls[i]).const_.Some?
             && (|| JudgeItem(w.a, w.b, t, K(ls[i]).const_.value) == Some(true)
                 || exists j | 0 <= j < |ls| :: JudgeItem(w.a, w.b, ls[j], K(ls[i]).const_.value) == Some(false));
    JudgedAt(w, ls, t, i, v);
  }

  lemma SaysSameSound(w: World, x: Item, y: Item, v: Json)
    requires SaysSame(x, y) && Accepts(w, x, v) && Fits(w, y)
    ensures Accepts(w, y, v)
  {
    if x.left != y.left {
      var r, q := Doc(w, x.left), Doc(w, y.left);
      assert Alike(r, q, x.schema, w.o, w.o) by { reveal Alike(); }
      RankIsFree(r, q, RootRank(r), RootRank(q), x.schema, v, w.o, w.o);
    }
  }

  lemma StartSound(w: World, ls: seq<Item>, t: Item, first: bool, v: Json)
    requires Guarded(w.a) && Guarded(w.b)
    requires Start(w.a, w.b, ls, t, first).Some? && Means(w, Start(w.a, w.b, ls, t, first).value, v)
    ensures Follows(w, ls, t, v)
  {
    if AllAccept(w, ls, v) && Fits(w, t) && !t.schema.True? {
      if i :| 0 <= i < |ls| && SaysSame(ls[i], t) {
        SaysSameSound(w, ls[i], t, v);
      } else if AllOut(ls) {
        KindsAreAll(KindOf(v));
        var i :| 0 <= i < |Kinds| && Kinds[i] == KindOf(v);
        KindOutExcludes(w, ls, Kinds[i], v);
      } else if Judged(w.a, w.b, ls, t) {
        JudgedSound(w, ls, t, v);
      } else if exists i | 0 <= i < |ls| :: Opens(w.a, w.b, ls[i]) {
        OpenSound(w, ls, v);
      } else if Settled(KeywordsGoal(w.a, w.b, ls, t)) {
        SettledMeans(w, KeywordsGoal(w.a, w.b, ls, t), v);
        KeywordsSound(w, ls, t, v);
      } else {
        SplitSound(w, ls, FirstSplit(ls, 0).value, t, v);
      }
    }
  }

  lemma EnumSound(w: World, ls: seq<Item>, t: Item, v: Json)
    requires Guarded(w.a) && Means(w, EnumGoal(ls, t), v)
    ensures Follows(w, ls, t, v)
  {
    if AllAccept(w, ls, v) && Fits(w, t) {
      var j := FirstEnum(ls, 0).value;
      var it := ls[j];
      var k := K(it);
      assert it in ls;
      SaysValues(w, it, v);
      var i :| 0 <= i < |k.enum.value| && k.enum.value[i] == v;
      assert Means(w, EnumGoal(ls, t).goals[i], v);
      DropSound(w, it, k.(enum := None), v);
      ConstantSound(w, v);
      var rest := ls[..j] + ls[j + 1..] + [Item(it.left, Node(k.(enum := None)))];
      assert AllAccept(w, rest + [Constant(v)], v) by {
        forall x | x in rest + [Constant(v)] ensures Accepts(w, x, v) {
          assert x in ls || x == Item(it.left, Node(k.(enum := None))) || x == Constant(v);
        }
      }
    }
  }

  // ---------------------------------------------------------------------
  // Items that accept nothing together
  // ---------------------------------------------------------------------

  lemma MissingMemberSound(w: World, ls: seq<Item>, v: Json)
    requires Guarded(w.a) && Means(w, MissingMember(ls), v) && AllAccept(w, ls, v)
    ensures !v.Obj?
  {
    if v.Obj? {
      var lists := seq(|ls|, j requires 0 <= j < |ls| => if K(ls[j]).required.Some? then K(ls[j]).required.value else []);
      var names := Concat(lists);
      var goals := MissingMember(ls).goals;
      var i :| 0 <= i < |goals| && Means(w, goals[i], v);
      InFlatten(lists, |lists|, names[i]);
      var j :| 0 <= j < |lists| && names[i] in lists[j];
      assert RequiredBy(ls, names[i]);
      RequiredSound(w, ls, names[i], v);
      var m :| 0 <= m < |v.members| && v.members[m].0 == names[i];
      assert Refs(False, false) == {};
      PlainItemFits(w, true, False);
      MemberGoalSound(w, ls, Named(names[i]), [], [], Nothing, names[i], v, m);
    }
  }

  lemma WithoutNotSound(w: World, ls: seq<Item>, v: Json)
    requires AllAccept(w, ls, v)
    ensures AllAccept(w, seq(|ls|, j requires 0 <= j < |ls| => WithoutNot(ls[j])), v)
  {
    var plain := seq(|ls|, j requires 0 <= j < |ls| => WithoutNot(ls[j]));
    forall x | x in plain ensures Accepts(w, x, v) {
      var j :| 0 <= j < |plain| && plain[j] == x;
      assert ls[j] in ls;
      if Excludes(K(ls[j])) { DropSound(w, ls[j], K(ls[j]).(not := None), v); }
    }
  }

  // Each kind is out: by the keywords, or by an element or a member that must
  // be there and cannot.
  lemma EveryKindOut(w: World, ls: seq<Item>, v: Json)
    requires Guarded(w.a) && AllAccept(w, ls, v) && Means(w, EmptyGoal(ls).goals[0], v)
    ensures false
  {
    var g := EmptyGoal(ls).goals[0].goals;
    assert Means(w, g[0], v) && Means(w, g[1], v) && Means(w, g[2], v);
    if v.Arr? {
      if KindOut(ls, ArrayKind) { KindOutExcludes(w, ls, ArrayKind, v); }
      assert Refs(False, false) == {};
      PlainItemFits(w, true, False);
      WitnessesSound(w, ls, Nothing, v);
    } else if v.Obj? {
      if KindOut(ls, ObjectKind) { KindOutExcludes(w, ls, ObjectKind, v); }
      MissingMemberSound(w, ls, v);
    } else {
      assert OtherKindsOut(ls);
      KindOutExcludes(w, ls, KindOf(v), v);
    }
  }

  // What the `not` of one item excludes, the items accept.
  lemma ExcludedByNot(w: World, ls: seq<Item>, n: nat, v: Json)
    requires Guarded(w.a) && AllAccept(w, ls, v) && n < |ls| && Means(w, EmptyGoal(ls).goals[n + 1], v)
    ensures false
  {
    var it := ls[n];
    var plain := seq(|ls|, j requires 0 <= j < |ls| => WithoutNot(ls[j]));
    assert it in ls && Excludes(K(it)) && EmptyGoal(ls).goals[n + 1] == Same(plain, Item(it.left, K(it).not.value), true);
    WithoutNotSound(w, ls, v);
    Says(w, it, v);
    ChildrenFit(w, it);
  }

  lemma EmptySound(w: World, ls: seq<Item>, v: Json)
    requires Guarded(w.a) && Means(w, EmptyGoal(ls), v)
    ensures !AllAccept(w, ls, v)
  {
    if AllAccept(w, ls, v) {
      var n :| 0 <= n < |EmptyGoal(ls).goals| && Means(w, EmptyGoal(ls).goals[n], v);
      if n == 0 { EveryKindOut(w, ls, v); } else { ExcludedByNot(w, ls, n - 1, v); }
    }
  }

  // =====================================================================
  // Soundness of the evaluation
  // =====================================================================

  // What the remembered questions are worth at a value of size `n`.
  ghost predicate KnownHolds(w: World, known: Assumed, n: nat)
  {
    && (forall q | q in known.open :: FollowsBelow(w, q.items, q.right, n))
    && (forall q | q in known.usable :: FollowsBelow(w, q.items, q.right, n + 1))
  }

  // What `Ask` may use at a value of size `n`, which for `part` is a part of
  // the value at hand.
  ghost predicate MayUse(w: World, known: Assumed, part: bool, n: nat)
  {
    if part then KnownHolds(w, Assumed([], known.open + known.usable), n) else KnownHolds(w, known, n)
  }

  lemma MayUseLess(w: World, known: Assumed, part: bool, n: nat, m: nat)
    requires MayUse(w, known, part, n) && m <= n
    ensures MayUse(w, known, part, m)
  {
  }

  // A remembered question holds for every smaller value by the induction on
  // the size of the value, so it may be used below a part of the value.
  lemma AskSound(w: World, depth: nat, rest: nat, known: Assumed, part: bool, ls: seq<Item>, t: Item, first: bool, v: Json)
    requires Guarded(w.a) && Guarded(w.b)
    requires Ask(w.a, w.b, depth, rest, known, part, ls, t, first).yes
    requires MayUse(w, known, part, Size(v))
    ensures Follows(w, ls, t, v)
    decreases Size(v), depth, 0
  {
    var usable := if part then known.open + known.usable else known.usable;
    var question := Question(ls, t);
    if Remembered(t) && question in usable {
      assert FollowsBelow(w, ls, t, Size(v) + 1);
    } else {
      var open := (if part then [] else known.open) + (if Remembered(t) then [question] else []);
      var next := Assumed(open, usable);
      forall u | Size(u) < Size(v) ensures Follows(w, ls, t, u) {
        MayUseLess(w, known, part, Size(v), Size(u));
        AskSound(w, depth, rest, known, part, ls, t, first, u);
      }
      assert KnownHolds(w, next, Size(v)) by {
        forall q | q in next.open ensures FollowsBelow(w, q.items, q.right, Size(v)) {
          if q != question { assert !part && q in known.open; }
        }
      }
      var start := Start(w.a, w.b, ls, t, first);
      if start.Some? {
        EvalSound(w, depth - 1, rest - 1, next, start.value, v);
        StartSound(w, ls, t, first, v);
      } else {
        var direct := Eval(w.a, w.b, depth - 1, rest - 1, next, KeywordsGoal(w.a, w.b, ls, t));
        if direct.yes || !first {
          EvalSound(w, depth - 1, rest - 1, next, KeywordsGoal(w.a, w.b, ls, t), v);
          KeywordsSound(w, ls, t, v);
        } else {
          var listed := Eval(w.a, w.b, depth - 1, direct.rest, next, EnumGoal(ls, t));
          if listed.yes {
            EvalSound(w, depth - 1, direct.rest, next, EnumGoal(ls, t), v);
            EnumSound(w, ls, t, v);
          } else {
            EvalSound(w, depth - 1, listed.rest, next, EmptyGoal(ls), v);
            EmptySound(w, ls, v);
          }
        }
      }
    }
  }

  lemma EvalSound(w: World, depth: nat, rest: nat, known: Assumed, g: Goal, v: Json)
    requires Guarded(w.a) && Guarded(w.b)
    requires Eval(w.a, w.b, depth, rest, known, g).yes
    requires KnownHolds(w, known, Size(v))
    ensures Means(w, g, v)
    decreases Size(v), depth, 1, g, |SubGoals(g)| + 1
  {
    match g
    case Yes =>
    case No =>
    case All(goals) => EvalAllSound(w, depth, rest, known, g, |goals|, v);
    case Any(goals) => EvalAnySound(w, depth, rest, known, g, |goals|, v);
    case Same(items, right, first) =>
      AskSound(w, depth, rest, known, false, items, right, first, v);
    case Part(items, right) =>
      forall u | Size(u) < Size(v) ensures Follows(w, items, right, u) {
        forall q | q in known.open + known.usable ensures FollowsBelow(w, q.items, q.right, Size(u) + 1) {
        }
        AskSound(w, depth, rest, known, true, items, right, true, u);
      }
  }

  ghost function SubGoals(g: Goal): seq<Goal>
  {
    match g
    case All(goals) => goals
    case Any(goals) => goals
    case _ => []
  }

  lemma EvalAllSound(w: World, depth: nat, rest: nat, known: Assumed, g: Goal, n: nat, v: Json)
    requires Guarded(w.a) && Guarded(w.b) && g.All? && n <= |g.goals|
    requires EvalAllSpec(w.a, w.b, depth, rest, known, g, g.goals, n).yes
    requires KnownHolds(w, known, Size(v))
    ensures forall i | 0 <= i < n :: Means(w, g.goals[i], v)
    decreases Size(v), depth, 1, g, n
  {
    if n > 0 {
      EvalAllSound(w, depth, rest, known, g, n - 1, v);
      EvalSound(w, depth, EvalAllSpec(w.a, w.b, depth, rest, known, g, g.goals, n - 1).rest, known, g.goals[n - 1], v);
    }
  }

  lemma EvalAnySound(w: World, depth: nat, rest: nat, known: Assumed, g: Goal, n: nat, v: Json)
    requires Guarded(w.a) && Guarded(w.b) && g.Any? && n <= |g.goals|
    requires EvalAnySpec(w.a, w.b, depth, rest, known, g, g.goals, n).yes
    requires KnownHolds(w, known, Size(v))
    ensures exists i | 0 <= i < n :: Means(w, g.goals[i], v)
    decreases Size(v), depth, 1, g, n
  {
    var before := EvalAnySpec(w.a, w.b, depth, rest, known, g, g.goals, n - 1);
    if before.yes {
      EvalAnySound(w, depth, rest, known, g, n - 1, v);
    } else {
      EvalSound(w, depth, before.rest, known, g.goals[n - 1], v);
    }
  }

  // Kernel theorem K11. Whatever the two limits, a yes means that every value
  // `a` accepts, `b` accepts, with one format oracle and one pattern oracle
  // for both. See the register at the head of the module for the mutations.
  lemma IncludesSound(depth: nat, comparisons: nat, a: Root, b: Root, v: Json, o: Oracles)
    requires Guarded(a) && Guarded(b) && Includes(depth, comparisons, a, b) && Valid.Valid(a, v, o)
    ensures Valid.Valid(b, v, o)
  {
    if W.Widens(a, b) {
      W.WidensSound(a, b, v, o);
    } else {
      var w := World(a, b, o);
      RootIsWithinRank(a, Ranks(a));
      RootIsWithinRank(b, Ranks(b));
      AskSound(w, depth, comparisons, Assumed([], []), false, [Item(true, a.schema)], Item(false, b.schema), true, v);
      assert AllAccept(w, [Item(true, a.schema)], v);
    }
  }

  // A value the checker accepts for one document and rejects for the other
  // shows that the first is not included in the second under these oracles.
  // By K1 (`Check.CheckCorrect`).
  lemma CounterexampleRefutes(a: Root, b: Root, v: Json, o: Oracles)
    requires Guarded(a) && Guarded(b)
    requires C.Check(a, v, o) == C.Accept && C.Check(b, v, o) != C.Accept
    ensures Valid.Valid(a, v, o) && !Valid.Valid(b, v, o)
    ensures forall depth, comparisons: nat :: !Includes(depth, comparisons, a, b)
  {
    C.CheckCorrect(a, v, o);
    C.CheckCorrect(b, v, o);
    forall depth, comparisons: nat | Includes(depth, comparisons, a, b) ensures false {
      IncludesSound(depth, comparisons, a, b, v, o);
    }
  }
}
