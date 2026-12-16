"""Keeping descriptor 0 occupied when the program was started without one.

The next pipe a process opens takes the lowest free descriptor. If that is 0,
a worker process that inherits it dies when its interpreter starts. This
module imports nothing heavy, so the command line can call it first.
"""

from __future__ import annotations

import os
from typing import Final

STDIN: Final = 0


def occupy_stdin() -> bool:
    """Open ``os.devnull`` on descriptor 0, inheritable, if the descriptor is closed. Whether it did.

    A descriptor 0 that is open is never replaced, also when another thread opens it at the same moment.
    """
    try:
        os.fstat(STDIN)
    except OSError:
        opened = os.open(os.devnull, os.O_RDONLY)  # the lowest free number, so 0 unless somebody was faster
        if opened == STDIN:
            os.set_inheritable(STDIN, True)
            return True
        os.close(opened)
    return False
