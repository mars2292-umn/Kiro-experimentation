// A fixture with one {:verify false} attribute. {:verify true} is not an escape.
module Skipped {
  lemma {:verify false} NotChecked(n: nat)
    ensures n < n
  {
  }

  lemma {:verify true} Checked(n: nat)
    ensures n <= n
  {
  }
}
