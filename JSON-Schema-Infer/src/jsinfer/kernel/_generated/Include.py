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

# Module: Include

class default__:
    def  __init__(self):
        pass

    @staticmethod
    def If(b):
        if b:
            return Goal_Yes()
        elif True:
            return Goal_No()

    @staticmethod
    def Settled(g):
        source0_ = g
        if True:
            if source0_.is_Yes:
                return True
        if True:
            if source0_.is_All:
                d_0_goals_ = source0_.goals
                def lambda0_(forall_var_0_):
                    d_1_i_: int = forall_var_0_
                    return not (((0) <= (d_1_i_)) and ((d_1_i_) < (len(d_0_goals_)))) or (default__.Settled((d_0_goals_)[d_1_i_]))

                return _dafny.quantifier(_dafny.IntegerRange(0, len(d_0_goals_)), True, lambda0_)
        if True:
            if source0_.is_Any:
                d_2_goals_ = source0_.goals
                def lambda1_(exists_var_0_):
                    d_3_i_: int = exists_var_0_
                    return (((0) <= (d_3_i_)) and ((d_3_i_) < (len(d_2_goals_)))) and (default__.Settled((d_2_goals_)[d_3_i_]))

                return _dafny.quantifier(_dafny.IntegerRange(0, len(d_2_goals_)), False, lambda1_)
        if True:
            return False

    @staticmethod
    def Flatten(lists, n):
        hresult_: _dafny.Seq = _dafny.Seq({})
        d_0_all_: _dafny.Seq
        d_0_all_ = _dafny.SeqWithoutIsStrInference([])
        hi0_ = n
        for d_1_i_ in range(0, hi0_):
            d_0_all_ = (d_0_all_) + ((lists)[d_1_i_])
        hresult_ = d_0_all_
        return hresult_
        return hresult_

    @staticmethod
    def Concat(lists):
        return default__.Flatten(lists, len(lists))

    @staticmethod
    def PickFirst(entries, keys, n):
        hresult_: _dafny.Seq = _dafny.Seq({})
        d_0_found_: _dafny.Seq
        d_0_found_ = _dafny.SeqWithoutIsStrInference([])
        hi0_ = n
        for d_1_i_ in range(0, hi0_):
            d_0_found_ = (d_0_found_) + ((_dafny.SeqWithoutIsStrInference([((entries)[d_1_i_])[1]]) if (((entries)[d_1_i_])[0]) in (keys) else _dafny.SeqWithoutIsStrInference([])))
        hresult_ = d_0_found_
        return hresult_
        return hresult_

    @staticmethod
    def Pick(entries, keys):
        return default__.PickFirst(entries, keys, len(entries))

    @staticmethod
    def Items(left, schemas):
        return _dafny.SeqWithoutIsStrInference([Item_Item(left, (schemas)[d_0_i_]) for d_0_i_ in range(len(schemas))])

    @staticmethod
    def K(it):
        if ((it).schema).is_Node:
            return ((it).schema).keywords
        elif True:
            return Schema.default__.EmptyKeywords

    @staticmethod
    def OfType(name):
        pat_let_tv0_ = name
        def iife0_(_pat_let63_0):
            def iife1_(d_0_dt__update__tmp_h0_):
                def iife2_(_pat_let64_0):
                    def iife3_(d_1_dt__update_htype___h0_):
                        return Schema.Keywords_Keywords(d_1_dt__update_htype___h0_, (d_0_dt__update__tmp_h0_).properties, (d_0_dt__update__tmp_h0_).required, (d_0_dt__update__tmp_h0_).additionalProperties, (d_0_dt__update__tmp_h0_).patternProperties, (d_0_dt__update__tmp_h0_).propertyNames, (d_0_dt__update__tmp_h0_).items, (d_0_dt__update__tmp_h0_).prefixItems, (d_0_dt__update__tmp_h0_).contains, (d_0_dt__update__tmp_h0_).enum_, (d_0_dt__update__tmp_h0_).const__, (d_0_dt__update__tmp_h0_).format_, (d_0_dt__update__tmp_h0_).pattern, (d_0_dt__update__tmp_h0_).minimum, (d_0_dt__update__tmp_h0_).maximum, (d_0_dt__update__tmp_h0_).exclusiveMinimum, (d_0_dt__update__tmp_h0_).exclusiveMaximum, (d_0_dt__update__tmp_h0_).minLength, (d_0_dt__update__tmp_h0_).maxLength, (d_0_dt__update__tmp_h0_).minItems, (d_0_dt__update__tmp_h0_).maxItems, (d_0_dt__update__tmp_h0_).minProperties, (d_0_dt__update__tmp_h0_).maxProperties, (d_0_dt__update__tmp_h0_).uniqueItems, (d_0_dt__update__tmp_h0_).anyOf, (d_0_dt__update__tmp_h0_).oneOf, (d_0_dt__update__tmp_h0_).allOf, (d_0_dt__update__tmp_h0_).not_, (d_0_dt__update__tmp_h0_).if__, (d_0_dt__update__tmp_h0_).then__, (d_0_dt__update__tmp_h0_).else__, (d_0_dt__update__tmp_h0_).dependentRequired, (d_0_dt__update__tmp_h0_).ref, (d_0_dt__update__tmp_h0_).annotations)
                    return iife3_(_pat_let64_0)
                return iife2_(Schema.Option_Some(_dafny.SeqWithoutIsStrInference([pat_let_tv0_])))
            return iife1_(_pat_let63_0)
        return Item_Item(True, Schema.Schema_Node(iife0_(Schema.default__.EmptyKeywords)))

    @staticmethod
    def Constant(v):
        pat_let_tv0_ = v
        def iife0_(_pat_let65_0):
            def iife1_(d_0_dt__update__tmp_h0_):
                def iife2_(_pat_let66_0):
                    def iife3_(d_1_dt__update_hconst___h0_):
                        return Schema.Keywords_Keywords((d_0_dt__update__tmp_h0_).type__, (d_0_dt__update__tmp_h0_).properties, (d_0_dt__update__tmp_h0_).required, (d_0_dt__update__tmp_h0_).additionalProperties, (d_0_dt__update__tmp_h0_).patternProperties, (d_0_dt__update__tmp_h0_).propertyNames, (d_0_dt__update__tmp_h0_).items, (d_0_dt__update__tmp_h0_).prefixItems, (d_0_dt__update__tmp_h0_).contains, (d_0_dt__update__tmp_h0_).enum_, d_1_dt__update_hconst___h0_, (d_0_dt__update__tmp_h0_).format_, (d_0_dt__update__tmp_h0_).pattern, (d_0_dt__update__tmp_h0_).minimum, (d_0_dt__update__tmp_h0_).maximum, (d_0_dt__update__tmp_h0_).exclusiveMinimum, (d_0_dt__update__tmp_h0_).exclusiveMaximum, (d_0_dt__update__tmp_h0_).minLength, (d_0_dt__update__tmp_h0_).maxLength, (d_0_dt__update__tmp_h0_).minItems, (d_0_dt__update__tmp_h0_).maxItems, (d_0_dt__update__tmp_h0_).minProperties, (d_0_dt__update__tmp_h0_).maxProperties, (d_0_dt__update__tmp_h0_).uniqueItems, (d_0_dt__update__tmp_h0_).anyOf, (d_0_dt__update__tmp_h0_).oneOf, (d_0_dt__update__tmp_h0_).allOf, (d_0_dt__update__tmp_h0_).not_, (d_0_dt__update__tmp_h0_).if__, (d_0_dt__update__tmp_h0_).then__, (d_0_dt__update__tmp_h0_).else__, (d_0_dt__update__tmp_h0_).dependentRequired, (d_0_dt__update__tmp_h0_).ref, (d_0_dt__update__tmp_h0_).annotations)
                    return iife3_(_pat_let66_0)
                return iife2_(Schema.Option_Some(pat_let_tv0_))
            return iife1_(_pat_let65_0)
        return Item_Item(True, Schema.Schema_Node(iife0_(Schema.default__.EmptyKeywords)))

    @staticmethod
    def Negated(left, s):
        pat_let_tv0_ = s
        def iife0_(_pat_let67_0):
            def iife1_(d_0_dt__update__tmp_h0_):
                def iife2_(_pat_let68_0):
                    def iife3_(d_1_dt__update_hnot_h0_):
                        return Schema.Keywords_Keywords((d_0_dt__update__tmp_h0_).type__, (d_0_dt__update__tmp_h0_).properties, (d_0_dt__update__tmp_h0_).required, (d_0_dt__update__tmp_h0_).additionalProperties, (d_0_dt__update__tmp_h0_).patternProperties, (d_0_dt__update__tmp_h0_).propertyNames, (d_0_dt__update__tmp_h0_).items, (d_0_dt__update__tmp_h0_).prefixItems, (d_0_dt__update__tmp_h0_).contains, (d_0_dt__update__tmp_h0_).enum_, (d_0_dt__update__tmp_h0_).const__, (d_0_dt__update__tmp_h0_).format_, (d_0_dt__update__tmp_h0_).pattern, (d_0_dt__update__tmp_h0_).minimum, (d_0_dt__update__tmp_h0_).maximum, (d_0_dt__update__tmp_h0_).exclusiveMinimum, (d_0_dt__update__tmp_h0_).exclusiveMaximum, (d_0_dt__update__tmp_h0_).minLength, (d_0_dt__update__tmp_h0_).maxLength, (d_0_dt__update__tmp_h0_).minItems, (d_0_dt__update__tmp_h0_).maxItems, (d_0_dt__update__tmp_h0_).minProperties, (d_0_dt__update__tmp_h0_).maxProperties, (d_0_dt__update__tmp_h0_).uniqueItems, (d_0_dt__update__tmp_h0_).anyOf, (d_0_dt__update__tmp_h0_).oneOf, (d_0_dt__update__tmp_h0_).allOf, d_1_dt__update_hnot_h0_, (d_0_dt__update__tmp_h0_).if__, (d_0_dt__update__tmp_h0_).then__, (d_0_dt__update__tmp_h0_).else__, (d_0_dt__update__tmp_h0_).dependentRequired, (d_0_dt__update__tmp_h0_).ref, (d_0_dt__update__tmp_h0_).annotations)
                    return iife3_(_pat_let68_0)
                return iife2_(Schema.Option_Some(pat_let_tv0_))
            return iife1_(_pat_let67_0)
        return Item_Item(left, Schema.Schema_Node(iife0_(Schema.default__.EmptyKeywords)))

    @staticmethod
    def KindOf(v):
        source0_ = v
        if True:
            if source0_.is_Null:
                return Kind_NullKind()
        if True:
            if source0_.is_Bool:
                return Kind_BoolKind()
        if True:
            if source0_.is_Num:
                d_0_n_ = source0_.n
                if Json.default__.IsInteger(d_0_n_):
                    return Kind_IntegerKind()
                elif True:
                    return Kind_FractionKind()
        if True:
            if source0_.is_Str:
                return Kind_StringKind()
        if True:
            if source0_.is_Arr:
                return Kind_ArrayKind()
        if True:
            return Kind_ObjectKind()

    @staticmethod
    def Admits(name, kind):
        source0_ = kind
        if True:
            if source0_.is_NullKind:
                return (name) == (_dafny.SeqWithoutIsStrInference(map(_dafny.CodePoint, "null")))
        if True:
            if source0_.is_BoolKind:
                return (name) == (_dafny.SeqWithoutIsStrInference(map(_dafny.CodePoint, "boolean")))
        if True:
            if source0_.is_IntegerKind:
                return ((name) == (_dafny.SeqWithoutIsStrInference(map(_dafny.CodePoint, "integer")))) or ((name) == (_dafny.SeqWithoutIsStrInference(map(_dafny.CodePoint, "number"))))
        if True:
            if source0_.is_FractionKind:
                return (name) == (_dafny.SeqWithoutIsStrInference(map(_dafny.CodePoint, "number")))
        if True:
            if source0_.is_StringKind:
                return (name) == (_dafny.SeqWithoutIsStrInference(map(_dafny.CodePoint, "string")))
        if True:
            if source0_.is_ArrayKind:
                return (name) == (_dafny.SeqWithoutIsStrInference(map(_dafny.CodePoint, "array")))
        if True:
            return (name) == (_dafny.SeqWithoutIsStrInference(map(_dafny.CodePoint, "object")))

    @staticmethod
    def Listed(names, kind):
        def lambda0_(exists_var_0_):
            d_0_i_: int = exists_var_0_
            return (((0) <= (d_0_i_)) and ((d_0_i_) < (len(names)))) and (default__.Admits((names)[d_0_i_], kind))

        return _dafny.quantifier(_dafny.IntegerRange(0, len(names)), False, lambda0_)

    @staticmethod
    def OnlyTypes(s):
        def iife0_(_pat_let69_0):
            def iife1_(d_0_dt__update__tmp_h0_):
                def iife2_(_pat_let70_0):
                    def iife3_(d_1_dt__update_hannotations_h0_):
                        def iife4_(_pat_let71_0):
                            def iife5_(d_2_dt__update_htype___h0_):
                                return Schema.Keywords_Keywords(d_2_dt__update_htype___h0_, (d_0_dt__update__tmp_h0_).properties, (d_0_dt__update__tmp_h0_).required, (d_0_dt__update__tmp_h0_).additionalProperties, (d_0_dt__update__tmp_h0_).patternProperties, (d_0_dt__update__tmp_h0_).propertyNames, (d_0_dt__update__tmp_h0_).items, (d_0_dt__update__tmp_h0_).prefixItems, (d_0_dt__update__tmp_h0_).contains, (d_0_dt__update__tmp_h0_).enum_, (d_0_dt__update__tmp_h0_).const__, (d_0_dt__update__tmp_h0_).format_, (d_0_dt__update__tmp_h0_).pattern, (d_0_dt__update__tmp_h0_).minimum, (d_0_dt__update__tmp_h0_).maximum, (d_0_dt__update__tmp_h0_).exclusiveMinimum, (d_0_dt__update__tmp_h0_).exclusiveMaximum, (d_0_dt__update__tmp_h0_).minLength, (d_0_dt__update__tmp_h0_).maxLength, (d_0_dt__update__tmp_h0_).minItems, (d_0_dt__update__tmp_h0_).maxItems, (d_0_dt__update__tmp_h0_).minProperties, (d_0_dt__update__tmp_h0_).maxProperties, (d_0_dt__update__tmp_h0_).uniqueItems, (d_0_dt__update__tmp_h0_).anyOf, (d_0_dt__update__tmp_h0_).oneOf, (d_0_dt__update__tmp_h0_).allOf, (d_0_dt__update__tmp_h0_).not_, (d_0_dt__update__tmp_h0_).if__, (d_0_dt__update__tmp_h0_).then__, (d_0_dt__update__tmp_h0_).else__, (d_0_dt__update__tmp_h0_).dependentRequired, (d_0_dt__update__tmp_h0_).ref, d_1_dt__update_hannotations_h0_)
                            return iife5_(_pat_let71_0)
                        return iife4_(Schema.Option_None())
                    return iife3_(_pat_let70_0)
                return iife2_(_dafny.Map({}))
            return iife1_(_pat_let69_0)
        return ((s).is_True) or (((s).is_Node) and ((iife0_((s).keywords)) == (Schema.default__.EmptyKeywords)))

    @staticmethod
    def TakesKind(s, kind):
        return ((s).is_True) or (((s).is_Node) and (((((s).keywords).type__).is_None) or (default__.Listed((((s).keywords).type__).value, kind))))

    @staticmethod
    def Ceiling(x):
        return (0) - (floor(((_dafny.BigRational('0e0')) - (x))))

    @staticmethod
    def Larger(a, b):
        if (a).is_None:
            return b
        elif ((b).is_None) or (((a).value) >= ((b).value)):
            return a
        elif True:
            return b

    @staticmethod
    def Smaller(a, b):
        if (a).is_None:
            return b
        elif ((b).is_None) or (((a).value) <= ((b).value)):
            return a
        elif True:
            return b

    @staticmethod
    def LeastInteger(k):
        return default__.Larger((Schema.Option_Some(default__.Ceiling(((k).minimum).value)) if ((k).minimum).is_Some else Schema.Option_None()), (Schema.Option_Some((floor((((k).exclusiveMinimum).value))) + (1)) if ((k).exclusiveMinimum).is_Some else Schema.Option_None()))

    @staticmethod
    def GreatestInteger(k):
        return default__.Smaller((Schema.Option_Some(floor((((k).maximum).value))) if ((k).maximum).is_Some else Schema.Option_None()), (Schema.Option_Some((default__.Ceiling(((k).exclusiveMaximum).value)) - (1)) if ((k).exclusiveMaximum).is_Some else Schema.Option_None()))

    @staticmethod
    def MostItems(k):
        return default__.Smaller((k).maxItems, (Schema.Option_Some(Valid.default__.PrefixLength(k)) if ((k).items) == (Schema.Option_Some(Schema.Schema_False())) else Schema.Option_None()))

    @staticmethod
    def NoInteger(k, k2):
        return (((default__.LeastInteger(k)).is_Some) and ((default__.GreatestInteger(k2)).is_Some)) and (((default__.GreatestInteger(k2)).value) < ((default__.LeastInteger(k)).value))

    @staticmethod
    def NoFraction(k, k2):
        return (((((((k).minimum).is_Some) and (((k2).maximum).is_Some)) and (((((k2).maximum).value) < (((k).minimum).value)) or (((((k).minimum).value) == (((k2).maximum).value)) and (Json.default__.IsInteger(((k).minimum).value))))) or (((((k).minimum).is_Some) and (((k2).exclusiveMaximum).is_Some)) and ((((k2).exclusiveMaximum).value) <= (((k).minimum).value)))) or (((((k).exclusiveMinimum).is_Some) and (((k2).maximum).is_Some)) and ((((k2).maximum).value) <= (((k).exclusiveMinimum).value)))) or (((((k).exclusiveMinimum).is_Some) and (((k2).exclusiveMaximum).is_Some)) and ((((k2).exclusiveMaximum).value) <= (((k).exclusiveMinimum).value)))

    @staticmethod
    def Crossed(k, k2, kind):
        source0_ = kind
        if True:
            if source0_.is_IntegerKind:
                return default__.NoInteger(k, k2)
        if True:
            if source0_.is_FractionKind:
                return default__.NoFraction(k, k2)
        if True:
            if source0_.is_StringKind:
                return ((((k).minLength).is_Some) and (((k2).maxLength).is_Some)) and ((((k2).maxLength).value) < (((k).minLength).value))
        if True:
            if source0_.is_ArrayKind:
                return ((((k).minItems).is_Some) and ((default__.MostItems(k2)).is_Some)) and (((default__.MostItems(k2)).value) < (((k).minItems).value))
        if True:
            if source0_.is_ObjectKind:
                return (((k2).maxProperties).is_Some) and (((((k).minProperties).is_Some) and ((((k2).maxProperties).value) < (((k).minProperties).value))) or ((((k).required).is_Some) and ((((k2).maxProperties).value) < (len(default__.NameSet(((k).required).value))))))
        if True:
            return False

    @staticmethod
    def HasLower(k, kind):
        source0_ = kind
        if True:
            if source0_.is_IntegerKind:
                return (((k).minimum).is_Some) or (((k).exclusiveMinimum).is_Some)
        if True:
            if source0_.is_FractionKind:
                return (((k).minimum).is_Some) or (((k).exclusiveMinimum).is_Some)
        if True:
            if source0_.is_StringKind:
                return ((k).minLength).is_Some
        if True:
            if source0_.is_ArrayKind:
                return ((k).minItems).is_Some
        if True:
            if source0_.is_ObjectKind:
                return (((k).minProperties).is_Some) or (((k).required).is_Some)
        if True:
            return False

    @staticmethod
    def Unlisted(k, kind):
        def lambda0_(forall_var_0_):
            d_0_i_: int = forall_var_0_
            return not (((0) <= (d_0_i_)) and ((d_0_i_) < (len(((k).enum_).value)))) or ((default__.KindOf((((k).enum_).value)[d_0_i_])) != (kind))

        return ((((((k).type__).is_Some) and (not(default__.Listed(((k).type__).value, kind)))) or ((((k).const__).is_Some) and ((default__.KindOf(((k).const__).value)) != (kind)))) or ((((k).enum_).is_Some) and (_dafny.quantifier(_dafny.IntegerRange(0, len(((k).enum_).value)), True, lambda0_)))) or (((((k).not_).is_Some) and (default__.OnlyTypes(((k).not_).value))) and (default__.TakesKind(((k).not_).value, kind)))

    @staticmethod
    def KindOut(ls, kind):
        def lambda0_(exists_var_0_):
            def lambda1_(exists_var_1_):
                d_1_j_: int = exists_var_1_
                return (((0) <= (d_1_j_)) and ((d_1_j_) < (len(ls)))) and (default__.Crossed(default__.K((ls)[d_0_i_]), default__.K((ls)[d_1_j_]), kind))

            d_0_i_: int = exists_var_0_
            return (((0) <= (d_0_i_)) and ((d_0_i_) < (len(ls)))) and ((((((ls)[d_0_i_]).schema).is_False) or (default__.Unlisted(default__.K((ls)[d_0_i_]), kind))) or ((default__.HasLower(default__.K((ls)[d_0_i_]), kind)) and (_dafny.quantifier(_dafny.IntegerRange(0, len(ls)), False, lambda1_))))

        return _dafny.quantifier(_dafny.IntegerRange(0, len(ls)), False, lambda0_)

    @staticmethod
    def AllOut(ls):
        def lambda0_(forall_var_0_):
            d_0_i_: int = forall_var_0_
            return not (((0) <= (d_0_i_)) and ((d_0_i_) < (len(default__.Kinds)))) or (default__.KindOut(ls, (default__.Kinds)[d_0_i_]))

        return _dafny.quantifier(_dafny.IntegerRange(0, len(default__.Kinds)), True, lambda0_)

    @staticmethod
    def ClassOut(ls, name):
        def lambda0_(forall_var_0_):
            d_0_i_: int = forall_var_0_
            return not (((0) <= (d_0_i_)) and ((d_0_i_) < (len(default__.Kinds)))) or (not (default__.Admits(name, (default__.Kinds)[d_0_i_])) or (default__.KindOut(ls, (default__.Kinds)[d_0_i_])))

        return _dafny.quantifier(_dafny.IntegerRange(0, len(default__.Kinds)), True, lambda0_)

    @staticmethod
    def TypesFollow(ls, k):
        def lambda0_(forall_var_0_):
            d_0_i_: int = forall_var_0_
            return not (((0) <= (d_0_i_)) and ((d_0_i_) < (len(default__.Kinds)))) or ((default__.Listed(((k).type__).value, (default__.Kinds)[d_0_i_])) or (default__.KindOut(ls, (default__.Kinds)[d_0_i_])))

        return (((k).type__).is_None) or (_dafny.quantifier(_dafny.IntegerRange(0, len(default__.Kinds)), True, lambda0_))

    @staticmethod
    def KindWithin(ls, kind, values):
        def lambda0_(exists_var_0_):
            def lambda1_(forall_var_0_):
                d_1_j_: int = forall_var_0_
                return not (((0) <= (d_1_j_)) and ((d_1_j_) < (len(((default__.K((ls)[d_0_i_])).enum_).value)))) or (not ((default__.KindOf((((default__.K((ls)[d_0_i_])).enum_).value)[d_1_j_])) == (kind)) or (((((default__.K((ls)[d_0_i_])).enum_).value)[d_1_j_]) in (values)))

            d_0_i_: int = exists_var_0_
            return (((0) <= (d_0_i_)) and ((d_0_i_) < (len(ls)))) and (((((default__.K((ls)[d_0_i_])).const__).is_Some) and ((((default__.K((ls)[d_0_i_])).const__).value) in (values))) or ((((default__.K((ls)[d_0_i_])).enum_).is_Some) and (_dafny.quantifier(_dafny.IntegerRange(0, len(((default__.K((ls)[d_0_i_])).enum_).value)), True, lambda1_))))

        return (((((kind).is_NullKind) and ((Json.Json_Null()) in (values))) or ((((kind).is_BoolKind) and ((Json.Json_Bool(False)) in (values))) and ((Json.Json_Bool(True)) in (values)))) or (default__.KindOut(ls, kind))) or (_dafny.quantifier(_dafny.IntegerRange(0, len(ls)), False, lambda0_))

    @staticmethod
    def ValuesFollow(ls, values):
        def lambda0_(forall_var_0_):
            d_0_i_: int = forall_var_0_
            return not (((0) <= (d_0_i_)) and ((d_0_i_) < (len(default__.Kinds)))) or (default__.KindWithin(ls, (default__.Kinds)[d_0_i_], values))

        return _dafny.quantifier(_dafny.IntegerRange(0, len(default__.Kinds)), True, lambda0_)

    @staticmethod
    def StringsFollow(ls, k):
        def lambda0_(exists_var_0_):
            d_0_i_: int = exists_var_0_
            return (((0) <= (d_0_i_)) and ((d_0_i_) < (len(ls)))) and (((default__.K((ls)[d_0_i_])).format_) == ((k).format_))

        def lambda1_(exists_var_1_):
            d_1_i_: int = exists_var_1_
            return (((0) <= (d_1_i_)) and ((d_1_i_) < (len(ls)))) and (((default__.K((ls)[d_1_i_])).pattern) == ((k).pattern))

        def lambda2_(exists_var_2_):
            d_2_i_: int = exists_var_2_
            return (((0) <= (d_2_i_)) and ((d_2_i_) < (len(ls)))) and (Widen.default__.LowerCountOk((default__.K((ls)[d_2_i_])).minLength, (k).minLength))

        def lambda3_(exists_var_3_):
            d_3_i_: int = exists_var_3_
            return (((0) <= (d_3_i_)) and ((d_3_i_) < (len(ls)))) and (Widen.default__.UpperCountOk((default__.K((ls)[d_3_i_])).maxLength, (k).maxLength))

        return ((((((k).format_).is_None) or (_dafny.quantifier(_dafny.IntegerRange(0, len(ls)), False, lambda0_))) and ((((k).pattern).is_None) or (_dafny.quantifier(_dafny.IntegerRange(0, len(ls)), False, lambda1_)))) and (((((k).minLength).is_None) or ((((k).minLength).value) <= (0))) or (_dafny.quantifier(_dafny.IntegerRange(0, len(ls)), False, lambda2_)))) and ((((k).maxLength).is_None) or (_dafny.quantifier(_dafny.IntegerRange(0, len(ls)), False, lambda3_)))

    @staticmethod
    def MinimumFollows(k, m, integers):
        return (((((k).minimum).is_Some) and ((m) <= (((k).minimum).value))) or ((((k).exclusiveMinimum).is_Some) and ((m) <= (((k).exclusiveMinimum).value)))) or (((integers) and ((default__.LeastInteger(k)).is_Some)) and ((m) <= (_dafny.BigRational((default__.LeastInteger(k)).value, 1))))

    @staticmethod
    def AboveFollows(k, m, integers):
        return (((((k).minimum).is_Some) and ((m) < (((k).minimum).value))) or ((((k).exclusiveMinimum).is_Some) and ((m) <= (((k).exclusiveMinimum).value)))) or (((integers) and ((default__.LeastInteger(k)).is_Some)) and ((m) < (_dafny.BigRational((default__.LeastInteger(k)).value, 1))))

    @staticmethod
    def MaximumFollows(k, m, integers):
        return (((((k).maximum).is_Some) and ((((k).maximum).value) <= (m))) or ((((k).exclusiveMaximum).is_Some) and ((((k).exclusiveMaximum).value) <= (m)))) or (((integers) and ((default__.GreatestInteger(k)).is_Some)) and ((_dafny.BigRational((default__.GreatestInteger(k)).value, 1)) <= (m)))

    @staticmethod
    def BelowFollows(k, m, integers):
        return (((((k).maximum).is_Some) and ((((k).maximum).value) < (m))) or ((((k).exclusiveMaximum).is_Some) and ((((k).exclusiveMaximum).value) <= (m)))) or (((integers) and ((default__.GreatestInteger(k)).is_Some)) and ((_dafny.BigRational((default__.GreatestInteger(k)).value, 1)) < (m)))

    @staticmethod
    def NumbersFollow(ls, k):
        d_0_integers_ = default__.KindOut(ls, Kind_FractionKind())
        def lambda0_(exists_var_0_):
            d_1_i_: int = exists_var_0_
            return (((0) <= (d_1_i_)) and ((d_1_i_) < (len(ls)))) and (default__.MinimumFollows(default__.K((ls)[d_1_i_]), ((k).minimum).value, d_0_integers_))

        def lambda1_(exists_var_1_):
            d_2_i_: int = exists_var_1_
            return (((0) <= (d_2_i_)) and ((d_2_i_) < (len(ls)))) and (default__.AboveFollows(default__.K((ls)[d_2_i_]), ((k).exclusiveMinimum).value, d_0_integers_))

        def lambda2_(exists_var_2_):
            d_3_i_: int = exists_var_2_
            return (((0) <= (d_3_i_)) and ((d_3_i_) < (len(ls)))) and (default__.MaximumFollows(default__.K((ls)[d_3_i_]), ((k).maximum).value, d_0_integers_))

        def lambda3_(exists_var_3_):
            d_4_i_: int = exists_var_3_
            return (((0) <= (d_4_i_)) and ((d_4_i_) < (len(ls)))) and (default__.BelowFollows(default__.K((ls)[d_4_i_]), ((k).exclusiveMaximum).value, d_0_integers_))

        return ((((((k).minimum).is_None) or (_dafny.quantifier(_dafny.IntegerRange(0, len(ls)), False, lambda0_))) and ((((k).exclusiveMinimum).is_None) or (_dafny.quantifier(_dafny.IntegerRange(0, len(ls)), False, lambda1_)))) and ((((k).maximum).is_None) or (_dafny.quantifier(_dafny.IntegerRange(0, len(ls)), False, lambda2_)))) and ((((k).exclusiveMaximum).is_None) or (_dafny.quantifier(_dafny.IntegerRange(0, len(ls)), False, lambda3_)))

    @staticmethod
    def AtMostItems(ls, n):
        def lambda0_(exists_var_0_):
            d_0_i_: int = exists_var_0_
            return (((0) <= (d_0_i_)) and ((d_0_i_) < (len(ls)))) and (((default__.MostItems(default__.K((ls)[d_0_i_]))).is_Some) and (((default__.MostItems(default__.K((ls)[d_0_i_]))).value) <= (n)))

        return _dafny.quantifier(_dafny.IntegerRange(0, len(ls)), False, lambda0_)

    @staticmethod
    def AtLeastItems(ls, n):
        def lambda0_(exists_var_0_):
            d_0_i_: int = exists_var_0_
            return (((0) <= (d_0_i_)) and ((d_0_i_) < (len(ls)))) and (((((default__.K((ls)[d_0_i_])).minItems).is_Some) and ((n) <= (((default__.K((ls)[d_0_i_])).minItems).value))) or (((n) == (1)) and (((default__.K((ls)[d_0_i_])).contains).is_Some)))

        return ((n) <= (0)) or (_dafny.quantifier(_dafny.IntegerRange(0, len(ls)), False, lambda0_))

    @staticmethod
    def LengthsFollow(ls, k):
        def lambda0_(exists_var_0_):
            d_0_i_: int = exists_var_0_
            return (((0) <= (d_0_i_)) and ((d_0_i_) < (len(ls)))) and (((default__.K((ls)[d_0_i_])).uniqueItems) == (Schema.Option_Some(True)))

        return (((((k).minItems).is_None) or (default__.AtLeastItems(ls, ((k).minItems).value))) and ((((k).maxItems).is_None) or (default__.AtMostItems(ls, ((k).maxItems).value)))) and (not (((k).uniqueItems) == (Schema.Option_Some(True))) or ((default__.AtMostItems(ls, 1)) or (_dafny.quantifier(_dafny.IntegerRange(0, len(ls)), False, lambda0_))))

    @staticmethod
    def RequiredBy(ls, name):
        def lambda0_(exists_var_0_):
            d_0_i_: int = exists_var_0_
            return (((0) <= (d_0_i_)) and ((d_0_i_) < (len(ls)))) and ((((default__.K((ls)[d_0_i_])).required).is_Some) and ((name) in (((default__.K((ls)[d_0_i_])).required).value)))

        return _dafny.quantifier(_dafny.IntegerRange(0, len(ls)), False, lambda0_)

    @staticmethod
    def NameSet(names):
        def iife0_():
            coll0_ = _dafny.Set()
            compr_0_: _dafny.Seq
            for compr_0_ in (names).Elements:
                d_0_x_: _dafny.Seq = compr_0_
                if (d_0_x_) in (names):
                    coll0_ = coll0_.union(_dafny.Set([d_0_x_]))
            return _dafny.Set(coll0_)
        return iife0_()
        

    @staticmethod
    def NamesFollow(ls, k):
        def lambda0_(exists_var_0_):
            d_0_i_: int = exists_var_0_
            return (((0) <= (d_0_i_)) and ((d_0_i_) < (len(ls)))) and ((Widen.default__.LowerCountOk((default__.K((ls)[d_0_i_])).minProperties, (k).minProperties)) or ((((default__.K((ls)[d_0_i_])).required).is_Some) and ((((k).minProperties).value) <= (len(default__.NameSet(((default__.K((ls)[d_0_i_])).required).value))))))

        def lambda1_(exists_var_1_):
            d_1_i_: int = exists_var_1_
            return (((0) <= (d_1_i_)) and ((d_1_i_) < (len(ls)))) and (Widen.default__.UpperCountOk((default__.K((ls)[d_1_i_])).maxProperties, (k).maxProperties))

        def lambda2_(forall_var_0_):
            d_2_j_: int = forall_var_0_
            return not (((0) <= (d_2_j_)) and ((d_2_j_) < (len(((k).required).value)))) or (default__.RequiredBy(ls, (((k).required).value)[d_2_j_]))

        def lambda3_(forall_var_1_):
            def lambda4_(forall_var_2_):
                d_4_j_: int = forall_var_2_
                return not (((0) <= (d_4_j_)) and ((d_4_j_) < (len(((((k).dependentRequired).value)[d_3_d_])[1])))) or (default__.DependentFollows(ls, ((((k).dependentRequired).value)[d_3_d_])[0], (((((k).dependentRequired).value)[d_3_d_])[1])[d_4_j_]))

            d_3_d_: int = forall_var_1_
            return not (((0) <= (d_3_d_)) and ((d_3_d_) < (len(((k).dependentRequired).value)))) or (_dafny.quantifier(_dafny.IntegerRange(0, len(((((k).dependentRequired).value)[d_3_d_])[1])), True, lambda4_))

        return (((((((k).minProperties).is_None) or ((((k).minProperties).value) <= (0))) or (_dafny.quantifier(_dafny.IntegerRange(0, len(ls)), False, lambda0_))) and (((((k).maxProperties).is_None) or (((((k).maxProperties).value) >= (0)) and (default__.NoMembers(ls)))) or (_dafny.quantifier(_dafny.IntegerRange(0, len(ls)), False, lambda1_)))) and ((((k).required).is_None) or (_dafny.quantifier(_dafny.IntegerRange(0, len(((k).required).value)), True, lambda2_)))) and ((((k).dependentRequired).is_None) or (_dafny.quantifier(_dafny.IntegerRange(0, len(((k).dependentRequired).value)), True, lambda3_)))

    @staticmethod
    def DependentFollows(ls, key, name):
        def lambda0_(exists_var_0_):
            d_0_i_: int = exists_var_0_
            return (((0) <= (d_0_i_)) and ((d_0_i_) < (len(ls)))) and ((((default__.K((ls)[d_0_i_])).dependentRequired).is_Some) and (Widen.default__.Depends(((default__.K((ls)[d_0_i_])).dependentRequired).value, key, name)))

        return (((key) == (name)) or (default__.RequiredBy(ls, name))) or (_dafny.quantifier(_dafny.IntegerRange(0, len(ls)), False, lambda0_))

    @staticmethod
    def PlainFollows(ls, k):
        return ((((((default__.TypesFollow(ls, k)) and ((((k).enum_).is_None) or (default__.ValuesFollow(ls, ((k).enum_).value)))) and ((((k).const__).is_None) or (default__.ValuesFollow(ls, _dafny.SeqWithoutIsStrInference([((k).const__).value]))))) and ((default__.StringsFollow(ls, k)) or (default__.KindOut(ls, Kind_StringKind())))) and ((default__.NumbersFollow(ls, k)) or ((default__.KindOut(ls, Kind_IntegerKind())) and (default__.KindOut(ls, Kind_FractionKind()))))) and ((default__.LengthsFollow(ls, k)) or (default__.KindOut(ls, Kind_ArrayKind())))) and ((default__.NamesFollow(ls, k)) or (default__.KindOut(ls, Kind_ObjectKind())))

    @staticmethod
    def ElementOf(it, i):
        if (i) < (Valid.default__.PrefixLength(default__.K(it))):
            return _dafny.SeqWithoutIsStrInference([Item_Item((it).left, (((default__.K(it)).prefixItems).value)[i])])
        elif ((default__.K(it)).items).is_Some:
            return _dafny.SeqWithoutIsStrInference([Item_Item((it).left, ((default__.K(it)).items).value)])
        elif True:
            return _dafny.SeqWithoutIsStrInference([])

    @staticmethod
    def Element(ls, i):
        return default__.Concat(_dafny.SeqWithoutIsStrInference([default__.ElementOf((ls)[d_0_j_], i) for d_0_j_ in range(len(ls))]))

    @staticmethod
    def AnyElement(ls):
        return default__.Concat(_dafny.SeqWithoutIsStrInference([(default__.ElementOf((ls)[d_0_j_], 0) if (Valid.default__.PrefixLength(default__.K((ls)[d_0_j_]))) == (0) else _dafny.SeqWithoutIsStrInference([])) for d_0_j_ in range(len(ls))]))

    @staticmethod
    def Beyond(ls, i):
        def lambda0_(exists_var_0_):
            d_0_j_: int = exists_var_0_
            return (((0) <= (d_0_j_)) and ((d_0_j_) < (len(ls)))) and (((default__.MostItems(default__.K((ls)[d_0_j_]))).is_Some) and (((default__.MostItems(default__.K((ls)[d_0_j_]))).value) <= (i)))

        return _dafny.quantifier(_dafny.IntegerRange(0, len(ls)), False, lambda0_)

    @staticmethod
    def LongestOf(ls, n):
        hresult_: int = int(0)
        d_0_most_: int
        d_0_most_ = 0
        hi0_ = n
        for d_1_i_ in range(0, hi0_):
            if (d_0_most_) < (Valid.default__.PrefixLength(default__.K((ls)[d_1_i_]))):
                d_0_most_ = Valid.default__.PrefixLength(default__.K((ls)[d_1_i_]))
        hresult_ = d_0_most_
        return hresult_
        return hresult_

    @staticmethod
    def Longest(ls):
        return default__.LongestOf(ls, len(ls))

    @staticmethod
    def ElementGoal(ls, i, right):
        if (((right).schema).is_True) or (default__.Beyond(ls, i)):
            return Goal_Yes()
        elif True:
            return Goal_Part(default__.Element(ls, i), right)

    @staticmethod
    def PrefixGoal(ls, t):
        d_0_k_ = default__.K(t)
        if ((d_0_k_).prefixItems).is_NoSchemas:
            return Goal_Yes()
        elif True:
            return Goal_All(_dafny.SeqWithoutIsStrInference([default__.ElementGoal(ls, d_1_i_, Item_Item((t).left, (((d_0_k_).prefixItems).value)[d_1_i_])) for d_1_i_ in range(len(((d_0_k_).prefixItems).value))]))

    @staticmethod
    def ItemsGoal(ls, t):
        d_0_k_ = default__.K(t)
        if ((d_0_k_).items).is_None:
            return Goal_Yes()
        elif True:
            d_1_start_ = Valid.default__.PrefixLength(d_0_k_)
            d_2_stop_ = (d_1_start_ if (default__.Longest(ls)) < (d_1_start_) else default__.Longest(ls))
            return Goal_All(_dafny.SeqWithoutIsStrInference([default__.ElementGoal(ls, (d_1_start_) + (d_3_i_), Item_Item((t).left, ((d_0_k_).items).value)) for d_3_i_ in range(((d_2_stop_) - (d_1_start_)) + (1))]))

    @staticmethod
    def ContainsGoal(ls, t):
        d_0_k_ = default__.K(t)
        if ((d_0_k_).contains).is_None:
            return Goal_Yes()
        elif True:
            return Goal_Any(default__.Witnesses(ls, Item_Item((t).left, ((d_0_k_).contains).value)))

    @staticmethod
    def Witnesses(ls, right):
        return (_dafny.SeqWithoutIsStrInference([(Goal_Part((_dafny.SeqWithoutIsStrInference([Item_Item(((ls)[d_0_j_]).left, ((default__.K((ls)[d_0_j_])).contains).value)])) + (default__.AnyElement(ls)), right) if ((default__.K((ls)[d_0_j_])).contains).is_Some else Goal_No()) for d_0_j_ in range(len(ls))])) + (_dafny.SeqWithoutIsStrInference([(Goal_Part(default__.Element(ls, d_1_i_), right) if default__.AtLeastItems(ls, (d_1_i_) + (1)) else Goal_No()) for d_1_i_ in range((default__.Longest(ls)) + (1))]))

    @staticmethod
    def KeyNamed(k, key):
        return ((key).is_Named) and (Valid.default__.NamedByProperties(k, (key).name))

    @staticmethod
    def PatternsWithin(k, patterns):
        def lambda0_(forall_var_0_):
            d_0_q_: int = forall_var_0_
            return not (((0) <= (d_0_q_)) and ((d_0_q_) < (len(Widen.default__.PatternEntries((k).patternProperties))))) or ((((Widen.default__.PatternEntries((k).patternProperties))[d_0_q_])[0]) in (patterns))

        return _dafny.quantifier(_dafny.IntegerRange(0, len(Widen.default__.PatternEntries((k).patternProperties))), True, lambda0_)

    @staticmethod
    def Additional(it):
        if ((default__.K(it)).additionalProperties).is_Some:
            return _dafny.SeqWithoutIsStrInference([Item_Item((it).left, ((default__.K(it)).additionalProperties).value)])
        elif True:
            return _dafny.SeqWithoutIsStrInference([])

    @staticmethod
    def CertainOf(it, key, yes, no):
        d_0_k_ = default__.K(it)
        return (((default__.Items((it).left, default__.Pick(Widen.default__.Entries((d_0_k_).properties), _dafny.SeqWithoutIsStrInference([(key).name]))) if (key).is_Named else _dafny.SeqWithoutIsStrInference([]))) + (default__.Items((it).left, default__.Pick(Widen.default__.PatternEntries((d_0_k_).patternProperties), yes)))) + ((default__.Additional(it) if (not(default__.KeyNamed(d_0_k_, key))) and (default__.PatternsWithin(d_0_k_, no)) else _dafny.SeqWithoutIsStrInference([])))

    @staticmethod
    def Certain(ls, key, yes, no):
        return default__.Concat(_dafny.SeqWithoutIsStrInference([default__.CertainOf((ls)[d_0_j_], key, yes, no) for d_0_j_ in range(len(ls))]))

    @staticmethod
    def MemberGoal(ls, key, yes, no, right):
        if ((right).schema).is_True:
            return Goal_Yes()
        elif True:
            d_0_certain_ = default__.Certain(ls, key, yes, no)
            return Goal_Any((_dafny.SeqWithoutIsStrInference([Goal_Part(d_0_certain_, right)])) + (_dafny.SeqWithoutIsStrInference([default__.CasesOf((ls)[d_1_j_], d_0_certain_, key, no, right) for d_1_j_ in range(len(ls))])))

    @staticmethod
    def CasesOf(it, certain, key, no, right):
        d_0_k_ = default__.K(it)
        d_1_entries_ = Widen.default__.PatternEntries((d_0_k_).patternProperties)
        if (default__.KeyNamed(d_0_k_, key)) or (default__.PatternsWithin(d_0_k_, no)):
            return Goal_No()
        elif True:
            return Goal_All((_dafny.SeqWithoutIsStrInference([Goal_Part((certain) + (default__.Additional(it)), right)])) + (_dafny.SeqWithoutIsStrInference([(Goal_Yes() if (((d_1_entries_)[d_2_q_])[0]) in (no) else Goal_Part((certain) + (_dafny.SeqWithoutIsStrInference([Item_Item((it).left, ((d_1_entries_)[d_2_q_])[1])])), right)) for d_2_q_ in range(len(d_1_entries_))])))

    @staticmethod
    def KeysOf(ls):
        return default__.Concat(_dafny.SeqWithoutIsStrInference([Schema.default__.Names(Widen.default__.Entries((default__.K((ls)[d_0_j_])).properties)) for d_0_j_ in range(len(ls))]))

    @staticmethod
    def PatternsOf(k):
        d_0_entries_ = Widen.default__.PatternEntries((k).patternProperties)
        return _dafny.SeqWithoutIsStrInference([((d_0_entries_)[d_1_q_])[0] for d_1_q_ in range(len(d_0_entries_))])

    @staticmethod
    def PropertiesGoal(ls, t):
        d_0_entries_ = Widen.default__.Entries((default__.K(t)).properties)
        return Goal_All(_dafny.SeqWithoutIsStrInference([default__.MemberGoal(ls, Key_Named(((d_0_entries_)[d_1_p_])[0]), _dafny.SeqWithoutIsStrInference([]), _dafny.SeqWithoutIsStrInference([]), Item_Item((t).left, ((d_0_entries_)[d_1_p_])[1])) for d_1_p_ in range(len(d_0_entries_))]))

    @staticmethod
    def EveryKey(ls, k, skipNamed, yes, no, right):
        d_0_keys_ = default__.KeysOf(ls)
        return Goal_All((_dafny.SeqWithoutIsStrInference([default__.MemberGoal(ls, Key_Unnamed(), yes, no, right)])) + (_dafny.SeqWithoutIsStrInference([(Goal_Yes() if (skipNamed) and (Valid.default__.NamedByProperties(k, (d_0_keys_)[d_1_j_])) else default__.MemberGoal(ls, Key_Named((d_0_keys_)[d_1_j_]), yes, no, right)) for d_1_j_ in range(len(d_0_keys_))])))

    @staticmethod
    def PatternsGoal(ls, t):
        d_0_entries_ = Widen.default__.PatternEntries((default__.K(t)).patternProperties)
        return Goal_All(_dafny.SeqWithoutIsStrInference([default__.EveryKey(ls, default__.K(t), False, _dafny.SeqWithoutIsStrInference([((d_0_entries_)[d_1_q_])[0]]), _dafny.SeqWithoutIsStrInference([]), Item_Item((t).left, ((d_0_entries_)[d_1_q_])[1])) for d_1_q_ in range(len(d_0_entries_))]))

    @staticmethod
    def AdditionalGoal(ls, t):
        d_0_k_ = default__.K(t)
        if (((d_0_k_).additionalProperties).is_None) or ((((d_0_k_).additionalProperties).value).is_True):
            return Goal_Yes()
        elif True:
            return default__.EveryKey(ls, d_0_k_, True, _dafny.SeqWithoutIsStrInference([]), default__.PatternsOf(d_0_k_), Item_Item((t).left, ((d_0_k_).additionalProperties).value))

    @staticmethod
    def KeyItems(ls):
        return (_dafny.SeqWithoutIsStrInference([default__.OfType(_dafny.SeqWithoutIsStrInference(map(_dafny.CodePoint, "string")))])) + (default__.Concat(_dafny.SeqWithoutIsStrInference([(_dafny.SeqWithoutIsStrInference([Item_Item(((ls)[d_0_j_]).left, ((default__.K((ls)[d_0_j_])).propertyNames).value)]) if ((default__.K((ls)[d_0_j_])).propertyNames).is_Some else _dafny.SeqWithoutIsStrInference([])) for d_0_j_ in range(len(ls))])))

    @staticmethod
    def Closed(k):
        return (((k).additionalProperties) == (Schema.Option_Some(Schema.Schema_False()))) and ((len(Widen.default__.PatternEntries((k).patternProperties))) == (0))

    @staticmethod
    def NoMembers(ls):
        def lambda0_(exists_var_0_):
            d_0_i_: int = exists_var_0_
            return (((0) <= (d_0_i_)) and ((d_0_i_) < (len(ls)))) and (((((default__.K((ls)[d_0_i_])).maxProperties).is_Some) and ((((default__.K((ls)[d_0_i_])).maxProperties).value) <= (0))) or ((default__.Closed(default__.K((ls)[d_0_i_]))) and ((((default__.K((ls)[d_0_i_])).properties).is_NoProperties) or ((len(((default__.K((ls)[d_0_i_])).properties).value)) == (0)))))

        return _dafny.quantifier(_dafny.IntegerRange(0, len(ls)), False, lambda0_)

    @staticmethod
    def PropertyNamesGoal(ls, t):
        d_0_k_ = default__.K(t)
        if ((d_0_k_).propertyNames).is_None:
            return Goal_Yes()
        elif True:
            d_1_right_ = Item_Item((t).left, ((d_0_k_).propertyNames).value)
            return Goal_Any((_dafny.SeqWithoutIsStrInference([Goal_Part(default__.KeyItems(ls), d_1_right_)])) + (_dafny.SeqWithoutIsStrInference([(default__.NamesGoal(ls, default__.K((ls)[d_2_j_]), d_1_right_) if default__.Closed(default__.K((ls)[d_2_j_])) else Goal_No()) for d_2_j_ in range(len(ls))])))

    @staticmethod
    def NamesGoal(ls, k, right):
        d_0_entries_ = Widen.default__.Entries((k).properties)
        return Goal_All(_dafny.SeqWithoutIsStrInference([Goal_Part((default__.KeyItems(ls)) + (_dafny.SeqWithoutIsStrInference([default__.Constant(Json.Json_Str(((d_0_entries_)[d_1_p_])[0]))])), right) for d_1_p_ in range(len(d_0_entries_))]))

    @staticmethod
    def Branches(x):
        if (x).is_Schemas:
            return (x).value
        elif True:
            return _dafny.SeqWithoutIsStrInference([])

    @staticmethod
    def Bare(it):
        pat_let_tv0_ = it
        pat_let_tv1_ = it
        def iife0_(_pat_let72_0):
            def iife1_(d_0_dt__update__tmp_h0_):
                def iife2_(_pat_let73_0):
                    def iife3_(d_1_dt__update_honeOf_h0_):
                        def iife4_(_pat_let74_0):
                            def iife5_(d_2_dt__update_hanyOf_h0_):
                                return Schema.Keywords_Keywords((d_0_dt__update__tmp_h0_).type__, (d_0_dt__update__tmp_h0_).properties, (d_0_dt__update__tmp_h0_).required, (d_0_dt__update__tmp_h0_).additionalProperties, (d_0_dt__update__tmp_h0_).patternProperties, (d_0_dt__update__tmp_h0_).propertyNames, (d_0_dt__update__tmp_h0_).items, (d_0_dt__update__tmp_h0_).prefixItems, (d_0_dt__update__tmp_h0_).contains, (d_0_dt__update__tmp_h0_).enum_, (d_0_dt__update__tmp_h0_).const__, (d_0_dt__update__tmp_h0_).format_, (d_0_dt__update__tmp_h0_).pattern, (d_0_dt__update__tmp_h0_).minimum, (d_0_dt__update__tmp_h0_).maximum, (d_0_dt__update__tmp_h0_).exclusiveMinimum, (d_0_dt__update__tmp_h0_).exclusiveMaximum, (d_0_dt__update__tmp_h0_).minLength, (d_0_dt__update__tmp_h0_).maxLength, (d_0_dt__update__tmp_h0_).minItems, (d_0_dt__update__tmp_h0_).maxItems, (d_0_dt__update__tmp_h0_).minProperties, (d_0_dt__update__tmp_h0_).maxProperties, (d_0_dt__update__tmp_h0_).uniqueItems, d_2_dt__update_hanyOf_h0_, d_1_dt__update_honeOf_h0_, (d_0_dt__update__tmp_h0_).allOf, (d_0_dt__update__tmp_h0_).not_, (d_0_dt__update__tmp_h0_).if__, (d_0_dt__update__tmp_h0_).then__, (d_0_dt__update__tmp_h0_).else__, (d_0_dt__update__tmp_h0_).dependentRequired, (d_0_dt__update__tmp_h0_).ref, (d_0_dt__update__tmp_h0_).annotations)
                            return iife5_(_pat_let74_0)
                        return iife4_((default__.K(pat_let_tv1_)).anyOf)
                    return iife3_(_pat_let73_0)
                return iife2_((default__.K(pat_let_tv0_)).oneOf)
            return iife1_(_pat_let72_0)
        return Item_Item((it).left, Schema.Schema_Node(iife0_(Schema.default__.EmptyKeywords)))

    @staticmethod
    def ChoiceGoal(ls, t):
        def lambda0_(exists_var_0_):
            def lambda1_(exists_var_1_):
                d_4_j_: int = exists_var_1_
                return (((d_3_i_) < (d_4_j_)) and ((d_4_j_) < (len(d_1_open_)))) and ((d_1_open_)[d_4_j_])

            d_3_i_: int = exists_var_0_
            return (((0) <= (d_3_i_)) and ((d_3_i_) < (len(d_1_open_)))) and (((d_1_open_)[d_3_i_]) and (_dafny.quantifier(_dafny.IntegerRange((d_3_i_) + (1), len(d_1_open_)), False, lambda1_)))

        def lambda2_(exists_var_2_):
            d_6_i_: int = exists_var_2_
            return (((0) <= (d_6_i_)) and ((d_6_i_) < (len(ls)))) and (((default__.K((ls)[d_6_i_])).const__).is_Some)

        d_0_k_ = default__.K(t)
        if (((d_0_k_).anyOf).is_NoSchemas) and (((d_0_k_).oneOf).is_NoSchemas):
            return Goal_Yes()
        elif True:
            d_1_open_ = _dafny.SeqWithoutIsStrInference([not(default__.ClassOut(ls, (default__.Classes)[d_2_i_])) for d_2_i_ in range(len(default__.Classes))])
            if _dafny.quantifier(_dafny.IntegerRange(0, len(d_1_open_)), False, lambda0_):
                return Goal_All(_dafny.SeqWithoutIsStrInference([(Goal_Yes() if not((d_1_open_)[d_5_i_]) else Goal_Same((ls) + (_dafny.SeqWithoutIsStrInference([default__.OfType((default__.Classes)[d_5_i_])])), default__.Bare(t), True)) for d_5_i_ in range(len(default__.Classes))]))
            elif ((d_1_open_)[1]) and (not(_dafny.quantifier(_dafny.IntegerRange(0, len(ls)), False, lambda2_))):
                return Goal_All(_dafny.SeqWithoutIsStrInference([Goal_Same((ls) + (_dafny.SeqWithoutIsStrInference([default__.Constant(Json.Json_Bool(False))])), default__.Bare(t), True), Goal_Same((ls) + (_dafny.SeqWithoutIsStrInference([default__.Constant(Json.Json_Bool(True))])), default__.Bare(t), True)]))
            elif True:
                return Goal_All(_dafny.SeqWithoutIsStrInference([(Goal_Yes() if ((d_0_k_).anyOf).is_NoSchemas else default__.SomeBranch(ls, (t).left, ((d_0_k_).anyOf).value)), (Goal_Yes() if ((d_0_k_).oneOf).is_NoSchemas else default__.OneBranch(ls, (t).left, ((d_0_k_).oneOf).value))]))

    @staticmethod
    def SomeBranch(ls, left, branches):
        return Goal_Any(_dafny.SeqWithoutIsStrInference([Goal_Same(ls, Item_Item(left, (branches)[d_0_i_]), False) for d_0_i_ in range(len(branches))]))

    @staticmethod
    def OneBranch(ls, left, branches):
        return Goal_Any(_dafny.SeqWithoutIsStrInference([Goal_All((_dafny.SeqWithoutIsStrInference([Goal_Same(ls, Item_Item(left, (branches)[d_0_i_]), False)])) + (_dafny.SeqWithoutIsStrInference([(Goal_Yes() if (d_1_j_) == (d_0_i_) else Goal_Same((ls) + (_dafny.SeqWithoutIsStrInference([Item_Item(left, (branches)[d_1_j_])])), default__.Nothing, True)) for d_1_j_ in range(len(branches))]))) for d_0_i_ in range(len(branches))]))

    @staticmethod
    def RefGoal(a, b, ls, t):
        d_0_k_ = default__.K(t)
        d_1_defs_ = ((a if (t).left else b)).defs
        if ((d_0_k_).ref).is_None:
            return Goal_Yes()
        elif (((d_0_k_).ref).value) not in (d_1_defs_):
            return Goal_No()
        elif True:
            return Goal_Same(ls, Item_Item((t).left, (d_1_defs_)[((d_0_k_).ref).value]), False)

    @staticmethod
    def AllOfGoal(ls, t):
        d_0_entries_ = default__.Branches((default__.K(t)).allOf)
        return Goal_All(_dafny.SeqWithoutIsStrInference([Goal_Same(ls, Item_Item((t).left, (d_0_entries_)[d_1_i_]), False) for d_1_i_ in range(len(d_0_entries_))]))

    @staticmethod
    def NotGoal(ls, t):
        d_0_k_ = default__.K(t)
        if ((d_0_k_).not_).is_None:
            return Goal_Yes()
        elif True:
            return Goal_Same((ls) + (_dafny.SeqWithoutIsStrInference([Item_Item((t).left, ((d_0_k_).not_).value)])), default__.Nothing, True)

    @staticmethod
    def ThenGoal(ls, t):
        d_0_k_ = default__.K(t)
        if (((d_0_k_).if__).is_None) or (((d_0_k_).then__).is_None):
            return Goal_Yes()
        elif True:
            return Goal_Same((ls) + (_dafny.SeqWithoutIsStrInference([Item_Item((t).left, ((d_0_k_).if__).value)])), Item_Item((t).left, ((d_0_k_).then__).value), True)

    @staticmethod
    def ElseGoal(ls, t):
        d_0_k_ = default__.K(t)
        if (((d_0_k_).if__).is_None) or (((d_0_k_).else__).is_None):
            return Goal_Yes()
        elif True:
            return Goal_Same((ls) + (_dafny.SeqWithoutIsStrInference([default__.Negated((t).left, ((d_0_k_).if__).value)])), Item_Item((t).left, ((d_0_k_).else__).value), True)

    @staticmethod
    def KeywordsGoal(a, b, ls, t):
        if ((t).schema).is_True:
            return Goal_Yes()
        elif ((t).schema).is_False:
            return Goal_No()
        elif not(default__.PlainFollows(ls, default__.K(t))):
            return Goal_No()
        elif True:
            return Goal_All(_dafny.SeqWithoutIsStrInference([default__.RefGoal(a, b, ls, t), default__.AllOfGoal(ls, t), default__.ChoiceGoal(ls, t), default__.NotGoal(ls, t), default__.ThenGoal(ls, t), default__.ElseGoal(ls, t), default__.ArraysGoal(ls, t), default__.ObjectsGoal(ls, t)]))

    @staticmethod
    def ArraysGoal(ls, t):
        if default__.KindOut(ls, Kind_ArrayKind()):
            return Goal_Yes()
        elif True:
            return Goal_All(_dafny.SeqWithoutIsStrInference([default__.PrefixGoal(ls, t), default__.ItemsGoal(ls, t), default__.ContainsGoal(ls, t)]))

    @staticmethod
    def ObjectsGoal(ls, t):
        if (default__.KindOut(ls, Kind_ObjectKind())) or (default__.NoMembers(ls)):
            return Goal_Yes()
        elif True:
            return Goal_All(_dafny.SeqWithoutIsStrInference([default__.PropertiesGoal(ls, t), default__.PatternsGoal(ls, t), default__.AdditionalGoal(ls, t), default__.PropertyNamesGoal(ls, t)]))

    @staticmethod
    def IdleIf(k):
        return ((((k).if__).is_Some) and (((k).then__).is_None)) and (((k).else__).is_None)

    @staticmethod
    def Opens(a, b, it):
        d_0_k_ = default__.K(it)
        return (((((((d_0_k_).ref).is_Some) and ((((d_0_k_).ref).value) in (((a if (it).left else b)).defs))) or (((d_0_k_).allOf).is_Schemas)) or ((len(default__.Branches((d_0_k_).anyOf))) == (1))) or ((len(default__.Branches((d_0_k_).oneOf))) == (1))) or (default__.IdleIf(d_0_k_))

    @staticmethod
    def OpenItem(a, b, it):
        if not(default__.Opens(a, b, it)):
            return _dafny.SeqWithoutIsStrInference([it])
        elif True:
            d_0_k_ = default__.K(it)
            d_1_defs_ = ((a if (it).left else b)).defs
            d_2_one_ = (len(default__.Branches((d_0_k_).anyOf))) == (1)
            d_3_only_ = (len(default__.Branches((d_0_k_).oneOf))) == (1)
            def iife0_(_pat_let75_0):
                def iife1_(d_4_dt__update__tmp_h0_):
                    def iife2_(_pat_let76_0):
                        def iife3_(d_5_dt__update_hif___h0_):
                            def iife4_(_pat_let77_0):
                                def iife5_(d_6_dt__update_honeOf_h0_):
                                    def iife6_(_pat_let78_0):
                                        def iife7_(d_7_dt__update_hanyOf_h0_):
                                            def iife8_(_pat_let79_0):
                                                def iife9_(d_8_dt__update_hallOf_h0_):
                                                    def iife10_(_pat_let80_0):
                                                        def iife11_(d_9_dt__update_href_h0_):
                                                            return Schema.Keywords_Keywords((d_4_dt__update__tmp_h0_).type__, (d_4_dt__update__tmp_h0_).properties, (d_4_dt__update__tmp_h0_).required, (d_4_dt__update__tmp_h0_).additionalProperties, (d_4_dt__update__tmp_h0_).patternProperties, (d_4_dt__update__tmp_h0_).propertyNames, (d_4_dt__update__tmp_h0_).items, (d_4_dt__update__tmp_h0_).prefixItems, (d_4_dt__update__tmp_h0_).contains, (d_4_dt__update__tmp_h0_).enum_, (d_4_dt__update__tmp_h0_).const__, (d_4_dt__update__tmp_h0_).format_, (d_4_dt__update__tmp_h0_).pattern, (d_4_dt__update__tmp_h0_).minimum, (d_4_dt__update__tmp_h0_).maximum, (d_4_dt__update__tmp_h0_).exclusiveMinimum, (d_4_dt__update__tmp_h0_).exclusiveMaximum, (d_4_dt__update__tmp_h0_).minLength, (d_4_dt__update__tmp_h0_).maxLength, (d_4_dt__update__tmp_h0_).minItems, (d_4_dt__update__tmp_h0_).maxItems, (d_4_dt__update__tmp_h0_).minProperties, (d_4_dt__update__tmp_h0_).maxProperties, (d_4_dt__update__tmp_h0_).uniqueItems, d_7_dt__update_hanyOf_h0_, d_6_dt__update_honeOf_h0_, d_8_dt__update_hallOf_h0_, (d_4_dt__update__tmp_h0_).not_, d_5_dt__update_hif___h0_, (d_4_dt__update__tmp_h0_).then__, (d_4_dt__update__tmp_h0_).else__, (d_4_dt__update__tmp_h0_).dependentRequired, d_9_dt__update_href_h0_, (d_4_dt__update__tmp_h0_).annotations)
                                                        return iife11_(_pat_let80_0)
                                                    return iife10_(Schema.Option_None())
                                                return iife9_(_pat_let79_0)
                                            return iife8_(Schema.SchemaList_NoSchemas())
                                        return iife7_(_pat_let78_0)
                                    return iife6_((Schema.SchemaList_NoSchemas() if d_2_one_ else (d_0_k_).anyOf))
                                return iife5_(_pat_let77_0)
                            return iife4_((Schema.SchemaList_NoSchemas() if d_3_only_ else (d_0_k_).oneOf))
                        return iife3_(_pat_let76_0)
                    return iife2_((Schema.Option_None() if default__.IdleIf(d_0_k_) else (d_0_k_).if__))
                return iife1_(_pat_let75_0)
            return ((((_dafny.SeqWithoutIsStrInference([Item_Item((it).left, Schema.Schema_Node(iife0_(d_0_k_)))])) + ((_dafny.SeqWithoutIsStrInference([Item_Item((it).left, (d_1_defs_)[((d_0_k_).ref).value])]) if (((d_0_k_).ref).is_Some) and ((((d_0_k_).ref).value) in (d_1_defs_)) else _dafny.SeqWithoutIsStrInference([])))) + (default__.Items((it).left, default__.Branches((d_0_k_).allOf)))) + ((default__.Items((it).left, default__.Branches((d_0_k_).anyOf)) if d_2_one_ else _dafny.SeqWithoutIsStrInference([])))) + ((default__.Items((it).left, default__.Branches((d_0_k_).oneOf)) if d_3_only_ else _dafny.SeqWithoutIsStrInference([])))

    @staticmethod
    def Open(a, b, ls):
        return default__.Concat(_dafny.SeqWithoutIsStrInference([default__.OpenItem(a, b, (ls)[d_0_j_]) for d_0_j_ in range(len(ls))]))

    @staticmethod
    def Splits(it):
        return ((((default__.K(it)).anyOf).is_Schemas) or (((default__.K(it)).oneOf).is_Schemas)) or (((default__.K(it)).if__).is_Some)

    @staticmethod
    def SplitAt(ls, j, t):
        d_0_left_ = ((ls)[j]).left
        d_1_k_ = default__.K((ls)[j])
        d_2_others_ = (_dafny.SeqWithoutIsStrInference((ls)[:j:])) + (_dafny.SeqWithoutIsStrInference((ls)[(j) + (1)::]))
        if ((d_1_k_).anyOf).is_Schemas:
            def iife0_(_pat_let81_0):
                def iife1_(d_4_dt__update__tmp_h0_):
                    def iife2_(_pat_let82_0):
                        def iife3_(d_5_dt__update_hanyOf_h0_):
                            return Schema.Keywords_Keywords((d_4_dt__update__tmp_h0_).type__, (d_4_dt__update__tmp_h0_).properties, (d_4_dt__update__tmp_h0_).required, (d_4_dt__update__tmp_h0_).additionalProperties, (d_4_dt__update__tmp_h0_).patternProperties, (d_4_dt__update__tmp_h0_).propertyNames, (d_4_dt__update__tmp_h0_).items, (d_4_dt__update__tmp_h0_).prefixItems, (d_4_dt__update__tmp_h0_).contains, (d_4_dt__update__tmp_h0_).enum_, (d_4_dt__update__tmp_h0_).const__, (d_4_dt__update__tmp_h0_).format_, (d_4_dt__update__tmp_h0_).pattern, (d_4_dt__update__tmp_h0_).minimum, (d_4_dt__update__tmp_h0_).maximum, (d_4_dt__update__tmp_h0_).exclusiveMinimum, (d_4_dt__update__tmp_h0_).exclusiveMaximum, (d_4_dt__update__tmp_h0_).minLength, (d_4_dt__update__tmp_h0_).maxLength, (d_4_dt__update__tmp_h0_).minItems, (d_4_dt__update__tmp_h0_).maxItems, (d_4_dt__update__tmp_h0_).minProperties, (d_4_dt__update__tmp_h0_).maxProperties, (d_4_dt__update__tmp_h0_).uniqueItems, d_5_dt__update_hanyOf_h0_, (d_4_dt__update__tmp_h0_).oneOf, (d_4_dt__update__tmp_h0_).allOf, (d_4_dt__update__tmp_h0_).not_, (d_4_dt__update__tmp_h0_).if__, (d_4_dt__update__tmp_h0_).then__, (d_4_dt__update__tmp_h0_).else__, (d_4_dt__update__tmp_h0_).dependentRequired, (d_4_dt__update__tmp_h0_).ref, (d_4_dt__update__tmp_h0_).annotations)
                        return iife3_(_pat_let82_0)
                    return iife2_(Schema.SchemaList_NoSchemas())
                return iife1_(_pat_let81_0)
            d_3_rest_ = (d_2_others_) + (_dafny.SeqWithoutIsStrInference([Item_Item(d_0_left_, Schema.Schema_Node(iife0_(d_1_k_)))]))
            return Goal_All(_dafny.SeqWithoutIsStrInference([Goal_Same((d_3_rest_) + (_dafny.SeqWithoutIsStrInference([Item_Item(d_0_left_, (((d_1_k_).anyOf).value)[d_6_i_])])), t, True) for d_6_i_ in range(len(((d_1_k_).anyOf).value))]))
        elif ((d_1_k_).oneOf).is_Schemas:
            def iife4_(_pat_let83_0):
                def iife5_(d_8_dt__update__tmp_h1_):
                    def iife6_(_pat_let84_0):
                        def iife7_(d_9_dt__update_honeOf_h0_):
                            return Schema.Keywords_Keywords((d_8_dt__update__tmp_h1_).type__, (d_8_dt__update__tmp_h1_).properties, (d_8_dt__update__tmp_h1_).required, (d_8_dt__update__tmp_h1_).additionalProperties, (d_8_dt__update__tmp_h1_).patternProperties, (d_8_dt__update__tmp_h1_).propertyNames, (d_8_dt__update__tmp_h1_).items, (d_8_dt__update__tmp_h1_).prefixItems, (d_8_dt__update__tmp_h1_).contains, (d_8_dt__update__tmp_h1_).enum_, (d_8_dt__update__tmp_h1_).const__, (d_8_dt__update__tmp_h1_).format_, (d_8_dt__update__tmp_h1_).pattern, (d_8_dt__update__tmp_h1_).minimum, (d_8_dt__update__tmp_h1_).maximum, (d_8_dt__update__tmp_h1_).exclusiveMinimum, (d_8_dt__update__tmp_h1_).exclusiveMaximum, (d_8_dt__update__tmp_h1_).minLength, (d_8_dt__update__tmp_h1_).maxLength, (d_8_dt__update__tmp_h1_).minItems, (d_8_dt__update__tmp_h1_).maxItems, (d_8_dt__update__tmp_h1_).minProperties, (d_8_dt__update__tmp_h1_).maxProperties, (d_8_dt__update__tmp_h1_).uniqueItems, (d_8_dt__update__tmp_h1_).anyOf, d_9_dt__update_honeOf_h0_, (d_8_dt__update__tmp_h1_).allOf, (d_8_dt__update__tmp_h1_).not_, (d_8_dt__update__tmp_h1_).if__, (d_8_dt__update__tmp_h1_).then__, (d_8_dt__update__tmp_h1_).else__, (d_8_dt__update__tmp_h1_).dependentRequired, (d_8_dt__update__tmp_h1_).ref, (d_8_dt__update__tmp_h1_).annotations)
                        return iife7_(_pat_let84_0)
                    return iife6_(Schema.SchemaList_NoSchemas())
                return iife5_(_pat_let83_0)
            d_7_rest_ = (d_2_others_) + (_dafny.SeqWithoutIsStrInference([Item_Item(d_0_left_, Schema.Schema_Node(iife4_(d_1_k_)))]))
            return Goal_All(_dafny.SeqWithoutIsStrInference([Goal_Same((d_7_rest_) + (_dafny.SeqWithoutIsStrInference([Item_Item(d_0_left_, (((d_1_k_).oneOf).value)[d_10_i_]), default__.NoneBut(d_0_left_, ((d_1_k_).oneOf).value, d_10_i_)])), t, True) for d_10_i_ in range(len(((d_1_k_).oneOf).value))]))
        elif ((d_1_k_).if__).is_Some:
            def iife8_(_pat_let85_0):
                def iife9_(d_12_dt__update__tmp_h2_):
                    def iife10_(_pat_let86_0):
                        def iife11_(d_13_dt__update_helse___h0_):
                            def iife12_(_pat_let87_0):
                                def iife13_(d_14_dt__update_hthen___h0_):
                                    def iife14_(_pat_let88_0):
                                        def iife15_(d_15_dt__update_hif___h0_):
                                            return Schema.Keywords_Keywords((d_12_dt__update__tmp_h2_).type__, (d_12_dt__update__tmp_h2_).properties, (d_12_dt__update__tmp_h2_).required, (d_12_dt__update__tmp_h2_).additionalProperties, (d_12_dt__update__tmp_h2_).patternProperties, (d_12_dt__update__tmp_h2_).propertyNames, (d_12_dt__update__tmp_h2_).items, (d_12_dt__update__tmp_h2_).prefixItems, (d_12_dt__update__tmp_h2_).contains, (d_12_dt__update__tmp_h2_).enum_, (d_12_dt__update__tmp_h2_).const__, (d_12_dt__update__tmp_h2_).format_, (d_12_dt__update__tmp_h2_).pattern, (d_12_dt__update__tmp_h2_).minimum, (d_12_dt__update__tmp_h2_).maximum, (d_12_dt__update__tmp_h2_).exclusiveMinimum, (d_12_dt__update__tmp_h2_).exclusiveMaximum, (d_12_dt__update__tmp_h2_).minLength, (d_12_dt__update__tmp_h2_).maxLength, (d_12_dt__update__tmp_h2_).minItems, (d_12_dt__update__tmp_h2_).maxItems, (d_12_dt__update__tmp_h2_).minProperties, (d_12_dt__update__tmp_h2_).maxProperties, (d_12_dt__update__tmp_h2_).uniqueItems, (d_12_dt__update__tmp_h2_).anyOf, (d_12_dt__update__tmp_h2_).oneOf, (d_12_dt__update__tmp_h2_).allOf, (d_12_dt__update__tmp_h2_).not_, d_15_dt__update_hif___h0_, d_14_dt__update_hthen___h0_, d_13_dt__update_helse___h0_, (d_12_dt__update__tmp_h2_).dependentRequired, (d_12_dt__update__tmp_h2_).ref, (d_12_dt__update__tmp_h2_).annotations)
                                        return iife15_(_pat_let88_0)
                                    return iife14_(Schema.Option_None())
                                return iife13_(_pat_let87_0)
                            return iife12_(Schema.Option_None())
                        return iife11_(_pat_let86_0)
                    return iife10_(Schema.Option_None())
                return iife9_(_pat_let85_0)
            d_11_rest_ = (d_2_others_) + (_dafny.SeqWithoutIsStrInference([Item_Item(d_0_left_, Schema.Schema_Node(iife8_(d_1_k_)))]))
            return Goal_All(_dafny.SeqWithoutIsStrInference([Goal_Same(((d_11_rest_) + (_dafny.SeqWithoutIsStrInference([Item_Item(d_0_left_, ((d_1_k_).if__).value)]))) + ((_dafny.SeqWithoutIsStrInference([Item_Item(d_0_left_, ((d_1_k_).then__).value)]) if ((d_1_k_).then__).is_Some else _dafny.SeqWithoutIsStrInference([]))), t, True), Goal_Same(((d_11_rest_) + (_dafny.SeqWithoutIsStrInference([default__.Negated(d_0_left_, ((d_1_k_).if__).value)]))) + ((_dafny.SeqWithoutIsStrInference([Item_Item(d_0_left_, ((d_1_k_).else__).value)]) if ((d_1_k_).else__).is_Some else _dafny.SeqWithoutIsStrInference([]))), t, True)]))
        elif True:
            return Goal_No()

    @staticmethod
    def NoneBut(left, branches, i):
        pat_let_tv0_ = branches
        pat_let_tv1_ = i
        pat_let_tv2_ = branches
        pat_let_tv3_ = i
        if (len(branches)) == (1):
            return Item_Item(left, Schema.Schema_True())
        elif True:
            def iife0_(_pat_let89_0):
                def iife1_(d_0_dt__update__tmp_h0_):
                    def iife2_(_pat_let90_0):
                        def iife3_(d_1_dt__update_hanyOf_h0_):
                            return Schema.Keywords_Keywords((d_0_dt__update__tmp_h0_).type__, (d_0_dt__update__tmp_h0_).properties, (d_0_dt__update__tmp_h0_).required, (d_0_dt__update__tmp_h0_).additionalProperties, (d_0_dt__update__tmp_h0_).patternProperties, (d_0_dt__update__tmp_h0_).propertyNames, (d_0_dt__update__tmp_h0_).items, (d_0_dt__update__tmp_h0_).prefixItems, (d_0_dt__update__tmp_h0_).contains, (d_0_dt__update__tmp_h0_).enum_, (d_0_dt__update__tmp_h0_).const__, (d_0_dt__update__tmp_h0_).format_, (d_0_dt__update__tmp_h0_).pattern, (d_0_dt__update__tmp_h0_).minimum, (d_0_dt__update__tmp_h0_).maximum, (d_0_dt__update__tmp_h0_).exclusiveMinimum, (d_0_dt__update__tmp_h0_).exclusiveMaximum, (d_0_dt__update__tmp_h0_).minLength, (d_0_dt__update__tmp_h0_).maxLength, (d_0_dt__update__tmp_h0_).minItems, (d_0_dt__update__tmp_h0_).maxItems, (d_0_dt__update__tmp_h0_).minProperties, (d_0_dt__update__tmp_h0_).maxProperties, (d_0_dt__update__tmp_h0_).uniqueItems, d_1_dt__update_hanyOf_h0_, (d_0_dt__update__tmp_h0_).oneOf, (d_0_dt__update__tmp_h0_).allOf, (d_0_dt__update__tmp_h0_).not_, (d_0_dt__update__tmp_h0_).if__, (d_0_dt__update__tmp_h0_).then__, (d_0_dt__update__tmp_h0_).else__, (d_0_dt__update__tmp_h0_).dependentRequired, (d_0_dt__update__tmp_h0_).ref, (d_0_dt__update__tmp_h0_).annotations)
                        return iife3_(_pat_let90_0)
                    return iife2_(Schema.SchemaList_Schemas((_dafny.SeqWithoutIsStrInference((pat_let_tv0_)[:pat_let_tv1_:])) + (_dafny.SeqWithoutIsStrInference((pat_let_tv2_)[(pat_let_tv3_) + (1)::]))))
                return iife1_(_pat_let89_0)
            return default__.Negated(left, Schema.Schema_Node(iife0_(Schema.default__.EmptyKeywords)))

    @staticmethod
    def FirstSplit(ls, j):
        hresult_: Schema.Option = Schema.Option.default()()
        hi0_ = len(ls)
        for d_0_i_ in range(j, hi0_):
            if default__.Splits((ls)[d_0_i_]):
                hresult_ = Schema.Option_Some(d_0_i_)
                return hresult_
        hresult_ = Schema.Option_None()
        return hresult_
        return hresult_

    @staticmethod
    def AsksNothing(s):
        source0_ = s
        if True:
            if source0_.is_True:
                return True
        if True:
            if source0_.is_False:
                return True
        if True:
            d_0_k_ = source0_.keywords
            def lambda0_(forall_var_0_):
                d_1_i_: int = forall_var_0_
                return not (((0) <= (d_1_i_)) and ((d_1_i_) < (len(((d_0_k_).properties).value)))) or (default__.AsksNothing(((((d_0_k_).properties).value)[d_1_i_])[1]))

            def lambda1_(forall_var_1_):
                d_2_i_: int = forall_var_1_
                return not (((0) <= (d_2_i_)) and ((d_2_i_) < (len(((d_0_k_).prefixItems).value)))) or (default__.AsksNothing((((d_0_k_).prefixItems).value)[d_2_i_]))

            def lambda2_(forall_var_2_):
                d_3_i_: int = forall_var_2_
                return not (((0) <= (d_3_i_)) and ((d_3_i_) < (len(((d_0_k_).anyOf).value)))) or (default__.AsksNothing((((d_0_k_).anyOf).value)[d_3_i_]))

            def lambda3_(forall_var_3_):
                d_4_i_: int = forall_var_3_
                return not (((0) <= (d_4_i_)) and ((d_4_i_) < (len(((d_0_k_).oneOf).value)))) or (default__.AsksNothing((((d_0_k_).oneOf).value)[d_4_i_]))

            def lambda4_(forall_var_4_):
                d_5_i_: int = forall_var_4_
                return not (((0) <= (d_5_i_)) and ((d_5_i_) < (len(((d_0_k_).allOf).value)))) or (default__.AsksNothing((((d_0_k_).allOf).value)[d_5_i_]))

            return (((((((((((((((((d_0_k_).format_).is_None) and (((d_0_k_).pattern).is_None)) and (((d_0_k_).patternProperties).is_NoPatterns)) and (not (((d_0_k_).properties).is_Properties) or (_dafny.quantifier(_dafny.IntegerRange(0, len(((d_0_k_).properties).value)), True, lambda0_)))) and (not (((d_0_k_).additionalProperties).is_Some) or (default__.AsksNothing(((d_0_k_).additionalProperties).value)))) and (not (((d_0_k_).propertyNames).is_Some) or (default__.AsksNothing(((d_0_k_).propertyNames).value)))) and (not (((d_0_k_).items).is_Some) or (default__.AsksNothing(((d_0_k_).items).value)))) and (not (((d_0_k_).prefixItems).is_Schemas) or (_dafny.quantifier(_dafny.IntegerRange(0, len(((d_0_k_).prefixItems).value)), True, lambda1_)))) and (not (((d_0_k_).contains).is_Some) or (default__.AsksNothing(((d_0_k_).contains).value)))) and (not (((d_0_k_).anyOf).is_Schemas) or (_dafny.quantifier(_dafny.IntegerRange(0, len(((d_0_k_).anyOf).value)), True, lambda2_)))) and (not (((d_0_k_).oneOf).is_Schemas) or (_dafny.quantifier(_dafny.IntegerRange(0, len(((d_0_k_).oneOf).value)), True, lambda3_)))) and (not (((d_0_k_).allOf).is_Schemas) or (_dafny.quantifier(_dafny.IntegerRange(0, len(((d_0_k_).allOf).value)), True, lambda4_)))) and (not (((d_0_k_).not_).is_Some) or (default__.AsksNothing(((d_0_k_).not_).value)))) and (not (((d_0_k_).if__).is_Some) or (default__.AsksNothing(((d_0_k_).if__).value)))) and (not (((d_0_k_).then__).is_Some) or (default__.AsksNothing(((d_0_k_).then__).value)))) and (not (((d_0_k_).else__).is_Some) or (default__.AsksNothing(((d_0_k_).else__).value)))

    @staticmethod
    def NeedsNoOracle(root, s):
        def lambda0_(forall_var_0_):
            d_0_name_: _dafny.Seq = forall_var_0_
            return not ((d_0_name_) in ((root).defs)) or (default__.AsksNothing(((root).defs)[d_0_name_]))

        return (default__.AsksNothing(s)) and (((Guard.default__.Refs(s, False)) == (_dafny.Set({}))) or (((Guard.default__.Refs(s, False)).issubset(((root).defs).keys)) and (_dafny.quantifier(((root).defs).keys.Elements, True, lambda0_))))

    @staticmethod
    def Judge(root, s, v):
        if not(default__.NeedsNoOracle(root, s)):
            return Schema.Option_None()
        elif True:
            return Schema.Option_Some((Check.default__.CheckAt(root, s, v, default__.NoOracle)) == (Check.Found_Ok()))

    @staticmethod
    def JudgeItem(a, b, it, v):
        return default__.Judge((a if (it).left else b), (it).schema, v)

    @staticmethod
    def Judged(a, b, ls, t):
        def lambda0_(exists_var_0_):
            def lambda1_(exists_var_1_):
                d_1_j_: int = exists_var_1_
                return (((0) <= (d_1_j_)) and ((d_1_j_) < (len(ls)))) and ((default__.JudgeItem(a, b, (ls)[d_1_j_], ((default__.K((ls)[d_0_i_])).const__).value)) == (Schema.Option_Some(False)))

            d_0_i_: int = exists_var_0_
            return (((0) <= (d_0_i_)) and ((d_0_i_) < (len(ls)))) and ((((default__.K((ls)[d_0_i_])).const__).is_Some) and (((default__.JudgeItem(a, b, t, ((default__.K((ls)[d_0_i_])).const__).value)) == (Schema.Option_Some(True))) or (_dafny.quantifier(_dafny.IntegerRange(0, len(ls)), False, lambda1_))))

        return _dafny.quantifier(_dafny.IntegerRange(0, len(ls)), False, lambda0_)

    @staticmethod
    def FirstEnum(ls, j):
        hresult_: Schema.Option = Schema.Option.default()()
        hi0_ = len(ls)
        for d_0_i_ in range(j, hi0_):
            if ((default__.K((ls)[d_0_i_])).enum_).is_Some:
                hresult_ = Schema.Option_Some(d_0_i_)
                return hresult_
        hresult_ = Schema.Option_None()
        return hresult_
        return hresult_

    @staticmethod
    def EnumGoal(ls, t):
        def lambda0_(exists_var_0_):
            d_1_i_: int = exists_var_0_
            return (((0) <= (d_1_i_)) and ((d_1_i_) < (len(ls)))) and (((default__.K((ls)[d_1_i_])).const__).is_Some)

        d_0_j_ = default__.FirstEnum(ls, 0)
        if ((d_0_j_).is_None) or (_dafny.quantifier(_dafny.IntegerRange(0, len(ls)), False, lambda0_)):
            return Goal_No()
        elif True:
            d_2_k_ = default__.K((ls)[(d_0_j_).value])
            def iife0_(_pat_let91_0):
                def iife1_(d_4_dt__update__tmp_h0_):
                    def iife2_(_pat_let92_0):
                        def iife3_(d_5_dt__update_henum_h0_):
                            return Schema.Keywords_Keywords((d_4_dt__update__tmp_h0_).type__, (d_4_dt__update__tmp_h0_).properties, (d_4_dt__update__tmp_h0_).required, (d_4_dt__update__tmp_h0_).additionalProperties, (d_4_dt__update__tmp_h0_).patternProperties, (d_4_dt__update__tmp_h0_).propertyNames, (d_4_dt__update__tmp_h0_).items, (d_4_dt__update__tmp_h0_).prefixItems, (d_4_dt__update__tmp_h0_).contains, d_5_dt__update_henum_h0_, (d_4_dt__update__tmp_h0_).const__, (d_4_dt__update__tmp_h0_).format_, (d_4_dt__update__tmp_h0_).pattern, (d_4_dt__update__tmp_h0_).minimum, (d_4_dt__update__tmp_h0_).maximum, (d_4_dt__update__tmp_h0_).exclusiveMinimum, (d_4_dt__update__tmp_h0_).exclusiveMaximum, (d_4_dt__update__tmp_h0_).minLength, (d_4_dt__update__tmp_h0_).maxLength, (d_4_dt__update__tmp_h0_).minItems, (d_4_dt__update__tmp_h0_).maxItems, (d_4_dt__update__tmp_h0_).minProperties, (d_4_dt__update__tmp_h0_).maxProperties, (d_4_dt__update__tmp_h0_).uniqueItems, (d_4_dt__update__tmp_h0_).anyOf, (d_4_dt__update__tmp_h0_).oneOf, (d_4_dt__update__tmp_h0_).allOf, (d_4_dt__update__tmp_h0_).not_, (d_4_dt__update__tmp_h0_).if__, (d_4_dt__update__tmp_h0_).then__, (d_4_dt__update__tmp_h0_).else__, (d_4_dt__update__tmp_h0_).dependentRequired, (d_4_dt__update__tmp_h0_).ref, (d_4_dt__update__tmp_h0_).annotations)
                        return iife3_(_pat_let92_0)
                    return iife2_(Schema.Option_None())
                return iife1_(_pat_let91_0)
            d_3_rest_ = ((_dafny.SeqWithoutIsStrInference((ls)[:(d_0_j_).value:])) + (_dafny.SeqWithoutIsStrInference((ls)[((d_0_j_).value) + (1)::]))) + (_dafny.SeqWithoutIsStrInference([Item_Item(((ls)[(d_0_j_).value]).left, Schema.Schema_Node(iife0_(d_2_k_)))]))
            return Goal_All(_dafny.SeqWithoutIsStrInference([Goal_Same((d_3_rest_) + (_dafny.SeqWithoutIsStrInference([default__.Constant((((d_2_k_).enum_).value)[d_6_i_])])), t, True) for d_6_i_ in range(len(((d_2_k_).enum_).value))]))

    @staticmethod
    def Excludes(k):
        return (((k).not_).is_Some) and (not(default__.OnlyTypes(((k).not_).value)))

    @staticmethod
    def WithoutNot(it):
        if default__.Excludes(default__.K(it)):
            def iife0_(_pat_let93_0):
                def iife1_(d_0_dt__update__tmp_h0_):
                    def iife2_(_pat_let94_0):
                        def iife3_(d_1_dt__update_hnot_h0_):
                            return Schema.Keywords_Keywords((d_0_dt__update__tmp_h0_).type__, (d_0_dt__update__tmp_h0_).properties, (d_0_dt__update__tmp_h0_).required, (d_0_dt__update__tmp_h0_).additionalProperties, (d_0_dt__update__tmp_h0_).patternProperties, (d_0_dt__update__tmp_h0_).propertyNames, (d_0_dt__update__tmp_h0_).items, (d_0_dt__update__tmp_h0_).prefixItems, (d_0_dt__update__tmp_h0_).contains, (d_0_dt__update__tmp_h0_).enum_, (d_0_dt__update__tmp_h0_).const__, (d_0_dt__update__tmp_h0_).format_, (d_0_dt__update__tmp_h0_).pattern, (d_0_dt__update__tmp_h0_).minimum, (d_0_dt__update__tmp_h0_).maximum, (d_0_dt__update__tmp_h0_).exclusiveMinimum, (d_0_dt__update__tmp_h0_).exclusiveMaximum, (d_0_dt__update__tmp_h0_).minLength, (d_0_dt__update__tmp_h0_).maxLength, (d_0_dt__update__tmp_h0_).minItems, (d_0_dt__update__tmp_h0_).maxItems, (d_0_dt__update__tmp_h0_).minProperties, (d_0_dt__update__tmp_h0_).maxProperties, (d_0_dt__update__tmp_h0_).uniqueItems, (d_0_dt__update__tmp_h0_).anyOf, (d_0_dt__update__tmp_h0_).oneOf, (d_0_dt__update__tmp_h0_).allOf, d_1_dt__update_hnot_h0_, (d_0_dt__update__tmp_h0_).if__, (d_0_dt__update__tmp_h0_).then__, (d_0_dt__update__tmp_h0_).else__, (d_0_dt__update__tmp_h0_).dependentRequired, (d_0_dt__update__tmp_h0_).ref, (d_0_dt__update__tmp_h0_).annotations)
                        return iife3_(_pat_let94_0)
                    return iife2_(Schema.Option_None())
                return iife1_(_pat_let93_0)
            return Item_Item((it).left, Schema.Schema_Node(iife0_(default__.K(it))))
        elif True:
            return it

    @staticmethod
    def EmptyGoal(ls):
        d_0_plain_ = _dafny.SeqWithoutIsStrInference([default__.WithoutNot((ls)[d_1_j_]) for d_1_j_ in range(len(ls))])
        return Goal_Any((_dafny.SeqWithoutIsStrInference([Goal_All(_dafny.SeqWithoutIsStrInference([(Goal_Yes() if default__.OtherKindsOut(ls) else Goal_No()), (Goal_Yes() if default__.KindOut(ls, Kind_ArrayKind()) else Goal_Any(default__.Witnesses(ls, default__.Nothing))), (Goal_Yes() if default__.KindOut(ls, Kind_ObjectKind()) else default__.MissingMember(ls))]))])) + (_dafny.SeqWithoutIsStrInference([(Goal_Same(d_0_plain_, Item_Item(((ls)[d_2_j_]).left, ((default__.K((ls)[d_2_j_])).not_).value), True) if default__.Excludes(default__.K((ls)[d_2_j_])) else Goal_No()) for d_2_j_ in range(len(ls))])))

    @staticmethod
    def OtherKindsOut(ls):
        return ((((default__.KindOut(ls, Kind_NullKind())) and (default__.KindOut(ls, Kind_BoolKind()))) and (default__.KindOut(ls, Kind_IntegerKind()))) and (default__.KindOut(ls, Kind_FractionKind()))) and (default__.KindOut(ls, Kind_StringKind()))

    @staticmethod
    def MissingMember(ls):
        d_0_names_ = default__.Concat(_dafny.SeqWithoutIsStrInference([(((default__.K((ls)[d_1_j_])).required).value if ((default__.K((ls)[d_1_j_])).required).is_Some else _dafny.SeqWithoutIsStrInference([])) for d_1_j_ in range(len(ls))]))
        return Goal_Any(_dafny.SeqWithoutIsStrInference([default__.MemberGoal(ls, Key_Named((d_0_names_)[d_2_i_]), _dafny.SeqWithoutIsStrInference([]), _dafny.SeqWithoutIsStrInference([]), default__.Nothing) for d_2_i_ in range(len(d_0_names_))]))

    @staticmethod
    def SaysSame(x, y):
        return (((x).schema) == ((y).schema)) and ((((x).left) == ((y).left)) or ((Guard.default__.Refs((x).schema, False)) == (_dafny.Set({}))))

    @staticmethod
    def Start(a, b, ls, t, first):
        def lambda0_(exists_var_0_):
            d_0_i_: int = exists_var_0_
            return (((0) <= (d_0_i_)) and ((d_0_i_) < (len(ls)))) and (default__.SaysSame((ls)[d_0_i_], t))

        def lambda1_(exists_var_1_):
            d_1_i_: int = exists_var_1_
            return (((0) <= (d_1_i_)) and ((d_1_i_) < (len(ls)))) and (default__.Opens(a, b, (ls)[d_1_i_]))

        if (((((t).schema).is_True) or (_dafny.quantifier(_dafny.IntegerRange(0, len(ls)), False, lambda0_))) or (default__.AllOut(ls))) or (default__.Judged(a, b, ls, t)):
            return Schema.Option_Some(Goal_Yes())
        elif _dafny.quantifier(_dafny.IntegerRange(0, len(ls)), False, lambda1_):
            return Schema.Option_Some(Goal_Same(default__.Open(a, b, ls), t, first))
        elif True:
            d_2_j_ = default__.FirstSplit(ls, 0)
            if (d_2_j_).is_None:
                return Schema.Option_None()
            elif default__.Settled(default__.KeywordsGoal(a, b, ls, t)):
                return Schema.Option_Some(Goal_Yes())
            elif True:
                return Schema.Option_Some(default__.SplitAt(ls, (d_2_j_).value, t))

    @staticmethod
    def Remembered(t):
        return (((default__.K(t)).ref).is_Some) or (((t).schema).is_False)

    @staticmethod
    def Ask(a, b, depth, rest, known, part, ls, t, first):
        if ((depth) == (0)) or ((rest) == (0)):
            return Answer_Answer(False, rest)
        elif True:
            d_0_usable_ = (((known).open_) + ((known).usable) if part else (known).usable)
            d_1_question_ = Question_Question(ls, t)
            if (default__.Remembered(t)) and ((d_1_question_) in (d_0_usable_)):
                return Answer_Answer(True, (rest) - (1))
            elif True:
                d_2_open_ = ((_dafny.SeqWithoutIsStrInference([]) if part else (known).open_)) + ((_dafny.SeqWithoutIsStrInference([d_1_question_]) if default__.Remembered(t) else _dafny.SeqWithoutIsStrInference([])))
                d_3_next_ = Assumed_Assumed(d_2_open_, d_0_usable_)
                d_4_start_ = default__.Start(a, b, ls, t, first)
                if (d_4_start_).is_Some:
                    return default__.Eval(a, b, (depth) - (1), (rest) - (1), d_3_next_, (d_4_start_).value)
                elif True:
                    d_5_direct_ = default__.Eval(a, b, (depth) - (1), (rest) - (1), d_3_next_, default__.KeywordsGoal(a, b, ls, t))
                    if ((d_5_direct_).yes) or (not(first)):
                        return d_5_direct_
                    elif True:
                        d_6_listed_ = default__.Eval(a, b, (depth) - (1), (d_5_direct_).rest, d_3_next_, default__.EnumGoal(ls, t))
                        if (d_6_listed_).yes:
                            return d_6_listed_
                        elif True:
                            return default__.Eval(a, b, (depth) - (1), (d_6_listed_).rest, d_3_next_, default__.EmptyGoal(ls))

    @staticmethod
    def Eval(a, b, depth, rest, known, g):
        source0_ = g
        if True:
            if source0_.is_Yes:
                return Answer_Answer(True, rest)
        if True:
            if source0_.is_No:
                return Answer_Answer(False, rest)
        if True:
            if source0_.is_All:
                d_0_goals_ = source0_.goals
                return default__.EvalAll(a, b, depth, rest, known, d_0_goals_, len(d_0_goals_))
        if True:
            if source0_.is_Any:
                d_1_goals_ = source0_.goals
                return default__.EvalAny(a, b, depth, rest, known, d_1_goals_, len(d_1_goals_))
        if True:
            if source0_.is_Same:
                d_2_items_ = source0_.items
                d_3_right_ = source0_.right
                d_4_first_ = source0_.first
                return default__.Ask(a, b, depth, rest, known, False, d_2_items_, d_3_right_, d_4_first_)
        if True:
            d_5_items_ = source0_.items
            d_6_right_ = source0_.right
            return default__.Ask(a, b, depth, rest, known, True, d_5_items_, d_6_right_, True)

    @staticmethod
    def EvalAll(a, b, depth, rest, known, goals, n):
        hresult_: Answer = Answer.default()()
        d_0_all_: Answer
        d_0_all_ = Answer_Answer(True, rest)
        hi0_ = n
        for d_1_i_ in range(0, hi0_):
            if (d_0_all_).yes:
                d_0_all_ = default__.Eval(a, b, depth, (d_0_all_).rest, known, (goals)[d_1_i_])
        hresult_ = d_0_all_
        return hresult_
        return hresult_

    @staticmethod
    def EvalAny(a, b, depth, rest, known, goals, n):
        hresult_: Answer = Answer.default()()
        d_0_any_: Answer
        d_0_any_ = Answer_Answer(False, rest)
        hi0_ = n
        for d_1_i_ in range(0, hi0_):
            if not((d_0_any_).yes):
                d_0_any_ = default__.Eval(a, b, depth, (d_0_any_).rest, known, (goals)[d_1_i_])
        hresult_ = d_0_any_
        return hresult_
        return hresult_

    @staticmethod
    def Includes(depth, comparisons, a, b):
        return (Widen.default__.Widens(a, b)) or ((default__.Ask(a, b, depth, comparisons, Assumed_Assumed(_dafny.SeqWithoutIsStrInference([]), _dafny.SeqWithoutIsStrInference([])), False, _dafny.SeqWithoutIsStrInference([Item_Item(True, (a).schema)]), Item_Item(False, (b).schema), True)).yes)

    @_dafny.classproperty
    def Nothing(instance):
        return Item_Item(True, Schema.Schema_False())
    @_dafny.classproperty
    def Kinds(instance):
        return _dafny.SeqWithoutIsStrInference([Kind_NullKind(), Kind_BoolKind(), Kind_IntegerKind(), Kind_FractionKind(), Kind_StringKind(), Kind_ArrayKind(), Kind_ObjectKind()])
    @_dafny.classproperty
    def Classes(instance):
        return _dafny.SeqWithoutIsStrInference([_dafny.SeqWithoutIsStrInference(map(_dafny.CodePoint, "null")), _dafny.SeqWithoutIsStrInference(map(_dafny.CodePoint, "boolean")), _dafny.SeqWithoutIsStrInference(map(_dafny.CodePoint, "number")), _dafny.SeqWithoutIsStrInference(map(_dafny.CodePoint, "string")), _dafny.SeqWithoutIsStrInference(map(_dafny.CodePoint, "array")), _dafny.SeqWithoutIsStrInference(map(_dafny.CodePoint, "object"))])
    @_dafny.classproperty
    def NoOracle(instance):
        def lambda0_(d_0___v7_, d_1___v8_):
            return False

        def lambda1_(d_2___v9_, d_3___v10_):
            return False

        return Valid.Oracles_Oracles(lambda0_, lambda1_)

