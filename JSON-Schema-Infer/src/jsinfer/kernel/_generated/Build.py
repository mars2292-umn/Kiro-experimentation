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
import jsinfer.kernel._generated.Canon as Canon
import jsinfer.kernel._generated.Include as Include

# Module: Build

class default__:
    def  __init__(self):
        pass

    @staticmethod
    def Distinct(vs):
        hresult_: _dafny.Seq = _dafny.Seq({})
        d_0_found_: _dafny.Seq
        d_0_found_ = _dafny.SeqWithoutIsStrInference([])
        hi0_ = len(vs)
        for d_1_i_ in range(0, hi0_):
            if ((vs)[d_1_i_]) not in (d_0_found_):
                d_0_found_ = (d_0_found_) + (_dafny.SeqWithoutIsStrInference([(vs)[d_1_i_]]))
        hresult_ = d_0_found_
        return hresult_
        return hresult_

    @staticmethod
    def EnumOf(vs):
        d_0_distinct_ = default__.Distinct(vs)
        if (len(d_0_distinct_)) == (1):
            d_1_dt__update__tmp_h0_ = Schema.default__.EmptyKeywords
            d_2_dt__update_hconst___h0_ = Schema.Option_Some((d_0_distinct_)[0])
            return Schema.Keywords_Keywords((d_1_dt__update__tmp_h0_).type__, (d_1_dt__update__tmp_h0_).properties, (d_1_dt__update__tmp_h0_).required, (d_1_dt__update__tmp_h0_).additionalProperties, (d_1_dt__update__tmp_h0_).patternProperties, (d_1_dt__update__tmp_h0_).propertyNames, (d_1_dt__update__tmp_h0_).items, (d_1_dt__update__tmp_h0_).prefixItems, (d_1_dt__update__tmp_h0_).contains, (d_1_dt__update__tmp_h0_).enum_, d_2_dt__update_hconst___h0_, (d_1_dt__update__tmp_h0_).format_, (d_1_dt__update__tmp_h0_).pattern, (d_1_dt__update__tmp_h0_).minimum, (d_1_dt__update__tmp_h0_).maximum, (d_1_dt__update__tmp_h0_).exclusiveMinimum, (d_1_dt__update__tmp_h0_).exclusiveMaximum, (d_1_dt__update__tmp_h0_).minLength, (d_1_dt__update__tmp_h0_).maxLength, (d_1_dt__update__tmp_h0_).minItems, (d_1_dt__update__tmp_h0_).maxItems, (d_1_dt__update__tmp_h0_).minProperties, (d_1_dt__update__tmp_h0_).maxProperties, (d_1_dt__update__tmp_h0_).uniqueItems, (d_1_dt__update__tmp_h0_).anyOf, (d_1_dt__update__tmp_h0_).oneOf, (d_1_dt__update__tmp_h0_).allOf, (d_1_dt__update__tmp_h0_).not_, (d_1_dt__update__tmp_h0_).if__, (d_1_dt__update__tmp_h0_).then__, (d_1_dt__update__tmp_h0_).else__, (d_1_dt__update__tmp_h0_).dependentRequired, (d_1_dt__update__tmp_h0_).ref, (d_1_dt__update__tmp_h0_).annotations)
        elif True:
            d_3_dt__update__tmp_h1_ = Schema.default__.EmptyKeywords
            d_4_dt__update_henum_h0_ = Schema.Option_Some(d_0_distinct_)
            return Schema.Keywords_Keywords((d_3_dt__update__tmp_h1_).type__, (d_3_dt__update__tmp_h1_).properties, (d_3_dt__update__tmp_h1_).required, (d_3_dt__update__tmp_h1_).additionalProperties, (d_3_dt__update__tmp_h1_).patternProperties, (d_3_dt__update__tmp_h1_).propertyNames, (d_3_dt__update__tmp_h1_).items, (d_3_dt__update__tmp_h1_).prefixItems, (d_3_dt__update__tmp_h1_).contains, d_4_dt__update_henum_h0_, (d_3_dt__update__tmp_h1_).const__, (d_3_dt__update__tmp_h1_).format_, (d_3_dt__update__tmp_h1_).pattern, (d_3_dt__update__tmp_h1_).minimum, (d_3_dt__update__tmp_h1_).maximum, (d_3_dt__update__tmp_h1_).exclusiveMinimum, (d_3_dt__update__tmp_h1_).exclusiveMaximum, (d_3_dt__update__tmp_h1_).minLength, (d_3_dt__update__tmp_h1_).maxLength, (d_3_dt__update__tmp_h1_).minItems, (d_3_dt__update__tmp_h1_).maxItems, (d_3_dt__update__tmp_h1_).minProperties, (d_3_dt__update__tmp_h1_).maxProperties, (d_3_dt__update__tmp_h1_).uniqueItems, (d_3_dt__update__tmp_h1_).anyOf, (d_3_dt__update__tmp_h1_).oneOf, (d_3_dt__update__tmp_h1_).allOf, (d_3_dt__update__tmp_h1_).not_, (d_3_dt__update__tmp_h1_).if__, (d_3_dt__update__tmp_h1_).then__, (d_3_dt__update__tmp_h1_).else__, (d_3_dt__update__tmp_h1_).dependentRequired, (d_3_dt__update__tmp_h1_).ref, (d_3_dt__update__tmp_h1_).annotations)

    @staticmethod
    def BoundNamed(name, candidate):
        if (name) == (_dafny.SeqWithoutIsStrInference(map(_dafny.CodePoint, "minimum"))):
            return Schema.Option_Some(Bound_Minimum(candidate))
        elif (name) == (_dafny.SeqWithoutIsStrInference(map(_dafny.CodePoint, "maximum"))):
            return Schema.Option_Some(Bound_Maximum(candidate))
        elif not(Json.default__.IsInteger(candidate)):
            return Schema.Option_None()
        elif (name) == (_dafny.SeqWithoutIsStrInference(map(_dafny.CodePoint, "minLength"))):
            return Schema.Option_Some(Bound_MinLength(floor((candidate))))
        elif (name) == (_dafny.SeqWithoutIsStrInference(map(_dafny.CodePoint, "maxLength"))):
            return Schema.Option_Some(Bound_MaxLength(floor((candidate))))
        elif (name) == (_dafny.SeqWithoutIsStrInference(map(_dafny.CodePoint, "minItems"))):
            return Schema.Option_Some(Bound_MinItems(floor((candidate))))
        elif (name) == (_dafny.SeqWithoutIsStrInference(map(_dafny.CodePoint, "maxItems"))):
            return Schema.Option_Some(Bound_MaxItems(floor((candidate))))
        elif (name) == (_dafny.SeqWithoutIsStrInference(map(_dafny.CodePoint, "minProperties"))):
            return Schema.Option_Some(Bound_MinProperties(floor((candidate))))
        elif (name) == (_dafny.SeqWithoutIsStrInference(map(_dafny.CodePoint, "maxProperties"))):
            return Schema.Option_Some(Bound_MaxProperties(floor((candidate))))
        elif True:
            return Schema.Option_None()

    @staticmethod
    def Meets(b, v):
        source0_ = b
        if True:
            if source0_.is_Minimum:
                d_0_r_ = source0_.r
                return not ((v).is_Num) or ((d_0_r_) <= ((v).n))
        if True:
            if source0_.is_Maximum:
                d_1_r_ = source0_.r
                return not ((v).is_Num) or (((v).n) <= (d_1_r_))
        if True:
            if source0_.is_MinLength:
                d_2_n_ = source0_.n
                return not ((v).is_Str) or ((d_2_n_) <= (len((v).s)))
        if True:
            if source0_.is_MaxLength:
                d_3_n_ = source0_.n
                return not ((v).is_Str) or ((len((v).s)) <= (d_3_n_))
        if True:
            if source0_.is_MinItems:
                d_4_n_ = source0_.n
                return not ((v).is_Arr) or ((d_4_n_) <= (len((v).items)))
        if True:
            if source0_.is_MaxItems:
                d_5_n_ = source0_.n
                return not ((v).is_Arr) or ((len((v).items)) <= (d_5_n_))
        if True:
            if source0_.is_MinProperties:
                d_6_n_ = source0_.n
                return not ((v).is_Obj) or ((d_6_n_) <= (len((v).members)))
        if True:
            d_7_n_ = source0_.n
            return not ((v).is_Obj) or ((len((v).members)) <= (d_7_n_))

    @staticmethod
    def AllMeet(b, vs):
        def lambda0_(forall_var_0_):
            d_0_i_: int = forall_var_0_
            return not (((0) <= (d_0_i_)) and ((d_0_i_) < (len(vs)))) or (default__.Meets(b, (vs)[d_0_i_]))

        return _dafny.quantifier(_dafny.IntegerRange(0, len(vs)), True, lambda0_)

    @staticmethod
    def IsCandidate(b):
        source0_ = b
        if True:
            if source0_.is_Minimum:
                d_0_r_ = source0_.r
                return True
        if True:
            if source0_.is_Maximum:
                d_1_r_ = source0_.r
                return True
        if True:
            if source0_.is_MinLength:
                d_2_n_ = source0_.n
                return (d_2_n_) >= (0)
        if True:
            if source0_.is_MaxLength:
                d_3_n_ = source0_.n
                return (d_3_n_) >= (0)
        if True:
            if source0_.is_MinItems:
                d_4_n_ = source0_.n
                return (d_4_n_) >= (0)
        if True:
            if source0_.is_MaxItems:
                d_5_n_ = source0_.n
                return (d_5_n_) >= (0)
        if True:
            if source0_.is_MinProperties:
                d_6_n_ = source0_.n
                return (d_6_n_) >= (0)
        if True:
            d_7_n_ = source0_.n
            return (d_7_n_) >= (0)

    @staticmethod
    def KeywordOf(b):
        source0_ = b
        if True:
            if source0_.is_Minimum:
                d_0_r_ = source0_.r
                d_1_dt__update__tmp_h0_ = Schema.default__.EmptyKeywords
                d_2_dt__update_hminimum_h0_ = Schema.Option_Some(d_0_r_)
                return Schema.Keywords_Keywords((d_1_dt__update__tmp_h0_).type__, (d_1_dt__update__tmp_h0_).properties, (d_1_dt__update__tmp_h0_).required, (d_1_dt__update__tmp_h0_).additionalProperties, (d_1_dt__update__tmp_h0_).patternProperties, (d_1_dt__update__tmp_h0_).propertyNames, (d_1_dt__update__tmp_h0_).items, (d_1_dt__update__tmp_h0_).prefixItems, (d_1_dt__update__tmp_h0_).contains, (d_1_dt__update__tmp_h0_).enum_, (d_1_dt__update__tmp_h0_).const__, (d_1_dt__update__tmp_h0_).format_, (d_1_dt__update__tmp_h0_).pattern, d_2_dt__update_hminimum_h0_, (d_1_dt__update__tmp_h0_).maximum, (d_1_dt__update__tmp_h0_).exclusiveMinimum, (d_1_dt__update__tmp_h0_).exclusiveMaximum, (d_1_dt__update__tmp_h0_).minLength, (d_1_dt__update__tmp_h0_).maxLength, (d_1_dt__update__tmp_h0_).minItems, (d_1_dt__update__tmp_h0_).maxItems, (d_1_dt__update__tmp_h0_).minProperties, (d_1_dt__update__tmp_h0_).maxProperties, (d_1_dt__update__tmp_h0_).uniqueItems, (d_1_dt__update__tmp_h0_).anyOf, (d_1_dt__update__tmp_h0_).oneOf, (d_1_dt__update__tmp_h0_).allOf, (d_1_dt__update__tmp_h0_).not_, (d_1_dt__update__tmp_h0_).if__, (d_1_dt__update__tmp_h0_).then__, (d_1_dt__update__tmp_h0_).else__, (d_1_dt__update__tmp_h0_).dependentRequired, (d_1_dt__update__tmp_h0_).ref, (d_1_dt__update__tmp_h0_).annotations)
        if True:
            if source0_.is_Maximum:
                d_3_r_ = source0_.r
                d_4_dt__update__tmp_h1_ = Schema.default__.EmptyKeywords
                d_5_dt__update_hmaximum_h0_ = Schema.Option_Some(d_3_r_)
                return Schema.Keywords_Keywords((d_4_dt__update__tmp_h1_).type__, (d_4_dt__update__tmp_h1_).properties, (d_4_dt__update__tmp_h1_).required, (d_4_dt__update__tmp_h1_).additionalProperties, (d_4_dt__update__tmp_h1_).patternProperties, (d_4_dt__update__tmp_h1_).propertyNames, (d_4_dt__update__tmp_h1_).items, (d_4_dt__update__tmp_h1_).prefixItems, (d_4_dt__update__tmp_h1_).contains, (d_4_dt__update__tmp_h1_).enum_, (d_4_dt__update__tmp_h1_).const__, (d_4_dt__update__tmp_h1_).format_, (d_4_dt__update__tmp_h1_).pattern, (d_4_dt__update__tmp_h1_).minimum, d_5_dt__update_hmaximum_h0_, (d_4_dt__update__tmp_h1_).exclusiveMinimum, (d_4_dt__update__tmp_h1_).exclusiveMaximum, (d_4_dt__update__tmp_h1_).minLength, (d_4_dt__update__tmp_h1_).maxLength, (d_4_dt__update__tmp_h1_).minItems, (d_4_dt__update__tmp_h1_).maxItems, (d_4_dt__update__tmp_h1_).minProperties, (d_4_dt__update__tmp_h1_).maxProperties, (d_4_dt__update__tmp_h1_).uniqueItems, (d_4_dt__update__tmp_h1_).anyOf, (d_4_dt__update__tmp_h1_).oneOf, (d_4_dt__update__tmp_h1_).allOf, (d_4_dt__update__tmp_h1_).not_, (d_4_dt__update__tmp_h1_).if__, (d_4_dt__update__tmp_h1_).then__, (d_4_dt__update__tmp_h1_).else__, (d_4_dt__update__tmp_h1_).dependentRequired, (d_4_dt__update__tmp_h1_).ref, (d_4_dt__update__tmp_h1_).annotations)
        if True:
            if source0_.is_MinLength:
                d_6_n_ = source0_.n
                d_7_dt__update__tmp_h2_ = Schema.default__.EmptyKeywords
                d_8_dt__update_hminLength_h0_ = Schema.Option_Some(d_6_n_)
                return Schema.Keywords_Keywords((d_7_dt__update__tmp_h2_).type__, (d_7_dt__update__tmp_h2_).properties, (d_7_dt__update__tmp_h2_).required, (d_7_dt__update__tmp_h2_).additionalProperties, (d_7_dt__update__tmp_h2_).patternProperties, (d_7_dt__update__tmp_h2_).propertyNames, (d_7_dt__update__tmp_h2_).items, (d_7_dt__update__tmp_h2_).prefixItems, (d_7_dt__update__tmp_h2_).contains, (d_7_dt__update__tmp_h2_).enum_, (d_7_dt__update__tmp_h2_).const__, (d_7_dt__update__tmp_h2_).format_, (d_7_dt__update__tmp_h2_).pattern, (d_7_dt__update__tmp_h2_).minimum, (d_7_dt__update__tmp_h2_).maximum, (d_7_dt__update__tmp_h2_).exclusiveMinimum, (d_7_dt__update__tmp_h2_).exclusiveMaximum, d_8_dt__update_hminLength_h0_, (d_7_dt__update__tmp_h2_).maxLength, (d_7_dt__update__tmp_h2_).minItems, (d_7_dt__update__tmp_h2_).maxItems, (d_7_dt__update__tmp_h2_).minProperties, (d_7_dt__update__tmp_h2_).maxProperties, (d_7_dt__update__tmp_h2_).uniqueItems, (d_7_dt__update__tmp_h2_).anyOf, (d_7_dt__update__tmp_h2_).oneOf, (d_7_dt__update__tmp_h2_).allOf, (d_7_dt__update__tmp_h2_).not_, (d_7_dt__update__tmp_h2_).if__, (d_7_dt__update__tmp_h2_).then__, (d_7_dt__update__tmp_h2_).else__, (d_7_dt__update__tmp_h2_).dependentRequired, (d_7_dt__update__tmp_h2_).ref, (d_7_dt__update__tmp_h2_).annotations)
        if True:
            if source0_.is_MaxLength:
                d_9_n_ = source0_.n
                d_10_dt__update__tmp_h3_ = Schema.default__.EmptyKeywords
                d_11_dt__update_hmaxLength_h0_ = Schema.Option_Some(d_9_n_)
                return Schema.Keywords_Keywords((d_10_dt__update__tmp_h3_).type__, (d_10_dt__update__tmp_h3_).properties, (d_10_dt__update__tmp_h3_).required, (d_10_dt__update__tmp_h3_).additionalProperties, (d_10_dt__update__tmp_h3_).patternProperties, (d_10_dt__update__tmp_h3_).propertyNames, (d_10_dt__update__tmp_h3_).items, (d_10_dt__update__tmp_h3_).prefixItems, (d_10_dt__update__tmp_h3_).contains, (d_10_dt__update__tmp_h3_).enum_, (d_10_dt__update__tmp_h3_).const__, (d_10_dt__update__tmp_h3_).format_, (d_10_dt__update__tmp_h3_).pattern, (d_10_dt__update__tmp_h3_).minimum, (d_10_dt__update__tmp_h3_).maximum, (d_10_dt__update__tmp_h3_).exclusiveMinimum, (d_10_dt__update__tmp_h3_).exclusiveMaximum, (d_10_dt__update__tmp_h3_).minLength, d_11_dt__update_hmaxLength_h0_, (d_10_dt__update__tmp_h3_).minItems, (d_10_dt__update__tmp_h3_).maxItems, (d_10_dt__update__tmp_h3_).minProperties, (d_10_dt__update__tmp_h3_).maxProperties, (d_10_dt__update__tmp_h3_).uniqueItems, (d_10_dt__update__tmp_h3_).anyOf, (d_10_dt__update__tmp_h3_).oneOf, (d_10_dt__update__tmp_h3_).allOf, (d_10_dt__update__tmp_h3_).not_, (d_10_dt__update__tmp_h3_).if__, (d_10_dt__update__tmp_h3_).then__, (d_10_dt__update__tmp_h3_).else__, (d_10_dt__update__tmp_h3_).dependentRequired, (d_10_dt__update__tmp_h3_).ref, (d_10_dt__update__tmp_h3_).annotations)
        if True:
            if source0_.is_MinItems:
                d_12_n_ = source0_.n
                d_13_dt__update__tmp_h4_ = Schema.default__.EmptyKeywords
                d_14_dt__update_hminItems_h0_ = Schema.Option_Some(d_12_n_)
                return Schema.Keywords_Keywords((d_13_dt__update__tmp_h4_).type__, (d_13_dt__update__tmp_h4_).properties, (d_13_dt__update__tmp_h4_).required, (d_13_dt__update__tmp_h4_).additionalProperties, (d_13_dt__update__tmp_h4_).patternProperties, (d_13_dt__update__tmp_h4_).propertyNames, (d_13_dt__update__tmp_h4_).items, (d_13_dt__update__tmp_h4_).prefixItems, (d_13_dt__update__tmp_h4_).contains, (d_13_dt__update__tmp_h4_).enum_, (d_13_dt__update__tmp_h4_).const__, (d_13_dt__update__tmp_h4_).format_, (d_13_dt__update__tmp_h4_).pattern, (d_13_dt__update__tmp_h4_).minimum, (d_13_dt__update__tmp_h4_).maximum, (d_13_dt__update__tmp_h4_).exclusiveMinimum, (d_13_dt__update__tmp_h4_).exclusiveMaximum, (d_13_dt__update__tmp_h4_).minLength, (d_13_dt__update__tmp_h4_).maxLength, d_14_dt__update_hminItems_h0_, (d_13_dt__update__tmp_h4_).maxItems, (d_13_dt__update__tmp_h4_).minProperties, (d_13_dt__update__tmp_h4_).maxProperties, (d_13_dt__update__tmp_h4_).uniqueItems, (d_13_dt__update__tmp_h4_).anyOf, (d_13_dt__update__tmp_h4_).oneOf, (d_13_dt__update__tmp_h4_).allOf, (d_13_dt__update__tmp_h4_).not_, (d_13_dt__update__tmp_h4_).if__, (d_13_dt__update__tmp_h4_).then__, (d_13_dt__update__tmp_h4_).else__, (d_13_dt__update__tmp_h4_).dependentRequired, (d_13_dt__update__tmp_h4_).ref, (d_13_dt__update__tmp_h4_).annotations)
        if True:
            if source0_.is_MaxItems:
                d_15_n_ = source0_.n
                d_16_dt__update__tmp_h5_ = Schema.default__.EmptyKeywords
                d_17_dt__update_hmaxItems_h0_ = Schema.Option_Some(d_15_n_)
                return Schema.Keywords_Keywords((d_16_dt__update__tmp_h5_).type__, (d_16_dt__update__tmp_h5_).properties, (d_16_dt__update__tmp_h5_).required, (d_16_dt__update__tmp_h5_).additionalProperties, (d_16_dt__update__tmp_h5_).patternProperties, (d_16_dt__update__tmp_h5_).propertyNames, (d_16_dt__update__tmp_h5_).items, (d_16_dt__update__tmp_h5_).prefixItems, (d_16_dt__update__tmp_h5_).contains, (d_16_dt__update__tmp_h5_).enum_, (d_16_dt__update__tmp_h5_).const__, (d_16_dt__update__tmp_h5_).format_, (d_16_dt__update__tmp_h5_).pattern, (d_16_dt__update__tmp_h5_).minimum, (d_16_dt__update__tmp_h5_).maximum, (d_16_dt__update__tmp_h5_).exclusiveMinimum, (d_16_dt__update__tmp_h5_).exclusiveMaximum, (d_16_dt__update__tmp_h5_).minLength, (d_16_dt__update__tmp_h5_).maxLength, (d_16_dt__update__tmp_h5_).minItems, d_17_dt__update_hmaxItems_h0_, (d_16_dt__update__tmp_h5_).minProperties, (d_16_dt__update__tmp_h5_).maxProperties, (d_16_dt__update__tmp_h5_).uniqueItems, (d_16_dt__update__tmp_h5_).anyOf, (d_16_dt__update__tmp_h5_).oneOf, (d_16_dt__update__tmp_h5_).allOf, (d_16_dt__update__tmp_h5_).not_, (d_16_dt__update__tmp_h5_).if__, (d_16_dt__update__tmp_h5_).then__, (d_16_dt__update__tmp_h5_).else__, (d_16_dt__update__tmp_h5_).dependentRequired, (d_16_dt__update__tmp_h5_).ref, (d_16_dt__update__tmp_h5_).annotations)
        if True:
            if source0_.is_MinProperties:
                d_18_n_ = source0_.n
                d_19_dt__update__tmp_h6_ = Schema.default__.EmptyKeywords
                d_20_dt__update_hminProperties_h0_ = Schema.Option_Some(d_18_n_)
                return Schema.Keywords_Keywords((d_19_dt__update__tmp_h6_).type__, (d_19_dt__update__tmp_h6_).properties, (d_19_dt__update__tmp_h6_).required, (d_19_dt__update__tmp_h6_).additionalProperties, (d_19_dt__update__tmp_h6_).patternProperties, (d_19_dt__update__tmp_h6_).propertyNames, (d_19_dt__update__tmp_h6_).items, (d_19_dt__update__tmp_h6_).prefixItems, (d_19_dt__update__tmp_h6_).contains, (d_19_dt__update__tmp_h6_).enum_, (d_19_dt__update__tmp_h6_).const__, (d_19_dt__update__tmp_h6_).format_, (d_19_dt__update__tmp_h6_).pattern, (d_19_dt__update__tmp_h6_).minimum, (d_19_dt__update__tmp_h6_).maximum, (d_19_dt__update__tmp_h6_).exclusiveMinimum, (d_19_dt__update__tmp_h6_).exclusiveMaximum, (d_19_dt__update__tmp_h6_).minLength, (d_19_dt__update__tmp_h6_).maxLength, (d_19_dt__update__tmp_h6_).minItems, (d_19_dt__update__tmp_h6_).maxItems, d_20_dt__update_hminProperties_h0_, (d_19_dt__update__tmp_h6_).maxProperties, (d_19_dt__update__tmp_h6_).uniqueItems, (d_19_dt__update__tmp_h6_).anyOf, (d_19_dt__update__tmp_h6_).oneOf, (d_19_dt__update__tmp_h6_).allOf, (d_19_dt__update__tmp_h6_).not_, (d_19_dt__update__tmp_h6_).if__, (d_19_dt__update__tmp_h6_).then__, (d_19_dt__update__tmp_h6_).else__, (d_19_dt__update__tmp_h6_).dependentRequired, (d_19_dt__update__tmp_h6_).ref, (d_19_dt__update__tmp_h6_).annotations)
        if True:
            d_21_n_ = source0_.n
            d_22_dt__update__tmp_h7_ = Schema.default__.EmptyKeywords
            d_23_dt__update_hmaxProperties_h0_ = Schema.Option_Some(d_21_n_)
            return Schema.Keywords_Keywords((d_22_dt__update__tmp_h7_).type__, (d_22_dt__update__tmp_h7_).properties, (d_22_dt__update__tmp_h7_).required, (d_22_dt__update__tmp_h7_).additionalProperties, (d_22_dt__update__tmp_h7_).patternProperties, (d_22_dt__update__tmp_h7_).propertyNames, (d_22_dt__update__tmp_h7_).items, (d_22_dt__update__tmp_h7_).prefixItems, (d_22_dt__update__tmp_h7_).contains, (d_22_dt__update__tmp_h7_).enum_, (d_22_dt__update__tmp_h7_).const__, (d_22_dt__update__tmp_h7_).format_, (d_22_dt__update__tmp_h7_).pattern, (d_22_dt__update__tmp_h7_).minimum, (d_22_dt__update__tmp_h7_).maximum, (d_22_dt__update__tmp_h7_).exclusiveMinimum, (d_22_dt__update__tmp_h7_).exclusiveMaximum, (d_22_dt__update__tmp_h7_).minLength, (d_22_dt__update__tmp_h7_).maxLength, (d_22_dt__update__tmp_h7_).minItems, (d_22_dt__update__tmp_h7_).maxItems, (d_22_dt__update__tmp_h7_).minProperties, d_23_dt__update_hmaxProperties_h0_, (d_22_dt__update__tmp_h7_).uniqueItems, (d_22_dt__update__tmp_h7_).anyOf, (d_22_dt__update__tmp_h7_).oneOf, (d_22_dt__update__tmp_h7_).allOf, (d_22_dt__update__tmp_h7_).not_, (d_22_dt__update__tmp_h7_).if__, (d_22_dt__update__tmp_h7_).then__, (d_22_dt__update__tmp_h7_).else__, (d_22_dt__update__tmp_h7_).dependentRequired, (d_22_dt__update__tmp_h7_).ref, (d_22_dt__update__tmp_h7_).annotations)

    @staticmethod
    def BoundOk(b, vs):
        if (default__.IsCandidate(b)) and (default__.AllMeet(b, vs)):
            return Outcome_Built(default__.KeywordOf(b))
        elif True:
            return Outcome_Violated()

    @staticmethod
    def InEvery(vs, key):
        def lambda0_(forall_var_0_):
            d_0_j_: int = forall_var_0_
            return not (((0) <= (d_0_j_)) and ((d_0_j_) < (len(vs)))) or (not (((vs)[d_0_j_]).is_Obj) or (Valid.default__.HasKey(((vs)[d_0_j_]).members, key)))

        return _dafny.quantifier(_dafny.IntegerRange(0, len(vs)), True, lambda0_)

    @staticmethod
    def FirstObject(vs):
        hresult_: Schema.Option = Schema.Option.default()()
        hi0_ = len(vs)
        for d_0_i_ in range(0, hi0_):
            if ((vs)[d_0_i_]).is_Obj:
                hresult_ = Schema.Option_Some((vs)[d_0_i_])
                return hresult_
        hresult_ = Schema.Option_None()
        return hresult_
        return hresult_

    @staticmethod
    def Kept(keys, vs):
        hresult_: _dafny.Seq = _dafny.Seq({})
        d_0_kept_: _dafny.Seq
        d_0_kept_ = _dafny.SeqWithoutIsStrInference([])
        hi0_ = len(keys)
        for d_1_i_ in range(0, hi0_):
            if default__.InEvery(vs, (keys)[d_1_i_]):
                d_0_kept_ = (d_0_kept_) + (_dafny.SeqWithoutIsStrInference([(keys)[d_1_i_]]))
        hresult_ = d_0_kept_
        return hresult_
        return hresult_

    @staticmethod
    def RequiredOf(vs):
        d_0_first_ = default__.FirstObject(vs)
        d_1_dt__update__tmp_h0_ = Schema.default__.EmptyKeywords
        d_2_dt__update_hrequired_h0_ = Schema.Option_Some((default__.Kept(Schema.default__.Names(((d_0_first_).value).members), vs) if (d_0_first_).is_Some else _dafny.SeqWithoutIsStrInference([])))
        return Schema.Keywords_Keywords((d_1_dt__update__tmp_h0_).type__, (d_1_dt__update__tmp_h0_).properties, d_2_dt__update_hrequired_h0_, (d_1_dt__update__tmp_h0_).additionalProperties, (d_1_dt__update__tmp_h0_).patternProperties, (d_1_dt__update__tmp_h0_).propertyNames, (d_1_dt__update__tmp_h0_).items, (d_1_dt__update__tmp_h0_).prefixItems, (d_1_dt__update__tmp_h0_).contains, (d_1_dt__update__tmp_h0_).enum_, (d_1_dt__update__tmp_h0_).const__, (d_1_dt__update__tmp_h0_).format_, (d_1_dt__update__tmp_h0_).pattern, (d_1_dt__update__tmp_h0_).minimum, (d_1_dt__update__tmp_h0_).maximum, (d_1_dt__update__tmp_h0_).exclusiveMinimum, (d_1_dt__update__tmp_h0_).exclusiveMaximum, (d_1_dt__update__tmp_h0_).minLength, (d_1_dt__update__tmp_h0_).maxLength, (d_1_dt__update__tmp_h0_).minItems, (d_1_dt__update__tmp_h0_).maxItems, (d_1_dt__update__tmp_h0_).minProperties, (d_1_dt__update__tmp_h0_).maxProperties, (d_1_dt__update__tmp_h0_).uniqueItems, (d_1_dt__update__tmp_h0_).anyOf, (d_1_dt__update__tmp_h0_).oneOf, (d_1_dt__update__tmp_h0_).allOf, (d_1_dt__update__tmp_h0_).not_, (d_1_dt__update__tmp_h0_).if__, (d_1_dt__update__tmp_h0_).then__, (d_1_dt__update__tmp_h0_).else__, (d_1_dt__update__tmp_h0_).dependentRequired, (d_1_dt__update__tmp_h0_).ref, (d_1_dt__update__tmp_h0_).annotations)

    @staticmethod
    def AllNamed(vs, properties):
        def lambda0_(forall_var_0_):
            def lambda1_(forall_var_1_):
                def lambda2_(exists_var_0_):
                    d_2_p_: int = exists_var_0_
                    return (((0) <= (d_2_p_)) and ((d_2_p_) < (len(properties)))) and ((((properties)[d_2_p_])[0]) == (((((vs)[d_0_j_]).members)[d_1_m_])[0]))

                d_1_m_: int = forall_var_1_
                return not (((0) <= (d_1_m_)) and ((d_1_m_) < (len(((vs)[d_0_j_]).members)))) or (_dafny.quantifier(_dafny.IntegerRange(0, len(properties)), False, lambda2_))

            d_0_j_: int = forall_var_0_
            return not (((0) <= (d_0_j_)) and ((d_0_j_) < (len(vs)))) or (not (((vs)[d_0_j_]).is_Obj) or (_dafny.quantifier(_dafny.IntegerRange(0, len(((vs)[d_0_j_]).members)), True, lambda1_)))

        return _dafny.quantifier(_dafny.IntegerRange(0, len(vs)), True, lambda0_)

    @staticmethod
    def ClosedOver(vs, properties):
        pat_let_tv0_ = properties
        if default__.AllNamed(vs, properties):
            def iife0_(_pat_let95_0):
                def iife1_(d_0_dt__update__tmp_h0_):
                    def iife2_(_pat_let96_0):
                        def iife3_(d_1_dt__update_hadditionalProperties_h0_):
                            def iife4_(_pat_let97_0):
                                def iife5_(d_2_dt__update_hproperties_h0_):
                                    return Schema.Keywords_Keywords((d_0_dt__update__tmp_h0_).type__, d_2_dt__update_hproperties_h0_, (d_0_dt__update__tmp_h0_).required, d_1_dt__update_hadditionalProperties_h0_, (d_0_dt__update__tmp_h0_).patternProperties, (d_0_dt__update__tmp_h0_).propertyNames, (d_0_dt__update__tmp_h0_).items, (d_0_dt__update__tmp_h0_).prefixItems, (d_0_dt__update__tmp_h0_).contains, (d_0_dt__update__tmp_h0_).enum_, (d_0_dt__update__tmp_h0_).const__, (d_0_dt__update__tmp_h0_).format_, (d_0_dt__update__tmp_h0_).pattern, (d_0_dt__update__tmp_h0_).minimum, (d_0_dt__update__tmp_h0_).maximum, (d_0_dt__update__tmp_h0_).exclusiveMinimum, (d_0_dt__update__tmp_h0_).exclusiveMaximum, (d_0_dt__update__tmp_h0_).minLength, (d_0_dt__update__tmp_h0_).maxLength, (d_0_dt__update__tmp_h0_).minItems, (d_0_dt__update__tmp_h0_).maxItems, (d_0_dt__update__tmp_h0_).minProperties, (d_0_dt__update__tmp_h0_).maxProperties, (d_0_dt__update__tmp_h0_).uniqueItems, (d_0_dt__update__tmp_h0_).anyOf, (d_0_dt__update__tmp_h0_).oneOf, (d_0_dt__update__tmp_h0_).allOf, (d_0_dt__update__tmp_h0_).not_, (d_0_dt__update__tmp_h0_).if__, (d_0_dt__update__tmp_h0_).then__, (d_0_dt__update__tmp_h0_).else__, (d_0_dt__update__tmp_h0_).dependentRequired, (d_0_dt__update__tmp_h0_).ref, (d_0_dt__update__tmp_h0_).annotations)
                                return iife5_(_pat_let97_0)
                            return iife4_(Schema.PropertyList_Properties(pat_let_tv0_))
                        return iife3_(_pat_let96_0)
                    return iife2_(Schema.Option_Some(Schema.Schema_False()))
                return iife1_(_pat_let95_0)
            return Outcome_Built(iife0_(Schema.default__.EmptyKeywords))
        elif True:
            return Outcome_Violated()

    @staticmethod
    def NoLonger(vs, n):
        def lambda0_(forall_var_0_):
            d_0_j_: int = forall_var_0_
            return not (((0) <= (d_0_j_)) and ((d_0_j_) < (len(vs)))) or (not (((vs)[d_0_j_]).is_Arr) or ((len(((vs)[d_0_j_]).items)) <= (n)))

        return _dafny.quantifier(_dafny.IntegerRange(0, len(vs)), True, lambda0_)

    @staticmethod
    def Reached(vs, n):
        def lambda0_(exists_var_0_):
            d_0_j_: int = exists_var_0_
            return (((0) <= (d_0_j_)) and ((d_0_j_) < (len(vs)))) and ((((vs)[d_0_j_]).is_Arr) and ((len(((vs)[d_0_j_]).items)) == (n)))

        return ((n) == (0)) or (_dafny.quantifier(_dafny.IntegerRange(0, len(vs)), False, lambda0_))

    @staticmethod
    def TupleOver(vs, positions):
        pat_let_tv0_ = positions
        pat_let_tv1_ = positions
        if (default__.NoLonger(vs, len(positions))) and (default__.Reached(vs, len(positions))):
            def iife0_(_pat_let98_0):
                def iife1_(d_0_dt__update__tmp_h0_):
                    def iife2_(_pat_let99_0):
                        def iife3_(d_1_dt__update_hitems_h0_):
                            def iife4_(_pat_let100_0):
                                def iife5_(d_2_dt__update_hprefixItems_h0_):
                                    return Schema.Keywords_Keywords((d_0_dt__update__tmp_h0_).type__, (d_0_dt__update__tmp_h0_).properties, (d_0_dt__update__tmp_h0_).required, (d_0_dt__update__tmp_h0_).additionalProperties, (d_0_dt__update__tmp_h0_).patternProperties, (d_0_dt__update__tmp_h0_).propertyNames, d_1_dt__update_hitems_h0_, d_2_dt__update_hprefixItems_h0_, (d_0_dt__update__tmp_h0_).contains, (d_0_dt__update__tmp_h0_).enum_, (d_0_dt__update__tmp_h0_).const__, (d_0_dt__update__tmp_h0_).format_, (d_0_dt__update__tmp_h0_).pattern, (d_0_dt__update__tmp_h0_).minimum, (d_0_dt__update__tmp_h0_).maximum, (d_0_dt__update__tmp_h0_).exclusiveMinimum, (d_0_dt__update__tmp_h0_).exclusiveMaximum, (d_0_dt__update__tmp_h0_).minLength, (d_0_dt__update__tmp_h0_).maxLength, (d_0_dt__update__tmp_h0_).minItems, (d_0_dt__update__tmp_h0_).maxItems, (d_0_dt__update__tmp_h0_).minProperties, (d_0_dt__update__tmp_h0_).maxProperties, (d_0_dt__update__tmp_h0_).uniqueItems, (d_0_dt__update__tmp_h0_).anyOf, (d_0_dt__update__tmp_h0_).oneOf, (d_0_dt__update__tmp_h0_).allOf, (d_0_dt__update__tmp_h0_).not_, (d_0_dt__update__tmp_h0_).if__, (d_0_dt__update__tmp_h0_).then__, (d_0_dt__update__tmp_h0_).else__, (d_0_dt__update__tmp_h0_).dependentRequired, (d_0_dt__update__tmp_h0_).ref, (d_0_dt__update__tmp_h0_).annotations)
                                return iife5_(_pat_let100_0)
                            return iife4_((Schema.SchemaList_NoSchemas() if (len(pat_let_tv0_)) == (0) else Schema.SchemaList_Schemas(pat_let_tv1_)))
                        return iife3_(_pat_let99_0)
                    return iife2_(Schema.Option_Some(Schema.Schema_False()))
                return iife1_(_pat_let98_0)
            return Outcome_Built(iife0_(Schema.default__.EmptyKeywords))
        elif True:
            return Outcome_Violated()

    @staticmethod
    def AllUnique(vs):
        def lambda0_(forall_var_0_):
            d_0_j_: int = forall_var_0_
            return not (((0) <= (d_0_j_)) and ((d_0_j_) < (len(vs)))) or (not (((vs)[d_0_j_]).is_Arr) or (Schema.default__.NoDuplicates(((vs)[d_0_j_]).items)))

        return _dafny.quantifier(_dafny.IntegerRange(0, len(vs)), True, lambda0_)

    @staticmethod
    def UniqueOk(vs):
        if default__.AllUnique(vs):
            def iife0_(_pat_let101_0):
                def iife1_(d_0_dt__update__tmp_h0_):
                    def iife2_(_pat_let102_0):
                        def iife3_(d_1_dt__update_huniqueItems_h0_):
                            return Schema.Keywords_Keywords((d_0_dt__update__tmp_h0_).type__, (d_0_dt__update__tmp_h0_).properties, (d_0_dt__update__tmp_h0_).required, (d_0_dt__update__tmp_h0_).additionalProperties, (d_0_dt__update__tmp_h0_).patternProperties, (d_0_dt__update__tmp_h0_).propertyNames, (d_0_dt__update__tmp_h0_).items, (d_0_dt__update__tmp_h0_).prefixItems, (d_0_dt__update__tmp_h0_).contains, (d_0_dt__update__tmp_h0_).enum_, (d_0_dt__update__tmp_h0_).const__, (d_0_dt__update__tmp_h0_).format_, (d_0_dt__update__tmp_h0_).pattern, (d_0_dt__update__tmp_h0_).minimum, (d_0_dt__update__tmp_h0_).maximum, (d_0_dt__update__tmp_h0_).exclusiveMinimum, (d_0_dt__update__tmp_h0_).exclusiveMaximum, (d_0_dt__update__tmp_h0_).minLength, (d_0_dt__update__tmp_h0_).maxLength, (d_0_dt__update__tmp_h0_).minItems, (d_0_dt__update__tmp_h0_).maxItems, (d_0_dt__update__tmp_h0_).minProperties, (d_0_dt__update__tmp_h0_).maxProperties, d_1_dt__update_huniqueItems_h0_, (d_0_dt__update__tmp_h0_).anyOf, (d_0_dt__update__tmp_h0_).oneOf, (d_0_dt__update__tmp_h0_).allOf, (d_0_dt__update__tmp_h0_).not_, (d_0_dt__update__tmp_h0_).if__, (d_0_dt__update__tmp_h0_).then__, (d_0_dt__update__tmp_h0_).else__, (d_0_dt__update__tmp_h0_).dependentRequired, (d_0_dt__update__tmp_h0_).ref, (d_0_dt__update__tmp_h0_).annotations)
                        return iife3_(_pat_let102_0)
                    return iife2_(Schema.Option_Some(True))
                return iife1_(_pat_let101_0)
            return Outcome_Built(iife0_(Schema.default__.EmptyKeywords))
        elif True:
            return Outcome_Violated()

    @staticmethod
    def Counts(vs):
        hresult_: Schema.Option = Schema.Option.default()()
        d_0_counts_: Schema.Option
        d_0_counts_ = Schema.Option_None()
        hi0_ = len(vs)
        for d_1_i_ in range(0, hi0_):
            if ((vs)[d_1_i_]).is_Obj:
                d_2_n_: int
                d_2_n_ = len(((vs)[d_1_i_]).members)
                if (d_0_counts_).is_None:
                    d_0_counts_ = Schema.Option_Some((d_2_n_, d_2_n_))
                elif True:
                    d_0_counts_ = Schema.Option_Some(((d_2_n_ if (d_2_n_) < (((d_0_counts_).value)[0]) else ((d_0_counts_).value)[0]), (d_2_n_ if (d_2_n_) > (((d_0_counts_).value)[1]) else ((d_0_counts_).value)[1])))
        hresult_ = d_0_counts_
        return hresult_
        return hresult_

    @staticmethod
    def NamesOver(vs, names):
        d_0_counts_ = default__.Counts(vs)
        if (d_0_counts_).is_None:
            d_1_dt__update__tmp_h0_ = Schema.default__.EmptyKeywords
            d_2_dt__update_hpropertyNames_h0_ = Schema.Option_Some(names)
            return Schema.Keywords_Keywords((d_1_dt__update__tmp_h0_).type__, (d_1_dt__update__tmp_h0_).properties, (d_1_dt__update__tmp_h0_).required, (d_1_dt__update__tmp_h0_).additionalProperties, (d_1_dt__update__tmp_h0_).patternProperties, d_2_dt__update_hpropertyNames_h0_, (d_1_dt__update__tmp_h0_).items, (d_1_dt__update__tmp_h0_).prefixItems, (d_1_dt__update__tmp_h0_).contains, (d_1_dt__update__tmp_h0_).enum_, (d_1_dt__update__tmp_h0_).const__, (d_1_dt__update__tmp_h0_).format_, (d_1_dt__update__tmp_h0_).pattern, (d_1_dt__update__tmp_h0_).minimum, (d_1_dt__update__tmp_h0_).maximum, (d_1_dt__update__tmp_h0_).exclusiveMinimum, (d_1_dt__update__tmp_h0_).exclusiveMaximum, (d_1_dt__update__tmp_h0_).minLength, (d_1_dt__update__tmp_h0_).maxLength, (d_1_dt__update__tmp_h0_).minItems, (d_1_dt__update__tmp_h0_).maxItems, (d_1_dt__update__tmp_h0_).minProperties, (d_1_dt__update__tmp_h0_).maxProperties, (d_1_dt__update__tmp_h0_).uniqueItems, (d_1_dt__update__tmp_h0_).anyOf, (d_1_dt__update__tmp_h0_).oneOf, (d_1_dt__update__tmp_h0_).allOf, (d_1_dt__update__tmp_h0_).not_, (d_1_dt__update__tmp_h0_).if__, (d_1_dt__update__tmp_h0_).then__, (d_1_dt__update__tmp_h0_).else__, (d_1_dt__update__tmp_h0_).dependentRequired, (d_1_dt__update__tmp_h0_).ref, (d_1_dt__update__tmp_h0_).annotations)
        elif True:
            d_3_dt__update__tmp_h1_ = Schema.default__.EmptyKeywords
            d_4_dt__update_hmaxProperties_h0_ = Schema.Option_Some(((d_0_counts_).value)[1])
            d_5_dt__update_hminProperties_h0_ = Schema.Option_Some(((d_0_counts_).value)[0])
            d_6_dt__update_hpropertyNames_h1_ = Schema.Option_Some(names)
            return Schema.Keywords_Keywords((d_3_dt__update__tmp_h1_).type__, (d_3_dt__update__tmp_h1_).properties, (d_3_dt__update__tmp_h1_).required, (d_3_dt__update__tmp_h1_).additionalProperties, (d_3_dt__update__tmp_h1_).patternProperties, d_6_dt__update_hpropertyNames_h1_, (d_3_dt__update__tmp_h1_).items, (d_3_dt__update__tmp_h1_).prefixItems, (d_3_dt__update__tmp_h1_).contains, (d_3_dt__update__tmp_h1_).enum_, (d_3_dt__update__tmp_h1_).const__, (d_3_dt__update__tmp_h1_).format_, (d_3_dt__update__tmp_h1_).pattern, (d_3_dt__update__tmp_h1_).minimum, (d_3_dt__update__tmp_h1_).maximum, (d_3_dt__update__tmp_h1_).exclusiveMinimum, (d_3_dt__update__tmp_h1_).exclusiveMaximum, (d_3_dt__update__tmp_h1_).minLength, (d_3_dt__update__tmp_h1_).maxLength, (d_3_dt__update__tmp_h1_).minItems, (d_3_dt__update__tmp_h1_).maxItems, d_5_dt__update_hminProperties_h0_, d_4_dt__update_hmaxProperties_h0_, (d_3_dt__update__tmp_h1_).uniqueItems, (d_3_dt__update__tmp_h1_).anyOf, (d_3_dt__update__tmp_h1_).oneOf, (d_3_dt__update__tmp_h1_).allOf, (d_3_dt__update__tmp_h1_).not_, (d_3_dt__update__tmp_h1_).if__, (d_3_dt__update__tmp_h1_).then__, (d_3_dt__update__tmp_h1_).else__, (d_3_dt__update__tmp_h1_).dependentRequired, (d_3_dt__update__tmp_h1_).ref, (d_3_dt__update__tmp_h1_).annotations)


