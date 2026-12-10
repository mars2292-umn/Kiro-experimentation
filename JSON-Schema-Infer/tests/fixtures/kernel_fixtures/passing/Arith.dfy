// A fixture Kernel module whose proofs all pass (tests/unit/test_verify_command.py).
module Arith {
  function Double(n: nat): nat {
    n + n
  }

  function Sum(xs: seq<nat>): nat {
    if |xs| == 0 then 0 else xs[0] + Sum(xs[1..])
  }

  lemma DoubleIsEven(n: nat)
    ensures Double(n) % 2 == 0
  {
  }

  lemma SumOfOne(n: nat)
    ensures Sum([n]) == n
  {
    assert [n][1..] == [];
  }
}
