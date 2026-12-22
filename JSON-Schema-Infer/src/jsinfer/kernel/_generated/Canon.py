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
import jsinfer.kernel._generated.Disjoint as Disjoint

# Module: Canon

class default__:
    def  __init__(self):
        pass

    @staticmethod
    def StripSchema(s):
        source0_ = s
        if True:
            if source0_.is_True:
                return Schema.Schema_True()
        if True:
            if source0_.is_False:
                return Schema.Schema_False()
        if True:
            d_0_k_ = source0_.keywords
            def iife0_(_pat_let30_0):
                def iife1_(d_1_dt__update__tmp_h0_):
                    def iife2_(_pat_let31_0):
                        def iife3_(d_2_dt__update_hallOf_h0_):
                            def iife4_(_pat_let32_0):
                                def iife5_(d_3_dt__update_honeOf_h0_):
                                    def iife6_(_pat_let33_0):
                                        def iife7_(d_4_dt__update_hanyOf_h0_):
                                            def iife8_(_pat_let34_0):
                                                def iife9_(d_5_dt__update_hprefixItems_h0_):
                                                    def iife10_(_pat_let35_0):
                                                        def iife11_(d_6_dt__update_helse___h0_):
                                                            def iife12_(_pat_let36_0):
                                                                def iife13_(d_7_dt__update_hthen___h0_):
                                                                    def iife14_(_pat_let37_0):
                                                                        def iife15_(d_8_dt__update_hif___h0_):
                                                                            def iife16_(_pat_let38_0):
                                                                                def iife17_(d_9_dt__update_hnot_h0_):
                                                                                    def iife18_(_pat_let39_0):
                                                                                        def iife19_(d_10_dt__update_hcontains_h0_):
                                                                                            def iife20_(_pat_let40_0):
                                                                                                def iife21_(d_11_dt__update_hitems_h0_):
                                                                                                    def iife22_(_pat_let41_0):
                                                                                                        def iife23_(d_12_dt__update_hpropertyNames_h0_):
                                                                                                            def iife24_(_pat_let42_0):
                                                                                                                def iife25_(d_13_dt__update_hadditionalProperties_h0_):
                                                                                                                    def iife26_(_pat_let43_0):
                                                                                                                        def iife27_(d_14_dt__update_hpatternProperties_h0_):
                                                                                                                            def iife28_(_pat_let44_0):
                                                                                                                                def iife29_(d_15_dt__update_hproperties_h0_):
                                                                                                                                    def iife30_(_pat_let45_0):
                                                                                                                                        def iife31_(d_16_dt__update_hannotations_h0_):
                                                                                                                                            return Schema.Keywords_Keywords((d_1_dt__update__tmp_h0_).type__, d_15_dt__update_hproperties_h0_, (d_1_dt__update__tmp_h0_).required, d_13_dt__update_hadditionalProperties_h0_, d_14_dt__update_hpatternProperties_h0_, d_12_dt__update_hpropertyNames_h0_, d_11_dt__update_hitems_h0_, d_5_dt__update_hprefixItems_h0_, d_10_dt__update_hcontains_h0_, (d_1_dt__update__tmp_h0_).enum_, (d_1_dt__update__tmp_h0_).const__, (d_1_dt__update__tmp_h0_).format_, (d_1_dt__update__tmp_h0_).pattern, (d_1_dt__update__tmp_h0_).minimum, (d_1_dt__update__tmp_h0_).maximum, (d_1_dt__update__tmp_h0_).exclusiveMinimum, (d_1_dt__update__tmp_h0_).exclusiveMaximum, (d_1_dt__update__tmp_h0_).minLength, (d_1_dt__update__tmp_h0_).maxLength, (d_1_dt__update__tmp_h0_).minItems, (d_1_dt__update__tmp_h0_).maxItems, (d_1_dt__update__tmp_h0_).minProperties, (d_1_dt__update__tmp_h0_).maxProperties, (d_1_dt__update__tmp_h0_).uniqueItems, d_4_dt__update_hanyOf_h0_, d_3_dt__update_honeOf_h0_, d_2_dt__update_hallOf_h0_, d_9_dt__update_hnot_h0_, d_8_dt__update_hif___h0_, d_7_dt__update_hthen___h0_, d_6_dt__update_helse___h0_, (d_1_dt__update__tmp_h0_).dependentRequired, (d_1_dt__update__tmp_h0_).ref, d_16_dt__update_hannotations_h0_)
                                                                                                                                        return iife31_(_pat_let45_0)
                                                                                                                                    return iife30_(_dafny.Map({}))
                                                                                                                                return iife29_(_pat_let44_0)
                                                                                                                            return iife28_((Schema.PropertyList_Properties(default__.StripEntries(((d_0_k_).properties).value)) if ((d_0_k_).properties).is_Properties else Schema.PropertyList_NoProperties()))
                                                                                                                        return iife27_(_pat_let43_0)
                                                                                                                    return iife26_((Schema.PatternList_Patterns(default__.StripEntries(((d_0_k_).patternProperties).value)) if ((d_0_k_).patternProperties).is_Patterns else Schema.PatternList_NoPatterns()))
                                                                                                                return iife25_(_pat_let42_0)
                                                                                                            return iife24_((Schema.Option_Some(default__.StripSchema(((d_0_k_).additionalProperties).value)) if ((d_0_k_).additionalProperties).is_Some else Schema.Option_None()))
                                                                                                        return iife23_(_pat_let41_0)
                                                                                                    return iife22_((Schema.Option_Some(default__.StripSchema(((d_0_k_).propertyNames).value)) if ((d_0_k_).propertyNames).is_Some else Schema.Option_None()))
                                                                                                return iife21_(_pat_let40_0)
                                                                                            return iife20_((Schema.Option_Some(default__.StripSchema(((d_0_k_).items).value)) if ((d_0_k_).items).is_Some else Schema.Option_None()))
                                                                                        return iife19_(_pat_let39_0)
                                                                                    return iife18_((Schema.Option_Some(default__.StripSchema(((d_0_k_).contains).value)) if ((d_0_k_).contains).is_Some else Schema.Option_None()))
                                                                                return iife17_(_pat_let38_0)
                                                                            return iife16_((Schema.Option_Some(default__.StripSchema(((d_0_k_).not_).value)) if ((d_0_k_).not_).is_Some else Schema.Option_None()))
                                                                        return iife15_(_pat_let37_0)
                                                                    return iife14_((Schema.Option_Some(default__.StripSchema(((d_0_k_).if__).value)) if ((d_0_k_).if__).is_Some else Schema.Option_None()))
                                                                return iife13_(_pat_let36_0)
                                                            return iife12_((Schema.Option_Some(default__.StripSchema(((d_0_k_).then__).value)) if ((d_0_k_).then__).is_Some else Schema.Option_None()))
                                                        return iife11_(_pat_let35_0)
                                                    return iife10_((Schema.Option_Some(default__.StripSchema(((d_0_k_).else__).value)) if ((d_0_k_).else__).is_Some else Schema.Option_None()))
                                                return iife9_(_pat_let34_0)
                                            return iife8_((Schema.SchemaList_Schemas(default__.StripAll(((d_0_k_).prefixItems).value)) if ((d_0_k_).prefixItems).is_Schemas else Schema.SchemaList_NoSchemas()))
                                        return iife7_(_pat_let33_0)
                                    return iife6_((Schema.SchemaList_Schemas(default__.StripAll(((d_0_k_).anyOf).value)) if ((d_0_k_).anyOf).is_Schemas else Schema.SchemaList_NoSchemas()))
                                return iife5_(_pat_let32_0)
                            return iife4_((Schema.SchemaList_Schemas(default__.StripAll(((d_0_k_).oneOf).value)) if ((d_0_k_).oneOf).is_Schemas else Schema.SchemaList_NoSchemas()))
                        return iife3_(_pat_let31_0)
                    return iife2_((Schema.SchemaList_Schemas(default__.StripAll(((d_0_k_).allOf).value)) if ((d_0_k_).allOf).is_Schemas else Schema.SchemaList_NoSchemas()))
                return iife1_(_pat_let30_0)
            return Schema.Schema_Node(iife0_(d_0_k_))

    @staticmethod
    def StripAll(schemas):
        return _dafny.SeqWithoutIsStrInference([default__.StripSchema((schemas)[d_0_i_]) for d_0_i_ in range(len(schemas))])

    @staticmethod
    def StripEntries(entries):
        return _dafny.SeqWithoutIsStrInference([(((entries)[d_0_i_])[0], default__.StripSchema(((entries)[d_0_i_])[1])) for d_0_i_ in range(len(entries))])

    @staticmethod
    def Strip(root):
        def iife0_():
            coll0_ = _dafny.Map()
            compr_0_: _dafny.Seq
            for compr_0_ in ((root).defs).keys.Elements:
                d_0_name_: _dafny.Seq = compr_0_
                if (d_0_name_) in ((root).defs):
                    coll0_[d_0_name_] = default__.StripSchema(((root).defs)[d_0_name_])
            return _dafny.Map(coll0_)
        return Schema.Root_Root(default__.StripSchema((root).schema), iife0_()
)

    @staticmethod
    def Kind(v):
        source0_ = v
        if True:
            if source0_.is_Null:
                return 0
        if True:
            if source0_.is_Bool:
                return 1
        if True:
            if source0_.is_Num:
                return 2
        if True:
            if source0_.is_Str:
                return 3
        if True:
            if source0_.is_Arr:
                return 4
        if True:
            return 5

    @staticmethod
    def Less(a, b):
        while True:
            with _dafny.label():
                hresult_: bool = False
                if (default__.Kind(a)) != (default__.Kind(b)):
                    hresult_ = (default__.Kind(a)) < (default__.Kind(b))
                    return hresult_
                source0_ = a
                with _dafny.label("match0"):
                    if True:
                        if source0_.is_Null:
                            hresult_ = False
                            return hresult_
                            raise _dafny.Break("match0")
                    if True:
                        if source0_.is_Bool:
                            d_0_x_ = source0_.b
                            hresult_ = (not(d_0_x_)) and ((b).b)
                            return hresult_
                            raise _dafny.Break("match0")
                    if True:
                        if source0_.is_Num:
                            d_1_x_ = source0_.n
                            hresult_ = (d_1_x_) < ((b).n)
                            return hresult_
                            raise _dafny.Break("match0")
                    if True:
                        if source0_.is_Str:
                            d_2_x_ = source0_.s
                            hresult_ = Json.default__.StrLess(d_2_x_, (b).s)
                            return hresult_
                            raise _dafny.Break("match0")
                    if True:
                        if source0_.is_Arr:
                            d_3_xs_ = source0_.items
                            d_4_ys_: _dafny.Seq
                            d_4_ys_ = (b).items
                            d_5_j_: int
                            d_5_j_ = 0
                            while (((d_5_j_) < (len(d_3_xs_))) and ((d_5_j_) < (len(d_4_ys_)))) and (((d_3_xs_)[d_5_j_]) == ((d_4_ys_)[d_5_j_])):
                                d_5_j_ = (d_5_j_) + (1)
                            if (d_5_j_) == (len(d_3_xs_)):
                                hresult_ = (d_5_j_) < (len(d_4_ys_))
                                return hresult_
                            if (d_5_j_) == (len(d_4_ys_)):
                                hresult_ = False
                                return hresult_
                            in0_ = (d_3_xs_)[d_5_j_]
                            in1_ = (d_4_ys_)[d_5_j_]
                            a = in0_
                            b = in1_
                            raise _dafny.TailCall()
                            raise _dafny.Break("match0")
                    if True:
                        d_6_ms_ = source0_.members
                        d_7_ys_: _dafny.Seq
                        d_7_ys_ = (b).members
                        d_8_j_: int
                        d_8_j_ = 0
                        while (((d_8_j_) < (len(d_6_ms_))) and ((d_8_j_) < (len(d_7_ys_)))) and (((d_6_ms_)[d_8_j_]) == ((d_7_ys_)[d_8_j_])):
                            d_8_j_ = (d_8_j_) + (1)
                        if (d_8_j_) == (len(d_6_ms_)):
                            hresult_ = (d_8_j_) < (len(d_7_ys_))
                            return hresult_
                        if (d_8_j_) == (len(d_7_ys_)):
                            hresult_ = False
                            return hresult_
                        if (((d_6_ms_)[d_8_j_])[0]) != (((d_7_ys_)[d_8_j_])[0]):
                            hresult_ = Json.default__.StrLess(((d_6_ms_)[d_8_j_])[0], ((d_7_ys_)[d_8_j_])[0])
                            return hresult_
                        in2_ = ((d_6_ms_)[d_8_j_])[1]
                        in3_ = ((d_7_ys_)[d_8_j_])[1]
                        a = in2_
                        b = in3_
                        raise _dafny.TailCall()
                    pass
                return hresult_
                break

    @staticmethod
    def Insert(less, x, s):
        hresult_: _dafny.Seq = _dafny.Seq({})
        d_0_j_: int
        d_0_j_ = 0
        while (((d_0_j_) < (len(s))) and ((x) != ((s)[d_0_j_]))) and (not(less(x, (s)[d_0_j_]))):
            d_0_j_ = (d_0_j_) + (1)
        if ((d_0_j_) < (len(s))) and ((x) == ((s)[d_0_j_])):
            hresult_ = s
            return hresult_
        hresult_ = ((_dafny.SeqWithoutIsStrInference((s)[:d_0_j_:])) + (_dafny.SeqWithoutIsStrInference([x]))) + (_dafny.SeqWithoutIsStrInference((s)[d_0_j_::]))
        return hresult_
        return hresult_

    @staticmethod
    def SortDedup(less, xs):
        hresult_: _dafny.Seq = _dafny.Seq({})
        d_0_r_: _dafny.Seq
        d_0_r_ = _dafny.SeqWithoutIsStrInference([])
        hi0_ = len(xs)
        for d_1_i_ in range(0, hi0_):
            d_0_r_ = default__.Insert(less, (xs)[d_1_i_], d_0_r_)
        hresult_ = d_0_r_
        return hresult_
        return hresult_

    @staticmethod
    def SortNames(names):
        return default__.SortDedup(Json.default__.StrLess, names)

    @staticmethod
    def SortValues(values):
        return default__.SortDedup(default__.Less, values)

    @staticmethod
    def SortEach(entries):
        return _dafny.SeqWithoutIsStrInference([(((entries)[d_0_i_])[0], default__.SortNames(((entries)[d_0_i_])[1])) for d_0_i_ in range(len(entries))])

    @staticmethod
    def CanonPlain(k):
        d_0_dt__update__tmp_h0_ = k
        d_1_dt__update_hdependentRequired_h0_ = (Schema.Option_Some(default__.SortEach(((k).dependentRequired).value)) if ((k).dependentRequired).is_Some else Schema.Option_None())
        d_2_dt__update_henum_h0_ = (Schema.Option_Some(default__.SortValues(((k).enum_).value)) if ((k).enum_).is_Some else Schema.Option_None())
        d_3_dt__update_hrequired_h0_ = (Schema.Option_Some(default__.SortNames(((k).required).value)) if ((k).required).is_Some else Schema.Option_None())
        d_4_dt__update_htype___h0_ = (Schema.Option_Some(default__.SortNames(((k).type__).value)) if ((k).type__).is_Some else Schema.Option_None())
        d_5_dt__update_hannotations_h0_ = ((k).annotations) - (default__.Skipped)
        return Schema.Keywords_Keywords(d_4_dt__update_htype___h0_, (d_0_dt__update__tmp_h0_).properties, d_3_dt__update_hrequired_h0_, (d_0_dt__update__tmp_h0_).additionalProperties, (d_0_dt__update__tmp_h0_).patternProperties, (d_0_dt__update__tmp_h0_).propertyNames, (d_0_dt__update__tmp_h0_).items, (d_0_dt__update__tmp_h0_).prefixItems, (d_0_dt__update__tmp_h0_).contains, d_2_dt__update_henum_h0_, (d_0_dt__update__tmp_h0_).const__, (d_0_dt__update__tmp_h0_).format_, (d_0_dt__update__tmp_h0_).pattern, (d_0_dt__update__tmp_h0_).minimum, (d_0_dt__update__tmp_h0_).maximum, (d_0_dt__update__tmp_h0_).exclusiveMinimum, (d_0_dt__update__tmp_h0_).exclusiveMaximum, (d_0_dt__update__tmp_h0_).minLength, (d_0_dt__update__tmp_h0_).maxLength, (d_0_dt__update__tmp_h0_).minItems, (d_0_dt__update__tmp_h0_).maxItems, (d_0_dt__update__tmp_h0_).minProperties, (d_0_dt__update__tmp_h0_).maxProperties, (d_0_dt__update__tmp_h0_).uniqueItems, (d_0_dt__update__tmp_h0_).anyOf, (d_0_dt__update__tmp_h0_).oneOf, (d_0_dt__update__tmp_h0_).allOf, (d_0_dt__update__tmp_h0_).not_, (d_0_dt__update__tmp_h0_).if__, (d_0_dt__update__tmp_h0_).then__, (d_0_dt__update__tmp_h0_).else__, d_1_dt__update_hdependentRequired_h0_, (d_0_dt__update__tmp_h0_).ref, d_5_dt__update_hannotations_h0_)

    @staticmethod
    def Lists(k):
        return ((k).type__, (k).required, (k).enum_, (k).dependentRequired, (k).annotations)

    @staticmethod
    def Scalars(k):
        return ((k).const__, (k).format_, (k).pattern, ((k).minimum, (k).maximum, (k).exclusiveMinimum, (k).exclusiveMaximum), ((k).minLength, (k).maxLength, (k).minItems, (k).maxItems, (k).minProperties, (k).maxProperties), (k).uniqueItems, (k).ref)

    @staticmethod
    def CanonSchema(s):
        source0_ = s
        if True:
            if source0_.is_True:
                return Schema.Schema_True()
        if True:
            if source0_.is_False:
                return Schema.Schema_False()
        if True:
            d_0_k_ = source0_.keywords
            def iife0_(_pat_let46_0):
                def iife1_(d_1_dt__update__tmp_h0_):
                    def iife2_(_pat_let47_0):
                        def iife3_(d_2_dt__update_hallOf_h0_):
                            def iife4_(_pat_let48_0):
                                def iife5_(d_3_dt__update_honeOf_h0_):
                                    def iife6_(_pat_let49_0):
                                        def iife7_(d_4_dt__update_hanyOf_h0_):
                                            def iife8_(_pat_let50_0):
                                                def iife9_(d_5_dt__update_hprefixItems_h0_):
                                                    def iife10_(_pat_let51_0):
                                                        def iife11_(d_6_dt__update_helse___h0_):
                                                            def iife12_(_pat_let52_0):
                                                                def iife13_(d_7_dt__update_hthen___h0_):
                                                                    def iife14_(_pat_let53_0):
                                                                        def iife15_(d_8_dt__update_hif___h0_):
                                                                            def iife16_(_pat_let54_0):
                                                                                def iife17_(d_9_dt__update_hnot_h0_):
                                                                                    def iife18_(_pat_let55_0):
                                                                                        def iife19_(d_10_dt__update_hcontains_h0_):
                                                                                            def iife20_(_pat_let56_0):
                                                                                                def iife21_(d_11_dt__update_hitems_h0_):
                                                                                                    def iife22_(_pat_let57_0):
                                                                                                        def iife23_(d_12_dt__update_hpropertyNames_h0_):
                                                                                                            def iife24_(_pat_let58_0):
                                                                                                                def iife25_(d_13_dt__update_hadditionalProperties_h0_):
                                                                                                                    def iife26_(_pat_let59_0):
                                                                                                                        def iife27_(d_14_dt__update_hpatternProperties_h0_):
                                                                                                                            def iife28_(_pat_let60_0):
                                                                                                                                def iife29_(d_15_dt__update_hproperties_h0_):
                                                                                                                                    return Schema.Keywords_Keywords((d_1_dt__update__tmp_h0_).type__, d_15_dt__update_hproperties_h0_, (d_1_dt__update__tmp_h0_).required, d_13_dt__update_hadditionalProperties_h0_, d_14_dt__update_hpatternProperties_h0_, d_12_dt__update_hpropertyNames_h0_, d_11_dt__update_hitems_h0_, d_5_dt__update_hprefixItems_h0_, d_10_dt__update_hcontains_h0_, (d_1_dt__update__tmp_h0_).enum_, (d_1_dt__update__tmp_h0_).const__, (d_1_dt__update__tmp_h0_).format_, (d_1_dt__update__tmp_h0_).pattern, (d_1_dt__update__tmp_h0_).minimum, (d_1_dt__update__tmp_h0_).maximum, (d_1_dt__update__tmp_h0_).exclusiveMinimum, (d_1_dt__update__tmp_h0_).exclusiveMaximum, (d_1_dt__update__tmp_h0_).minLength, (d_1_dt__update__tmp_h0_).maxLength, (d_1_dt__update__tmp_h0_).minItems, (d_1_dt__update__tmp_h0_).maxItems, (d_1_dt__update__tmp_h0_).minProperties, (d_1_dt__update__tmp_h0_).maxProperties, (d_1_dt__update__tmp_h0_).uniqueItems, d_4_dt__update_hanyOf_h0_, d_3_dt__update_honeOf_h0_, d_2_dt__update_hallOf_h0_, d_9_dt__update_hnot_h0_, d_8_dt__update_hif___h0_, d_7_dt__update_hthen___h0_, d_6_dt__update_helse___h0_, (d_1_dt__update__tmp_h0_).dependentRequired, (d_1_dt__update__tmp_h0_).ref, (d_1_dt__update__tmp_h0_).annotations)
                                                                                                                                return iife29_(_pat_let60_0)
                                                                                                                            return iife28_((Schema.PropertyList_Properties(default__.CanonEntries(((d_0_k_).properties).value)) if ((d_0_k_).properties).is_Properties else Schema.PropertyList_NoProperties()))
                                                                                                                        return iife27_(_pat_let59_0)
                                                                                                                    return iife26_((Schema.PatternList_Patterns(default__.CanonEntries(((d_0_k_).patternProperties).value)) if ((d_0_k_).patternProperties).is_Patterns else Schema.PatternList_NoPatterns()))
                                                                                                                return iife25_(_pat_let58_0)
                                                                                                            return iife24_((Schema.Option_Some(default__.CanonSchema(((d_0_k_).additionalProperties).value)) if ((d_0_k_).additionalProperties).is_Some else Schema.Option_None()))
                                                                                                        return iife23_(_pat_let57_0)
                                                                                                    return iife22_((Schema.Option_Some(default__.CanonSchema(((d_0_k_).propertyNames).value)) if ((d_0_k_).propertyNames).is_Some else Schema.Option_None()))
                                                                                                return iife21_(_pat_let56_0)
                                                                                            return iife20_((Schema.Option_Some(default__.CanonSchema(((d_0_k_).items).value)) if ((d_0_k_).items).is_Some else Schema.Option_None()))
                                                                                        return iife19_(_pat_let55_0)
                                                                                    return iife18_((Schema.Option_Some(default__.CanonSchema(((d_0_k_).contains).value)) if ((d_0_k_).contains).is_Some else Schema.Option_None()))
                                                                                return iife17_(_pat_let54_0)
                                                                            return iife16_((Schema.Option_Some(default__.CanonSchema(((d_0_k_).not_).value)) if ((d_0_k_).not_).is_Some else Schema.Option_None()))
                                                                        return iife15_(_pat_let53_0)
                                                                    return iife14_((Schema.Option_Some(default__.CanonSchema(((d_0_k_).if__).value)) if ((d_0_k_).if__).is_Some else Schema.Option_None()))
                                                                return iife13_(_pat_let52_0)
                                                            return iife12_((Schema.Option_Some(default__.CanonSchema(((d_0_k_).then__).value)) if ((d_0_k_).then__).is_Some else Schema.Option_None()))
                                                        return iife11_(_pat_let51_0)
                                                    return iife10_((Schema.Option_Some(default__.CanonSchema(((d_0_k_).else__).value)) if ((d_0_k_).else__).is_Some else Schema.Option_None()))
                                                return iife9_(_pat_let50_0)
                                            return iife8_((Schema.SchemaList_Schemas(default__.CanonAll(((d_0_k_).prefixItems).value)) if ((d_0_k_).prefixItems).is_Schemas else Schema.SchemaList_NoSchemas()))
                                        return iife7_(_pat_let49_0)
                                    return iife6_((Schema.SchemaList_Schemas(default__.CanonAll(((d_0_k_).anyOf).value)) if ((d_0_k_).anyOf).is_Schemas else Schema.SchemaList_NoSchemas()))
                                return iife5_(_pat_let48_0)
                            return iife4_((Schema.SchemaList_Schemas(default__.CanonAll(((d_0_k_).oneOf).value)) if ((d_0_k_).oneOf).is_Schemas else Schema.SchemaList_NoSchemas()))
                        return iife3_(_pat_let47_0)
                    return iife2_((Schema.SchemaList_Schemas(default__.CanonAll(((d_0_k_).allOf).value)) if ((d_0_k_).allOf).is_Schemas else Schema.SchemaList_NoSchemas()))
                return iife1_(_pat_let46_0)
            return Schema.Schema_Node(iife0_(default__.CanonPlain(d_0_k_)))

    @staticmethod
    def CanonAll(schemas):
        return _dafny.SeqWithoutIsStrInference([default__.CanonSchema((schemas)[d_0_i_]) for d_0_i_ in range(len(schemas))])

    @staticmethod
    def CanonEntries(entries):
        return _dafny.SeqWithoutIsStrInference([(((entries)[d_0_i_])[0], default__.CanonSchema(((entries)[d_0_i_])[1])) for d_0_i_ in range(len(entries))])

    @staticmethod
    def Canon(root):
        def iife0_():
            coll0_ = _dafny.Map()
            compr_0_: _dafny.Seq
            for compr_0_ in ((root).defs).keys.Elements:
                d_0_name_: _dafny.Seq = compr_0_
                if (d_0_name_) in ((root).defs):
                    coll0_[d_0_name_] = default__.CanonSchema(((root).defs)[d_0_name_])
            return _dafny.Map(coll0_)
        return Schema.Root_Root(default__.CanonSchema((root).schema), iife0_()
)

    @staticmethod
    def Reference(name):
        pat_let_tv0_ = name
        def iife0_(_pat_let61_0):
            def iife1_(d_0_dt__update__tmp_h0_):
                def iife2_(_pat_let62_0):
                    def iife3_(d_1_dt__update_href_h0_):
                        return Schema.Keywords_Keywords((d_0_dt__update__tmp_h0_).type__, (d_0_dt__update__tmp_h0_).properties, (d_0_dt__update__tmp_h0_).required, (d_0_dt__update__tmp_h0_).additionalProperties, (d_0_dt__update__tmp_h0_).patternProperties, (d_0_dt__update__tmp_h0_).propertyNames, (d_0_dt__update__tmp_h0_).items, (d_0_dt__update__tmp_h0_).prefixItems, (d_0_dt__update__tmp_h0_).contains, (d_0_dt__update__tmp_h0_).enum_, (d_0_dt__update__tmp_h0_).const__, (d_0_dt__update__tmp_h0_).format_, (d_0_dt__update__tmp_h0_).pattern, (d_0_dt__update__tmp_h0_).minimum, (d_0_dt__update__tmp_h0_).maximum, (d_0_dt__update__tmp_h0_).exclusiveMinimum, (d_0_dt__update__tmp_h0_).exclusiveMaximum, (d_0_dt__update__tmp_h0_).minLength, (d_0_dt__update__tmp_h0_).maxLength, (d_0_dt__update__tmp_h0_).minItems, (d_0_dt__update__tmp_h0_).maxItems, (d_0_dt__update__tmp_h0_).minProperties, (d_0_dt__update__tmp_h0_).maxProperties, (d_0_dt__update__tmp_h0_).uniqueItems, (d_0_dt__update__tmp_h0_).anyOf, (d_0_dt__update__tmp_h0_).oneOf, (d_0_dt__update__tmp_h0_).allOf, (d_0_dt__update__tmp_h0_).not_, (d_0_dt__update__tmp_h0_).if__, (d_0_dt__update__tmp_h0_).then__, (d_0_dt__update__tmp_h0_).else__, (d_0_dt__update__tmp_h0_).dependentRequired, d_1_dt__update_href_h0_, (d_0_dt__update__tmp_h0_).annotations)
                    return iife3_(_pat_let62_0)
                return iife2_(Schema.Option_Some(pat_let_tv0_))
            return iife1_(_pat_let61_0)
        return Schema.Schema_Node(iife0_(Schema.default__.EmptyKeywords))

    @staticmethod
    def Put(s, p, c):
        if (p) == (_dafny.SeqWithoutIsStrInference([])):
            return Schema.Option_Some(c)
        elif not((s).is_Node):
            return Schema.Option_None()
        elif True:
            d_0_slot_ = Widen.default__.SlotOf((s).keywords, (p)[0], _dafny.SeqWithoutIsStrInference((p)[1::]))
            if (d_0_slot_).is_None:
                return Schema.Option_None()
            elif True:
                d_1_inner_ = default__.Put(Widen.default__.Child((s).keywords, ((d_0_slot_).value)[0]), ((d_0_slot_).value)[1], c)
                if (d_1_inner_).is_None:
                    return Schema.Option_None()
                elif True:
                    return Schema.Option_Some(Schema.Schema_Node(Widen.default__.WithChild((s).keywords, ((d_0_slot_).value)[0], (d_1_inner_).value)))

    @staticmethod
    def PutAt(root, p, c):
        if ((len(p)) >= (2)) and (((p)[0]) == (_dafny.SeqWithoutIsStrInference(map(_dafny.CodePoint, "$defs")))):
            if ((p)[1]) in ((root).defs):
                d_0_s_ = default__.Put(((root).defs)[(p)[1]], _dafny.SeqWithoutIsStrInference((p)[2::]), c)
                if (d_0_s_).is_Some:
                    return Schema.Option_Some(Schema.Root_Root((root).schema, ((root).defs).set((p)[1], (d_0_s_).value)))
                elif True:
                    return Schema.Option_None()
            elif True:
                return Schema.Option_None()
        elif True:
            d_1_s_ = default__.Put((root).schema, p, c)
            if (d_1_s_).is_Some:
                return Schema.Option_Some(Schema.Root_Root((d_1_s_).value, (root).defs))
            elif True:
                return Schema.Option_None()

    @staticmethod
    def Fold(root, p, name):
        d_0_sub_ = Disjoint.default__.At(root, p)
        if (d_0_sub_).is_None:
            return Refolding_NoSuchPlace()
        elif ((name) in ((root).defs)) and ((((root).defs)[name]) != ((d_0_sub_).value)):
            return Refolding_OtherEntry()
        elif True:
            d_1_put_ = default__.PutAt(root, p, default__.Reference(name))
            if (d_1_put_).is_None:
                return Refolding_NoSuchPlace()
            elif True:
                d_2_folded_ = Schema.Root_Root(((d_1_put_).value).schema, (((d_1_put_).value).defs).set(name, (d_0_sub_).value))
                if (Guard.default__.Guard(d_2_folded_)).is_None:
                    return Refolding_Unguarded()
                elif True:
                    return Refolding_Refolded(d_2_folded_)

    @staticmethod
    def Unfold(root, p):
        d_0_sub_ = Disjoint.default__.At(root, p)
        if (d_0_sub_).is_None:
            return Refolding_NoSuchPlace()
        elif (not(((d_0_sub_).value).is_Node)) or (((((d_0_sub_).value).keywords).ref).is_None):
            return Refolding_NoReference()
        elif True:
            d_1_name_ = ((((d_0_sub_).value).keywords).ref).value
            if (((d_0_sub_).value) != (default__.Reference(d_1_name_))) or ((d_1_name_) not in ((root).defs)):
                return Refolding_NoReference()
            elif True:
                d_2_put_ = default__.PutAt(root, p, ((root).defs)[d_1_name_])
                if (d_2_put_).is_None:
                    return Refolding_NoSuchPlace()
                elif True:
                    if (Guard.default__.Guard((d_2_put_).value)).is_None:
                        return Refolding_Unguarded()
                    elif True:
                        return Refolding_Refolded((d_2_put_).value)

    @_dafny.classproperty
    def Skipped(instance):
        return _dafny.Set({_dafny.SeqWithoutIsStrInference(map(_dafny.CodePoint, "$schema")), _dafny.SeqWithoutIsStrInference(map(_dafny.CodePoint, "x-provenance"))})

