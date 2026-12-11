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

# Module: Naive

class default__:
    def  __init__(self):
        pass

    @staticmethod
    def Opt(present, name):
        if present:
            return _dafny.SeqWithoutIsStrInference([name])
        elif True:
            return _dafny.SeqWithoutIsStrInference([])

    @staticmethod
    def TypeNamesOf(t):
        return ((((((default__.Opt((t).hasNull, _dafny.SeqWithoutIsStrInference(map(_dafny.CodePoint, "null")))) + (default__.Opt((t).hasBoolean, _dafny.SeqWithoutIsStrInference(map(_dafny.CodePoint, "boolean"))))) + (default__.Opt((t).hasInteger, _dafny.SeqWithoutIsStrInference(map(_dafny.CodePoint, "integer"))))) + (default__.Opt((t).hasNumber, _dafny.SeqWithoutIsStrInference(map(_dafny.CodePoint, "number"))))) + (default__.Opt((t).hasString, _dafny.SeqWithoutIsStrInference(map(_dafny.CodePoint, "string"))))) + (default__.Opt((t).hasArray, _dafny.SeqWithoutIsStrInference(map(_dafny.CodePoint, "array"))))) + (default__.Opt((t).hasObject, _dafny.SeqWithoutIsStrInference(map(_dafny.CodePoint, "object"))))

    @staticmethod
    def ReadTypes(names):
        return Types_Types((_dafny.SeqWithoutIsStrInference(map(_dafny.CodePoint, "null"))) in (names), (_dafny.SeqWithoutIsStrInference(map(_dafny.CodePoint, "boolean"))) in (names), (_dafny.SeqWithoutIsStrInference(map(_dafny.CodePoint, "integer"))) in (names), (_dafny.SeqWithoutIsStrInference(map(_dafny.CodePoint, "number"))) in (names), (_dafny.SeqWithoutIsStrInference(map(_dafny.CodePoint, "string"))) in (names), (_dafny.SeqWithoutIsStrInference(map(_dafny.CodePoint, "array"))) in (names), (_dafny.SeqWithoutIsStrInference(map(_dafny.CodePoint, "object"))) in (names))

    @staticmethod
    def JoinBits(x, y):
        d_0_number_ = ((x).hasNumber) or ((y).hasNumber)
        return Types_Types(((x).hasNull) or ((y).hasNull), ((x).hasBoolean) or ((y).hasBoolean), (((x).hasInteger) or ((y).hasInteger)) and (not(d_0_number_)), d_0_number_, ((x).hasString) or ((y).hasString), ((x).hasArray) or ((y).hasArray), ((x).hasObject) or ((y).hasObject))

    @staticmethod
    def JoinTypes(x, y):
        return default__.TypeNamesOf(default__.JoinBits(default__.ReadTypes(x), default__.ReadTypes(y)))

    @staticmethod
    def JoinTypeLists(x, y):
        if (x).is_None:
            return y
        elif (y).is_None:
            return x
        elif True:
            return Schema.Option_Some(default__.JoinTypes((x).value, (y).value))

    @staticmethod
    def IsTypeList(names):
        d_0_t_ = default__.ReadTypes(names)
        return (((names) == (default__.TypeNamesOf(d_0_t_))) and ((len(names)) > (0))) and (not(((d_0_t_).hasInteger) and ((d_0_t_).hasNumber)))

    @staticmethod
    def Inter(a, b):
        hresult_: _dafny.Seq = _dafny.Seq({})
        d_0_i_: int
        d_1_j_: int
        rhs0_ = 0
        rhs1_ = 0
        d_0_i_ = rhs0_
        d_1_j_ = rhs1_
        d_2_out_: _dafny.Seq
        d_2_out_ = _dafny.SeqWithoutIsStrInference([])
        while ((d_0_i_) < (len(a))) and ((d_1_j_) < (len(b))):
            if ((a)[d_0_i_]) == ((b)[d_1_j_]):
                d_2_out_ = (d_2_out_) + (_dafny.SeqWithoutIsStrInference([(a)[d_0_i_]]))
                rhs2_ = (d_0_i_) + (1)
                rhs3_ = (d_1_j_) + (1)
                d_0_i_ = rhs2_
                d_1_j_ = rhs3_
            elif Json.default__.StrLess((a)[d_0_i_], (b)[d_1_j_]):
                d_0_i_ = (d_0_i_) + (1)
            elif True:
                d_1_j_ = (d_1_j_) + (1)
        hresult_ = d_2_out_
        return hresult_
        return hresult_

    @staticmethod
    def JoinRequired(x, y):
        if (x).is_None:
            return y
        elif (y).is_None:
            return x
        elif True:
            return Schema.Option_Some(default__.Inter((x).value, (y).value))

    @staticmethod
    def Join(a, b):
        if not((a).is_Node):
            return b
        elif not((b).is_Node):
            return a
        elif True:
            d_0_ka_ = (a).keywords
            d_1_kb_ = (b).keywords
            def iife0_(_pat_let0_0):
                def iife1_(d_2_dt__update__tmp_h0_):
                    def iife2_(_pat_let1_0):
                        def iife3_(d_3_dt__update_hitems_h0_):
                            def iife4_(_pat_let2_0):
                                def iife5_(d_4_dt__update_hrequired_h0_):
                                    def iife6_(_pat_let3_0):
                                        def iife7_(d_5_dt__update_hproperties_h0_):
                                            def iife8_(_pat_let4_0):
                                                def iife9_(d_6_dt__update_htype___h0_):
                                                    return Schema.Keywords_Keywords(d_6_dt__update_htype___h0_, d_5_dt__update_hproperties_h0_, d_4_dt__update_hrequired_h0_, (d_2_dt__update__tmp_h0_).additionalProperties, (d_2_dt__update__tmp_h0_).patternProperties, (d_2_dt__update__tmp_h0_).propertyNames, d_3_dt__update_hitems_h0_, (d_2_dt__update__tmp_h0_).prefixItems, (d_2_dt__update__tmp_h0_).contains, (d_2_dt__update__tmp_h0_).enum_, (d_2_dt__update__tmp_h0_).const__, (d_2_dt__update__tmp_h0_).format_, (d_2_dt__update__tmp_h0_).pattern, (d_2_dt__update__tmp_h0_).minimum, (d_2_dt__update__tmp_h0_).maximum, (d_2_dt__update__tmp_h0_).exclusiveMinimum, (d_2_dt__update__tmp_h0_).exclusiveMaximum, (d_2_dt__update__tmp_h0_).minLength, (d_2_dt__update__tmp_h0_).maxLength, (d_2_dt__update__tmp_h0_).minItems, (d_2_dt__update__tmp_h0_).maxItems, (d_2_dt__update__tmp_h0_).minProperties, (d_2_dt__update__tmp_h0_).maxProperties, (d_2_dt__update__tmp_h0_).uniqueItems, (d_2_dt__update__tmp_h0_).anyOf, (d_2_dt__update__tmp_h0_).oneOf, (d_2_dt__update__tmp_h0_).allOf, (d_2_dt__update__tmp_h0_).not_, (d_2_dt__update__tmp_h0_).if__, (d_2_dt__update__tmp_h0_).then__, (d_2_dt__update__tmp_h0_).else__, (d_2_dt__update__tmp_h0_).dependentRequired, (d_2_dt__update__tmp_h0_).ref, (d_2_dt__update__tmp_h0_).annotations)
                                                return iife9_(_pat_let4_0)
                                            return iife8_(default__.JoinTypeLists((d_0_ka_).type__, (d_1_kb_).type__))
                                        return iife7_(_pat_let3_0)
                                    return iife6_(((d_1_kb_).properties if ((d_0_ka_).properties).is_NoProperties else ((d_0_ka_).properties if ((d_1_kb_).properties).is_NoProperties else Schema.PropertyList_Properties(default__.MergeRun(((d_0_ka_).properties).value, ((d_1_kb_).properties).value)))))
                                return iife5_(_pat_let2_0)
                            return iife4_(default__.JoinRequired((d_0_ka_).required, (d_1_kb_).required))
                        return iife3_(_pat_let1_0)
                    return iife2_(((d_1_kb_).items if ((d_0_ka_).items).is_None else ((d_0_ka_).items if ((d_1_kb_).items).is_None else Schema.Option_Some(default__.Join(((d_0_ka_).items).value, ((d_1_kb_).items).value)))))
                return iife1_(_pat_let0_0)
            return Schema.Schema_Node(iife0_(Schema.default__.EmptyKeywords))

    @staticmethod
    def MergeRun(a, b):
        hresult_: _dafny.Seq = _dafny.Seq({})
        d_0_i_: int
        d_1_j_: int
        rhs0_ = 0
        rhs1_ = 0
        d_0_i_ = rhs0_
        d_1_j_ = rhs1_
        d_2_out_: _dafny.Seq
        d_2_out_ = _dafny.SeqWithoutIsStrInference([])
        while ((d_0_i_) < (len(a))) and ((d_1_j_) < (len(b))):
            if (((a)[d_0_i_])[0]) == (((b)[d_1_j_])[0]):
                d_3_joined_: Schema.Schema
                d_3_joined_ = default__.Join(((a)[d_0_i_])[1], ((b)[d_1_j_])[1])
                d_2_out_ = (d_2_out_) + (_dafny.SeqWithoutIsStrInference([(((a)[d_0_i_])[0], d_3_joined_)]))
                rhs2_ = (d_0_i_) + (1)
                rhs3_ = (d_1_j_) + (1)
                d_0_i_ = rhs2_
                d_1_j_ = rhs3_
            elif Json.default__.StrLess(((a)[d_0_i_])[0], ((b)[d_1_j_])[0]):
                d_2_out_ = (d_2_out_) + (_dafny.SeqWithoutIsStrInference([(a)[d_0_i_]]))
                d_0_i_ = (d_0_i_) + (1)
            elif True:
                d_2_out_ = (d_2_out_) + (_dafny.SeqWithoutIsStrInference([(b)[d_1_j_]]))
                d_1_j_ = (d_1_j_) + (1)
        hresult_ = ((d_2_out_) + (_dafny.SeqWithoutIsStrInference((a)[d_0_i_::]))) + (_dafny.SeqWithoutIsStrInference((b)[d_1_j_::]))
        return hresult_
        return hresult_

    @staticmethod
    def OnlyNaiveKeywords(k):
        pat_let_tv0_ = k
        pat_let_tv1_ = k
        pat_let_tv2_ = k
        pat_let_tv3_ = k
        def iife0_(_pat_let5_0):
            def iife1_(d_0_dt__update__tmp_h0_):
                def iife2_(_pat_let6_0):
                    def iife3_(d_1_dt__update_hitems_h0_):
                        def iife4_(_pat_let7_0):
                            def iife5_(d_2_dt__update_hrequired_h0_):
                                def iife6_(_pat_let8_0):
                                    def iife7_(d_3_dt__update_hproperties_h0_):
                                        def iife8_(_pat_let9_0):
                                            def iife9_(d_4_dt__update_htype___h0_):
                                                return Schema.Keywords_Keywords(d_4_dt__update_htype___h0_, d_3_dt__update_hproperties_h0_, d_2_dt__update_hrequired_h0_, (d_0_dt__update__tmp_h0_).additionalProperties, (d_0_dt__update__tmp_h0_).patternProperties, (d_0_dt__update__tmp_h0_).propertyNames, d_1_dt__update_hitems_h0_, (d_0_dt__update__tmp_h0_).prefixItems, (d_0_dt__update__tmp_h0_).contains, (d_0_dt__update__tmp_h0_).enum_, (d_0_dt__update__tmp_h0_).const__, (d_0_dt__update__tmp_h0_).format_, (d_0_dt__update__tmp_h0_).pattern, (d_0_dt__update__tmp_h0_).minimum, (d_0_dt__update__tmp_h0_).maximum, (d_0_dt__update__tmp_h0_).exclusiveMinimum, (d_0_dt__update__tmp_h0_).exclusiveMaximum, (d_0_dt__update__tmp_h0_).minLength, (d_0_dt__update__tmp_h0_).maxLength, (d_0_dt__update__tmp_h0_).minItems, (d_0_dt__update__tmp_h0_).maxItems, (d_0_dt__update__tmp_h0_).minProperties, (d_0_dt__update__tmp_h0_).maxProperties, (d_0_dt__update__tmp_h0_).uniqueItems, (d_0_dt__update__tmp_h0_).anyOf, (d_0_dt__update__tmp_h0_).oneOf, (d_0_dt__update__tmp_h0_).allOf, (d_0_dt__update__tmp_h0_).not_, (d_0_dt__update__tmp_h0_).if__, (d_0_dt__update__tmp_h0_).then__, (d_0_dt__update__tmp_h0_).else__, (d_0_dt__update__tmp_h0_).dependentRequired, (d_0_dt__update__tmp_h0_).ref, (d_0_dt__update__tmp_h0_).annotations)
                                            return iife9_(_pat_let9_0)
                                        return iife8_((pat_let_tv3_).type__)
                                    return iife7_(_pat_let8_0)
                                return iife6_((pat_let_tv2_).properties)
                            return iife5_(_pat_let7_0)
                        return iife4_((pat_let_tv1_).required)
                    return iife3_(_pat_let6_0)
                return iife2_((pat_let_tv0_).items)
            return iife1_(_pat_let5_0)
        return (k) == (iife0_(Schema.default__.EmptyKeywords))

    @staticmethod
    def IsNaive(s):
        def lambda0_(forall_var_0_):
            d_0_i_: int = forall_var_0_
            return not (((0) <= (d_0_i_)) and ((d_0_i_) < (len((((s).keywords).properties).value)))) or (default__.IsNaive((((((s).keywords).properties).value)[d_0_i_])[1]))

        return ((((((((((s).is_Node) and (default__.OnlyNaiveKeywords((s).keywords))) and ((((s).keywords).type__).is_Some)) and (default__.IsTypeList((((s).keywords).type__).value))) and (((((s).keywords).properties).is_Properties) == ((_dafny.SeqWithoutIsStrInference(map(_dafny.CodePoint, "object"))) in ((((s).keywords).type__).value)))) and (((((s).keywords).required).is_Some) == ((_dafny.SeqWithoutIsStrInference(map(_dafny.CodePoint, "object"))) in ((((s).keywords).type__).value)))) and (not ((((s).keywords).items).is_Some) or ((_dafny.SeqWithoutIsStrInference(map(_dafny.CodePoint, "array"))) in ((((s).keywords).type__).value)))) and (not ((((s).keywords).properties).is_Properties) or ((Schema.default__.Ascending(Schema.default__.Names((((s).keywords).properties).value))) and (_dafny.quantifier(_dafny.IntegerRange(0, len((((s).keywords).properties).value)), True, lambda0_))))) and (not ((((s).keywords).required).is_Some) or (Schema.default__.Ascending((((s).keywords).required).value)))) and (not ((((s).keywords).items).is_Some) or (default__.IsNaive((((s).keywords).items).value)))

    @staticmethod
    def Fold(xs):
        hresult_: Schema.Schema = Schema.Schema.default()()
        d_0_acc_: Schema.Schema
        d_0_acc_ = (xs)[0]
        hi0_ = len(xs)
        for d_1_i_ in range(1, hi0_):
            d_0_acc_ = default__.Join(d_0_acc_, (xs)[d_1_i_])
        hresult_ = d_0_acc_
        return hresult_
        return hresult_

    @staticmethod
    def TypeOf(v):
        return Types_Types((v).is_Null, (v).is_Bool, ((v).is_Num) and (Json.default__.IsInteger((v).n)), ((v).is_Num) and (not(Json.default__.IsInteger((v).n))), (v).is_Str, (v).is_Arr, (v).is_Obj)

    @staticmethod
    def NaiveOf(v):
        pat_let_tv0_ = v
        pat_let_tv1_ = v
        d_0_type___ = Schema.Option_Some(default__.TypeNamesOf(default__.TypeOf(v)))
        source0_ = v
        if True:
            if source0_.is_Arr:
                d_1_items_ = source0_.items
                def iife0_(_pat_let10_0):
                    def iife1_(d_2_dt__update__tmp_h0_):
                        def iife2_(_pat_let11_0):
                            def iife3_(d_3_dt__update_hitems_h0_):
                                def iife4_(_pat_let12_0):
                                    def iife5_(d_4_dt__update_htype___h0_):
                                        return Schema.Keywords_Keywords(d_4_dt__update_htype___h0_, (d_2_dt__update__tmp_h0_).properties, (d_2_dt__update__tmp_h0_).required, (d_2_dt__update__tmp_h0_).additionalProperties, (d_2_dt__update__tmp_h0_).patternProperties, (d_2_dt__update__tmp_h0_).propertyNames, d_3_dt__update_hitems_h0_, (d_2_dt__update__tmp_h0_).prefixItems, (d_2_dt__update__tmp_h0_).contains, (d_2_dt__update__tmp_h0_).enum_, (d_2_dt__update__tmp_h0_).const__, (d_2_dt__update__tmp_h0_).format_, (d_2_dt__update__tmp_h0_).pattern, (d_2_dt__update__tmp_h0_).minimum, (d_2_dt__update__tmp_h0_).maximum, (d_2_dt__update__tmp_h0_).exclusiveMinimum, (d_2_dt__update__tmp_h0_).exclusiveMaximum, (d_2_dt__update__tmp_h0_).minLength, (d_2_dt__update__tmp_h0_).maxLength, (d_2_dt__update__tmp_h0_).minItems, (d_2_dt__update__tmp_h0_).maxItems, (d_2_dt__update__tmp_h0_).minProperties, (d_2_dt__update__tmp_h0_).maxProperties, (d_2_dt__update__tmp_h0_).uniqueItems, (d_2_dt__update__tmp_h0_).anyOf, (d_2_dt__update__tmp_h0_).oneOf, (d_2_dt__update__tmp_h0_).allOf, (d_2_dt__update__tmp_h0_).not_, (d_2_dt__update__tmp_h0_).if__, (d_2_dt__update__tmp_h0_).then__, (d_2_dt__update__tmp_h0_).else__, (d_2_dt__update__tmp_h0_).dependentRequired, (d_2_dt__update__tmp_h0_).ref, (d_2_dt__update__tmp_h0_).annotations)
                                    return iife5_(_pat_let12_0)
                                return iife4_(d_0_type___)
                            return iife3_(_pat_let11_0)
                        return iife2_((Schema.Option_None() if (len(d_1_items_)) == (0) else Schema.Option_Some(default__.Fold(default__.ItemSchemas(pat_let_tv0_)))))
                    return iife1_(_pat_let10_0)
                return Schema.Schema_Node(iife0_(Schema.default__.EmptyKeywords))
        if True:
            if source0_.is_Obj:
                d_5_members_ = source0_.members
                def iife6_(_pat_let13_0):
                    def iife7_(d_6_dt__update__tmp_h1_):
                        def iife8_(_pat_let14_0):
                            def iife9_(d_7_dt__update_hrequired_h0_):
                                def iife10_(_pat_let15_0):
                                    def iife11_(d_8_dt__update_hproperties_h0_):
                                        def iife12_(_pat_let16_0):
                                            def iife13_(d_9_dt__update_htype___h1_):
                                                return Schema.Keywords_Keywords(d_9_dt__update_htype___h1_, d_8_dt__update_hproperties_h0_, d_7_dt__update_hrequired_h0_, (d_6_dt__update__tmp_h1_).additionalProperties, (d_6_dt__update__tmp_h1_).patternProperties, (d_6_dt__update__tmp_h1_).propertyNames, (d_6_dt__update__tmp_h1_).items, (d_6_dt__update__tmp_h1_).prefixItems, (d_6_dt__update__tmp_h1_).contains, (d_6_dt__update__tmp_h1_).enum_, (d_6_dt__update__tmp_h1_).const__, (d_6_dt__update__tmp_h1_).format_, (d_6_dt__update__tmp_h1_).pattern, (d_6_dt__update__tmp_h1_).minimum, (d_6_dt__update__tmp_h1_).maximum, (d_6_dt__update__tmp_h1_).exclusiveMinimum, (d_6_dt__update__tmp_h1_).exclusiveMaximum, (d_6_dt__update__tmp_h1_).minLength, (d_6_dt__update__tmp_h1_).maxLength, (d_6_dt__update__tmp_h1_).minItems, (d_6_dt__update__tmp_h1_).maxItems, (d_6_dt__update__tmp_h1_).minProperties, (d_6_dt__update__tmp_h1_).maxProperties, (d_6_dt__update__tmp_h1_).uniqueItems, (d_6_dt__update__tmp_h1_).anyOf, (d_6_dt__update__tmp_h1_).oneOf, (d_6_dt__update__tmp_h1_).allOf, (d_6_dt__update__tmp_h1_).not_, (d_6_dt__update__tmp_h1_).if__, (d_6_dt__update__tmp_h1_).then__, (d_6_dt__update__tmp_h1_).else__, (d_6_dt__update__tmp_h1_).dependentRequired, (d_6_dt__update__tmp_h1_).ref, (d_6_dt__update__tmp_h1_).annotations)
                                            return iife13_(_pat_let16_0)
                                        return iife12_(d_0_type___)
                                    return iife11_(_pat_let15_0)
                                return iife10_(Schema.PropertyList_Properties(default__.MemberSchemas(pat_let_tv1_)))
                            return iife9_(_pat_let14_0)
                        return iife8_(Schema.Option_Some(Schema.default__.Names(d_5_members_)))
                    return iife7_(_pat_let13_0)
                return Schema.Schema_Node(iife6_(Schema.default__.EmptyKeywords))
        if True:
            def iife14_(_pat_let17_0):
                def iife15_(d_10_dt__update__tmp_h2_):
                    def iife16_(_pat_let18_0):
                        def iife17_(d_11_dt__update_htype___h2_):
                            return Schema.Keywords_Keywords(d_11_dt__update_htype___h2_, (d_10_dt__update__tmp_h2_).properties, (d_10_dt__update__tmp_h2_).required, (d_10_dt__update__tmp_h2_).additionalProperties, (d_10_dt__update__tmp_h2_).patternProperties, (d_10_dt__update__tmp_h2_).propertyNames, (d_10_dt__update__tmp_h2_).items, (d_10_dt__update__tmp_h2_).prefixItems, (d_10_dt__update__tmp_h2_).contains, (d_10_dt__update__tmp_h2_).enum_, (d_10_dt__update__tmp_h2_).const__, (d_10_dt__update__tmp_h2_).format_, (d_10_dt__update__tmp_h2_).pattern, (d_10_dt__update__tmp_h2_).minimum, (d_10_dt__update__tmp_h2_).maximum, (d_10_dt__update__tmp_h2_).exclusiveMinimum, (d_10_dt__update__tmp_h2_).exclusiveMaximum, (d_10_dt__update__tmp_h2_).minLength, (d_10_dt__update__tmp_h2_).maxLength, (d_10_dt__update__tmp_h2_).minItems, (d_10_dt__update__tmp_h2_).maxItems, (d_10_dt__update__tmp_h2_).minProperties, (d_10_dt__update__tmp_h2_).maxProperties, (d_10_dt__update__tmp_h2_).uniqueItems, (d_10_dt__update__tmp_h2_).anyOf, (d_10_dt__update__tmp_h2_).oneOf, (d_10_dt__update__tmp_h2_).allOf, (d_10_dt__update__tmp_h2_).not_, (d_10_dt__update__tmp_h2_).if__, (d_10_dt__update__tmp_h2_).then__, (d_10_dt__update__tmp_h2_).else__, (d_10_dt__update__tmp_h2_).dependentRequired, (d_10_dt__update__tmp_h2_).ref, (d_10_dt__update__tmp_h2_).annotations)
                        return iife17_(_pat_let18_0)
                    return iife16_(d_0_type___)
                return iife15_(_pat_let17_0)
            return Schema.Schema_Node(iife14_(Schema.default__.EmptyKeywords))

    @staticmethod
    def ItemSchemas(v):
        return _dafny.SeqWithoutIsStrInference([default__.NaiveOf(((v).items)[d_0_i_]) for d_0_i_ in range(len((v).items))])

    @staticmethod
    def MemberSchemas(v):
        return _dafny.SeqWithoutIsStrInference([((((v).members)[d_0_i_])[0], default__.NaiveOf((((v).members)[d_0_i_])[1])) for d_0_i_ in range(len((v).members))])

    @staticmethod
    def NaiveRoot(s):
        return Schema.Root_Root(s, _dafny.Map({}))

    @staticmethod
    def SchemasOf(docs):
        return _dafny.SeqWithoutIsStrInference([default__.NaiveOf((docs)[d_0_i_]) for d_0_i_ in range(len(docs))])

    @staticmethod
    def MergeAll(docs):
        return default__.Fold(default__.SchemasOf(docs))