class Outcome:
    @classmethod
    def default(cls, ):
        return lambda: Outcome_Built(Schema.Keywords.default()())
    def __ne__(self, __o: object) -> bool:
        return not self.__eq__(__o)
    @property
    def is_Built(self) -> bool:
        return isinstance(self, Outcome_Built)
    @property
    def is_Violated(self) -> bool:
        return isinstance(self, Outcome_Violated)

class Outcome_Built(Outcome, NamedTuple('Built', [('keywords', Any)])):
    def __dafnystr__(self) -> str:
        return f'Build.Outcome.Built({_dafny.string_of(self.keywords)})'
    def __eq__(self, __o: object) -> bool:
        return isinstance(__o, Outcome_Built) and self.keywords == __o.keywords
    def __hash__(self) -> int:
        return super().__hash__()

class Outcome_Violated(Outcome, NamedTuple('Violated', [])):
    def __dafnystr__(self) -> str:
        return f'Build.Outcome.Violated'
    def __eq__(self, __o: object) -> bool:
        return isinstance(__o, Outcome_Violated)
    def __hash__(self) -> int:
        return super().__hash__()


class Bound:
    @classmethod
    def default(cls, ):
        return lambda: Bound_Minimum(_dafny.BigRational())
    def __ne__(self, __o: object) -> bool:
        return not self.__eq__(__o)
    @property
    def is_Minimum(self) -> bool:
        return isinstance(self, Bound_Minimum)
    @property
    def is_Maximum(self) -> bool:
        return isinstance(self, Bound_Maximum)
    @property
    def is_MinLength(self) -> bool:
        return isinstance(self, Bound_MinLength)
    @property
    def is_MaxLength(self) -> bool:
        return isinstance(self, Bound_MaxLength)
    @property
    def is_MinItems(self) -> bool:
        return isinstance(self, Bound_MinItems)
    @property
    def is_MaxItems(self) -> bool:
        return isinstance(self, Bound_MaxItems)
    @property
    def is_MinProperties(self) -> bool:
        return isinstance(self, Bound_MinProperties)
    @property
    def is_MaxProperties(self) -> bool:
        return isinstance(self, Bound_MaxProperties)

