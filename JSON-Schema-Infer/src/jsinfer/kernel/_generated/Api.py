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

# Module: Api

class default__:
    def  __init__(self):
        pass

    @staticmethod
    def WellFormedValue(v):
        return Json.default__.WellFormed(v)

    @staticmethod
    def WellFormedRoot(root):
        return Schema.default__.WellFormedRoot(root)

    @staticmethod
    def WellFormedKeywords(k):
        return Schema.default__.KeywordsWellFormed(k)

    @staticmethod
    def Admit(root):
        if not(Schema.default__.WellFormedRoot(root)):
            return Schema.Option_Some(Error_NotWellFormed())
        elif (Guard.default__.Guard(root)).is_None:
            return Schema.Option_Some(Error_NotGuarded())
        elif True:
            return Schema.Option_None()

    @staticmethod
    def Guard(root):
        if not(Schema.default__.WellFormedRoot(root)):
            return Result_Err(Error_NotWellFormed())
        elif True:
            d_0_ranks_ = Guard.default__.Guard(root)
            if (d_0_ranks_).is_None:
                return Result_Err(Error_NotGuarded())
            elif True:
                return Result_Ok((d_0_ranks_).value)

    @staticmethod
    def UnguardedRefs(root, name):
        if (name) in ((root).defs):
            return Guard.default__.Refs(((root).defs)[name], True)
        elif True:
            return _dafny.Set({})

    @staticmethod
    def Check(root, v, o):
        d_0_refused_ = default__.Admit(root)
        if (d_0_refused_).is_Some:
            return Result_Err((d_0_refused_).value)
        elif not(Json.default__.WellFormed(v)):
            return Result_Err(Error_NotWellFormed())
        elif True:
            return Result_Ok(Check.default__.Check(root, v, o))

    @staticmethod
    def CheckAll(root, vs, o):
        d_0_refused_ = default__.Admit(root)
        if (d_0_refused_).is_Some:
            return Result_Err((d_0_refused_).value)
        elif True:
            return Result_Ok(_dafny.SeqWithoutIsStrInference([(Result_Err(Error_NotWellFormed()) if not(Json.default__.WellFormed((vs)[d_1_i_])) else Result_Ok(Check.default__.Check(root, (vs)[d_1_i_], o))) for d_1_i_ in range(len(vs))]))

    @staticmethod
    def NaiveOf(v):
        if not(Json.default__.WellFormed(v)):
            return Result_Err(Error_NotWellFormed())
        elif True:
            return Result_Ok(Naive.default__.NaiveOf(v))

    @staticmethod
    def Join(a, b):
        if (not(Naive.default__.IsNaive(a))) or (not(Naive.default__.IsNaive(b))):
            return Result_Err(Error_NotNaive())
        elif True:
            return Result_Ok(Naive.default__.Join(a, b))

    @staticmethod
    def Widens(root, root_k):
        d_0_refused_ = default__.Admit(root)
        d_1_refused_k_ = default__.Admit(root_k)
        if (d_0_refused_).is_Some:
            return Result_Err((d_0_refused_).value)
        elif (d_1_refused_k_).is_Some:
            return Result_Err((d_1_refused_k_).value)
        elif True:
            return Result_Ok(Widen.default__.Widens(root, root_k))

    @staticmethod
    def KeywordCount(root):
        d_0_refused_ = default__.Admit(root)
        if (d_0_refused_).is_Some:
            return Result_Err((d_0_refused_).value)
        elif True:
            return Result_Ok(Widen.default__.KeywordCount(root))

    @staticmethod
    def RemoveAt(root, p):
        d_0_refused_ = default__.Admit(root)
        if (d_0_refused_).is_Some:
            return Result_Err((d_0_refused_).value)
        elif True:
            d_1_removal_ = Widen.default__.RemoveAt(root, p)
            if (d_1_removal_).is_NotRemovable:
                return Result_Err(Error_BadPointer())
            elif True:
                return Result_Ok((d_1_removal_).root)

    @staticmethod
    def IsMonotone(root, p):
        d_0_refused_ = default__.Admit(root)
        if (d_0_refused_).is_Some:
            return Result_Err((d_0_refused_).value)
        elif (Widen.default__.RemoveAt(root, p)).is_NotRemovable:
            return Result_Err(Error_BadPointer())
        elif True:
            return Result_Ok(Widen.default__.IsMonotone(root, p))

    @staticmethod
    def Strip(root):
        d_0_refused_ = default__.Admit(root)
        if (d_0_refused_).is_Some:
            return Result_Err((d_0_refused_).value)
        elif True:
            return Result_Ok(Canon.default__.Strip(root))

    @staticmethod
    def Includes(root, root_k, depth, comparisons):
        d_0_refused_ = default__.Admit(root)
        d_1_refused_k_ = default__.Admit(root_k)
        if (d_0_refused_).is_Some:
            return Result_Err((d_0_refused_).value)
        elif (d_1_refused_k_).is_Some:
            return Result_Err((d_1_refused_k_).value)
        elif True:
            return Result_Ok(Include.default__.Includes(depth, comparisons, root, root_k))

    @_dafny.classproperty
    def Version(instance):
        return _dafny.SeqWithoutIsStrInference(map(_dafny.CodePoint, "0.1.0"))