class Item:
    @classmethod
    def default(cls, ):
        return lambda: Item_Item(False, Schema.Schema.default()())
    def __ne__(self, __o: object) -> bool:
        return not self.__eq__(__o)
    @property
    def is_Item(self) -> bool:
        return isinstance(self, Item_Item)

class Item_Item(Item, NamedTuple('Item', [('left', Any), ('schema', Any)])):
    def __dafnystr__(self) -> str:
        return f'Include.Item.Item({_dafny.string_of(self.left)}, {_dafny.string_of(self.schema)})'
    def __eq__(self, __o: object) -> bool:
        return isinstance(__o, Item_Item) and self.left == __o.left and self.schema == __o.schema
    def __hash__(self) -> int:
        return super().__hash__()


class Goal:
    @classmethod
    def default(cls, ):
        return lambda: Goal_Yes()
    def __ne__(self, __o: object) -> bool:
        return not self.__eq__(__o)
    @property
    def is_Yes(self) -> bool:
        return isinstance(self, Goal_Yes)
    @property
    def is_No(self) -> bool:
        return isinstance(self, Goal_No)
    @property
    def is_All(self) -> bool:
        return isinstance(self, Goal_All)
    @property
    def is_Any(self) -> bool:
        return isinstance(self, Goal_Any)
    @property
    def is_Same(self) -> bool:
        return isinstance(self, Goal_Same)
    @property
    def is_Part(self) -> bool:
        return isinstance(self, Goal_Part)

