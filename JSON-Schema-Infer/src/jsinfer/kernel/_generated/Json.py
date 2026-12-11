import sys
from typing import Callable, Any, TypeVar, NamedTuple
from math import floor
from itertools import count

import jsinfer.kernel._generated.module_ as module_
import _dafny as _dafny
import System_ as System_

# Module: Json

class default__:
    def  __init__(self):
        pass

    @staticmethod
    def StrLess(a, b):
        hresult_: bool = False
        d_0_i_: int
        d_0_i_ = 0
        while ((d_0_i_) < (len(a))) and ((d_0_i_) < (len(b))):
            if ((a)[d_0_i_]) != ((b)[d_0_i_]):
                hresult_ = ((a)[d_0_i_]) < ((b)[d_0_i_])
                return hresult_
            d_0_i_ = (d_0_i_) + (1)
        hresult_ = (d_0_i_) < (len(b))
        return hresult_
        return hresult_

    @staticmethod
    def KeysIncreasing(members):
        hresult_: bool = False
        d_0_i_: int
        d_0_i_ = 1
        while (d_0_i_) < (len(members)):
            if not(default__.StrLess(((members)[(d_0_i_) - (1)])[0], ((members)[d_0_i_])[0])):
                hresult_ = False
                return hresult_
            d_0_i_ = (d_0_i_) + (1)
        hresult_ = True
        return hresult_
        return hresult_

    @staticmethod
    def WellFormed(v):
        hresult_: bool = False
        source0_ = v
        with _dafny.label("match0"):
            if True:
                if source0_.is_Arr:
                    d_0_items_ = source0_.items
                    hi0_ = len(d_0_items_)
                    for d_1_i_ in range(0, hi0_):
                        if not(default__.WellFormed((d_0_items_)[d_1_i_])):
                            hresult_ = False
                            return hresult_
                    hresult_ = True
                    return hresult_
                    raise _dafny.Break("match0")
            if True:
                if source0_.is_Obj:
                    d_2_members_ = source0_.members
                    if not(default__.KeysIncreasing(d_2_members_)):
                        hresult_ = False
                        return hresult_
                    hi1_ = len(d_2_members_)
                    for d_3_i_ in range(0, hi1_):
                        if not(default__.WellFormed(((d_2_members_)[d_3_i_])[1])):
                            hresult_ = False
                            return hresult_
                    hresult_ = True
                    return hresult_
                    raise _dafny.Break("match0")
            if True:
                hresult_ = True
                return hresult_
            pass
        return hresult_

    @staticmethod
    def Size(v):
        hresult_: int = int(0)
        d_0_total_: int
        d_0_total_ = 1
        source0_ = v
        with _dafny.label("match0"):
            if True:
                if source0_.is_Arr:
                    d_1_items_ = source0_.items
                    d_2_i_: int
                    d_2_i_ = len(d_1_items_)
                    while (d_2_i_) > (0):
                        d_2_i_ = (d_2_i_) - (1)
                        d_3_part_: int
                        d_3_part_ = default__.Size((d_1_items_)[d_2_i_])
                        d_0_total_ = (d_0_total_) + (d_3_part_)
                    raise _dafny.Break("match0")
            if True:
                if source0_.is_Obj:
                    d_4_members_ = source0_.members
                    d_5_i_: int
                    d_5_i_ = len(d_4_members_)
                    while (d_5_i_) > (0):
                        d_5_i_ = (d_5_i_) - (1)
                        d_6_part_: int
                        d_6_part_ = default__.Size(((d_4_members_)[d_5_i_])[1])
                        d_0_total_ = (d_0_total_) + (d_6_part_)
                    raise _dafny.Break("match0")
            if True:
                pass
            pass
        hresult_ = d_0_total_
        return hresult_
        return hresult_

    @staticmethod
    def IsInteger(n):
        return (_dafny.BigRational(floor((n)), 1)) == (n)

    @staticmethod
    def DigitChar(d):
        return _dafny.CodePoint(chr((ord(_dafny.CodePoint('0'))) + (d)))

    @staticmethod
    def IsDigit(c):
        return ((_dafny.CodePoint('0')) <= (c)) and ((c) <= (_dafny.CodePoint('9')))

    @staticmethod
    def NatToDecimal(n):
        hresult_: _dafny.Seq = _dafny.SeqWithoutIsStrInference(map(_dafny.CodePoint, ""))
        d_0_digits_: _dafny.Seq
        d_0_digits_ = _dafny.SeqWithoutIsStrInference([default__.DigitChar(_dafny.euclidian_modulus(n, 10))])
        d_1_rest_: int
        d_1_rest_ = _dafny.euclidian_division(n, 10)
        while (d_1_rest_) > (0):
            d_0_digits_ = (_dafny.SeqWithoutIsStrInference([default__.DigitChar(_dafny.euclidian_modulus(d_1_rest_, 10))])) + (d_0_digits_)
            d_1_rest_ = _dafny.euclidian_division(d_1_rest_, 10)
        hresult_ = d_0_digits_
        return hresult_
        return hresult_

    @staticmethod
    def AppendKey(p, key):
        return (p) + (_dafny.SeqWithoutIsStrInference([key]))

    @staticmethod
    def AppendIndex(p, index):
        return (p) + (_dafny.SeqWithoutIsStrInference([default__.NatToDecimal(index)]))


