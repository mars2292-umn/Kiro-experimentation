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

# Module: Disjoint

class default__:
    def  __init__(self):
        pass

    @staticmethod
    def Decide(p, name):
        source0_ = p
        if True:
            d_0_source_ = source0_
            return Decided_Unknown()

    @staticmethod
    def MatchedByNoPattern(k, name):
        d_0_entries_ = Widen.default__.PatternEntries((k).patternProperties)
        def lambda0_(forall_var_0_):
            d_1_i_: int = forall_var_0_
            return not (((0) <= (d_1_i_)) and ((d_1_i_) < (len(d_0_entries_)))) or ((default__.Decide(((d_0_entries_)[d_1_i_])[0], name)).is_Miss)

        return _dafny.quantifier(_dafny.IntegerRange(0, len(d_0_entries_)), True, lambda0_)

    @staticmethod
    def Readable(k, name):
        d_0_entries_ = Widen.default__.PatternEntries((k).patternProperties)
        def lambda0_(forall_var_0_):
            d_1_i_: int = forall_var_0_
            return not (((0) <= (d_1_i_)) and ((d_1_i_) < (len(d_0_entries_)))) or (not((default__.Decide(((d_0_entries_)[d_1_i_])[0], name)).is_Unknown))

        return (_dafny.quantifier(_dafny.IntegerRange(0, len(d_0_entries_)), True, lambda0_)) and (default__.NamesReadable(k, name))

    @staticmethod
    def NamesReadable(k, name):
        return not (((((k).propertyNames).is_Some) and ((((k).propertyNames).value).is_Node)) and ((((((k).propertyNames).value).keywords).pattern).is_Some)) or (not((default__.Decide((((((k).propertyNames).value).keywords).pattern).value, name)).is_Unknown))

    @staticmethod
    def ValuesOf(s):
        if not((s).is_Node):
            return Values_Anything()
        elif True:
            d_0_k_ = (s).keywords
            if ((d_0_k_).const__).is_Some:
                if (((d_0_k_).enum_).is_Some) and ((((d_0_k_).const__).value) not in (((d_0_k_).enum_).value)):
                    return Values_Only(_dafny.SeqWithoutIsStrInference([]))
                elif True:
                    return Values_Only(_dafny.SeqWithoutIsStrInference([((d_0_k_).const__).value]))
            elif ((d_0_k_).enum_).is_Some:
                return Values_Only(((d_0_k_).enum_).value)
            elif True:
                return Values_Anything()

    @staticmethod
    def NoCommon(a, b):
        def lambda0_(forall_var_0_):
            d_0_i_: int = forall_var_0_
            return not (((0) <= (d_0_i_)) and ((d_0_i_) < (len(a)))) or (((a)[d_0_i_]) not in (b))

        return _dafny.quantifier(_dafny.IntegerRange(0, len(a)), True, lambda0_)

    @staticmethod
    def Position(entries, name):
        hresult_: Schema.Option = Schema.Option.default()()
        d_0_i_: int
        d_0_i_ = len(entries)
        while (d_0_i_) > (0):
            if (((entries)[(d_0_i_) - (1)])[0]) == (name):
                hresult_ = Schema.Option_Some((d_0_i_) - (1))
                return hresult_
            d_0_i_ = (d_0_i_) - (1)
        hresult_ = Schema.Option_None()
        return hresult_
        return hresult_

    @staticmethod
    def Requires(k, name):
        return (((k).required).is_Some) and ((name) in (((k).required).value))

    @staticmethod
    def ObjectsOnly(k):
        return ((k).type__) == (Schema.Option_Some(_dafny.SeqWithoutIsStrInference([_dafny.SeqWithoutIsStrInference(map(_dafny.CodePoint, "object"))])))

    @staticmethod
    def ValuesApart(k1, k2, name):
        d_0_e1_ = Widen.default__.Entries((k1).properties)
        d_1_e2_ = Widen.default__.Entries((k2).properties)
        d_2_p1_ = default__.Position(d_0_e1_, name)
        d_3_p2_ = default__.Position(d_1_e2_, name)
        def iife0_(_pat_let85_0):
            def iife1_(d_4_s1_):
                def iife2_(_pat_let85_1):
                    def iife3_(d_5_s2_):
                        return (((d_4_s1_).is_Only) and ((d_5_s2_).is_Only)) and (default__.NoCommon((d_4_s1_).values, (d_5_s2_).values))
                    return iife3_(_pat_let85_1)
                return iife2_(default__.ValuesOf(((d_1_e2_)[(d_3_p2_).value])[1]))
            return iife1_(_pat_let85_0)
        return (((d_2_p1_).is_Some) and ((d_3_p2_).is_Some)) and (iife0_(default__.ValuesOf(((d_0_e1_)[(d_2_p1_).value])[1])))

    @staticmethod
    def Forbids(k, name):
        d_0_entries_ = Widen.default__.Entries((k).properties)
        d_1_p_ = default__.Position(d_0_entries_, name)
        if (d_1_p_).is_Some:
            return ((((d_0_entries_)[(d_1_p_).value])[1]).is_False) and (default__.Readable(k, name))
        elif True:
            return ((default__.MatchedByNoPattern(k, name)) and (default__.NamesReadable(k, name))) and (((k).additionalProperties) == (Schema.Option_Some(Schema.Schema_False())))

    @staticmethod
    def ApartAt(k1, k2, name):
        return ((default__.Requires(k1, name)) and (default__.Readable(k1, name))) and ((((default__.Requires(k2, name)) and (default__.Readable(k2, name))) and (default__.ValuesApart(k1, k2, name))) or (default__.Forbids(k2, name)))

    @staticmethod
    def ApartBy(k1, k2):
        def lambda0_(exists_var_0_):
            d_0_i_: int = exists_var_0_
            return (((0) <= (d_0_i_)) and ((d_0_i_) < (len(((k1).required).value)))) and (default__.ApartAt(k1, k2, (((k1).required).value)[d_0_i_]))

        return (((k1).required).is_Some) and (_dafny.quantifier(_dafny.IntegerRange(0, len(((k1).required).value)), False, lambda0_))

    @staticmethod
    def Disjoint(root, b1, b2):
        return ((((((b1).is_Node) and ((b2).is_Node)) and ((((b1).keywords).ref).is_None)) and ((((b2).keywords).ref).is_None)) and ((default__.ObjectsOnly((b1).keywords)) or (default__.ObjectsOnly((b2).keywords)))) and ((default__.ApartBy((b1).keywords, (b2).keywords)) or (default__.ApartBy((b2).keywords, (b1).keywords)))

    @staticmethod
    def Pairwise(root, bs):
        def lambda0_(forall_var_0_):
            def lambda1_(forall_var_1_):
                d_1_j_: int = forall_var_1_
                return not ((((0) <= (d_0_i_)) and ((d_0_i_) < (d_1_j_))) and ((d_1_j_) < (len(bs)))) or (default__.Disjoint(root, (bs)[d_0_i_], (bs)[d_1_j_]))

            d_0_i_: int = forall_var_0_
            return _dafny.quantifier(_dafny.IntegerRange((d_0_i_) + (1), len(bs)), True, lambda1_)

        return _dafny.quantifier(_dafny.IntegerRange(0, len(bs)), True, lambda0_)

    @staticmethod
    def Below(s, p):
        while True:
            with _dafny.label():
                if (p) == (_dafny.SeqWithoutIsStrInference([])):
                    return Schema.Option_Some(s)
                elif not((s).is_Node):
                    return Schema.Option_None()
                elif True:
                    d_0_slot_ = Widen.default__.SlotOf((s).keywords, (p)[0], _dafny.SeqWithoutIsStrInference((p)[1::]))
                    if (d_0_slot_).is_None:
                        return Schema.Option_None()
                    elif True:
                        in0_ = Widen.default__.Child((s).keywords, ((d_0_slot_).value)[0])
                        in1_ = ((d_0_slot_).value)[1]
                        s = in0_
                        p = in1_
                        raise _dafny.TailCall()
                break

    @staticmethod
    def At(root, p):
        if ((len(p)) >= (2)) and (((p)[0]) == (_dafny.SeqWithoutIsStrInference(map(_dafny.CodePoint, "$defs")))):
            if ((p)[1]) in ((root).defs):
                return default__.Below(((root).defs)[(p)[1]], _dafny.SeqWithoutIsStrInference((p)[2::]))
            elif True:
                return Schema.Option_None()
        elif True:
            return default__.Below((root).schema, p)


