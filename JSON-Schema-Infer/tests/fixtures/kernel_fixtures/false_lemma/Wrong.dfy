// A fixture Kernel module with one false lemma beside a true one.
module Wrong {
  function Half(n: nat): nat {
    n / 2
  }

  lemma HalfIsSmaller(n: nat)
    ensures Half(n) <= n
  {
  }

  // False: Half(1) + Half(1) is 0.
  lemma HalvesAddUp(n: nat)
    ensures Half(n) + Half(n) == n
  {
  }
}
