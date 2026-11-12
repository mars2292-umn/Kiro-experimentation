// A fixture Kernel module with members of a datatype and of a class, which
// Dafny names Module.Type.Member (tests/unit/test_verify_command.py).
module Shapes {
  datatype Shape = Dot | Box(side: nat) {
    function Area(): nat {
      if this.Dot? then 0 else side * side
    }

    lemma AreaOfADotIsZero()
      requires this.Dot?
      ensures Area() == 0
    {
    }
  }

  datatype Colour = Red | Green

  lemma ColoursDiffer()
    ensures Red != Green
  {
  }

  class Counter {
    var count: nat

    constructor()
      ensures count == 0
    {
      count := 0;
    }

    method Step()
      modifies this
      ensures count == old(count) + 1
    {
      count := count + 1;
    }
  }
}