class Bound_Minimum(Bound, NamedTuple('Minimum', [('r', Any)])):
    def __dafnystr__(self) -> str:
        return f'Build.Bound.Minimum({_dafny.string_of(self.r)})'
    def __eq__(self, __o: object) -> bool:
        return isinstance(__o, Bound_Minimum) and self.r == __o.r
    def __hash__(self) -> int:
        return super().__hash__()

class Bound_Maximum(Bound, NamedTuple('Maximum', [('r', Any)])):
    def __dafnystr__(self) -> str:
        return f'Build.Bound.Maximum({_dafny.string_of(self.r)})'
    def __eq__(self, __o: object) -> bool:
        return isinstance(__o, Bound_Maximum) and self.r == __o.r
    def __hash__(self) -> int:
        return super().__hash__()

class Bound_MinLength(Bound, NamedTuple('MinLength', [('n', Any)])):
    def __dafnystr__(self) -> str:
        return f'Build.Bound.MinLength({_dafny.string_of(self.n)})'
    def __eq__(self, __o: object) -> bool:
        return isinstance(__o, Bound_MinLength) and self.n == __o.n
    def __hash__(self) -> int:
        return super().__hash__()

class Bound_MaxLength(Bound, NamedTuple('MaxLength', [('n', Any)])):
    def __dafnystr__(self) -> str:
        return f'Build.Bound.MaxLength({_dafny.string_of(self.n)})'
    def __eq__(self, __o: object) -> bool:
        return isinstance(__o, Bound_MaxLength) and self.n == __o.n
    def __hash__(self) -> int:
        return super().__hash__()

