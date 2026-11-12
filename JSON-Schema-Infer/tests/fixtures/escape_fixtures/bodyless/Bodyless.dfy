// A fixture with declarations that have no body, between ones that have.
module Bodyless {
  datatype Colour = Red | Green

  const Limit: nat := 3

  const Small: set<nat> := {1, 2}

  function Undefined(n: nat): nat

  ghost predicate Unknown(s: seq<nat>)
    requires |s| > 0

  lemma Unproven(s: set<nat>)
    requires s != {}
    ensures s - {0} != s || 0 !in s

  function Defined(n: nat): nat
    decreases n
  {
    if n == 0 then 0 else Defined(n - 1)
  }

  lemma Last(n: nat)
    ensures n in {n}

  trait Shape {
    function Area(): nat

    lemma AreaIsNatural()
      ensures Area() >= 0
    {
    }
  }

  class Counter {
    var count: nat

    static method Reset(c: Counter)
      modifies c

    method Step()
      modifies this
    {
      count := count + 1;
    }
  }

  module Inner {
    opaque function Hidden(): nat
  }
}

lemma Outside()
  ensures true
