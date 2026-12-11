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

# Module: Check

class default__:
    def  __init__(self):
        pass

    @staticmethod
    def Blame(kw):
        return Found_Fail(_dafny.SeqWithoutIsStrInference([Valid.default__.Name(kw)]), False, _dafny.SeqWithoutIsStrInference([]))

    @staticmethod
    def Under(f, steps, into):
        return Found_Fail(((f).keyword if (f).anchored else (steps) + ((f).keyword)), (f).anchored, (into) + ((f).instance))

    @staticmethod
    def InEntry(f, name):
        if (f).anchored:
            return f
        elif True:
            return Found_Fail((_dafny.SeqWithoutIsStrInference([_dafny.SeqWithoutIsStrInference(map(_dafny.CodePoint, "$defs")), name])) + ((f).keyword), True, (f).instance)

    @staticmethod
    def Passes(k, kw, v, o):
        source0_ = kw
        if True:
            if source0_.is_KType:
                def lambda0_(exists_var_0_):
                    d_0_i_: int = exists_var_0_
                    return (((0) <= (d_0_i_)) and ((d_0_i_) < (len(((k).type__).value)))) and (Valid.default__.HasType(v, (((k).type__).value)[d_0_i_]))

                return (((k).type__).is_None) or (_dafny.quantifier(_dafny.IntegerRange(0, len(((k).type__).value)), False, lambda0_))
        if True:
            if source0_.is_KEnum:
                return (((k).enum_).is_None) or ((v) in (((k).enum_).value))
        if True:
            if source0_.is_KConst:
                return (((k).const__).is_None) or ((((k).const__).value) == (v))
        if True:
            if source0_.is_KFormat:
                return ((not((v).is_Str)) or (((k).format_).is_None)) or ((o).format_(((k).format_).value, (v).s))
        if True:
            if source0_.is_KPattern:
                return ((not((v).is_Str)) or (((k).pattern).is_None)) or (Valid.default__.Matches(o, ((k).pattern).value, (v).s))
        if True:
            if source0_.is_KMinLength:
                return ((not((v).is_Str)) or (((k).minLength).is_None)) or ((((k).minLength).value) <= (len((v).s)))
        if True:
            if source0_.is_KMaxLength:
                return ((not((v).is_Str)) or (((k).maxLength).is_None)) or ((len((v).s)) <= (((k).maxLength).value))
        if True:
            if source0_.is_KMinimum:
                return ((not((v).is_Num)) or (((k).minimum).is_None)) or ((((k).minimum).value) <= ((v).n))
        if True:
            if source0_.is_KMaximum:
                return ((not((v).is_Num)) or (((k).maximum).is_None)) or (((v).n) <= (((k).maximum).value))
        if True:
            if source0_.is_KExclusiveMinimum:
                return ((not((v).is_Num)) or (((k).exclusiveMinimum).is_None)) or ((((k).exclusiveMinimum).value) < ((v).n))
        if True:
            if source0_.is_KExclusiveMaximum:
                return ((not((v).is_Num)) or (((k).exclusiveMaximum).is_None)) or (((v).n) < (((k).exclusiveMaximum).value))
        if True:
            if source0_.is_KMinItems:
                return ((not((v).is_Arr)) or (((k).minItems).is_None)) or ((((k).minItems).value) <= (len((v).items)))
        if True:
            if source0_.is_KMaxItems:
                return ((not((v).is_Arr)) or (((k).maxItems).is_None)) or ((len((v).items)) <= (((k).maxItems).value))
        if True:
            if source0_.is_KUniqueItems:
                return ((not((v).is_Arr)) or (((k).uniqueItems) != (Schema.Option_Some(True)))) or (default__.Distinct((v).items))
        if True:
            if source0_.is_KMinProperties:
                return ((not((v).is_Obj)) or (((k).minProperties).is_None)) or ((((k).minProperties).value) <= (len((v).members)))
        if True:
            if source0_.is_KMaxProperties:
                return ((not((v).is_Obj)) or (((k).maxProperties).is_None)) or ((len((v).members)) <= (((k).maxProperties).value))
        if True:
            if source0_.is_KRequired:
                return ((not((v).is_Obj)) or (((k).required).is_None)) or (default__.HasKeys((v).members, ((k).required).value))
        if True:
            if source0_.is_KDependentRequired:
                def lambda1_(forall_var_0_):
                    d_1_d_: int = forall_var_0_
                    return not (((0) <= (d_1_d_)) and ((d_1_d_) < (len(((k).dependentRequired).value)))) or ((not(Valid.default__.HasKey((v).members, ((((k).dependentRequired).value)[d_1_d_])[0]))) or (default__.HasKeys((v).members, ((((k).dependentRequired).value)[d_1_d_])[1])))

                return ((not((v).is_Obj)) or (((k).dependentRequired).is_None)) or (_dafny.quantifier(_dafny.IntegerRange(0, len(((k).dependentRequired).value)), True, lambda1_))
        if True:
            return True

    @staticmethod
    def Distinct(items):
        def lambda0_(forall_var_0_):
            def lambda1_(forall_var_1_):
                d_1_j_: int = forall_var_1_
                return not ((((0) <= (d_0_i_)) and ((d_0_i_) < (d_1_j_))) and ((d_1_j_) < (len(items)))) or (((items)[d_0_i_]) != ((items)[d_1_j_]))

            d_0_i_: int = forall_var_0_
            return _dafny.quantifier(_dafny.IntegerRange((d_0_i_) + (1), len(items)), True, lambda1_)

        return _dafny.quantifier(_dafny.IntegerRange(0, len(items)), True, lambda0_)

    @staticmethod
    def HasKeys(members, keys):
        def lambda0_(forall_var_0_):
            d_0_i_: int = forall_var_0_
            return not (((0) <= (d_0_i_)) and ((d_0_i_) < (len(keys)))) or (Valid.default__.HasKey(members, (keys)[d_0_i_]))

        return _dafny.quantifier(_dafny.IntegerRange(0, len(keys)), True, lambda0_)

    @staticmethod
    def CheckValueKeywords(k, v, o):
        if not(default__.Passes(k, Valid.Keyword_KType(), v, o)):
            return default__.Blame(Valid.Keyword_KType())
        elif not(default__.Passes(k, Valid.Keyword_KEnum(), v, o)):
            return default__.Blame(Valid.Keyword_KEnum())
        elif not(default__.Passes(k, Valid.Keyword_KConst(), v, o)):
            return default__.Blame(Valid.Keyword_KConst())
        elif not(default__.Passes(k, Valid.Keyword_KFormat(), v, o)):
            return default__.Blame(Valid.Keyword_KFormat())
        elif not(default__.Passes(k, Valid.Keyword_KPattern(), v, o)):
            return default__.Blame(Valid.Keyword_KPattern())
        elif not(default__.Passes(k, Valid.Keyword_KMinLength(), v, o)):
            return default__.Blame(Valid.Keyword_KMinLength())
        elif not(default__.Passes(k, Valid.Keyword_KMaxLength(), v, o)):
            return default__.Blame(Valid.Keyword_KMaxLength())
        elif not(default__.Passes(k, Valid.Keyword_KMinimum(), v, o)):
            return default__.Blame(Valid.Keyword_KMinimum())
        elif not(default__.Passes(k, Valid.Keyword_KMaximum(), v, o)):
            return default__.Blame(Valid.Keyword_KMaximum())
        elif not(default__.Passes(k, Valid.Keyword_KExclusiveMinimum(), v, o)):
            return default__.Blame(Valid.Keyword_KExclusiveMinimum())
        elif not(default__.Passes(k, Valid.Keyword_KExclusiveMaximum(), v, o)):
            return default__.Blame(Valid.Keyword_KExclusiveMaximum())
        elif not(default__.Passes(k, Valid.Keyword_KMinItems(), v, o)):
            return default__.Blame(Valid.Keyword_KMinItems())
        elif not(default__.Passes(k, Valid.Keyword_KMaxItems(), v, o)):
            return default__.Blame(Valid.Keyword_KMaxItems())
        elif not(default__.Passes(k, Valid.Keyword_KUniqueItems(), v, o)):
            return default__.Blame(Valid.Keyword_KUniqueItems())
        elif not(default__.Passes(k, Valid.Keyword_KMinProperties(), v, o)):
            return default__.Blame(Valid.Keyword_KMinProperties())
        elif not(default__.Passes(k, Valid.Keyword_KMaxProperties(), v, o)):
            return default__.Blame(Valid.Keyword_KMaxProperties())
        elif not(default__.Passes(k, Valid.Keyword_KRequired(), v, o)):
            return default__.Blame(Valid.Keyword_KRequired())
        elif not(default__.Passes(k, Valid.Keyword_KDependentRequired(), v, o)):
            return default__.Blame(Valid.Keyword_KDependentRequired())
        elif True:
            return Found_Ok()

    @staticmethod
    def CheckAt(root, s, v, o):
        source0_ = s
        if True:
            if source0_.is_True:
                return Found_Ok()
        if True:
            if source0_.is_False:
                return Found_Fail(_dafny.SeqWithoutIsStrInference([]), False, _dafny.SeqWithoutIsStrInference([]))
        if True:
            d_0_k_ = source0_.keywords
            d_1_a_ = default__.CheckValueKeywords(d_0_k_, v, o)
            if (d_1_a_).is_Fail:
                return d_1_a_
            elif True:
                d_2_b_ = default__.CheckSame(root, s, v, o)
                if (d_2_b_).is_Fail:
                    return d_2_b_
                elif (v).is_Arr:
                    return default__.CheckArray(root, s, v, o)
                elif (v).is_Obj:
                    return default__.CheckObject(root, s, v, o)
                elif True:
                    return Found_Ok()

    @staticmethod
    def CheckSame(root, s, v, o):
        d_0_a_ = default__.CheckRef(root, s, v, o)
        if (d_0_a_).is_Fail:
            return d_0_a_
        elif True:
            d_1_b_ = default__.CheckAllOf(root, s, v, o)
            if (d_1_b_).is_Fail:
                return d_1_b_
            elif True:
                d_2_c_ = default__.CheckAnyOf(root, s, v, o)
                if (d_2_c_).is_Fail:
                    return d_2_c_
                elif True:
                    d_3_d_ = default__.CheckOneOf(root, s, v, o)
                    if (d_3_d_).is_Fail:
                        return d_3_d_
                    elif True:
                        d_4_e_ = default__.CheckNot(root, s, v, o)
                        if (d_4_e_).is_Fail:
                            return d_4_e_
                        elif True:
                            return default__.CheckConditional(root, s, v, o)

    @staticmethod
    def CheckRef(root, s, v, o):
        d_0_k_ = (s).keywords
        if ((d_0_k_).ref).is_None:
            return Found_Ok()
        elif True:
            d_1_a_ = default__.CheckAt(root, ((root).defs)[((d_0_k_).ref).value], v, o)
            if (d_1_a_).is_Fail:
                return default__.InEntry(d_1_a_, ((d_0_k_).ref).value)
            elif True:
                return Found_Ok()

    @staticmethod
    def CheckAllOf(root, s, v, o):
        d_0_k_ = (s).keywords
        if ((d_0_k_).allOf).is_Schemas:
            return default__.EachOf(root, ((d_0_k_).allOf).value, v, o, 0)
        elif True:
            return Found_Ok()

    @staticmethod
    def CheckAnyOf(root, s, v, o):
        d_0_k_ = (s).keywords
        if (((d_0_k_).anyOf).is_Schemas) and (not(default__.AnyOf(root, ((d_0_k_).anyOf).value, v, o, 0))):
            return default__.Blame(Valid.Keyword_KAnyOf())
        elif True:
            return Found_Ok()

    @staticmethod
    def CheckOneOf(root, s, v, o):
        d_0_k_ = (s).keywords
        if (((d_0_k_).oneOf).is_Schemas) and ((default__.CountOf(root, ((d_0_k_).oneOf).value, v, o, 0)) != (1)):
            return default__.Blame(Valid.Keyword_KOneOf())
        elif True:
            return Found_Ok()

    @staticmethod
    def CheckNot(root, s, v, o):
        d_0_k_ = (s).keywords
        if (((d_0_k_).not_).is_Some) and ((default__.CheckAt(root, ((d_0_k_).not_).value, v, o)).is_Ok):
            return default__.Blame(Valid.Keyword_KNot())
        elif True:
            return Found_Ok()

    @staticmethod
    def CheckConditional(root, s, v, o):
        d_0_k_ = (s).keywords
        if ((d_0_k_).if__).is_None:
            return Found_Ok()
        elif (default__.CheckAt(root, ((d_0_k_).if__).value, v, o)).is_Ok:
            d_1_c_ = (default__.CheckAt(root, ((d_0_k_).then__).value, v, o) if ((d_0_k_).then__).is_Some else Found_Ok())
            if (d_1_c_).is_Fail:
                return default__.Under(d_1_c_, _dafny.SeqWithoutIsStrInference([Valid.default__.Name(Valid.Keyword_KThen())]), _dafny.SeqWithoutIsStrInference([]))
            elif True:
                return Found_Ok()
        elif True:
            d_2_c_ = (default__.CheckAt(root, ((d_0_k_).else__).value, v, o) if ((d_0_k_).else__).is_Some else Found_Ok())
            if (d_2_c_).is_Fail:
                return default__.Under(d_2_c_, _dafny.SeqWithoutIsStrInference([Valid.default__.Name(Valid.Keyword_KElse())]), _dafny.SeqWithoutIsStrInference([]))
            elif True:
                return Found_Ok()

    @staticmethod
    def EachOf(root, schemas, v, o, i):
        hresult_: Found = Found.default()()
        hi0_ = len(schemas)
        for d_0_j_ in range(i, hi0_):
            d_1_r_: Found
            d_1_r_ = default__.CheckAt(root, (schemas)[d_0_j_], v, o)
            if (d_1_r_).is_Fail:
                hresult_ = default__.Under(d_1_r_, _dafny.SeqWithoutIsStrInference([Valid.default__.Name(Valid.Keyword_KAllOf()), Json.default__.NatToDecimal(d_0_j_)]), _dafny.SeqWithoutIsStrInference([]))
                return hresult_
        hresult_ = Found_Ok()
        return hresult_
        return hresult_

    @staticmethod
    def AnyOf(root, schemas, v, o, i):
        hresult_: bool = False
        hi0_ = len(schemas)
        for d_0_j_ in range(i, hi0_):
            d_1_r_: Found
            d_1_r_ = default__.CheckAt(root, (schemas)[d_0_j_], v, o)
            if (d_1_r_).is_Ok:
                hresult_ = True
                return hresult_
        hresult_ = False
        return hresult_
        return hresult_

    @staticmethod
    def CountOf(root, schemas, v, o, i):
        hresult_: int = int(0)
        d_0_count_: int
        d_0_count_ = 0
        d_1_j_: int
        d_1_j_ = len(schemas)
        while (d_1_j_) > (i):
            d_1_j_ = (d_1_j_) - (1)
            d_2_r_: Found
            d_2_r_ = default__.CheckAt(root, (schemas)[d_1_j_], v, o)
            if (d_2_r_).is_Ok:
                d_0_count_ = (d_0_count_) + (1)
        hresult_ = d_0_count_
        return hresult_
        return hresult_

    @staticmethod
    def CheckArray(root, s, v, o):
        d_0_k_ = (s).keywords
        d_1_a_ = (default__.Prefix(root, s, v, o, 0) if ((d_0_k_).prefixItems).is_Schemas else Found_Ok())
        if (d_1_a_).is_Fail:
            return d_1_a_
        elif True:
            d_2_start_ = (Valid.default__.PrefixLength(d_0_k_) if (Valid.default__.PrefixLength(d_0_k_)) < (len((v).items)) else len((v).items))
            d_3_b_ = (default__.Items(root, s, v, o, d_2_start_) if ((d_0_k_).items).is_Some else Found_Ok())
            if (d_3_b_).is_Fail:
                return d_3_b_
            elif (((d_0_k_).contains).is_Some) and (not(default__.AnyItem(root, s, v, o, 0))):
                return default__.Blame(Valid.Keyword_KContains())
            elif True:
                return Found_Ok()

    @staticmethod
    def Prefix(root, s, v, o, i):
        hresult_: Found = Found.default()()
        d_0_schemas_: _dafny.Seq
        d_0_schemas_ = (((s).keywords).prefixItems).value
        d_1_end_: int
        if (len(d_0_schemas_)) < (len((v).items)):
            d_1_end_ = len(d_0_schemas_)
        elif True:
            d_1_end_ = len((v).items)
        d_2_j_: int
        d_2_j_ = i
        while (d_2_j_) < (d_1_end_):
            d_3_r_: Found
            d_3_r_ = default__.CheckAt(root, (d_0_schemas_)[d_2_j_], ((v).items)[d_2_j_], o)
            if (d_3_r_).is_Fail:
                hresult_ = default__.Under(d_3_r_, _dafny.SeqWithoutIsStrInference([Valid.default__.Name(Valid.Keyword_KPrefixItems()), Json.default__.NatToDecimal(d_2_j_)]), _dafny.SeqWithoutIsStrInference([Json.default__.NatToDecimal(d_2_j_)]))
                return hresult_
            d_2_j_ = (d_2_j_) + (1)
        hresult_ = Found_Ok()
        return hresult_
        return hresult_

    @staticmethod
    def Items(root, s, v, o, i):
        hresult_: Found = Found.default()()
        hi0_ = len((v).items)
        for d_0_j_ in range(i, hi0_):
            d_1_r_: Found
            d_1_r_ = default__.CheckAt(root, (((s).keywords).items).value, ((v).items)[d_0_j_], o)
            if (d_1_r_).is_Fail:
                hresult_ = default__.Under(d_1_r_, _dafny.SeqWithoutIsStrInference([Valid.default__.Name(Valid.Keyword_KItems())]), _dafny.SeqWithoutIsStrInference([Json.default__.NatToDecimal(d_0_j_)]))
                return hresult_
        hresult_ = Found_Ok()
        return hresult_
        return hresult_

    @staticmethod
    def AnyItem(root, s, v, o, i):
        hresult_: bool = False
        hi0_ = len((v).items)
        for d_0_j_ in range(i, hi0_):
            d_1_r_: Found
            d_1_r_ = default__.CheckAt(root, (((s).keywords).contains).value, ((v).items)[d_0_j_], o)
            if (d_1_r_).is_Ok:
                hresult_ = True
                return hresult_
        hresult_ = False
        return hresult_
        return hresult_

    @staticmethod
    def CheckObject(root, s, v, o):
        d_0_k_ = (s).keywords
        d_1_a_ = (default__.Members(root, s, v, o, 0) if ((((d_0_k_).properties).is_Properties) or (((d_0_k_).patternProperties).is_Patterns)) or (((d_0_k_).additionalProperties).is_Some) else Found_Ok())
        if (d_1_a_).is_Fail:
            return d_1_a_
        elif (((d_0_k_).propertyNames).is_Some) and (not(default__.AllKeys(root, s, v, o, 0))):
            return default__.Blame(Valid.Keyword_KPropertyNames())
        elif True:
            return Found_Ok()

    @staticmethod
    def Members(root, s, v, o, m):
        hresult_: Found = Found.default()()
        hi0_ = len((v).members)
        for d_0_j_ in range(m, hi0_):
            d_1_r_: Found
            d_1_r_ = default__.CheckMember(root, s, v, o, d_0_j_)
            if (d_1_r_).is_Fail:
                hresult_ = d_1_r_
                return hresult_
        hresult_ = Found_Ok()
        return hresult_
        return hresult_

    @staticmethod
    def CheckMember(root, s, v, o, m):
        d_0_k_ = (s).keywords
        d_1_key_ = (((v).members)[m])[0]
        d_2_a_ = (default__.Named(root, s, v, o, m, 0) if ((d_0_k_).properties).is_Properties else Found_Ok())
        if (d_2_a_).is_Fail:
            return d_2_a_
        elif True:
            d_3_b_ = (default__.Matched(root, s, v, o, m, 0) if ((d_0_k_).patternProperties).is_Patterns else Found_Ok())
            if (d_3_b_).is_Fail:
                return d_3_b_
            elif (((d_0_k_).additionalProperties).is_Some) and (Valid.default__.IsAdditional(d_0_k_, d_1_key_, o)):
                d_4_c_ = default__.CheckAt(root, ((d_0_k_).additionalProperties).value, (((v).members)[m])[1], o)
                if (d_4_c_).is_Fail:
                    return default__.Under(d_4_c_, _dafny.SeqWithoutIsStrInference([Valid.default__.Name(Valid.Keyword_KAdditionalProperties())]), _dafny.SeqWithoutIsStrInference([d_1_key_]))
                elif True:
                    return Found_Ok()
            elif True:
                return Found_Ok()

    @staticmethod
    def Named(root, s, v, o, m, p):
        hresult_: Found = Found.default()()
        d_0_entries_: _dafny.Seq
        d_0_entries_ = (((s).keywords).properties).value
        d_1_key_: _dafny.Seq
        d_1_key_ = (((v).members)[m])[0]
        hi0_ = len(d_0_entries_)
        for d_2_q_ in range(p, hi0_):
            if (((d_0_entries_)[d_2_q_])[0]) == (d_1_key_):
                d_3_r_: Found
                d_3_r_ = default__.CheckAt(root, ((d_0_entries_)[d_2_q_])[1], (((v).members)[m])[1], o)
                if (d_3_r_).is_Fail:
                    hresult_ = default__.Under(d_3_r_, _dafny.SeqWithoutIsStrInference([Valid.default__.Name(Valid.Keyword_KProperties()), d_1_key_]), _dafny.SeqWithoutIsStrInference([d_1_key_]))
                    return hresult_
        hresult_ = Found_Ok()
        return hresult_
        return hresult_

    @staticmethod
    def Matched(root, s, v, o, m, p):
        hresult_: Found = Found.default()()
        d_0_entries_: _dafny.Seq
        d_0_entries_ = (((s).keywords).patternProperties).value
        d_1_key_: _dafny.Seq
        d_1_key_ = (((v).members)[m])[0]
        hi0_ = len(d_0_entries_)
        for d_2_q_ in range(p, hi0_):
            if Valid.default__.Matches(o, ((d_0_entries_)[d_2_q_])[0], d_1_key_):
                d_3_r_: Found
                d_3_r_ = default__.CheckAt(root, ((d_0_entries_)[d_2_q_])[1], (((v).members)[m])[1], o)
                if (d_3_r_).is_Fail:
                    hresult_ = default__.Under(d_3_r_, _dafny.SeqWithoutIsStrInference([Valid.default__.Name(Valid.Keyword_KPatternProperties()), Schema.default__.PatternKey(((d_0_entries_)[d_2_q_])[0])]), _dafny.SeqWithoutIsStrInference([d_1_key_]))
                    return hresult_
        hresult_ = Found_Ok()
        return hresult_
        return hresult_

    @staticmethod
    def AllKeys(root, s, v, o, m):
        hresult_: bool = False
        hi0_ = len((v).members)
        for d_0_j_ in range(m, hi0_):
            d_1_r_: Found
            d_1_r_ = default__.CheckAt(root, (((s).keywords).propertyNames).value, Json.Json_Str((((v).members)[d_0_j_])[0]), o)
            if (d_1_r_).is_Fail:
                hresult_ = False
                return hresult_
        hresult_ = True
        return hresult_
        return hresult_

    @staticmethod
    def Report(f):
        if (f).is_Fail:
            return Verdict_Reject((f).keyword, (f).instance)
        elif True:
            return Verdict_Accept()

    @staticmethod
    def Check(root, v, o):
        return default__.Report(default__.CheckAt(root, (root).schema, v, o))

    @staticmethod
    def CheckEntry(root, name, v, o):
        d_0_f_ = default__.CheckAt(root, ((root).defs)[name], v, o)
        return default__.Report((default__.InEntry(d_0_f_, name) if (d_0_f_).is_Fail else Found_Ok()))