class Goal_Yes(Goal, NamedTuple('Yes', [])):
    def __dafnystr__(self) -> str:
        return f'Include.Goal.Yes'
    def __eq__(self, __o: object) -> bool:
        return isinstance(__o, Goal_Yes)
    def __hash__(self) -> int:
        return super().__hash__()

class Goal_No(Goal, NamedTuple('No', [])):
    def __dafnystr__(self) -> str:
        return f'Include.Goal.No'
    def __eq__(self, __o: object) -> bool:
        return isinstance(__o, Goal_No)
    def __hash__(self) -> int:
        return super().__hash__()

class Goal_All(Goal, NamedTuple('All', [('goals', Any)])):
    def __dafnystr__(self) -> str:
        return f'Include.Goal.All({_dafny.string_of(self.goals)})'
    def __eq__(self, __o: object) -> bool:
        return isinstance(__o, Goal_All) and self.goals == __o.goals
    def __hash__(self) -> int:
        return super().__hash__()

class Goal_Any(Goal, NamedTuple('Any', [('goals', Any)])):
    def __dafnystr__(self) -> str:
        return f'Include.Goal.Any({_dafny.string_of(self.goals)})'
    def __eq__(self, __o: object) -> bool:
        return isinstance(__o, Goal_Any) and self.goals == __o.goals
    def __hash__(self) -> int:
        return super().__hash__()

