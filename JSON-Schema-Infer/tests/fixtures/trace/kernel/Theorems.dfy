// Fixture Kernel source for tests/unit/test_trace_command.py. It is only read
// for its declaration names, never verified.
module Theorems {
  function Check(n: nat): bool {
    n >= 0
  }

  // lemma OnlyInAComment() ensures true {}

  lemma CheckIsSound(n: nat)
    ensures Check(n)
  {
    var text := "lemma OnlyInAString() {}";
  }

  function Canonical(n: nat): (r: nat)
    ensures r == n
  {
    n
  }

  datatype Shape = Dot | Box(side: nat) {
    lemma SideIsNatural()
      ensures true
    {
    }
  }

  datatype Colour = Red | Green

  lemma ColoursDiffer()
    ensures Red != Green
  {
  }

  module Inner {
    lemma {:induction false} Nested()
      ensures true
    {
    }
  }
}

lemma OutsideEveryModule()
  ensures true
{
}
