// A fixture whose escapes are all named in the register beside it.
module Oracle {
  function {:extern "host", "answer"} Answer(question: nat): bool

  lemma AnswerIsFixed(question: nat)
    ensures Answer(question) == Answer(question)
  {
  }

  class Table {
    lemma {:axiom} Total()
      ensures forall q: nat :: Answer(q) || !Answer(q)
  }
}
