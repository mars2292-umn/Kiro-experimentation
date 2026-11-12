// Feasibility spike (task 2): a Json value, a schema with `type` and
// `properties` only, a specification `Valid`, an executable `Check`, and the
// proof that they agree. Nothing here is imported by later code.

module Spike {
  datatype Option<T> = None | Some(value: T)

  datatype Json =
    | Null
    | Bool(b: bool)
    | Num(n: real)
    | Str(s: string)
    | Arr(items: seq<Json>)
    | Obj(members: seq<(string, Json)>)

  datatype Type = TNull | TBoolean | TInteger | TNumber | TString | TArray | TObject

  datatype Schema = Schema(types: Option<seq<Type>>, properties: seq<(string, Schema)>)

  predicate HasType(v: Json, t: Type) {
    match t
    case TNull => v.Null?
    case TBoolean => v.Bool?
    case TInteger => v.Num? && v.n.Floor as real == v.n
    case TNumber => v.Num?
    case TString => v.Str?
    case TArray => v.Arr?
    case TObject => v.Obj?
  }

  // The specification: what the two keywords mean.
  ghost predicate Valid(s: Schema, v: Json)
    decreases s
  {
    (s.types.Some? ==> exists k :: 0 <= k < |s.types.value| && HasType(v, s.types.value[k])) &&
    (v.Obj? ==>
       forall i, j :: 0 <= i < |v.members| && 0 <= j < |s.properties| && v.members[i].0 == s.properties[j].0
                      ==> Valid(s.properties[j].1, v.members[i].1))
  }

  // The executable checker. Each function states its meaning by recursion and
  // is compiled from the `by method` body, which uses loops: the compiled
  // Python then recurses only as deep as the schema, never once per member.
  function AnyType(ts: seq<Type>, v: Json, k: nat): bool
    requires k <= |ts|
    decreases |ts| - k
  {
    if k == |ts| then false else if HasType(v, ts[k]) then true else AnyType(ts, v, k + 1)
  }

  function Check(s: Schema, v: Json): bool
    decreases s, 2, 0
  {
    (s.types.None? || AnyType(s.types.value, v, 0)) && (!v.Obj? || CheckMembers(s, v.members, 0))
  } by method {
    if s.types.Some? {
      var ts := s.types.value;
      var found := false;
      var k := 0;
      while k < |ts| && !found
        invariant k <= |ts|
        invariant AnyType(ts, v, 0) == (found || AnyType(ts, v, k))
      {
        found := HasType(v, ts[k]);
        k := k + 1;
      }
      if !found {
        return false;
      }
    }
    if v.Obj? {
      var ms := v.members;
      for i := 0 to |ms|
        invariant CheckMembers(s, ms, 0) == CheckMembers(s, ms, i)
      {
        for j := 0 to |s.properties|
          invariant CheckProps(s, ms[i], 0) == CheckProps(s, ms[i], j)
        {
          if s.properties[j].0 == ms[i].0 {
            var ok := Check(s.properties[j].1, ms[i].1);
            if !ok {
              return false;
            }
          }
        }
      }
    }
    return true;
  }

  function CheckMembers(s: Schema, ms: seq<(string, Json)>, i: nat): bool
    requires i <= |ms|
    decreases s, 1, |ms| - i
  {
    if i == |ms| then true else if !CheckProps(s, ms[i], 0) then false else CheckMembers(s, ms, i + 1)
  }

  function CheckProps(s: Schema, m: (string, Json), j: nat): bool
    requires j <= |s.properties|
    decreases s, 0, |s.properties| - j
  {
    if j == |s.properties| then true
    else if s.properties[j].0 == m.0 && !Check(s.properties[j].1, m.1) then false
    else CheckProps(s, m, j + 1)
  }

  lemma AnyTypeCorrect(ts: seq<Type>, v: Json, k: nat)
    requires k <= |ts|
    ensures AnyType(ts, v, k) <==> exists q :: k <= q < |ts| && HasType(v, ts[q])
    decreases |ts| - k
  {
    if k < |ts| && !HasType(v, ts[k]) {
      AnyTypeCorrect(ts, v, k + 1);
    }
  }

  lemma CheckPropsCorrect(s: Schema, m: (string, Json), j: nat)
    requires j <= |s.properties|
    ensures CheckProps(s, m, j) <==>
            forall q :: j <= q < |s.properties| && s.properties[q].0 == m.0 ==> Valid(s.properties[q].1, m.1)
    decreases s, 0, |s.properties| - j
  {
    if j < |s.properties| {
      CheckCorrect(s.properties[j].1, m.1);
      CheckPropsCorrect(s, m, j + 1);
    }
  }

  lemma CheckMembersCorrect(s: Schema, ms: seq<(string, Json)>, i: nat)
    requires i <= |ms|
    ensures CheckMembers(s, ms, i) <==>
            forall p, q :: i <= p < |ms| && 0 <= q < |s.properties| && ms[p].0 == s.properties[q].0
                           ==> Valid(s.properties[q].1, ms[p].1)
    decreases s, 1, |ms| - i
  {
    if i < |ms| {
      CheckPropsCorrect(s, ms[i], 0);
      CheckMembersCorrect(s, ms, i + 1);
    }
  }

  // The checker decides exactly the specification.
  lemma CheckCorrect(s: Schema, v: Json)
    ensures Check(s, v) <==> Valid(s, v)
    decreases s, 2, 0
  {
    if s.types.Some? {
      AnyTypeCorrect(s.types.value, v, 0);
    }
    if v.Obj? {
      CheckMembersCorrect(s, v.members, 0);
    }
  }
}
