import sys
from typing import Callable, Any, TypeVar, NamedTuple
from math import floor
from itertools import count

import jsinfer.kernel._generated.module_ as module_
import _dafny as _dafny
import System_ as System_
import jsinfer.kernel._generated.Json as Json
import jsinfer.kernel._generated.Schema as Schema
import jsinfer.kernel._generated.Guard as Guard
import jsinfer.kernel._generated.Valid as Valid
import jsinfer.kernel._generated.Check as Check
import jsinfer.kernel._generated.Naive as Naive
import jsinfer.kernel._generated.Widen as Widen
import jsinfer.kernel._generated.Canon as Canon
import jsinfer.kernel._generated.Include as Include
import jsinfer.kernel._generated.Build as Build
import jsinfer.kernel._generated.Disjoint as Disjoint
import jsinfer.kernel._generated.Api as Api

# Module: module_