class Goal_Same(Goal, NamedTuple('Same', [('items', Any), ('right', Any), ('first', Any)])):
    def __dafnystr__(self) -> str:
        return f'Include.Goal.Same({_dafny.string_of(self.items)}, {_dafny.string_of(self.right)}, {_dafny.string_of(self.first)})'
    def __eq__(self, __o: object) -> bool:
        return isinstance(__o, Goal_Same) and self.items == __o.items and self.right == __o.right and self.first == __o.first
    def __hash__(self) -> int:
        return super().__hash__()

class Goal_Part(Goal, NamedTuple('Part', [('items', Any), ('right', Any)])):
    def __dafnystr__(self) -> str:
        return f'Include.Goal.Part({_dafny.string_of(self.items)}, {_dafny.string_of(self.right)})'
    def __eq__(self, __o: object) -> bool:
        return isinstance(__o, Goal_Part) and self.items == __o.items and self.right == __o.right
    def __hash__(self) -> int:
        return super().__hash__()


class Question:
    @classmethod
    def default(cls, ):
        return lambda: Question_Question(_dafny.Seq({}), Item.default()())
    def __ne__(self, __o: object) -> bool:
        return not self.__eq__(__o)
    @property
    def is_Question(self) -> bool:
        return isinstance(self, Question_Question)