class Error:
    @_dafny.classproperty
    def AllSingletonConstructors(cls):
        return [Error_NotWellFormed(), Error_NotGuarded(), Error_BadPointer(), Error_NotNaive()]
    @classmethod
    def default(cls, ):
        return lambda: Error_NotWellFormed()
    def __ne__(self, __o: object) -> bool:
        return not self.__eq__(__o)
    @property
    def is_NotWellFormed(self) -> bool:
        return isinstance(self, Error_NotWellFormed)
    @property
    def is_NotGuarded(self) -> bool:
        return isinstance(self, Error_NotGuarded)
    @property
    def is_BadPointer(self) -> bool:
        return isinstance(self, Error_BadPointer)
    @property
    def is_NotNaive(self) -> bool:
        return isinstance(self, Error_NotNaive)

class Error_NotWellFormed(Error, NamedTuple('NotWellFormed', [])):
    def __dafnystr__(self) -> str:
        return f'Api.Error.NotWellFormed'
    def __eq__(self, __o: object) -> bool:
        return isinstance(__o, Error_NotWellFormed)
    def __hash__(self) -> int:
        return super().__hash__()

class Error_NotGuarded(Error, NamedTuple('NotGuarded', [])):
    def __dafnystr__(self) -> str:
        return f'Api.Error.NotGuarded'
    def __eq__(self, __o: object) -> bool:
        return isinstance(__o, Error_NotGuarded)
    def __hash__(self) -> int:
        return super().__hash__()

class Error_BadPointer(Error, NamedTuple('BadPointer', [])):
    def __dafnystr__(self) -> str:
        return f'Api.Error.BadPointer'
    def __eq__(self, __o: object) -> bool:
        return isinstance(__o, Error_BadPointer)
    def __hash__(self) -> int:
        return super().__hash__()

class Error_NotNaive(Error, NamedTuple('NotNaive', [])):
    def __dafnystr__(self) -> str:
        return f'Api.Error.NotNaive'
    def __eq__(self, __o: object) -> bool:
        return isinstance(__o, Error_NotNaive)
    def __hash__(self) -> int:
        return super().__hash__()


class Result:
    @classmethod
    def default(cls, ):
        return lambda: Result_Err(Error.default()())
    def __ne__(self, __o: object) -> bool:
        return not self.__eq__(__o)
    @property
    def is_Ok(self) -> bool:
        return isinstance(self, Result_Ok)
    @property
    def is_Err(self) -> bool:
        return isinstance(self, Result_Err)

class Result_Ok(Result, NamedTuple('Ok', [('value', Any)])):
    def __dafnystr__(self) -> str:
        return f'Api.Result.Ok({_dafny.string_of(self.value)})'
    def __eq__(self, __o: object) -> bool:
        return isinstance(__o, Result_Ok) and self.value == __o.value
    def __hash__(self) -> int:
        return super().__hash__()

class Result_Err(Result, NamedTuple('Err', [('error', Any)])):
    def __dafnystr__(self) -> str:
        return f'Api.Result.Err({_dafny.string_of(self.error)})'
    def __eq__(self, __o: object) -> bool:
        return isinstance(__o, Result_Err) and self.error == __o.error
    def __hash__(self) -> int:
        return super().__hash__()