class Types:
    @classmethod
    def default(cls, ):
        return lambda: Types_Types(False, False, False, False, False, False, False)
    def __ne__(self, __o: object) -> bool:
        return not self.__eq__(__o)
    @property
    def is_Types(self) -> bool:
        return isinstance(self, Types_Types)

class Types_Types(Types, NamedTuple('Types', [('hasNull', Any), ('hasBoolean', Any), ('hasInteger', Any), ('hasNumber', Any), ('hasString', Any), ('hasArray', Any), ('hasObject', Any)])):
    def __dafnystr__(self) -> str:
        return f'Naive.Types.Types({_dafny.string_of(self.hasNull)}, {_dafny.string_of(self.hasBoolean)}, {_dafny.string_of(self.hasInteger)}, {_dafny.string_of(self.hasNumber)}, {_dafny.string_of(self.hasString)}, {_dafny.string_of(self.hasArray)}, {_dafny.string_of(self.hasObject)})'
    def __eq__(self, __o: object) -> bool:
        return isinstance(__o, Types_Types) and self.hasNull == __o.hasNull and self.hasBoolean == __o.hasBoolean and self.hasInteger == __o.hasInteger and self.hasNumber == __o.hasNumber and self.hasString == __o.hasString and self.hasArray == __o.hasArray and self.hasObject == __o.hasObject
    def __hash__(self) -> int:
        return super().__hash__()