class Bound_MinItems(Bound, NamedTuple('MinItems', [('n', Any)])):
    def __dafnystr__(self) -> str:
        return f'Build.Bound.MinItems({_dafny.string_of(self.n)})'
    def __eq__(self, __o: object) -> bool:
        return isinstance(__o, Bound_MinItems) and self.n == __o.n
    def __hash__(self) -> int:
        return super().__hash__()

class Bound_MaxItems(Bound, NamedTuple('MaxItems', [('n', Any)])):
    def __dafnystr__(self) -> str:
        return f'Build.Bound.MaxItems({_dafny.string_of(self.n)})'
    def __eq__(self, __o: object) -> bool:
        return isinstance(__o, Bound_MaxItems) and self.n == __o.n
    def __hash__(self) -> int:
        return super().__hash__()

class Bound_MinProperties(Bound, NamedTuple('MinProperties', [('n', Any)])):
    def __dafnystr__(self) -> str:
        return f'Build.Bound.MinProperties({_dafny.string_of(self.n)})'
    def __eq__(self, __o: object) -> bool:
        return isinstance(__o, Bound_MinProperties) and self.n == __o.n
    def __hash__(self) -> int:
        return super().__hash__()

class Bound_MaxProperties(Bound, NamedTuple('MaxProperties', [('n', Any)])):
    def __dafnystr__(self) -> str:
        return f'Build.Bound.MaxProperties({_dafny.string_of(self.n)})'
    def __eq__(self, __o: object) -> bool:
        return isinstance(__o, Bound_MaxProperties) and self.n == __o.n
    def __hash__(self) -> int:
        return super().__hash__()