class Json:
    @classmethod
    def default(cls, ):
        return lambda: Json_Null()
    def __ne__(self, __o: object) -> bool:
        return not self.__eq__(__o)
    @property
    def is_Null(self) -> bool:
        return isinstance(self, Json_Null)
    @property
    def is_Bool(self) -> bool:
        return isinstance(self, Json_Bool)
    @property
    def is_Num(self) -> bool:
        return isinstance(self, Json_Num)
    @property
    def is_Str(self) -> bool:
        return isinstance(self, Json_Str)
    @property
    def is_Arr(self) -> bool:
        return isinstance(self, Json_Arr)
    @property
    def is_Obj(self) -> bool:
        return isinstance(self, Json_Obj)

class Json_Null(Json, NamedTuple('Null', [])):
    def __dafnystr__(self) -> str:
        return f'Json.Json.Null'
    def __eq__(self, __o: object) -> bool:
        return isinstance(__o, Json_Null)
    def __hash__(self) -> int:
        return super().__hash__()

class Json_Bool(Json, NamedTuple('Bool', [('b', Any)])):
    def __dafnystr__(self) -> str:
        return f'Json.Json.Bool({_dafny.string_of(self.b)})'
    def __eq__(self, __o: object) -> bool:
        return isinstance(__o, Json_Bool) and self.b == __o.b
    def __hash__(self) -> int:
        return super().__hash__()

class Json_Num(Json, NamedTuple('Num', [('n', Any)])):
    def __dafnystr__(self) -> str:
        return f'Json.Json.Num({_dafny.string_of(self.n)})'
    def __eq__(self, __o: object) -> bool:
        return isinstance(__o, Json_Num) and self.n == __o.n
    def __hash__(self) -> int:
        return super().__hash__()

class Json_Str(Json, NamedTuple('Str', [('s', Any)])):
    def __dafnystr__(self) -> str:
        return f'Json.Json.Str({self.s.VerbatimString(True)})'
    def __eq__(self, __o: object) -> bool:
        return isinstance(__o, Json_Str) and self.s == __o.s
    def __hash__(self) -> int:
        return super().__hash__()

class Json_Arr(Json, NamedTuple('Arr', [('items', Any)])):
    def __dafnystr__(self) -> str:
        return f'Json.Json.Arr({_dafny.string_of(self.items)})'
    def __eq__(self, __o: object) -> bool:
        return isinstance(__o, Json_Arr) and self.items == __o.items
    def __hash__(self) -> int:
        return super().__hash__()

class Json_Obj(Json, NamedTuple('Obj', [('members', Any)])):
    def __dafnystr__(self) -> str:
        return f'Json.Json.Obj({_dafny.string_of(self.members)})'
    def __eq__(self, __o: object) -> bool:
        return isinstance(__o, Json_Obj) and self.members == __o.members
    def __hash__(self) -> int:
        return super().__hash__()