class Verdict:
    @classmethod
    def default(cls, ):
        return lambda: Verdict_Accept()
    def __ne__(self, __o: object) -> bool:
        return not self.__eq__(__o)
    @property
    def is_Accept(self) -> bool:
        return isinstance(self, Verdict_Accept)
    @property
    def is_Reject(self) -> bool:
        return isinstance(self, Verdict_Reject)

class Verdict_Accept(Verdict, NamedTuple('Accept', [])):
    def __dafnystr__(self) -> str:
        return f'Check.Verdict.Accept'
    def __eq__(self, __o: object) -> bool:
        return isinstance(__o, Verdict_Accept)
    def __hash__(self) -> int:
        return super().__hash__()

class Verdict_Reject(Verdict, NamedTuple('Reject', [('keyword', Any), ('instance', Any)])):
    def __dafnystr__(self) -> str:
        return f'Check.Verdict.Reject({_dafny.string_of(self.keyword)}, {_dafny.string_of(self.instance)})'
    def __eq__(self, __o: object) -> bool:
        return isinstance(__o, Verdict_Reject) and self.keyword == __o.keyword and self.instance == __o.instance
    def __hash__(self) -> int:
        return super().__hash__()


class Found:
    @classmethod
    def default(cls, ):
        return lambda: Found_Ok()
    def __ne__(self, __o: object) -> bool:
        return not self.__eq__(__o)
    @property
    def is_Ok(self) -> bool:
        return isinstance(self, Found_Ok)
    @property
    def is_Fail(self) -> bool:
        return isinstance(self, Found_Fail)

class Found_Ok(Found, NamedTuple('Ok', [])):
    def __dafnystr__(self) -> str:
        return f'Check.Found.Ok'
    def __eq__(self, __o: object) -> bool:
        return isinstance(__o, Found_Ok)
    def __hash__(self) -> int:
        return super().__hash__()

class Found_Fail(Found, NamedTuple('Fail', [('keyword', Any), ('anchored', Any), ('instance', Any)])):
    def __dafnystr__(self) -> str:
        return f'Check.Found.Fail({_dafny.string_of(self.keyword)}, {_dafny.string_of(self.anchored)}, {_dafny.string_of(self.instance)})'
    def __eq__(self, __o: object) -> bool:
        return isinstance(__o, Found_Fail) and self.keyword == __o.keyword and self.anchored == __o.anchored and self.instance == __o.instance
    def __hash__(self) -> int:
        return super().__hash__()

