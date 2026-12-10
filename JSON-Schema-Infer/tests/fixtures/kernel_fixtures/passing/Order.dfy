// A second fixture module, so the report has one line per module.
module Order {
  predicate Sorted(xs: seq<int>) {
    forall i, j :: 0 <= i < j < |xs| ==> xs[i] <= xs[j]
  }

  lemma TailOfSortedIsSorted(xs: seq<int>)
    requires Sorted(xs) && |xs| > 0
    ensures Sorted(xs[1..])
  {
  }
}