class Decided:
    @_dafny.classproperty
    def AllSingletonConstructors(cls):
        return [Decided_Hit(), Decided_Miss(), Decided_Unknown()]
    @classmethod
    def default(cls, ):
        return lambda: Decided_Hit()
    def __ne__(self, __o: object) -> bool:
        return not self.__eq__(__o)
    @property
    def is_Hit(self) -> bool:
        return isinstance(self, Decided_Hit)
    @property
    def is_Miss(self) -> bool:
        return isinstance(self, Decided_Miss)
    @property
    def is_Unknown(self) -> bool:
        return isinstance(self, Decided_Unknown)

class Decided_Hit(Decided, NamedTuple('Hit', [])):
    def __dafnystr__(self) -> str:
        return f'Disjoint.Decided.Hit'
    def __eq__(self, __o: object) -> bool:
        return isinstance(__o, Decided_Hit)
    def __hash__(self) -> int:
        return super().__hash__()

class Decided_Miss(Decided, NamedTuple('Miss', [])):
    def __dafnystr__(self) -> str:
        return f'Disjoint.Decided.Miss'
    def __eq__(self, __o: object) -> bool:
        return isinstance(__o, Decided_Miss)
    def __hash__(self) -> int:
        return super().__hash__()

class Decided_Unknown(Decided, NamedTuple('Unknown', [])):
    def __dafnystr__(self) -> str:
        return f'Disjoint.Decided.Unknown'
    def __eq__(self, __o: object) -> bool:
        return isinstance(__o, Decided_Unknown)
    def __hash__(self) -> int:
        return super().__hash__()


class Values:
    @classmethod
    def default(cls, ):
        return lambda: Values_Anything()
    def __ne__(self, __o: object) -> bool:
        return not self.__eq__(__o)
    @property
    def is_Anything(self) -> bool:
        return isinstance(self, Values_Anything)
    @property
    def is_Only(self) -> bool:
        return isinstance(self, Values_Only)

class Values_Anything(Values, NamedTuple('Anything', [])):
    def __dafnystr__(self) -> str:
        return f'Disjoint.Values.Anything'
    def __eq__(self, __o: object) -> bool:
        return isinstance(__o, Values_Anything)
    def __hash__(self) -> int:
        return super().__hash__()

class Values_Only(Values, NamedTuple('Only', [('values', Any)])):
    def __dafnystr__(self) -> str:
        return f'Disjoint.Values.Only({_dafny.string_of(self.values)})'
    def __eq__(self, __o: object) -> bool:
        return isinstance(__o, Values_Only) and self.values == __o.values
    def __hash__(self) -> int:
        return super().__hash__()

