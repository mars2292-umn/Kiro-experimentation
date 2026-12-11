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
            def iife0_(_pat_let29_0):
                def iife1_(d_1_dt__update__tmp_h0_):
                    def iife2_(_pat_let30_0):
                        def iife3_(d_2_dt__update_hallOf_h0_):
                            def iife4_(_pat_let31_0):
                                def iife5_(d_3_dt__update_honeOf_h0_):
                                    def iife6_(_pat_let32_0):
                                        def iife7_(d_4_dt__update_hanyOf_h0_):
                                            def iife8_(_pat_let33_0):
                                                def iife9_(d_5_dt__update_hprefixItems_h0_):
                                                    def iife10_(_pat_let34_0):
                                                        def iife11_(d_6_dt__update_helse___h0_):
                                                            def iife12_(_pat_let35_0):
                                                                def iife13_(d_7_dt__update_hthen___h0_):
                                                                    def iife14_(_pat_let36_0):
                                                                        def iife15_(d_8_dt__update_hif___h0_):
                                                                            def iife16_(_pat_let37_0):
                                                                                def iife17_(d_9_dt__update_hnot_h0_):
                                                                                    def iife18_(_pat_let38_0):
                                                                                        def iife19_(d_10_dt__update_hcontains_h0_):
                                                                                            def iife20_(_pat_let39_0):
                                                                                                def iife21_(d_11_dt__update_hitems_h0_):
                                                                                                    def iife22_(_pat_let40_0):
                                                                                                        def iife23_(d_12_dt__update_hpropertyNames_h0_):
                                                                                                            def iife24_(_pat_let41_0):
                                                                                                                def iife25_(d_13_dt__update_hadditionalProperties_h0_):
                                                                                                                    def iife26_(_pat_let42_0):
                                                                                                                        def iife27_(d_14_dt__update_hpatternProperties_h0_):
                                                                                                                            def iife28_(_pat_let43_0):
                                                                                                                                def iife29_(d_15_dt__update_hproperties_h0_):
                                                                                                                                    def iife30_(_pat_let44_0):
                                                                                                                                        def iife31_(d_16_dt__update_hannotations_h0_):
                                                                                                                                            return Schema.Keywords_Keywords((d_1_dt__update__tmp_h0_).type__, d_15_dt__update_hproperties_h0_, (d_1_dt__update__tmp_h0_).required, d_13_dt__update_hadditionalProperties_h0_, d_14_dt__update_hpatternProperties_h0_, d_12_dt__update_hpropertyNames_h0_, d_11_dt__update_hitems_h0_, d_5_dt__update_hprefixItems_h0_, d_10_dt__update_hcontains_h0_, (d_1_dt__update__tmp_h0_).enum_, (d_1_dt__update__tmp_h0_).const__, (d_1_dt__update__tmp_h0_).format_, (d_1_dt__update__tmp_h0_).pattern, (d_1_dt__update__tmp_h0_).minimum, (d_1_dt__update__tmp_h0_).maximum, (d_1_dt__update__tmp_h0_).exclusiveMinimum, (d_1_dt__update__tmp_h0_).exclusiveMaximum, (d_1_dt__update__tmp_h0_).minLength, (d_1_dt__update__tmp_h0_).maxLength, (d_1_dt__update__tmp_h0_).minItems, (d_1_dt__update__tmp_h0_).maxItems, (d_1_dt__update__tmp_h0_).minProperties, (d_1_dt__update__tmp_h0_).maxProperties, (d_1_dt__update__tmp_h0_).uniqueItems, d_4_dt__update_hanyOf_h0_, d_3_dt__update_honeOf_h0_, d_2_dt__update_hallOf_h0_, d_9_dt__update_hnot_h0_, d_8_dt__update_hif___h0_, d_7_dt__update_hthen___h0_, d_6_dt__update_helse___h0_, (d_1_dt__update__tmp_h0_).dependentRequired, (d_1_dt__update__tmp_h0_).ref, d_16_dt__update_hannotations_h0_)
                                                                                                                                        return iife31_(_pat_let44_0)
                                                                                                                                    return iife30_(_dafny.Map({}))
                                                                                                                                return iife29_(_pat_let43_0)
                                                                                                                            return iife28_((Schema.PropertyList_Properties(default__.StripEntries(((d_0_k_).properties).value)) if ((d_0_k_).properties).is_Properties else Schema.PropertyList_NoProperties()))
                                                                                                                        return iife27_(_pat_let42_0)
                                                                                                                    return iife26_((Schema.PatternList_Patterns(default__.StripEntries(((d_0_k_).patternProperties).value)) if ((d_0_k_).patternProperties).is_Patterns else Schema.PatternList_NoPatterns()))
                                                                                                                return iife25_(_pat_let41_0)
                                                                                                            return iife24_((Schema.Option_Some(default__.StripSchema(((d_0_k_).additionalProperties).value)) if ((d_0_k_).additionalProperties).is_Some else Schema.Option_None()))
                                                                                                        return iife23_(_pat_let40_0)
                                                                                                    return iife22_((Schema.Option_Some(default__.StripSchema(((d_0_k_).propertyNames).value)) if ((d_0_k_).propertyNames).is_Some else Schema.Option_None()))
                                                                                                return iife21_(_pat_let39_0)
                                                                                            return iife20_((Schema.Option_Some(default__.StripSchema(((d_0_k_).items).value)) if ((d_0_k_).items).is_Some else Schema.Option_None()))
                                                                                        return iife19_(_pat_let38_0)
                                                                                    return iife18_((Schema.Option_Some(default__.StripSchema(((d_0_k_).contains).value)) if ((d_0_k_).contains).is_Some else Schema.Option_None()))
                                                                                return iife17_(_pat_let37_0)
                                                                            return iife16_((Schema.Option_Some(default__.StripSchema(((d_0_k_).not_).value)) if ((d_0_k_).not_).is_Some else Schema.Option_None()))
                                                                        return iife15_(_pat_let36_0)
                                                                    return iife14_((Schema.Option_Some(default__.StripSchema(((d_0_k_).if__).value)) if ((d_0_k_).if__).is_Some else Schema.Option_None()))
                                                                return iife13_(_pat_let35_0)
                                                            return iife12_((Schema.Option_Some(default__.StripSchema(((d_0_k_).then__).value)) if ((d_0_k_).then__).is_Some else Schema.Option_None()))
                                                        return iife11_(_pat_let34_0)
                                                    return iife10_((Schema.Option_Some(default__.StripSchema(((d_0_k_).else__).value)) if ((d_0_k_).else__).is_Some else Schema.Option_None()))
                                                return iife9_(_pat_let33_0)
                                            return iife8_((Schema.SchemaList_Schemas(default__.StripAll(((d_0_k_).prefixItems).value)) if ((d_0_k_).prefixItems).is_Schemas else Schema.SchemaList_NoSchemas()))
                                        return iife7_(_pat_let32_0)
                                    return iife6_((Schema.SchemaList_Schemas(default__.StripAll(((d_0_k_).anyOf).value)) if ((d_0_k_).anyOf).is_Schemas else Schema.SchemaList_NoSchemas()))
                                return iife5_(_pat_let31_0)
                            return iife4_((Schema.SchemaList_Schemas(default__.StripAll(((d_0_k_).oneOf).value)) if ((d_0_k_).oneOf).is_Schemas else Schema.SchemaList_NoSchemas()))
                        return iife3_(_pat_let30_0)
                    return iife2_((Schema.SchemaList_Schemas(default__.StripAll(((d_0_k_).allOf).value)) if ((d_0_k_).allOf).is_Schemas else Schema.SchemaList_NoSchemas()))
                return iife1_(_pat_let29_0)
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

