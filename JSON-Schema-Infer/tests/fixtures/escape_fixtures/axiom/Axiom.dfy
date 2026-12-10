// A fixture with one {:axiom} attribute, on a lemma that has a body.
module Axiom {
  lemma {:axiom} Trusted(n: nat)
    ensures n + 0 == n
  {
  }

  lemma Proven(n: nat)
    ensures 0 + n == n
  {
  }
}