class Question_Question(Question, NamedTuple('Question', [('items', Any), ('right', Any)])):
    def __dafnystr__(self) -> str:
        return f'Include.Question.Question({_dafny.string_of(self.items)}, {_dafny.string_of(self.right)})'
    def __eq__(self, __o: object) -> bool:
        return isinstance(__o, Question_Question) and self.items == __o.items and self.right == __o.right
    def __hash__(self) -> int:
        return super().__hash__()


class Assumed:
    @classmethod
    def default(cls, ):
        return lambda: Assumed_Assumed(_dafny.Seq({}), _dafny.Seq({}))
    def __ne__(self, __o: object) -> bool:
        return not self.__eq__(__o)
    @property
    def is_Assumed(self) -> bool:
        return isinstance(self, Assumed_Assumed)

class Assumed_Assumed(Assumed, NamedTuple('Assumed', [('open_', Any), ('usable', Any)])):
    def __dafnystr__(self) -> str:
        return f'Include.Assumed.Assumed({_dafny.string_of(self.open_)}, {_dafny.string_of(self.usable)})'
    def __eq__(self, __o: object) -> bool:
        return isinstance(__o, Assumed_Assumed) and self.open_ == __o.open_ and self.usable == __o.usable
    def __hash__(self) -> int:
        return super().__hash__()


