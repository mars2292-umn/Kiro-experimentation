// A fixture with one `assume` statement (tests/unit/test_verify_escapes.py).
module Assume {
  function Half(n: nat): nat {
    n / 2
  }

  lemma HalfIsSmall(n: nat)
    ensures Half(n) < 10
  {
    assume n < 20;
  }
}
