// A fixture with {:extern} attributes: with arguments on a method that has a
// body, and with spaces on a class.
module Extern {
  method {:extern "host", "now"} Now() returns (t: nat)
  {
    t := 0;
  }

  class {: extern } Clock {
    var ticks: nat

    constructor()
    {
      ticks := 0;
    }
  }
}