class Refolding:
    @classmethod
    def default(cls, ):
        return lambda: Refolding_Refolded(Schema.Root.default()())
    def __ne__(self, __o: object) -> bool:
        return not self.__eq__(__o)
    @property
    def is_Refolded(self) -> bool:
        return isinstance(self, Refolding_Refolded)
    @property
    def is_NoSuchPlace(self) -> bool:
        return isinstance(self, Refolding_NoSuchPlace)
    @property
    def is_OtherEntry(self) -> bool:
        return isinstance(self, Refolding_OtherEntry)
    @property
    def is_NoReference(self) -> bool:
        return isinstance(self, Refolding_NoReference)
    @property
    def is_Unguarded(self) -> bool:
        return isinstance(self, Refolding_Unguarded)

class Refolding_Refolded(Refolding, NamedTuple('Refolded', [('root', Any)])):
    def __dafnystr__(self) -> str:
        return f'Canon.Refolding.Refolded({_dafny.string_of(self.root)})'
    def __eq__(self, __o: object) -> bool:
        return isinstance(__o, Refolding_Refolded) and self.root == __o.root
    def __hash__(self) -> int:
        return super().__hash__()

class Refolding_NoSuchPlace(Refolding, NamedTuple('NoSuchPlace', [])):
    def __dafnystr__(self) -> str:
        return f'Canon.Refolding.NoSuchPlace'
    def __eq__(self, __o: object) -> bool:
        return isinstance(__o, Refolding_NoSuchPlace)
    def __hash__(self) -> int:
        return super().__hash__()

