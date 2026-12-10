// A fixture without any escape. Everything the scan looks for appears here
// only where it must be ignored: an assume inside a comment, {:axiom} and
// {:extern} inside comments and literals, and braces that are not bodies.
//   assume false;
/* lemma Commented() ensures false
   /* a nested comment: assume false; {:axiom} */
   function AlsoCommented(): nat  {:verify false}
*/
module Clean {
  datatype Tree = Leaf | Node(left: Tree, right: Tree) {
    function Size(): nat {
      match this
      case Leaf => 1
      case Node(l, r) => l.Size() + r.Size()
    }
  }

  const Words: seq<string> := ["assume false;", "{:axiom}", @"lemma ""Quoted""() {:extern}", "function \"F\"(): nat"]

  const Brace: char := '{'

  const Small: set<nat> := {1, 2}

  type Pair = (nat, nat)

  function Sum(s: seq<nat>): nat
    decreases |s|
  {
    if s == [] then 0 else s[0] + Sum(s[1..])
  }

  // By-method bodies: the function has a body, and so has its method.
  function Double(n: nat): nat {
    n + n
  } by method {
    var r := 0;
    var i := 0;
    while i < n
      invariant i <= n && r == i + i
    {
      r, i := r + 2, i + 1;
    }
    return r;
  }

  function Members(n: nat): set<nat> {
    {n, n + 1}
  }

  predicate InSmall(n: nat)
    requires Small == {1, 2}
    ensures InSmall(n) ==> n in {1, 2}
  {
    n in Small
  }

  function Classify(t: Tree): (r: nat)
    ensures match t { case Leaf => r == 0 case Node(_, _) => r == 1 }
  {
    if t.Leaf? then 0 else 1
  }

  lemma {:induction false} SumIsNatural(s: seq<nat>)
    ensures Sum(s) >= 0
  {
    // assume Sum(s) >= 0;
    var assumed := "assume";
    assert |assumed| == 6;
  }

  method Forever()
    decreases *
  {
    while true
      decreases *
    {
    }
  }

  class Cell {
    var value: nat

    constructor()
    {
      value := 0;
    }

    function Get(): nat
      reads {this}
    {
      value
    }

    method Set(n: nat)
      modifies {this}
      ensures value == n
    {
      value := n;
    }
  }

  module Inner {
    ghost function Twice(n: nat): nat {
      2 * n
    }
  }
}