class Answer:
    @classmethod
    def default(cls, ):
        return lambda: Answer_Answer(False, int(0))
    def __ne__(self, __o: object) -> bool:
        return not self.__eq__(__o)
    @property
    def is_Answer(self) -> bool:
        return isinstance(self, Answer_Answer)

class Answer_Answer(Answer, NamedTuple('Answer', [('yes', Any), ('rest', Any)])):
    def __dafnystr__(self) -> str:
        return f'Include.Answer.Answer({_dafny.string_of(self.yes)}, {_dafny.string_of(self.rest)})'
    def __eq__(self, __o: object) -> bool:
        return isinstance(__o, Answer_Answer) and self.yes == __o.yes and self.rest == __o.rest
    def __hash__(self) -> int:
        return super().__hash__()


class Kind:
    @_dafny.classproperty
    def AllSingletonConstructors(cls):
        return [Kind_NullKind(), Kind_BoolKind(), Kind_IntegerKind(), Kind_FractionKind(), Kind_StringKind(), Kind_ArrayKind(), Kind_ObjectKind()]
    @classmethod
    def default(cls, ):
        return lambda: Kind_NullKind()
    def __ne__(self, __o: object) -> bool:
        return not self.__eq__(__o)
    @property
    def is_NullKind(self) -> bool:
        return isinstance(self, Kind_NullKind)
    @property
    def is_BoolKind(self) -> bool:
        return isinstance(self, Kind_BoolKind)
    @property
    def is_IntegerKind(self) -> bool:
        return isinstance(self, Kind_IntegerKind)
    @property
    def is_FractionKind(self) -> bool:
        return isinstance(self, Kind_FractionKind)
    @property
    def is_StringKind(self) -> bool:
        return isinstance(self, Kind_StringKind)
    @property
    def is_ArrayKind(self) -> bool:
        return isinstance(self, Kind_ArrayKind)
    @property
    def is_ObjectKind(self) -> bool:
        return isinstance(self, Kind_ObjectKind)

