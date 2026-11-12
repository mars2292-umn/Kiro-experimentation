// A fixture without any escape; the register beside it still names one.
module Plain {
  lemma Removed(n: nat)
    ensures n + 0 == n
  {
  }
}