class Refolding_OtherEntry(Refolding, NamedTuple('OtherEntry', [])):
    def __dafnystr__(self) -> str:
        return f'Canon.Refolding.OtherEntry'
    def __eq__(self, __o: object) -> bool:
        return isinstance(__o, Refolding_OtherEntry)
    def __hash__(self) -> int:
        return super().__hash__()

class Refolding_NoReference(Refolding, NamedTuple('NoReference', [])):
    def __dafnystr__(self) -> str:
        return f'Canon.Refolding.NoReference'
    def __eq__(self, __o: object) -> bool:
        return isinstance(__o, Refolding_NoReference)
    def __hash__(self) -> int:
        return super().__hash__()

class Refolding_Unguarded(Refolding, NamedTuple('Unguarded', [])):
    def __dafnystr__(self) -> str:
        return f'Canon.Refolding.Unguarded'
    def __eq__(self, __o: object) -> bool:
        return isinstance(__o, Refolding_Unguarded)
    def __hash__(self) -> int:
        return super().__hash__()


class Sides:
    @classmethod
    def default(cls, ):
        return lambda: Sides_Sides(Schema.Root.default()(), Schema.Root.default()(), _dafny.Map({}), _dafny.Map({}), Schema.Schema.default()(), _dafny.SeqWithoutIsStrInference(map(_dafny.CodePoint, "")))
    def __ne__(self, __o: object) -> bool:
        return not self.__eq__(__o)
    @property
    def is_Sides(self) -> bool:
        return isinstance(self, Sides_Sides)

class Sides_Sides(Sides, NamedTuple('Sides', [('a', Any), ('b', Any), ('ranksA', Any), ('ranksB', Any), ('sub', Any), ('name', Any)])):
    def __dafnystr__(self) -> str:
        return f'Canon.Sides.Sides({_dafny.string_of(self.a)}, {_dafny.string_of(self.b)}, {_dafny.string_of(self.ranksA)}, {_dafny.string_of(self.ranksB)}, {_dafny.string_of(self.sub)}, {self.name.VerbatimString(True)})'
    def __eq__(self, __o: object) -> bool:
        return isinstance(__o, Sides_Sides) and self.a == __o.a and self.b == __o.b and self.ranksA == __o.ranksA and self.ranksB == __o.ranksB and self.sub == __o.sub and self.name == __o.name
    def __hash__(self) -> int:
        return super().__hash__()