class Kind_NullKind(Kind, NamedTuple('NullKind', [])):
    def __dafnystr__(self) -> str:
        return f'Include.Kind.NullKind'
    def __eq__(self, __o: object) -> bool:
        return isinstance(__o, Kind_NullKind)
    def __hash__(self) -> int:
        return super().__hash__()

class Kind_BoolKind(Kind, NamedTuple('BoolKind', [])):
    def __dafnystr__(self) -> str:
        return f'Include.Kind.BoolKind'
    def __eq__(self, __o: object) -> bool:
        return isinstance(__o, Kind_BoolKind)
    def __hash__(self) -> int:
        return super().__hash__()

class Kind_IntegerKind(Kind, NamedTuple('IntegerKind', [])):
    def __dafnystr__(self) -> str:
        return f'Include.Kind.IntegerKind'
    def __eq__(self, __o: object) -> bool:
        return isinstance(__o, Kind_IntegerKind)
    def __hash__(self) -> int:
        return super().__hash__()

class Kind_FractionKind(Kind, NamedTuple('FractionKind', [])):
    def __dafnystr__(self) -> str:
        return f'Include.Kind.FractionKind'
    def __eq__(self, __o: object) -> bool:
        return isinstance(__o, Kind_FractionKind)
    def __hash__(self) -> int:
        return super().__hash__()

class Kind_StringKind(Kind, NamedTuple('StringKind', [])):
    def __dafnystr__(self) -> str:
        return f'Include.Kind.StringKind'
    def __eq__(self, __o: object) -> bool:
        return isinstance(__o, Kind_StringKind)
    def __hash__(self) -> int:
        return super().__hash__()

class Kind_ArrayKind(Kind, NamedTuple('ArrayKind', [])):
    def __dafnystr__(self) -> str:
        return f'Include.Kind.ArrayKind'
    def __eq__(self, __o: object) -> bool:
        return isinstance(__o, Kind_ArrayKind)
    def __hash__(self) -> int:
        return super().__hash__()

class Kind_ObjectKind(Kind, NamedTuple('ObjectKind', [])):
    def __dafnystr__(self) -> str:
        return f'Include.Kind.ObjectKind'
    def __eq__(self, __o: object) -> bool:
        return isinstance(__o, Kind_ObjectKind)
    def __hash__(self) -> int:
        return super().__hash__()


class Key:
    @classmethod
    def default(cls, ):
        return lambda: Key_Named(_dafny.SeqWithoutIsStrInference(map(_dafny.CodePoint, "")))
    def __ne__(self, __o: object) -> bool:
        return not self.__eq__(__o)
    @property
    def is_Named(self) -> bool:
        return isinstance(self, Key_Named)
    @property
    def is_Unnamed(self) -> bool:
        return isinstance(self, Key_Unnamed)

class Key_Named(Key, NamedTuple('Named', [('name', Any)])):
    def __dafnystr__(self) -> str:
        return f'Include.Key.Named({self.name.VerbatimString(True)})'
    def __eq__(self, __o: object) -> bool:
        return isinstance(__o, Key_Named) and self.name == __o.name
    def __hash__(self) -> int:
        return super().__hash__()

class Key_Unnamed(Key, NamedTuple('Unnamed', [])):
    def __dafnystr__(self) -> str:
        return f'Include.Key.Unnamed'
    def __eq__(self, __o: object) -> bool:
        return isinstance(__o, Key_Unnamed)
    def __hash__(self) -> int:
        return super().__hash__()


class World:
    @classmethod
    def default(cls, ):
        return lambda: World_World(Schema.Root.default()(), Schema.Root.default()(), Valid.Oracles.default()())
    def __ne__(self, __o: object) -> bool:
        return not self.__eq__(__o)
    @property
    def is_World(self) -> bool:
        return isinstance(self, World_World)

class World_World(World, NamedTuple('World', [('a', Any), ('b', Any), ('o', Any)])):
    def __dafnystr__(self) -> str:
        return f'Include.World.World({_dafny.string_of(self.a)}, {_dafny.string_of(self.b)}, {_dafny.string_of(self.o)})'
    def __eq__(self, __o: object) -> bool:
        return isinstance(__o, World_World) and self.a == __o.a and self.b == __o.b and self.o == __o.o
    def __hash__(self) -> int:
        return super().__hash__()

