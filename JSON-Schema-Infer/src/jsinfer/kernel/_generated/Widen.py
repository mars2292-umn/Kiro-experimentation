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

# Module: Widen

class default__:
    def  __init__(self):
        pass

    @staticmethod
    def Sub(x):
        if (x).is_Some:
            return (x).value
        elif True:
            return Schema.Schema_True()

    @staticmethod
    def KeywordsOf(s):
        if (s).is_True:
            return Schema.default__.EmptyKeywords
        elif True:
            return (s).keywords

    @staticmethod
    def Entries(p):
        if (p).is_Properties:
            return (p).value
        elif True:
            return _dafny.SeqWithoutIsStrInference([])

    @staticmethod
    def PatternEntries(p):
        if (p).is_Patterns:
            return (p).value
        elif True:
            return _dafny.SeqWithoutIsStrInference([])

    @staticmethod
    def Listed(s):
        if (s).is_Schemas:
            return (s).value
        elif True:
            return _dafny.SeqWithoutIsStrInference([])

    @staticmethod
    def Subset(a, b):
        def lambda0_(forall_var_0_):
            d_0_i_: int = forall_var_0_
            return not (((0) <= (d_0_i_)) and ((d_0_i_) < (len(a)))) or (((a)[d_0_i_]) in (b))

        return _dafny.quantifier(_dafny.IntegerRange(0, len(a)), True, lambda0_)

    @staticmethod
    def Depends(entries, key, name):
        def lambda0_(exists_var_0_):
            d_0_e_: int = exists_var_0_
            return (((0) <= (d_0_e_)) and ((d_0_e_) < (len(entries)))) and (((((entries)[d_0_e_])[0]) == (key)) and ((name) in (((entries)[d_0_e_])[1])))

        return _dafny.quantifier(_dafny.IntegerRange(0, len(entries)), False, lambda0_)

    @staticmethod
    def LowerOk(old__, new__):
        return ((new__).is_None) or (((old__).is_Some) and (((new__).value) <= ((old__).value)))

    @staticmethod
    def UpperOk(old__, new__):
        return ((new__).is_None) or (((old__).is_Some) and (((old__).value) <= ((new__).value)))

    @staticmethod
    def LowerCountOk(old__, new__):
        return ((new__).is_None) or (((old__).is_Some) and (((new__).value) <= ((old__).value)))

    @staticmethod
    def UpperCountOk(old__, new__):
        return ((new__).is_None) or (((old__).is_Some) and (((old__).value) <= ((new__).value)))

    @staticmethod
    def TypeOk(k, k_k):
        return (((k_k).type__).is_None) or ((((k).type__).is_Some) and (default__.Subset(((k).type__).value, ((k_k).type__).value)))

    @staticmethod
    def EnumOk(k, k_k):
        return ((((k_k).enum_).is_None) or ((((k).enum_).is_Some) and (default__.Subset(((k).enum_).value, ((k_k).enum_).value)))) or ((((k).const__).is_Some) and ((((k).const__).value) in (((k_k).enum_).value)))

    @staticmethod
    def RequiredOk(k, k_k):
        return (((k_k).required).is_None) or (default__.Subset(((k_k).required).value, (((k).required).value if ((k).required).is_Some else _dafny.SeqWithoutIsStrInference([]))))

    @staticmethod
    def DependentOk(k, k_k):
        def lambda0_(forall_var_0_):
            def lambda1_(forall_var_1_):
                d_1_j_: int = forall_var_1_
                return not (((0) <= (d_1_j_)) and ((d_1_j_) < (len(((((k_k).dependentRequired).value)[d_0_d_])[1])))) or (default__.Depends((((k).dependentRequired).value if ((k).dependentRequired).is_Some else _dafny.SeqWithoutIsStrInference([])), ((((k_k).dependentRequired).value)[d_0_d_])[0], (((((k_k).dependentRequired).value)[d_0_d_])[1])[d_1_j_]))

            d_0_d_: int = forall_var_0_
            return not (((0) <= (d_0_d_)) and ((d_0_d_) < (len(((k_k).dependentRequired).value)))) or (_dafny.quantifier(_dafny.IntegerRange(0, len(((((k_k).dependentRequired).value)[d_0_d_])[1])), True, lambda1_))

        return (((k_k).dependentRequired).is_None) or (_dafny.quantifier(_dafny.IntegerRange(0, len(((k_k).dependentRequired).value)), True, lambda0_))

    @staticmethod
    def NegationsOk(st, k, k_k):
        def lambda0_(forall_var_0_):
            d_0_i_: int = forall_var_0_
            return not (((0) <= (d_0_i_)) and ((d_0_i_) < (len(((k_k).oneOf).value)))) or ((Guard.default__.Refs((((k_k).oneOf).value)[d_0_i_], False)).issubset(st))

        return (((((k_k).not_).is_None) or ((((k).not_) == ((k_k).not_)) and ((Guard.default__.Refs(((k_k).not_).value, False)).issubset(st)))) and ((((k_k).if__).is_None) or ((((k).if__) == ((k_k).if__)) and ((Guard.default__.Refs(((k_k).if__).value, False)).issubset(st))))) and ((((k_k).oneOf).is_NoSchemas) or ((((k).oneOf) == ((k_k).oneOf)) and (_dafny.quantifier(_dafny.IntegerRange(0, len(((k_k).oneOf).value)), True, lambda0_))))

    @staticmethod
    def PlainOk(k, k_k):
        return ((((((((((((((((((default__.TypeOk(k, k_k)) and (default__.EnumOk(k, k_k))) and ((((k_k).const__).is_None) or (((k).const__) == ((k_k).const__)))) and ((((k_k).format_).is_None) or (((k).format_) == ((k_k).format_)))) and ((((k_k).pattern).is_None) or (((k).pattern) == ((k_k).pattern)))) and (default__.LowerOk((k).minimum, (k_k).minimum))) and (default__.LowerOk((k).exclusiveMinimum, (k_k).exclusiveMinimum))) and (default__.UpperOk((k).maximum, (k_k).maximum))) and (default__.UpperOk((k).exclusiveMaximum, (k_k).exclusiveMaximum))) and (default__.LowerCountOk((k).minLength, (k_k).minLength))) and (default__.UpperCountOk((k).maxLength, (k_k).maxLength))) and (default__.LowerCountOk((k).minItems, (k_k).minItems))) and (default__.UpperCountOk((k).maxItems, (k_k).maxItems))) and (default__.LowerCountOk((k).minProperties, (k_k).minProperties))) and (default__.UpperCountOk((k).maxProperties, (k_k).maxProperties))) and (not (((k_k).uniqueItems) == (Schema.Option_Some(True))) or (((k).uniqueItems) == (Schema.Option_Some(True))))) and (default__.RequiredOk(k, k_k))) and (default__.DependentOk(k, k_k))) and ((((k_k).ref).is_None) or (((k).ref) == ((k_k).ref)))

    @staticmethod
    def Walk(st, s, s_k):
        if (s).is_False:
            return True
        elif (s_k).is_True:
            return True
        elif (s_k).is_False:
            return False
        elif True:
            return default__.WalkNode(st, default__.KeywordsOf(s), s_k)

    @staticmethod
    def WalkNode(st, k, s_k):
        return ((((((((((((default__.PlainOk(k, (s_k).keywords)) and (default__.NegationsOk(st, k, (s_k).keywords))) and (default__.ThenOk(st, k, s_k))) and (default__.ElseOk(st, k, s_k))) and (default__.AnyOfOk(st, k, s_k))) and (default__.AllOfOk(st, k, s_k))) and (default__.PropertyNamesOk(st, k, s_k))) and (default__.ContainsOk(st, k, s_k))) and (default__.ItemsOk(st, k, s_k))) and (default__.PrefixOk(st, k, s_k))) and (default__.PropertiesOk(st, k, s_k))) and (default__.PatternsOk(st, k, s_k))) and (default__.AdditionalOk(st, k, s_k))

    @staticmethod
    def ThenOk(st, k, s_k):
        d_0_k_k_ = (s_k).keywords
        return ((((d_0_k_k_).if__).is_None) or (((d_0_k_k_).then__).is_None)) or (default__.Walk(st, default__.Sub((k).then__), ((d_0_k_k_).then__).value))

    @staticmethod
    def ElseOk(st, k, s_k):
        d_0_k_k_ = (s_k).keywords
        return ((((d_0_k_k_).if__).is_None) or (((d_0_k_k_).else__).is_None)) or (default__.Walk(st, default__.Sub((k).else__), ((d_0_k_k_).else__).value))

    @staticmethod
    def PrefixWidens(st, old__, new__):
        def lambda0_(forall_var_0_):
            d_0_i_: int = forall_var_0_
            return not (((0) <= (d_0_i_)) and ((d_0_i_) < (len(old__)))) or (default__.Walk(st, (old__)[d_0_i_], (new__)[d_0_i_]))

        return ((len(old__)) <= (len(new__))) and (_dafny.quantifier(_dafny.IntegerRange(0, len(old__)), True, lambda0_))

    @staticmethod
    def AnyOfOk(st, k, s_k):
        d_0_k_k_ = (s_k).keywords
        return ((((d_0_k_k_).anyOf).is_NoSchemas) or ((((k).anyOf).is_Schemas) and (default__.PrefixWidens(st, ((k).anyOf).value, ((d_0_k_k_).anyOf).value)))) or ((((k).oneOf).is_Schemas) and (default__.PrefixWidens(st, ((k).oneOf).value, ((d_0_k_k_).anyOf).value)))

    @staticmethod
    def AllOfOk(st, k, s_k):
        d_0_k_k_ = (s_k).keywords
        def lambda0_(forall_var_0_):
            d_1_j_: int = forall_var_0_
            return not (((0) <= (d_1_j_)) and ((d_1_j_) < (len(((d_0_k_k_).allOf).value)))) or ((((d_1_j_) < (len(default__.Listed((k).allOf)))) and (default__.Walk(st, (default__.Listed((k).allOf))[d_1_j_], (((d_0_k_k_).allOf).value)[d_1_j_]))) or (default__.Walk(st, Schema.Schema_Node(k), (((d_0_k_k_).allOf).value)[d_1_j_])))

        return (((d_0_k_k_).allOf).is_NoSchemas) or (_dafny.quantifier(_dafny.IntegerRange(0, len(((d_0_k_k_).allOf).value)), True, lambda0_))

    @staticmethod
    def PropertyNamesOk(st, k, s_k):
        d_0_k_k_ = (s_k).keywords
        return (((d_0_k_k_).propertyNames).is_None) or (default__.Walk(st, default__.Sub((k).propertyNames), ((d_0_k_k_).propertyNames).value))

    @staticmethod
    def ContainsOk(st, k, s_k):
        d_0_k_k_ = (s_k).keywords
        return (((d_0_k_k_).contains).is_None) or ((((k).contains).is_Some) and (default__.Walk(st, ((k).contains).value, ((d_0_k_k_).contains).value)))

    @staticmethod
    def ItemsOk(st, k, s_k):
        d_0_k_k_ = (s_k).keywords
        def lambda0_(forall_var_0_):
            d_1_i_: int = forall_var_0_
            return not (((Valid.default__.PrefixLength(d_0_k_k_)) <= (d_1_i_)) and ((d_1_i_) < (Valid.default__.PrefixLength(k)))) or (default__.Walk(st, (((k).prefixItems).value)[d_1_i_], ((d_0_k_k_).items).value))

        return (((d_0_k_k_).items).is_None) or ((default__.Walk(st, default__.Sub((k).items), ((d_0_k_k_).items).value)) and (_dafny.quantifier(_dafny.IntegerRange(Valid.default__.PrefixLength(d_0_k_k_), Valid.default__.PrefixLength(k)), True, lambda0_)))

    @staticmethod
    def PrefixOk(st, k, s_k):
        d_0_k_k_ = (s_k).keywords
        def lambda0_(forall_var_0_):
            d_1_i_: int = forall_var_0_
            return not (((0) <= (d_1_i_)) and ((d_1_i_) < (len(((d_0_k_k_).prefixItems).value)))) or (default__.Walk(st, ((((k).prefixItems).value)[d_1_i_] if (d_1_i_) < (Valid.default__.PrefixLength(k)) else default__.Sub((k).items)), (((d_0_k_k_).prefixItems).value)[d_1_i_]))

        return (((d_0_k_k_).prefixItems).is_NoSchemas) or (_dafny.quantifier(_dafny.IntegerRange(0, len(((d_0_k_k_).prefixItems).value)), True, lambda0_))

    @staticmethod
    def PropertiesOk(st, k, s_k):
        d_0_k_k_ = (s_k).keywords
        def lambda0_(forall_var_0_):
            def lambda1_(forall_var_1_):
                d_2_q_: int = forall_var_1_
                return not (((0) <= (d_2_q_)) and ((d_2_q_) < (len(default__.PatternEntries((k).patternProperties))))) or (default__.FromPattern(st, k, (((default__.PatternEntries((k).patternProperties))[d_2_q_])[0], ((((d_0_k_k_).properties).value)[d_1_j_])[1])))

            d_1_j_: int = forall_var_0_
            return not (((0) <= (d_1_j_)) and ((d_1_j_) < (len(((d_0_k_k_).properties).value)))) or ((default__.FromProperty(st, k, (((d_0_k_k_).properties).value)[d_1_j_])) or (((not(Valid.default__.NamedByProperties(k, ((((d_0_k_k_).properties).value)[d_1_j_])[0]))) and (default__.Walk(st, default__.Sub((k).additionalProperties), ((((d_0_k_k_).properties).value)[d_1_j_])[1]))) and (_dafny.quantifier(_dafny.IntegerRange(0, len(default__.PatternEntries((k).patternProperties))), True, lambda1_))))

        return (((d_0_k_k_).properties).is_NoProperties) or (_dafny.quantifier(_dafny.IntegerRange(0, len(((d_0_k_k_).properties).value)), True, lambda0_))

    @staticmethod
    def PatternsOk(st, k, s_k):
        d_0_k_k_ = (s_k).keywords
        def lambda0_(forall_var_0_):
            d_1_j_: int = forall_var_0_
            return not (((0) <= (d_1_j_)) and ((d_1_j_) < (len(((d_0_k_k_).patternProperties).value)))) or (default__.FromPattern(st, k, (((d_0_k_k_).patternProperties).value)[d_1_j_]))

        return (((d_0_k_k_).patternProperties).is_NoPatterns) or (_dafny.quantifier(_dafny.IntegerRange(0, len(((d_0_k_k_).patternProperties).value)), True, lambda0_))

    @staticmethod
    def FromProperty(st, k, entry):
        def lambda0_(exists_var_0_):
            d_0_i_: int = exists_var_0_
            return (((0) <= (d_0_i_)) and ((d_0_i_) < (len(default__.Entries((k).properties))))) and (((((default__.Entries((k).properties))[d_0_i_])[0]) == ((entry)[0])) and (default__.Walk(st, ((default__.Entries((k).properties))[d_0_i_])[1], (entry)[1])))

        return _dafny.quantifier(_dafny.IntegerRange(0, len(default__.Entries((k).properties))), False, lambda0_)

    @staticmethod
    def FromPattern(st, k, entry):
        def lambda0_(exists_var_0_):
            d_0_i_: int = exists_var_0_
            return (((0) <= (d_0_i_)) and ((d_0_i_) < (len(default__.PatternEntries((k).patternProperties))))) and (((((default__.PatternEntries((k).patternProperties))[d_0_i_])[0]) == ((entry)[0])) and (default__.Walk(st, ((default__.PatternEntries((k).patternProperties))[d_0_i_])[1], (entry)[1])))

        return _dafny.quantifier(_dafny.IntegerRange(0, len(default__.PatternEntries((k).patternProperties))), False, lambda0_)

    @staticmethod
    def HasPattern(k, p):
        def lambda0_(exists_var_0_):
            d_0_j_: int = exists_var_0_
            return (((0) <= (d_0_j_)) and ((d_0_j_) < (len(default__.PatternEntries((k).patternProperties))))) and ((((default__.PatternEntries((k).patternProperties))[d_0_j_])[0]) == (p))

        return _dafny.quantifier(_dafny.IntegerRange(0, len(default__.PatternEntries((k).patternProperties))), False, lambda0_)

    @staticmethod
    def AdditionalOk(st, k, s_k):
        d_0_k_k_ = (s_k).keywords
        def lambda0_(forall_var_0_):
            d_1_i_: int = forall_var_0_
            return not (((0) <= (d_1_i_)) and ((d_1_i_) < (len(default__.Entries((k).properties))))) or ((Valid.default__.NamedByProperties(d_0_k_k_, ((default__.Entries((k).properties))[d_1_i_])[0])) or (default__.FromProperty(st, k, (((default__.Entries((k).properties))[d_1_i_])[0], ((d_0_k_k_).additionalProperties).value))))

        def lambda1_(forall_var_1_):
            d_2_i_: int = forall_var_1_
            return not (((0) <= (d_2_i_)) and ((d_2_i_) < (len(default__.PatternEntries((k).patternProperties))))) or ((default__.HasPattern(d_0_k_k_, ((default__.PatternEntries((k).patternProperties))[d_2_i_])[0])) or (default__.FromPattern(st, k, (((default__.PatternEntries((k).patternProperties))[d_2_i_])[0], ((d_0_k_k_).additionalProperties).value))))

        return (((d_0_k_k_).additionalProperties).is_None) or (((default__.Walk(st, default__.Sub((k).additionalProperties), ((d_0_k_k_).additionalProperties).value)) and (_dafny.quantifier(_dafny.IntegerRange(0, len(default__.Entries((k).properties))), True, lambda0_))) and (_dafny.quantifier(_dafny.IntegerRange(0, len(default__.PatternEntries((k).patternProperties))), True, lambda1_)))

    @staticmethod
    def Hidden(s):
        source0_ = s
        if True:
            if source0_.is_True:
                return _dafny.Set({})
        if True:
            if source0_.is_False:
                return _dafny.Set({})
        if True:
            d_0_k_ = source0_.keywords
            return ((((((((((((((Guard.default__.Refs(((d_0_k_).not_).value, False) if ((d_0_k_).not_).is_Some else _dafny.Set({}))) | ((Guard.default__.Refs(((d_0_k_).if__).value, False) if ((d_0_k_).if__).is_Some else _dafny.Set({})))) | ((Guard.default__.RefsOfSchemas(((d_0_k_).oneOf).value, False) if ((d_0_k_).oneOf).is_Schemas else _dafny.Set({})))) | ((default__.Hidden(((d_0_k_).then__).value) if ((d_0_k_).then__).is_Some else _dafny.Set({})))) | ((default__.Hidden(((d_0_k_).else__).value) if ((d_0_k_).else__).is_Some else _dafny.Set({})))) | ((default__.Hidden(((d_0_k_).propertyNames).value) if ((d_0_k_).propertyNames).is_Some else _dafny.Set({})))) | ((default__.Hidden(((d_0_k_).additionalProperties).value) if ((d_0_k_).additionalProperties).is_Some else _dafny.Set({})))) | ((default__.Hidden(((d_0_k_).items).value) if ((d_0_k_).items).is_Some else _dafny.Set({})))) | ((default__.Hidden(((d_0_k_).contains).value) if ((d_0_k_).contains).is_Some else _dafny.Set({})))) | ((default__.HiddenOfSchemas(((d_0_k_).allOf).value) if ((d_0_k_).allOf).is_Schemas else _dafny.Set({})))) | ((default__.HiddenOfSchemas(((d_0_k_).anyOf).value) if ((d_0_k_).anyOf).is_Schemas else _dafny.Set({})))) | ((default__.HiddenOfSchemas(((d_0_k_).prefixItems).value) if ((d_0_k_).prefixItems).is_Schemas else _dafny.Set({})))) | ((default__.HiddenOfEntries(((d_0_k_).properties).value) if ((d_0_k_).properties).is_Properties else _dafny.Set({})))) | ((default__.HiddenOfEntries(((d_0_k_).patternProperties).value) if ((d_0_k_).patternProperties).is_Patterns else _dafny.Set({})))

    @staticmethod
    def HiddenOfSchemas(schemas):
        hresult_: _dafny.Set = _dafny.Set({})
        d_0_found_: _dafny.Set
        d_0_found_ = _dafny.Set({})
        hi0_ = len(schemas)
        for d_1_n_ in range(0, hi0_):
            d_2_hidden_: _dafny.Set
            d_2_hidden_ = default__.Hidden((schemas)[d_1_n_])
            d_0_found_ = (d_0_found_) | (d_2_hidden_)
        hresult_ = d_0_found_
        return hresult_
        return hresult_

    @staticmethod
    def HiddenOfEntries(entries):
        hresult_: _dafny.Set = _dafny.Set({})
        d_0_found_: _dafny.Set
        d_0_found_ = _dafny.Set({})
        hi0_ = len(entries)
        for d_1_n_ in range(0, hi0_):
            d_2_hidden_: _dafny.Set
            d_2_hidden_ = default__.Hidden(((entries)[d_1_n_])[1])
            d_0_found_ = (d_0_found_) | (d_2_hidden_)
        hresult_ = d_0_found_
        return hresult_
        return hresult_

    @staticmethod
    def HiddenOfRoot(root):
        def iife0_():
            coll0_ = _dafny.Set()
            compr_0_: _dafny.Seq
            for compr_0_ in ((root).defs).keys.Elements:
                d_0_e_: _dafny.Seq = compr_0_
                if (d_0_e_) in ((root).defs):
                    compr_1_: _dafny.Seq
                    for compr_1_ in (default__.Hidden(((root).defs)[d_0_e_])).Elements:
                        d_1_name_: _dafny.Seq = compr_1_
                        if (d_1_name_) in (default__.Hidden(((root).defs)[d_0_e_])):
                            coll0_ = coll0_.union(_dafny.Set([d_1_name_]))
            return _dafny.Set(coll0_)
        return (default__.Hidden((root).schema)) | (iife0_()
        )

    @staticmethod
    def Reached(defs, names):
        def iife0_():
            coll0_ = _dafny.Set()
            compr_0_: _dafny.Seq
            for compr_0_ in (names).Elements:
                d_0_e_: _dafny.Seq = compr_0_
                if ((d_0_e_) in (names)) and ((d_0_e_) in (defs)):
                    compr_1_: _dafny.Seq
                    for compr_1_ in (Guard.default__.Refs((defs)[d_0_e_], False)).Elements:
                        d_1_name_: _dafny.Seq = compr_1_
                        if ((d_1_name_) in (Guard.default__.Refs((defs)[d_0_e_], False))) and ((d_1_name_) in (defs)):
                            coll0_ = coll0_.union(_dafny.Set([d_1_name_]))
            return _dafny.Set(coll0_)
        return (names) | (iife0_()
        )

    @staticmethod
    def Closure(defs, names):
        while True:
            with _dafny.label():
                d_0_next_ = default__.Reached(defs, names)
                if (d_0_next_) == (names):
                    return names
                elif True:
                    in0_ = defs
                    in1_ = d_0_next_
                    defs = in0_
                    names = in1_
                    raise _dafny.TailCall()
                break

    @staticmethod
    def Frozen(root):
        return default__.Closure((root).defs, (default__.HiddenOfRoot(root)).intersection(((root).defs).keys))

    @staticmethod
    def Keep(root, root_k, names):
        def iife0_():
            coll0_ = _dafny.Set()
            compr_0_: _dafny.Seq
            for compr_0_ in (names).Elements:
                d_0_e_: _dafny.Seq = compr_0_
                if (((((d_0_e_) in (names)) and ((d_0_e_) in ((root).defs))) and ((d_0_e_) in ((root_k).defs))) and ((((root).defs)[d_0_e_]) == (((root_k).defs)[d_0_e_]))) and ((Guard.default__.Refs(((root).defs)[d_0_e_], False)).issubset(names)):
                    coll0_ = coll0_.union(_dafny.Set([d_0_e_]))
            return _dafny.Set(coll0_)
        return iife0_()
        

    @staticmethod
    def Stable(root, root_k, names):
        while True:
            with _dafny.label():
                d_0_next_ = default__.Keep(root, root_k, names)
                if (d_0_next_) == (names):
                    return names
                elif True:
                    in0_ = root
                    in1_ = root_k
                    in2_ = d_0_next_
                    root = in0_
                    root_k = in1_
                    names = in2_
                    raise _dafny.TailCall()
                break

    @staticmethod
    def Unchanged(root, root_k):
        return default__.Stable(root, root_k, (((root).defs).keys).intersection(((root_k).defs).keys))

    @staticmethod
    def Widens(root, root_k):
        d_0_st_ = default__.Unchanged(root, root_k)
        def lambda0_(forall_var_0_):
            d_1_e_: _dafny.Seq = forall_var_0_
            return not (((d_1_e_) in ((root).defs)) and ((d_1_e_) in ((root_k).defs))) or (default__.Walk(d_0_st_, ((root).defs)[d_1_e_], ((root_k).defs)[d_1_e_]))

        return (default__.Walk(d_0_st_, (root).schema, (root_k).schema)) and (_dafny.quantifier(((root).defs).keys.Elements, True, lambda0_))

    @staticmethod
    def One(x):
        if (x).is_Some:
            return 1
        elif True:
            return 0

    @staticmethod
    def OneList(x):
        if (x).is_Schemas:
            return 1
        elif True:
            return 0

    @staticmethod
    def DependentCount(entries):
        hresult_: int = int(0)
        d_0_total_: int
        d_0_total_ = 0
        hi0_ = len(entries)
        for d_1_n_ in range(0, hi0_):
            d_0_total_ = (d_0_total_) + (len(((entries)[d_1_n_])[1]))
        hresult_ = d_0_total_
        return hresult_
        return hresult_

    @staticmethod
    def RequiredCount(x):
        if (x).is_Some:
            return len((x).value)
        elif True:
            return 0

    @staticmethod
    def DependentOptCount(x):
        if (x).is_Some:
            return default__.DependentCount((x).value)
        elif True:
            return 0

    @staticmethod
    def PlainCount(k):
        return ((((((((((((((((((default__.One((k).type__)) + (default__.One((k).enum_))) + (default__.One((k).const__))) + (default__.One((k).format_))) + (default__.One((k).pattern))) + (default__.One((k).minimum))) + (default__.One((k).maximum))) + (default__.One((k).exclusiveMinimum))) + (default__.One((k).exclusiveMaximum))) + (default__.One((k).minLength))) + (default__.One((k).maxLength))) + (default__.One((k).minItems))) + (default__.One((k).maxItems))) + (default__.One((k).minProperties))) + (default__.One((k).maxProperties))) + (default__.One((k).uniqueItems))) + (default__.One((k).ref))) + (default__.RequiredCount((k).required))) + (default__.DependentOptCount((k).dependentRequired))

    @staticmethod
    def IfCount(k):
        if ((k).if__).is_Some:
            return 1
        elif True:
            return (default__.One((k).then__)) + (default__.One((k).else__))

    @staticmethod
    def ApplicatorCount(k):
        return ((((((((default__.One((k).additionalProperties)) + (default__.One((k).propertyNames))) + (default__.One((k).items))) + (default__.One((k).contains))) + (default__.OneList((k).anyOf))) + (default__.OneList((k).oneOf))) + (default__.OneList((k).allOf))) + (default__.One((k).not_))) + (default__.IfCount(k))

    @staticmethod
    def Count(s):
        source0_ = s
        if True:
            if source0_.is_True:
                return 0
        if True:
            if source0_.is_False:
                return 1
        if True:
            d_0_k_ = source0_.keywords
            return ((default__.PlainCount(d_0_k_)) + (default__.ApplicatorCount(d_0_k_))) + (default__.Inner(s))

    @staticmethod
    def Inner(s):
        d_0_k_ = (s).keywords
        return (((((((((((((default__.CountOfOption((d_0_k_).not_)) + (default__.CountOfOption((d_0_k_).if__))) + (default__.CountOfOption((d_0_k_).then__))) + (default__.CountOfOption((d_0_k_).else__))) + (default__.CountOfOption((d_0_k_).propertyNames))) + (default__.CountOfOption((d_0_k_).additionalProperties))) + (default__.CountOfOption((d_0_k_).items))) + (default__.CountOfOption((d_0_k_).contains))) + (default__.CountOfList((d_0_k_).anyOf))) + (default__.CountOfList((d_0_k_).oneOf))) + (default__.CountOfList((d_0_k_).allOf))) + (default__.CountOfList((d_0_k_).prefixItems))) + (default__.CountOfProperties((d_0_k_).properties))) + (default__.CountOfPatterns((d_0_k_).patternProperties))

    @staticmethod
    def CountOfOption(x):
        if (x).is_Some:
            return default__.Count((x).value)
        elif True:
            return 0

    @staticmethod
    def CountOfList(x):
        if (x).is_Schemas:
            return default__.CountOfSchemas((x).value)
        elif True:
            return 0

    @staticmethod
    def CountOfProperties(x):
        if (x).is_Properties:
            return default__.CountOfEntries((x).value)
        elif True:
            return 0

    @staticmethod
    def CountOfPatterns(x):
        if (x).is_Patterns:
            return default__.CountOfEntries((x).value)
        elif True:
            return 0

    @staticmethod
    def CountOfSchemas(schemas):
        hresult_: int = int(0)
        d_0_total_: int
        d_0_total_ = 0
        hi0_ = len(schemas)
        for d_1_n_ in range(0, hi0_):
            d_2_c_: int
            d_2_c_ = default__.Count((schemas)[d_1_n_])
            d_0_total_ = (d_0_total_) + (d_2_c_)
        hresult_ = d_0_total_
        return hresult_
        return hresult_

    @staticmethod
    def CountOfEntries(entries):
        hresult_: int = int(0)
        d_0_total_: int
        d_0_total_ = 0
        hi0_ = len(entries)
        for d_1_n_ in range(0, hi0_):
            d_2_c_: int
            d_2_c_ = default__.Count(((entries)[d_1_n_])[1])
            d_0_total_ = (d_0_total_) + (d_2_c_)
        hresult_ = d_0_total_
        return hresult_
        return hresult_

    @staticmethod
    def CountOfDefs(defs):
        hresult_: int = int(0)
        d_0_total_: int
        d_0_total_ = 0
        d_1_rest_: _dafny.Set
        d_1_rest_ = (defs).keys
        while (d_1_rest_) != (_dafny.Set({})):
            d_2_x_: _dafny.Seq
            with _dafny.label("_ASSIGN_SUCH_THAT_d_0"):
                assign_such_that_0_: _dafny.Seq
                for assign_such_that_0_ in (d_1_rest_).Elements:
                    d_2_x_ = assign_such_that_0_
                    if (d_2_x_) in (d_1_rest_):
                        raise _dafny.Break("_ASSIGN_SUCH_THAT_d_0")
                raise Exception("assign-such-that search produced no value")
                pass
            d_3_c_: int
            d_3_c_ = default__.Count((defs)[d_2_x_])
            d_0_total_ = (d_0_total_) + (d_3_c_)
            d_1_rest_ = (d_1_rest_) - (_dafny.Set({d_2_x_}))
        hresult_ = d_0_total_
        return hresult_
        return hresult_

    @staticmethod
    def KeywordCount(root):
        return (default__.Count((root).schema)) + (default__.CountOfDefs((root).defs))

    @staticmethod
    def IndexOf(token, n):
        hresult_: Schema.Option = Schema.Option.default()()
        d_0_i_: int
        d_0_i_ = n
        while (d_0_i_) > (0):
            d_1_numeral_: _dafny.Seq
            d_1_numeral_ = Json.default__.NatToDecimal((d_0_i_) - (1))
            if (d_1_numeral_) == (token):
                hresult_ = Schema.Option_Some((d_0_i_) - (1))
                return hresult_
            d_0_i_ = (d_0_i_) - (1)
        hresult_ = Schema.Option_None()
        return hresult_
        return hresult_

    @staticmethod
    def Find(keys, key):
        hresult_: Schema.Option = Schema.Option.default()()
        d_0_i_: int
        d_0_i_ = len(keys)
        while (d_0_i_) > (0):
            if ((keys)[(d_0_i_) - (1)]) == (key):
                hresult_ = Schema.Option_Some((d_0_i_) - (1))
                return hresult_
            d_0_i_ = (d_0_i_) - (1)
        hresult_ = Schema.Option_None()
        return hresult_
        return hresult_

    @staticmethod
    def PropertyNames(entries):
        return _dafny.SeqWithoutIsStrInference([((entries)[d_0_i_])[0] for d_0_i_ in range(len(entries))])

    @staticmethod
    def PatternNames(entries):
        return _dafny.SeqWithoutIsStrInference([Schema.default__.PatternKey(((entries)[d_0_i_])[0]) for d_0_i_ in range(len(entries))])

    @staticmethod
    def DependentKeys(entries):
        return _dafny.SeqWithoutIsStrInference([((entries)[d_0_i_])[0] for d_0_i_ in range(len(entries))])

    @staticmethod
    def Named(name):
        if (name) == (Valid.default__.Name(Valid.Keyword_KType())):
            return Schema.Option_Some(Valid.Keyword_KType())
        elif (name) == (Valid.default__.Name(Valid.Keyword_KEnum())):
            return Schema.Option_Some(Valid.Keyword_KEnum())
        elif (name) == (Valid.default__.Name(Valid.Keyword_KConst())):
            return Schema.Option_Some(Valid.Keyword_KConst())
        elif (name) == (Valid.default__.Name(Valid.Keyword_KFormat())):
            return Schema.Option_Some(Valid.Keyword_KFormat())
        elif (name) == (Valid.default__.Name(Valid.Keyword_KPattern())):
            return Schema.Option_Some(Valid.Keyword_KPattern())
        elif (name) == (Valid.default__.Name(Valid.Keyword_KMinLength())):
            return Schema.Option_Some(Valid.Keyword_KMinLength())
        elif (name) == (Valid.default__.Name(Valid.Keyword_KMaxLength())):
            return Schema.Option_Some(Valid.Keyword_KMaxLength())
        elif (name) == (Valid.default__.Name(Valid.Keyword_KMinimum())):
            return Schema.Option_Some(Valid.Keyword_KMinimum())
        elif (name) == (Valid.default__.Name(Valid.Keyword_KMaximum())):
            return Schema.Option_Some(Valid.Keyword_KMaximum())
        elif (name) == (Valid.default__.Name(Valid.Keyword_KExclusiveMinimum())):
            return Schema.Option_Some(Valid.Keyword_KExclusiveMinimum())
        elif (name) == (Valid.default__.Name(Valid.Keyword_KExclusiveMaximum())):
            return Schema.Option_Some(Valid.Keyword_KExclusiveMaximum())
        elif (name) == (Valid.default__.Name(Valid.Keyword_KMinItems())):
            return Schema.Option_Some(Valid.Keyword_KMinItems())
        elif (name) == (Valid.default__.Name(Valid.Keyword_KMaxItems())):
            return Schema.Option_Some(Valid.Keyword_KMaxItems())
        elif (name) == (Valid.default__.Name(Valid.Keyword_KUniqueItems())):
            return Schema.Option_Some(Valid.Keyword_KUniqueItems())
        elif (name) == (Valid.default__.Name(Valid.Keyword_KMinProperties())):
            return Schema.Option_Some(Valid.Keyword_KMinProperties())
        elif (name) == (Valid.default__.Name(Valid.Keyword_KMaxProperties())):
            return Schema.Option_Some(Valid.Keyword_KMaxProperties())
        elif (name) == (Valid.default__.Name(Valid.Keyword_KRequired())):
            return Schema.Option_Some(Valid.Keyword_KRequired())
        elif (name) == (Valid.default__.Name(Valid.Keyword_KDependentRequired())):
            return Schema.Option_Some(Valid.Keyword_KDependentRequired())
        elif (name) == (Valid.default__.Name(Valid.Keyword_KRef())):
            return Schema.Option_Some(Valid.Keyword_KRef())
        elif (name) == (Valid.default__.Name(Valid.Keyword_KAllOf())):
            return Schema.Option_Some(Valid.Keyword_KAllOf())
        elif (name) == (Valid.default__.Name(Valid.Keyword_KAnyOf())):
            return Schema.Option_Some(Valid.Keyword_KAnyOf())
        elif (name) == (Valid.default__.Name(Valid.Keyword_KOneOf())):
            return Schema.Option_Some(Valid.Keyword_KOneOf())
        elif (name) == (Valid.default__.Name(Valid.Keyword_KNot())):
            return Schema.Option_Some(Valid.Keyword_KNot())
        elif (name) == (Valid.default__.Name(Valid.Keyword_KIf())):
            return Schema.Option_Some(Valid.Keyword_KIf())
        elif (name) == (Valid.default__.Name(Valid.Keyword_KThen())):
            return Schema.Option_Some(Valid.Keyword_KThen())
        elif (name) == (Valid.default__.Name(Valid.Keyword_KElse())):
            return Schema.Option_Some(Valid.Keyword_KElse())
        elif (name) == (Valid.default__.Name(Valid.Keyword_KPrefixItems())):
            return Schema.Option_Some(Valid.Keyword_KPrefixItems())
        elif (name) == (Valid.default__.Name(Valid.Keyword_KItems())):
            return Schema.Option_Some(Valid.Keyword_KItems())
        elif (name) == (Valid.default__.Name(Valid.Keyword_KContains())):
            return Schema.Option_Some(Valid.Keyword_KContains())
        elif (name) == (Valid.default__.Name(Valid.Keyword_KProperties())):
            return Schema.Option_Some(Valid.Keyword_KProperties())
        elif (name) == (Valid.default__.Name(Valid.Keyword_KPatternProperties())):
            return Schema.Option_Some(Valid.Keyword_KPatternProperties())
        elif (name) == (Valid.default__.Name(Valid.Keyword_KAdditionalProperties())):
            return Schema.Option_Some(Valid.Keyword_KAdditionalProperties())
        elif (name) == (Valid.default__.Name(Valid.Keyword_KPropertyNames())):
            return Schema.Option_Some(Valid.Keyword_KPropertyNames())
        elif True:
            return Schema.Option_None()

    @staticmethod
    def Present(k, kw):
        source0_ = kw
        if True:
            if source0_.is_KType:
                return ((k).type__).is_Some
        if True:
            if source0_.is_KEnum:
                return ((k).enum_).is_Some
        if True:
            if source0_.is_KConst:
                return ((k).const__).is_Some
        if True:
            if source0_.is_KFormat:
                return ((k).format_).is_Some
        if True:
            if source0_.is_KPattern:
                return ((k).pattern).is_Some
        if True:
            if source0_.is_KMinLength:
                return ((k).minLength).is_Some
        if True:
            if source0_.is_KMaxLength:
                return ((k).maxLength).is_Some
        if True:
            if source0_.is_KMinimum:
                return ((k).minimum).is_Some
        if True:
            if source0_.is_KMaximum:
                return ((k).maximum).is_Some
        if True:
            if source0_.is_KExclusiveMinimum:
                return ((k).exclusiveMinimum).is_Some
        if True:
            if source0_.is_KExclusiveMaximum:
                return ((k).exclusiveMaximum).is_Some
        if True:
            if source0_.is_KMinItems:
                return ((k).minItems).is_Some
        if True:
            if source0_.is_KMaxItems:
                return ((k).maxItems).is_Some
        if True:
            if source0_.is_KUniqueItems:
                return ((k).uniqueItems).is_Some
        if True:
            if source0_.is_KMinProperties:
                return ((k).minProperties).is_Some
        if True:
            if source0_.is_KMaxProperties:
                return ((k).maxProperties).is_Some
        if True:
            if source0_.is_KRef:
                return ((k).ref).is_Some
        if True:
            if source0_.is_KNot:
                return ((k).not_).is_Some
        if True:
            if source0_.is_KItems:
                return ((k).items).is_Some
        if True:
            if source0_.is_KContains:
                return ((k).contains).is_Some
        if True:
            if source0_.is_KAdditionalProperties:
                return ((k).additionalProperties).is_Some
        if True:
            if source0_.is_KPropertyNames:
                return ((k).propertyNames).is_Some
        if True:
            if source0_.is_KAllOf:
                return ((k).allOf).is_Schemas
        if True:
            if source0_.is_KAnyOf:
                return ((k).anyOf).is_Schemas
        if True:
            if source0_.is_KOneOf:
                return ((k).oneOf).is_Schemas
        if True:
            if source0_.is_KIf:
                return ((k).if__).is_Some
        if True:
            if source0_.is_KThen:
                return (((k).if__).is_None) and (((k).then__).is_Some)
        if True:
            if source0_.is_KElse:
                return (((k).if__).is_None) and (((k).else__).is_Some)
        if True:
            return False

    @staticmethod
    def Clear(k, kw):
        return Schema.Keywords_Keywords((Schema.Option_None() if (kw).is_KType else (k).type__), (k).properties, (k).required, (Schema.Option_None() if (kw).is_KAdditionalProperties else (k).additionalProperties), (k).patternProperties, (Schema.Option_None() if (kw).is_KPropertyNames else (k).propertyNames), (Schema.Option_None() if (kw).is_KItems else (k).items), (k).prefixItems, (Schema.Option_None() if (kw).is_KContains else (k).contains), (Schema.Option_None() if (kw).is_KEnum else (k).enum_), (Schema.Option_None() if (kw).is_KConst else (k).const__), (Schema.Option_None() if (kw).is_KFormat else (k).format_), (Schema.Option_None() if (kw).is_KPattern else (k).pattern), (Schema.Option_None() if (kw).is_KMinimum else (k).minimum), (Schema.Option_None() if (kw).is_KMaximum else (k).maximum), (Schema.Option_None() if (kw).is_KExclusiveMinimum else (k).exclusiveMinimum), (Schema.Option_None() if (kw).is_KExclusiveMaximum else (k).exclusiveMaximum), (Schema.Option_None() if (kw).is_KMinLength else (k).minLength), (Schema.Option_None() if (kw).is_KMaxLength else (k).maxLength), (Schema.Option_None() if (kw).is_KMinItems else (k).minItems), (Schema.Option_None() if (kw).is_KMaxItems else (k).maxItems), (Schema.Option_None() if (kw).is_KMinProperties else (k).minProperties), (Schema.Option_None() if (kw).is_KMaxProperties else (k).maxProperties), (Schema.Option_None() if (kw).is_KUniqueItems else (k).uniqueItems), (Schema.SchemaList_NoSchemas() if (kw).is_KAnyOf else (k).anyOf), (Schema.SchemaList_NoSchemas() if (kw).is_KOneOf else (k).oneOf), (Schema.SchemaList_NoSchemas() if (kw).is_KAllOf else (k).allOf), (Schema.Option_None() if (kw).is_KNot else (k).not_), (Schema.Option_None() if (kw).is_KIf else (k).if__), (Schema.Option_None() if ((kw).is_KIf) or ((kw).is_KThen) else (k).then__), (Schema.Option_None() if ((kw).is_KIf) or ((kw).is_KElse) else (k).else__), (k).dependentRequired, (Schema.Option_None() if (kw).is_KRef else (k).ref), (k).annotations)

    @staticmethod
    def Drop(k, kw):
        if default__.Present(k, kw):
            return Schema.Option_Some(default__.Clear(k, kw))
        elif True:
            return Schema.Option_None()

    @staticmethod
    def RemoveKeyword(k, name):
        d_0_kw_ = default__.Named(name)
        if (d_0_kw_).is_Some:
            return default__.Drop(k, (d_0_kw_).value)
        elif True:
            return Schema.Option_None()

    @staticmethod
    def Without(list_, i):
        return (_dafny.SeqWithoutIsStrInference((list_)[:i:])) + (_dafny.SeqWithoutIsStrInference((list_)[(i) + (1)::]))

    @staticmethod
    def RemoveEntry(k, name, rest):
        pat_let_tv0_ = k
        if (((name) == (_dafny.SeqWithoutIsStrInference(map(_dafny.CodePoint, "required")))) and ((len(rest)) == (1))) and (((k).required).is_Some):
            d_0_i_ = default__.IndexOf((rest)[0], len(((k).required).value))
            if (d_0_i_).is_Some:
                def iife0_(_pat_let19_0):
                    def iife1_(d_1_dt__update__tmp_h0_):
                        def iife2_(_pat_let20_0):
                            def iife3_(d_2_dt__update_hrequired_h0_):
                                return Schema.Keywords_Keywords((d_1_dt__update__tmp_h0_).type__, (d_1_dt__update__tmp_h0_).properties, d_2_dt__update_hrequired_h0_, (d_1_dt__update__tmp_h0_).additionalProperties, (d_1_dt__update__tmp_h0_).patternProperties, (d_1_dt__update__tmp_h0_).propertyNames, (d_1_dt__update__tmp_h0_).items, (d_1_dt__update__tmp_h0_).prefixItems, (d_1_dt__update__tmp_h0_).contains, (d_1_dt__update__tmp_h0_).enum_, (d_1_dt__update__tmp_h0_).const__, (d_1_dt__update__tmp_h0_).format_, (d_1_dt__update__tmp_h0_).pattern, (d_1_dt__update__tmp_h0_).minimum, (d_1_dt__update__tmp_h0_).maximum, (d_1_dt__update__tmp_h0_).exclusiveMinimum, (d_1_dt__update__tmp_h0_).exclusiveMaximum, (d_1_dt__update__tmp_h0_).minLength, (d_1_dt__update__tmp_h0_).maxLength, (d_1_dt__update__tmp_h0_).minItems, (d_1_dt__update__tmp_h0_).maxItems, (d_1_dt__update__tmp_h0_).minProperties, (d_1_dt__update__tmp_h0_).maxProperties, (d_1_dt__update__tmp_h0_).uniqueItems, (d_1_dt__update__tmp_h0_).anyOf, (d_1_dt__update__tmp_h0_).oneOf, (d_1_dt__update__tmp_h0_).allOf, (d_1_dt__update__tmp_h0_).not_, (d_1_dt__update__tmp_h0_).if__, (d_1_dt__update__tmp_h0_).then__, (d_1_dt__update__tmp_h0_).else__, (d_1_dt__update__tmp_h0_).dependentRequired, (d_1_dt__update__tmp_h0_).ref, (d_1_dt__update__tmp_h0_).annotations)
                            return iife3_(_pat_let20_0)
                        return iife2_(Schema.Option_Some(default__.Without(((pat_let_tv0_).required).value, (d_0_i_).value)))
                    return iife1_(_pat_let19_0)
                return Schema.Option_Some(iife0_(k))
            elif True:
                return Schema.Option_None()
        elif (((name) == (_dafny.SeqWithoutIsStrInference(map(_dafny.CodePoint, "dependentRequired")))) and ((len(rest)) == (2))) and (((k).dependentRequired).is_Some):
            d_3_entries_ = ((k).dependentRequired).value
            d_4_d_ = default__.Find(default__.DependentKeys(d_3_entries_), (rest)[0])
            if (d_4_d_).is_None:
                return Schema.Option_None()
            elif True:
                d_5_i_ = default__.IndexOf((rest)[1], len(((d_3_entries_)[(d_4_d_).value])[1]))
                if (d_5_i_).is_None:
                    return Schema.Option_None()
                elif True:
                    d_6_list_ = default__.Without(((d_3_entries_)[(d_4_d_).value])[1], (d_5_i_).value)
                    def iife4_(_pat_let21_0):
                        def iife5_(d_7_dt__update__tmp_h1_):
                            def iife6_(_pat_let22_0):
                                def iife7_(d_8_dt__update_hdependentRequired_h0_):
                                    return Schema.Keywords_Keywords((d_7_dt__update__tmp_h1_).type__, (d_7_dt__update__tmp_h1_).properties, (d_7_dt__update__tmp_h1_).required, (d_7_dt__update__tmp_h1_).additionalProperties, (d_7_dt__update__tmp_h1_).patternProperties, (d_7_dt__update__tmp_h1_).propertyNames, (d_7_dt__update__tmp_h1_).items, (d_7_dt__update__tmp_h1_).prefixItems, (d_7_dt__update__tmp_h1_).contains, (d_7_dt__update__tmp_h1_).enum_, (d_7_dt__update__tmp_h1_).const__, (d_7_dt__update__tmp_h1_).format_, (d_7_dt__update__tmp_h1_).pattern, (d_7_dt__update__tmp_h1_).minimum, (d_7_dt__update__tmp_h1_).maximum, (d_7_dt__update__tmp_h1_).exclusiveMinimum, (d_7_dt__update__tmp_h1_).exclusiveMaximum, (d_7_dt__update__tmp_h1_).minLength, (d_7_dt__update__tmp_h1_).maxLength, (d_7_dt__update__tmp_h1_).minItems, (d_7_dt__update__tmp_h1_).maxItems, (d_7_dt__update__tmp_h1_).minProperties, (d_7_dt__update__tmp_h1_).maxProperties, (d_7_dt__update__tmp_h1_).uniqueItems, (d_7_dt__update__tmp_h1_).anyOf, (d_7_dt__update__tmp_h1_).oneOf, (d_7_dt__update__tmp_h1_).allOf, (d_7_dt__update__tmp_h1_).not_, (d_7_dt__update__tmp_h1_).if__, (d_7_dt__update__tmp_h1_).then__, (d_7_dt__update__tmp_h1_).else__, d_8_dt__update_hdependentRequired_h0_, (d_7_dt__update__tmp_h1_).ref, (d_7_dt__update__tmp_h1_).annotations)
                                return iife7_(_pat_let22_0)
                            return iife6_(Schema.Option_Some((default__.Without(d_3_entries_, (d_4_d_).value) if (d_6_list_) == (_dafny.SeqWithoutIsStrInference([])) else (d_3_entries_).set((d_4_d_).value, (((d_3_entries_)[(d_4_d_).value])[0], d_6_list_)))))
                        return iife5_(_pat_let21_0)
                    return Schema.Option_Some(iife4_(k))
        elif True:
            return Schema.Option_None()

    @staticmethod
    def HasSlot(k, slot):
        source0_ = slot
        if True:
            if source0_.is_SAdditional:
                return ((k).additionalProperties).is_Some
        if True:
            if source0_.is_SPropertyNames:
                return ((k).propertyNames).is_Some
        if True:
            if source0_.is_SItems:
                return ((k).items).is_Some
        if True:
            if source0_.is_SContains:
                return ((k).contains).is_Some
        if True:
            if source0_.is_SNot:
                return ((k).not_).is_Some
        if True:
            if source0_.is_SIf:
                return ((k).if__).is_Some
        if True:
            if source0_.is_SThen:
                return ((k).then__).is_Some
        if True:
            if source0_.is_SElse:
                return ((k).else__).is_Some
        if True:
            if source0_.is_SAnyOf:
                d_0_i_ = source0_.i
                return (((k).anyOf).is_Schemas) and ((d_0_i_) < (len(((k).anyOf).value)))
        if True:
            if source0_.is_SOneOf:
                d_1_i_ = source0_.i
                return (((k).oneOf).is_Schemas) and ((d_1_i_) < (len(((k).oneOf).value)))
        if True:
            if source0_.is_SAllOf:
                d_2_i_ = source0_.i
                return (((k).allOf).is_Schemas) and ((d_2_i_) < (len(((k).allOf).value)))
        if True:
            if source0_.is_SPrefix:
                d_3_i_ = source0_.i
                return (((k).prefixItems).is_Schemas) and ((d_3_i_) < (len(((k).prefixItems).value)))
        if True:
            if source0_.is_SProperty:
                d_4_i_ = source0_.i
                return (((k).properties).is_Properties) and ((d_4_i_) < (len(((k).properties).value)))
        if True:
            d_5_i_ = source0_.i
            return (((k).patternProperties).is_Patterns) and ((d_5_i_) < (len(((k).patternProperties).value)))

    @staticmethod
    def Child(k, slot):
        source0_ = slot
        if True:
            if source0_.is_SAdditional:
                return ((k).additionalProperties).value
        if True:
            if source0_.is_SPropertyNames:
                return ((k).propertyNames).value
        if True:
            if source0_.is_SItems:
                return ((k).items).value
        if True:
            if source0_.is_SContains:
                return ((k).contains).value
        if True:
            if source0_.is_SNot:
                return ((k).not_).value
        if True:
            if source0_.is_SIf:
                return ((k).if__).value
        if True:
            if source0_.is_SThen:
                return ((k).then__).value
        if True:
            if source0_.is_SElse:
                return ((k).else__).value
        if True:
            if source0_.is_SAnyOf:
                d_0_i_ = source0_.i
                return (((k).anyOf).value)[d_0_i_]
        if True:
            if source0_.is_SOneOf:
                d_1_i_ = source0_.i
                return (((k).oneOf).value)[d_1_i_]
        if True:
            if source0_.is_SAllOf:
                d_2_i_ = source0_.i
                return (((k).allOf).value)[d_2_i_]
        if True:
            if source0_.is_SPrefix:
                d_3_i_ = source0_.i
                return (((k).prefixItems).value)[d_3_i_]
        if True:
            if source0_.is_SProperty:
                d_4_i_ = source0_.i
                return ((((k).properties).value)[d_4_i_])[1]
        if True:
            d_5_i_ = source0_.i
            return ((((k).patternProperties).value)[d_5_i_])[1]

    @staticmethod
    def WithChild(k, slot, c):
        source0_ = slot
        if True:
            if source0_.is_SAdditional:
                d_0_dt__update__tmp_h0_ = k
                d_1_dt__update_hadditionalProperties_h0_ = Schema.Option_Some(c)
                return Schema.Keywords_Keywords((d_0_dt__update__tmp_h0_).type__, (d_0_dt__update__tmp_h0_).properties, (d_0_dt__update__tmp_h0_).required, d_1_dt__update_hadditionalProperties_h0_, (d_0_dt__update__tmp_h0_).patternProperties, (d_0_dt__update__tmp_h0_).propertyNames, (d_0_dt__update__tmp_h0_).items, (d_0_dt__update__tmp_h0_).prefixItems, (d_0_dt__update__tmp_h0_).contains, (d_0_dt__update__tmp_h0_).enum_, (d_0_dt__update__tmp_h0_).const__, (d_0_dt__update__tmp_h0_).format_, (d_0_dt__update__tmp_h0_).pattern, (d_0_dt__update__tmp_h0_).minimum, (d_0_dt__update__tmp_h0_).maximum, (d_0_dt__update__tmp_h0_).exclusiveMinimum, (d_0_dt__update__tmp_h0_).exclusiveMaximum, (d_0_dt__update__tmp_h0_).minLength, (d_0_dt__update__tmp_h0_).maxLength, (d_0_dt__update__tmp_h0_).minItems, (d_0_dt__update__tmp_h0_).maxItems, (d_0_dt__update__tmp_h0_).minProperties, (d_0_dt__update__tmp_h0_).maxProperties, (d_0_dt__update__tmp_h0_).uniqueItems, (d_0_dt__update__tmp_h0_).anyOf, (d_0_dt__update__tmp_h0_).oneOf, (d_0_dt__update__tmp_h0_).allOf, (d_0_dt__update__tmp_h0_).not_, (d_0_dt__update__tmp_h0_).if__, (d_0_dt__update__tmp_h0_).then__, (d_0_dt__update__tmp_h0_).else__, (d_0_dt__update__tmp_h0_).dependentRequired, (d_0_dt__update__tmp_h0_).ref, (d_0_dt__update__tmp_h0_).annotations)
        if True:
            if source0_.is_SPropertyNames:
                d_2_dt__update__tmp_h1_ = k
                d_3_dt__update_hpropertyNames_h0_ = Schema.Option_Some(c)
                return Schema.Keywords_Keywords((d_2_dt__update__tmp_h1_).type__, (d_2_dt__update__tmp_h1_).properties, (d_2_dt__update__tmp_h1_).required, (d_2_dt__update__tmp_h1_).additionalProperties, (d_2_dt__update__tmp_h1_).patternProperties, d_3_dt__update_hpropertyNames_h0_, (d_2_dt__update__tmp_h1_).items, (d_2_dt__update__tmp_h1_).prefixItems, (d_2_dt__update__tmp_h1_).contains, (d_2_dt__update__tmp_h1_).enum_, (d_2_dt__update__tmp_h1_).const__, (d_2_dt__update__tmp_h1_).format_, (d_2_dt__update__tmp_h1_).pattern, (d_2_dt__update__tmp_h1_).minimum, (d_2_dt__update__tmp_h1_).maximum, (d_2_dt__update__tmp_h1_).exclusiveMinimum, (d_2_dt__update__tmp_h1_).exclusiveMaximum, (d_2_dt__update__tmp_h1_).minLength, (d_2_dt__update__tmp_h1_).maxLength, (d_2_dt__update__tmp_h1_).minItems, (d_2_dt__update__tmp_h1_).maxItems, (d_2_dt__update__tmp_h1_).minProperties, (d_2_dt__update__tmp_h1_).maxProperties, (d_2_dt__update__tmp_h1_).uniqueItems, (d_2_dt__update__tmp_h1_).anyOf, (d_2_dt__update__tmp_h1_).oneOf, (d_2_dt__update__tmp_h1_).allOf, (d_2_dt__update__tmp_h1_).not_, (d_2_dt__update__tmp_h1_).if__, (d_2_dt__update__tmp_h1_).then__, (d_2_dt__update__tmp_h1_).else__, (d_2_dt__update__tmp_h1_).dependentRequired, (d_2_dt__update__tmp_h1_).ref, (d_2_dt__update__tmp_h1_).annotations)
        if True:
            if source0_.is_SItems:
                d_4_dt__update__tmp_h2_ = k
                d_5_dt__update_hitems_h0_ = Schema.Option_Some(c)
                return Schema.Keywords_Keywords((d_4_dt__update__tmp_h2_).type__, (d_4_dt__update__tmp_h2_).properties, (d_4_dt__update__tmp_h2_).required, (d_4_dt__update__tmp_h2_).additionalProperties, (d_4_dt__update__tmp_h2_).patternProperties, (d_4_dt__update__tmp_h2_).propertyNames, d_5_dt__update_hitems_h0_, (d_4_dt__update__tmp_h2_).prefixItems, (d_4_dt__update__tmp_h2_).contains, (d_4_dt__update__tmp_h2_).enum_, (d_4_dt__update__tmp_h2_).const__, (d_4_dt__update__tmp_h2_).format_, (d_4_dt__update__tmp_h2_).pattern, (d_4_dt__update__tmp_h2_).minimum, (d_4_dt__update__tmp_h2_).maximum, (d_4_dt__update__tmp_h2_).exclusiveMinimum, (d_4_dt__update__tmp_h2_).exclusiveMaximum, (d_4_dt__update__tmp_h2_).minLength, (d_4_dt__update__tmp_h2_).maxLength, (d_4_dt__update__tmp_h2_).minItems, (d_4_dt__update__tmp_h2_).maxItems, (d_4_dt__update__tmp_h2_).minProperties, (d_4_dt__update__tmp_h2_).maxProperties, (d_4_dt__update__tmp_h2_).uniqueItems, (d_4_dt__update__tmp_h2_).anyOf, (d_4_dt__update__tmp_h2_).oneOf, (d_4_dt__update__tmp_h2_).allOf, (d_4_dt__update__tmp_h2_).not_, (d_4_dt__update__tmp_h2_).if__, (d_4_dt__update__tmp_h2_).then__, (d_4_dt__update__tmp_h2_).else__, (d_4_dt__update__tmp_h2_).dependentRequired, (d_4_dt__update__tmp_h2_).ref, (d_4_dt__update__tmp_h2_).annotations)
        if True:
            if source0_.is_SContains:
                d_6_dt__update__tmp_h3_ = k
                d_7_dt__update_hcontains_h0_ = Schema.Option_Some(c)
                return Schema.Keywords_Keywords((d_6_dt__update__tmp_h3_).type__, (d_6_dt__update__tmp_h3_).properties, (d_6_dt__update__tmp_h3_).required, (d_6_dt__update__tmp_h3_).additionalProperties, (d_6_dt__update__tmp_h3_).patternProperties, (d_6_dt__update__tmp_h3_).propertyNames, (d_6_dt__update__tmp_h3_).items, (d_6_dt__update__tmp_h3_).prefixItems, d_7_dt__update_hcontains_h0_, (d_6_dt__update__tmp_h3_).enum_, (d_6_dt__update__tmp_h3_).const__, (d_6_dt__update__tmp_h3_).format_, (d_6_dt__update__tmp_h3_).pattern, (d_6_dt__update__tmp_h3_).minimum, (d_6_dt__update__tmp_h3_).maximum, (d_6_dt__update__tmp_h3_).exclusiveMinimum, (d_6_dt__update__tmp_h3_).exclusiveMaximum, (d_6_dt__update__tmp_h3_).minLength, (d_6_dt__update__tmp_h3_).maxLength, (d_6_dt__update__tmp_h3_).minItems, (d_6_dt__update__tmp_h3_).maxItems, (d_6_dt__update__tmp_h3_).minProperties, (d_6_dt__update__tmp_h3_).maxProperties, (d_6_dt__update__tmp_h3_).uniqueItems, (d_6_dt__update__tmp_h3_).anyOf, (d_6_dt__update__tmp_h3_).oneOf, (d_6_dt__update__tmp_h3_).allOf, (d_6_dt__update__tmp_h3_).not_, (d_6_dt__update__tmp_h3_).if__, (d_6_dt__update__tmp_h3_).then__, (d_6_dt__update__tmp_h3_).else__, (d_6_dt__update__tmp_h3_).dependentRequired, (d_6_dt__update__tmp_h3_).ref, (d_6_dt__update__tmp_h3_).annotations)
        if True:
            if source0_.is_SNot:
                d_8_dt__update__tmp_h4_ = k
                d_9_dt__update_hnot_h0_ = Schema.Option_Some(c)
                return Schema.Keywords_Keywords((d_8_dt__update__tmp_h4_).type__, (d_8_dt__update__tmp_h4_).properties, (d_8_dt__update__tmp_h4_).required, (d_8_dt__update__tmp_h4_).additionalProperties, (d_8_dt__update__tmp_h4_).patternProperties, (d_8_dt__update__tmp_h4_).propertyNames, (d_8_dt__update__tmp_h4_).items, (d_8_dt__update__tmp_h4_).prefixItems, (d_8_dt__update__tmp_h4_).contains, (d_8_dt__update__tmp_h4_).enum_, (d_8_dt__update__tmp_h4_).const__, (d_8_dt__update__tmp_h4_).format_, (d_8_dt__update__tmp_h4_).pattern, (d_8_dt__update__tmp_h4_).minimum, (d_8_dt__update__tmp_h4_).maximum, (d_8_dt__update__tmp_h4_).exclusiveMinimum, (d_8_dt__update__tmp_h4_).exclusiveMaximum, (d_8_dt__update__tmp_h4_).minLength, (d_8_dt__update__tmp_h4_).maxLength, (d_8_dt__update__tmp_h4_).minItems, (d_8_dt__update__tmp_h4_).maxItems, (d_8_dt__update__tmp_h4_).minProperties, (d_8_dt__update__tmp_h4_).maxProperties, (d_8_dt__update__tmp_h4_).uniqueItems, (d_8_dt__update__tmp_h4_).anyOf, (d_8_dt__update__tmp_h4_).oneOf, (d_8_dt__update__tmp_h4_).allOf, d_9_dt__update_hnot_h0_, (d_8_dt__update__tmp_h4_).if__, (d_8_dt__update__tmp_h4_).then__, (d_8_dt__update__tmp_h4_).else__, (d_8_dt__update__tmp_h4_).dependentRequired, (d_8_dt__update__tmp_h4_).ref, (d_8_dt__update__tmp_h4_).annotations)
        if True:
            if source0_.is_SIf:
                d_10_dt__update__tmp_h5_ = k
                d_11_dt__update_hif___h0_ = Schema.Option_Some(c)
                return Schema.Keywords_Keywords((d_10_dt__update__tmp_h5_).type__, (d_10_dt__update__tmp_h5_).properties, (d_10_dt__update__tmp_h5_).required, (d_10_dt__update__tmp_h5_).additionalProperties, (d_10_dt__update__tmp_h5_).patternProperties, (d_10_dt__update__tmp_h5_).propertyNames, (d_10_dt__update__tmp_h5_).items, (d_10_dt__update__tmp_h5_).prefixItems, (d_10_dt__update__tmp_h5_).contains, (d_10_dt__update__tmp_h5_).enum_, (d_10_dt__update__tmp_h5_).const__, (d_10_dt__update__tmp_h5_).format_, (d_10_dt__update__tmp_h5_).pattern, (d_10_dt__update__tmp_h5_).minimum, (d_10_dt__update__tmp_h5_).maximum, (d_10_dt__update__tmp_h5_).exclusiveMinimum, (d_10_dt__update__tmp_h5_).exclusiveMaximum, (d_10_dt__update__tmp_h5_).minLength, (d_10_dt__update__tmp_h5_).maxLength, (d_10_dt__update__tmp_h5_).minItems, (d_10_dt__update__tmp_h5_).maxItems, (d_10_dt__update__tmp_h5_).minProperties, (d_10_dt__update__tmp_h5_).maxProperties, (d_10_dt__update__tmp_h5_).uniqueItems, (d_10_dt__update__tmp_h5_).anyOf, (d_10_dt__update__tmp_h5_).oneOf, (d_10_dt__update__tmp_h5_).allOf, (d_10_dt__update__tmp_h5_).not_, d_11_dt__update_hif___h0_, (d_10_dt__update__tmp_h5_).then__, (d_10_dt__update__tmp_h5_).else__, (d_10_dt__update__tmp_h5_).dependentRequired, (d_10_dt__update__tmp_h5_).ref, (d_10_dt__update__tmp_h5_).annotations)
        if True:
            if source0_.is_SThen:
                d_12_dt__update__tmp_h6_ = k
                d_13_dt__update_hthen___h0_ = Schema.Option_Some(c)
                return Schema.Keywords_Keywords((d_12_dt__update__tmp_h6_).type__, (d_12_dt__update__tmp_h6_).properties, (d_12_dt__update__tmp_h6_).required, (d_12_dt__update__tmp_h6_).additionalProperties, (d_12_dt__update__tmp_h6_).patternProperties, (d_12_dt__update__tmp_h6_).propertyNames, (d_12_dt__update__tmp_h6_).items, (d_12_dt__update__tmp_h6_).prefixItems, (d_12_dt__update__tmp_h6_).contains, (d_12_dt__update__tmp_h6_).enum_, (d_12_dt__update__tmp_h6_).const__, (d_12_dt__update__tmp_h6_).format_, (d_12_dt__update__tmp_h6_).pattern, (d_12_dt__update__tmp_h6_).minimum, (d_12_dt__update__tmp_h6_).maximum, (d_12_dt__update__tmp_h6_).exclusiveMinimum, (d_12_dt__update__tmp_h6_).exclusiveMaximum, (d_12_dt__update__tmp_h6_).minLength, (d_12_dt__update__tmp_h6_).maxLength, (d_12_dt__update__tmp_h6_).minItems, (d_12_dt__update__tmp_h6_).maxItems, (d_12_dt__update__tmp_h6_).minProperties, (d_12_dt__update__tmp_h6_).maxProperties, (d_12_dt__update__tmp_h6_).uniqueItems, (d_12_dt__update__tmp_h6_).anyOf, (d_12_dt__update__tmp_h6_).oneOf, (d_12_dt__update__tmp_h6_).allOf, (d_12_dt__update__tmp_h6_).not_, (d_12_dt__update__tmp_h6_).if__, d_13_dt__update_hthen___h0_, (d_12_dt__update__tmp_h6_).else__, (d_12_dt__update__tmp_h6_).dependentRequired, (d_12_dt__update__tmp_h6_).ref, (d_12_dt__update__tmp_h6_).annotations)
        if True:
            if source0_.is_SElse:
                d_14_dt__update__tmp_h7_ = k
                d_15_dt__update_helse___h0_ = Schema.Option_Some(c)
                return Schema.Keywords_Keywords((d_14_dt__update__tmp_h7_).type__, (d_14_dt__update__tmp_h7_).properties, (d_14_dt__update__tmp_h7_).required, (d_14_dt__update__tmp_h7_).additionalProperties, (d_14_dt__update__tmp_h7_).patternProperties, (d_14_dt__update__tmp_h7_).propertyNames, (d_14_dt__update__tmp_h7_).items, (d_14_dt__update__tmp_h7_).prefixItems, (d_14_dt__update__tmp_h7_).contains, (d_14_dt__update__tmp_h7_).enum_, (d_14_dt__update__tmp_h7_).const__, (d_14_dt__update__tmp_h7_).format_, (d_14_dt__update__tmp_h7_).pattern, (d_14_dt__update__tmp_h7_).minimum, (d_14_dt__update__tmp_h7_).maximum, (d_14_dt__update__tmp_h7_).exclusiveMinimum, (d_14_dt__update__tmp_h7_).exclusiveMaximum, (d_14_dt__update__tmp_h7_).minLength, (d_14_dt__update__tmp_h7_).maxLength, (d_14_dt__update__tmp_h7_).minItems, (d_14_dt__update__tmp_h7_).maxItems, (d_14_dt__update__tmp_h7_).minProperties, (d_14_dt__update__tmp_h7_).maxProperties, (d_14_dt__update__tmp_h7_).uniqueItems, (d_14_dt__update__tmp_h7_).anyOf, (d_14_dt__update__tmp_h7_).oneOf, (d_14_dt__update__tmp_h7_).allOf, (d_14_dt__update__tmp_h7_).not_, (d_14_dt__update__tmp_h7_).if__, (d_14_dt__update__tmp_h7_).then__, d_15_dt__update_helse___h0_, (d_14_dt__update__tmp_h7_).dependentRequired, (d_14_dt__update__tmp_h7_).ref, (d_14_dt__update__tmp_h7_).annotations)
        if True:
            if source0_.is_SAnyOf:
                d_16_i_ = source0_.i
                d_17_dt__update__tmp_h8_ = k
                d_18_dt__update_hanyOf_h0_ = Schema.SchemaList_Schemas((((k).anyOf).value).set(d_16_i_, c))
                return Schema.Keywords_Keywords((d_17_dt__update__tmp_h8_).type__, (d_17_dt__update__tmp_h8_).properties, (d_17_dt__update__tmp_h8_).required, (d_17_dt__update__tmp_h8_).additionalProperties, (d_17_dt__update__tmp_h8_).patternProperties, (d_17_dt__update__tmp_h8_).propertyNames, (d_17_dt__update__tmp_h8_).items, (d_17_dt__update__tmp_h8_).prefixItems, (d_17_dt__update__tmp_h8_).contains, (d_17_dt__update__tmp_h8_).enum_, (d_17_dt__update__tmp_h8_).const__, (d_17_dt__update__tmp_h8_).format_, (d_17_dt__update__tmp_h8_).pattern, (d_17_dt__update__tmp_h8_).minimum, (d_17_dt__update__tmp_h8_).maximum, (d_17_dt__update__tmp_h8_).exclusiveMinimum, (d_17_dt__update__tmp_h8_).exclusiveMaximum, (d_17_dt__update__tmp_h8_).minLength, (d_17_dt__update__tmp_h8_).maxLength, (d_17_dt__update__tmp_h8_).minItems, (d_17_dt__update__tmp_h8_).maxItems, (d_17_dt__update__tmp_h8_).minProperties, (d_17_dt__update__tmp_h8_).maxProperties, (d_17_dt__update__tmp_h8_).uniqueItems, d_18_dt__update_hanyOf_h0_, (d_17_dt__update__tmp_h8_).oneOf, (d_17_dt__update__tmp_h8_).allOf, (d_17_dt__update__tmp_h8_).not_, (d_17_dt__update__tmp_h8_).if__, (d_17_dt__update__tmp_h8_).then__, (d_17_dt__update__tmp_h8_).else__, (d_17_dt__update__tmp_h8_).dependentRequired, (d_17_dt__update__tmp_h8_).ref, (d_17_dt__update__tmp_h8_).annotations)
        if True:
            if source0_.is_SOneOf:
                d_19_i_ = source0_.i
                d_20_dt__update__tmp_h9_ = k
                d_21_dt__update_honeOf_h0_ = Schema.SchemaList_Schemas((((k).oneOf).value).set(d_19_i_, c))
                return Schema.Keywords_Keywords((d_20_dt__update__tmp_h9_).type__, (d_20_dt__update__tmp_h9_).properties, (d_20_dt__update__tmp_h9_).required, (d_20_dt__update__tmp_h9_).additionalProperties, (d_20_dt__update__tmp_h9_).patternProperties, (d_20_dt__update__tmp_h9_).propertyNames, (d_20_dt__update__tmp_h9_).items, (d_20_dt__update__tmp_h9_).prefixItems, (d_20_dt__update__tmp_h9_).contains, (d_20_dt__update__tmp_h9_).enum_, (d_20_dt__update__tmp_h9_).const__, (d_20_dt__update__tmp_h9_).format_, (d_20_dt__update__tmp_h9_).pattern, (d_20_dt__update__tmp_h9_).minimum, (d_20_dt__update__tmp_h9_).maximum, (d_20_dt__update__tmp_h9_).exclusiveMinimum, (d_20_dt__update__tmp_h9_).exclusiveMaximum, (d_20_dt__update__tmp_h9_).minLength, (d_20_dt__update__tmp_h9_).maxLength, (d_20_dt__update__tmp_h9_).minItems, (d_20_dt__update__tmp_h9_).maxItems, (d_20_dt__update__tmp_h9_).minProperties, (d_20_dt__update__tmp_h9_).maxProperties, (d_20_dt__update__tmp_h9_).uniqueItems, (d_20_dt__update__tmp_h9_).anyOf, d_21_dt__update_honeOf_h0_, (d_20_dt__update__tmp_h9_).allOf, (d_20_dt__update__tmp_h9_).not_, (d_20_dt__update__tmp_h9_).if__, (d_20_dt__update__tmp_h9_).then__, (d_20_dt__update__tmp_h9_).else__, (d_20_dt__update__tmp_h9_).dependentRequired, (d_20_dt__update__tmp_h9_).ref, (d_20_dt__update__tmp_h9_).annotations)
        if True:
            if source0_.is_SAllOf:
                d_22_i_ = source0_.i
                d_23_dt__update__tmp_h10_ = k
                d_24_dt__update_hallOf_h0_ = Schema.SchemaList_Schemas((((k).allOf).value).set(d_22_i_, c))
                return Schema.Keywords_Keywords((d_23_dt__update__tmp_h10_).type__, (d_23_dt__update__tmp_h10_).properties, (d_23_dt__update__tmp_h10_).required, (d_23_dt__update__tmp_h10_).additionalProperties, (d_23_dt__update__tmp_h10_).patternProperties, (d_23_dt__update__tmp_h10_).propertyNames, (d_23_dt__update__tmp_h10_).items, (d_23_dt__update__tmp_h10_).prefixItems, (d_23_dt__update__tmp_h10_).contains, (d_23_dt__update__tmp_h10_).enum_, (d_23_dt__update__tmp_h10_).const__, (d_23_dt__update__tmp_h10_).format_, (d_23_dt__update__tmp_h10_).pattern, (d_23_dt__update__tmp_h10_).minimum, (d_23_dt__update__tmp_h10_).maximum, (d_23_dt__update__tmp_h10_).exclusiveMinimum, (d_23_dt__update__tmp_h10_).exclusiveMaximum, (d_23_dt__update__tmp_h10_).minLength, (d_23_dt__update__tmp_h10_).maxLength, (d_23_dt__update__tmp_h10_).minItems, (d_23_dt__update__tmp_h10_).maxItems, (d_23_dt__update__tmp_h10_).minProperties, (d_23_dt__update__tmp_h10_).maxProperties, (d_23_dt__update__tmp_h10_).uniqueItems, (d_23_dt__update__tmp_h10_).anyOf, (d_23_dt__update__tmp_h10_).oneOf, d_24_dt__update_hallOf_h0_, (d_23_dt__update__tmp_h10_).not_, (d_23_dt__update__tmp_h10_).if__, (d_23_dt__update__tmp_h10_).then__, (d_23_dt__update__tmp_h10_).else__, (d_23_dt__update__tmp_h10_).dependentRequired, (d_23_dt__update__tmp_h10_).ref, (d_23_dt__update__tmp_h10_).annotations)
        if True:
            if source0_.is_SPrefix:
                d_25_i_ = source0_.i
                d_26_dt__update__tmp_h11_ = k
                d_27_dt__update_hprefixItems_h0_ = Schema.SchemaList_Schemas((((k).prefixItems).value).set(d_25_i_, c))
                return Schema.Keywords_Keywords((d_26_dt__update__tmp_h11_).type__, (d_26_dt__update__tmp_h11_).properties, (d_26_dt__update__tmp_h11_).required, (d_26_dt__update__tmp_h11_).additionalProperties, (d_26_dt__update__tmp_h11_).patternProperties, (d_26_dt__update__tmp_h11_).propertyNames, (d_26_dt__update__tmp_h11_).items, d_27_dt__update_hprefixItems_h0_, (d_26_dt__update__tmp_h11_).contains, (d_26_dt__update__tmp_h11_).enum_, (d_26_dt__update__tmp_h11_).const__, (d_26_dt__update__tmp_h11_).format_, (d_26_dt__update__tmp_h11_).pattern, (d_26_dt__update__tmp_h11_).minimum, (d_26_dt__update__tmp_h11_).maximum, (d_26_dt__update__tmp_h11_).exclusiveMinimum, (d_26_dt__update__tmp_h11_).exclusiveMaximum, (d_26_dt__update__tmp_h11_).minLength, (d_26_dt__update__tmp_h11_).maxLength, (d_26_dt__update__tmp_h11_).minItems, (d_26_dt__update__tmp_h11_).maxItems, (d_26_dt__update__tmp_h11_).minProperties, (d_26_dt__update__tmp_h11_).maxProperties, (d_26_dt__update__tmp_h11_).uniqueItems, (d_26_dt__update__tmp_h11_).anyOf, (d_26_dt__update__tmp_h11_).oneOf, (d_26_dt__update__tmp_h11_).allOf, (d_26_dt__update__tmp_h11_).not_, (d_26_dt__update__tmp_h11_).if__, (d_26_dt__update__tmp_h11_).then__, (d_26_dt__update__tmp_h11_).else__, (d_26_dt__update__tmp_h11_).dependentRequired, (d_26_dt__update__tmp_h11_).ref, (d_26_dt__update__tmp_h11_).annotations)
        if True:
            if source0_.is_SProperty:
                d_28_i_ = source0_.i
                d_29_dt__update__tmp_h12_ = k
                d_30_dt__update_hproperties_h0_ = Schema.PropertyList_Properties((((k).properties).value).set(d_28_i_, (((((k).properties).value)[d_28_i_])[0], c)))
                return Schema.Keywords_Keywords((d_29_dt__update__tmp_h12_).type__, d_30_dt__update_hproperties_h0_, (d_29_dt__update__tmp_h12_).required, (d_29_dt__update__tmp_h12_).additionalProperties, (d_29_dt__update__tmp_h12_).patternProperties, (d_29_dt__update__tmp_h12_).propertyNames, (d_29_dt__update__tmp_h12_).items, (d_29_dt__update__tmp_h12_).prefixItems, (d_29_dt__update__tmp_h12_).contains, (d_29_dt__update__tmp_h12_).enum_, (d_29_dt__update__tmp_h12_).const__, (d_29_dt__update__tmp_h12_).format_, (d_29_dt__update__tmp_h12_).pattern, (d_29_dt__update__tmp_h12_).minimum, (d_29_dt__update__tmp_h12_).maximum, (d_29_dt__update__tmp_h12_).exclusiveMinimum, (d_29_dt__update__tmp_h12_).exclusiveMaximum, (d_29_dt__update__tmp_h12_).minLength, (d_29_dt__update__tmp_h12_).maxLength, (d_29_dt__update__tmp_h12_).minItems, (d_29_dt__update__tmp_h12_).maxItems, (d_29_dt__update__tmp_h12_).minProperties, (d_29_dt__update__tmp_h12_).maxProperties, (d_29_dt__update__tmp_h12_).uniqueItems, (d_29_dt__update__tmp_h12_).anyOf, (d_29_dt__update__tmp_h12_).oneOf, (d_29_dt__update__tmp_h12_).allOf, (d_29_dt__update__tmp_h12_).not_, (d_29_dt__update__tmp_h12_).if__, (d_29_dt__update__tmp_h12_).then__, (d_29_dt__update__tmp_h12_).else__, (d_29_dt__update__tmp_h12_).dependentRequired, (d_29_dt__update__tmp_h12_).ref, (d_29_dt__update__tmp_h12_).annotations)
        if True:
            d_31_i_ = source0_.i
            d_32_dt__update__tmp_h13_ = k
            d_33_dt__update_hpatternProperties_h0_ = Schema.PatternList_Patterns((((k).patternProperties).value).set(d_31_i_, (((((k).patternProperties).value)[d_31_i_])[0], c)))
            return Schema.Keywords_Keywords((d_32_dt__update__tmp_h13_).type__, (d_32_dt__update__tmp_h13_).properties, (d_32_dt__update__tmp_h13_).required, (d_32_dt__update__tmp_h13_).additionalProperties, d_33_dt__update_hpatternProperties_h0_, (d_32_dt__update__tmp_h13_).propertyNames, (d_32_dt__update__tmp_h13_).items, (d_32_dt__update__tmp_h13_).prefixItems, (d_32_dt__update__tmp_h13_).contains, (d_32_dt__update__tmp_h13_).enum_, (d_32_dt__update__tmp_h13_).const__, (d_32_dt__update__tmp_h13_).format_, (d_32_dt__update__tmp_h13_).pattern, (d_32_dt__update__tmp_h13_).minimum, (d_32_dt__update__tmp_h13_).maximum, (d_32_dt__update__tmp_h13_).exclusiveMinimum, (d_32_dt__update__tmp_h13_).exclusiveMaximum, (d_32_dt__update__tmp_h13_).minLength, (d_32_dt__update__tmp_h13_).maxLength, (d_32_dt__update__tmp_h13_).minItems, (d_32_dt__update__tmp_h13_).maxItems, (d_32_dt__update__tmp_h13_).minProperties, (d_32_dt__update__tmp_h13_).maxProperties, (d_32_dt__update__tmp_h13_).uniqueItems, (d_32_dt__update__tmp_h13_).anyOf, (d_32_dt__update__tmp_h13_).oneOf, (d_32_dt__update__tmp_h13_).allOf, (d_32_dt__update__tmp_h13_).not_, (d_32_dt__update__tmp_h13_).if__, (d_32_dt__update__tmp_h13_).then__, (d_32_dt__update__tmp_h13_).else__, (d_32_dt__update__tmp_h13_).dependentRequired, (d_32_dt__update__tmp_h13_).ref, (d_32_dt__update__tmp_h13_).annotations)

    @staticmethod
    def SlotOf(k, name, rest):
        if (name) == (_dafny.SeqWithoutIsStrInference(map(_dafny.CodePoint, "additionalProperties"))):
            if ((k).additionalProperties).is_Some:
                return Schema.Option_Some((Slot_SAdditional(), rest))
            elif True:
                return Schema.Option_None()
        elif (name) == (_dafny.SeqWithoutIsStrInference(map(_dafny.CodePoint, "propertyNames"))):
            if ((k).propertyNames).is_Some:
                return Schema.Option_Some((Slot_SPropertyNames(), rest))
            elif True:
                return Schema.Option_None()
        elif (name) == (_dafny.SeqWithoutIsStrInference(map(_dafny.CodePoint, "items"))):
            if ((k).items).is_Some:
                return Schema.Option_Some((Slot_SItems(), rest))
            elif True:
                return Schema.Option_None()
        elif (name) == (_dafny.SeqWithoutIsStrInference(map(_dafny.CodePoint, "contains"))):
            if ((k).contains).is_Some:
                return Schema.Option_Some((Slot_SContains(), rest))
            elif True:
                return Schema.Option_None()
        elif (name) == (_dafny.SeqWithoutIsStrInference(map(_dafny.CodePoint, "not"))):
            if ((k).not_).is_Some:
                return Schema.Option_Some((Slot_SNot(), rest))
            elif True:
                return Schema.Option_None()
        elif (name) == (_dafny.SeqWithoutIsStrInference(map(_dafny.CodePoint, "if"))):
            if ((k).if__).is_Some:
                return Schema.Option_Some((Slot_SIf(), rest))
            elif True:
                return Schema.Option_None()
        elif (name) == (_dafny.SeqWithoutIsStrInference(map(_dafny.CodePoint, "then"))):
            if ((k).then__).is_Some:
                return Schema.Option_Some((Slot_SThen(), rest))
            elif True:
                return Schema.Option_None()
        elif (name) == (_dafny.SeqWithoutIsStrInference(map(_dafny.CodePoint, "else"))):
            if ((k).else__).is_Some:
                return Schema.Option_Some((Slot_SElse(), rest))
            elif True:
                return Schema.Option_None()
        elif (rest) == (_dafny.SeqWithoutIsStrInference([])):
            return Schema.Option_None()
        elif (name) == (_dafny.SeqWithoutIsStrInference(map(_dafny.CodePoint, "anyOf"))):
            d_0_i_ = (default__.IndexOf((rest)[0], len(((k).anyOf).value)) if ((k).anyOf).is_Schemas else Schema.Option_None())
            if (d_0_i_).is_Some:
                return Schema.Option_Some((Slot_SAnyOf((d_0_i_).value), _dafny.SeqWithoutIsStrInference((rest)[1::])))
            elif True:
                return Schema.Option_None()
        elif (name) == (_dafny.SeqWithoutIsStrInference(map(_dafny.CodePoint, "oneOf"))):
            d_1_i_ = (default__.IndexOf((rest)[0], len(((k).oneOf).value)) if ((k).oneOf).is_Schemas else Schema.Option_None())
            if (d_1_i_).is_Some:
                return Schema.Option_Some((Slot_SOneOf((d_1_i_).value), _dafny.SeqWithoutIsStrInference((rest)[1::])))
            elif True:
                return Schema.Option_None()
        elif (name) == (_dafny.SeqWithoutIsStrInference(map(_dafny.CodePoint, "allOf"))):
            d_2_i_ = (default__.IndexOf((rest)[0], len(((k).allOf).value)) if ((k).allOf).is_Schemas else Schema.Option_None())
            if (d_2_i_).is_Some:
                return Schema.Option_Some((Slot_SAllOf((d_2_i_).value), _dafny.SeqWithoutIsStrInference((rest)[1::])))
            elif True:
                return Schema.Option_None()
        elif (name) == (_dafny.SeqWithoutIsStrInference(map(_dafny.CodePoint, "prefixItems"))):
            d_3_i_ = (default__.IndexOf((rest)[0], len(((k).prefixItems).value)) if ((k).prefixItems).is_Schemas else Schema.Option_None())
            if (d_3_i_).is_Some:
                return Schema.Option_Some((Slot_SPrefix((d_3_i_).value), _dafny.SeqWithoutIsStrInference((rest)[1::])))
            elif True:
                return Schema.Option_None()
        elif (name) == (_dafny.SeqWithoutIsStrInference(map(_dafny.CodePoint, "properties"))):
            d_4_i_ = (default__.Find(default__.PropertyNames(((k).properties).value), (rest)[0]) if ((k).properties).is_Properties else Schema.Option_None())
            if (d_4_i_).is_Some:
                return Schema.Option_Some((Slot_SProperty((d_4_i_).value), _dafny.SeqWithoutIsStrInference((rest)[1::])))
            elif True:
                return Schema.Option_None()
        elif (name) == (_dafny.SeqWithoutIsStrInference(map(_dafny.CodePoint, "patternProperties"))):
            d_5_i_ = (default__.Find(default__.PatternNames(((k).patternProperties).value), (rest)[0]) if ((k).patternProperties).is_Patterns else Schema.Option_None())
            if (d_5_i_).is_Some:
                return Schema.Option_Some((Slot_SPattern((d_5_i_).value), _dafny.SeqWithoutIsStrInference((rest)[1::])))
            elif True:
                return Schema.Option_None()
        elif True:
            return Schema.Option_None()

    @staticmethod
    def RemoveIn(s, p):
        if (p) == (_dafny.SeqWithoutIsStrInference([])):
            if (s).is_False:
                return Schema.Option_Some(Schema.Schema_True())
            elif True:
                return Schema.Option_None()
        elif not((s).is_Node):
            return Schema.Option_None()
        elif (len(p)) == (1):
            d_0_k_ = default__.RemoveKeyword((s).keywords, (p)[0])
            if (d_0_k_).is_Some:
                return Schema.Option_Some(Schema.Schema_Node((d_0_k_).value))
            elif True:
                return Schema.Option_None()
        elif True:
            d_1_k_ = default__.RemoveEntry((s).keywords, (p)[0], _dafny.SeqWithoutIsStrInference((p)[1::]))
            if (d_1_k_).is_Some:
                return Schema.Option_Some(Schema.Schema_Node((d_1_k_).value))
            elif True:
                return default__.RemoveBelow((s).keywords, (p)[0], _dafny.SeqWithoutIsStrInference((p)[1::]))

    @staticmethod
    def RemoveBelow(k, name, rest):
        d_0_slot_ = default__.SlotOf(k, name, rest)
        if (d_0_slot_).is_None:
            return Schema.Option_None()
        elif True:
            d_1_c_ = default__.RemoveIn(default__.Child(k, ((d_0_slot_).value)[0]), ((d_0_slot_).value)[1])
            if (d_1_c_).is_Some:
                return Schema.Option_Some(Schema.Schema_Node(default__.WithChild(k, ((d_0_slot_).value)[0], (d_1_c_).value)))
            elif True:
                return Schema.Option_None()

    @staticmethod
    def RemoveAt(root, p):
        if ((len(p)) >= (2)) and (((p)[0]) == (_dafny.SeqWithoutIsStrInference(map(_dafny.CodePoint, "$defs")))):
            if ((p)[1]) in ((root).defs):
                d_0_s_ = default__.RemoveIn(((root).defs)[(p)[1]], _dafny.SeqWithoutIsStrInference((p)[2::]))
                if (d_0_s_).is_Some:
                    return Removal_Removed(Schema.Root_Root((root).schema, ((root).defs).set((p)[1], (d_0_s_).value)))
                elif True:
                    return Removal_NotRemovable()
            elif True:
                return Removal_NotRemovable()
        elif True:
            d_1_s_ = default__.RemoveIn((root).schema, p)
            if (d_1_s_).is_Some:
                return Removal_Removed(Schema.Root_Root((d_1_s_).value, (root).defs))
            elif True:
                return Removal_NotRemovable()

    @staticmethod
    def MonotoneSlot(slot):
        return ((not((slot).is_SNot)) and (not((slot).is_SIf))) and (not((slot).is_SOneOf))

    @staticmethod
    def MonotoneIn(s, p):
        if ((len(p)) < (2)) or (not((s).is_Node)):
            return True
        elif True:
            d_0_slot_ = default__.SlotOf((s).keywords, (p)[0], _dafny.SeqWithoutIsStrInference((p)[1::]))
            return ((d_0_slot_).is_None) or ((default__.MonotoneSlot(((d_0_slot_).value)[0])) and (default__.MonotoneIn(default__.Child((s).keywords, ((d_0_slot_).value)[0]), ((d_0_slot_).value)[1])))

    @staticmethod
    def IsMonotone(root, p):
        if ((len(p)) >= (2)) and (((p)[0]) == (_dafny.SeqWithoutIsStrInference(map(_dafny.CodePoint, "$defs")))):
            return not (((p)[1]) in ((root).defs)) or ((((p)[1]) not in (default__.Frozen(root))) and (default__.MonotoneIn(((root).defs)[(p)[1]], _dafny.SeqWithoutIsStrInference((p)[2::]))))
        elif True:
            return default__.MonotoneIn((root).schema, p)

    @staticmethod
    def Lone(s):
        return Schema.Root_Root(s, _dafny.Map({}))

    @_dafny.classproperty
    def AtLeastFive(instance):
        def iife0_(_pat_let23_0):
            def iife1_(d_0_dt__update__tmp_h0_):
                def iife2_(_pat_let24_0):
                    def iife3_(d_1_dt__update_hminimum_h0_):
                        return Schema.Keywords_Keywords((d_0_dt__update__tmp_h0_).type__, (d_0_dt__update__tmp_h0_).properties, (d_0_dt__update__tmp_h0_).required, (d_0_dt__update__tmp_h0_).additionalProperties, (d_0_dt__update__tmp_h0_).patternProperties, (d_0_dt__update__tmp_h0_).propertyNames, (d_0_dt__update__tmp_h0_).items, (d_0_dt__update__tmp_h0_).prefixItems, (d_0_dt__update__tmp_h0_).contains, (d_0_dt__update__tmp_h0_).enum_, (d_0_dt__update__tmp_h0_).const__, (d_0_dt__update__tmp_h0_).format_, (d_0_dt__update__tmp_h0_).pattern, d_1_dt__update_hminimum_h0_, (d_0_dt__update__tmp_h0_).maximum, (d_0_dt__update__tmp_h0_).exclusiveMinimum, (d_0_dt__update__tmp_h0_).exclusiveMaximum, (d_0_dt__update__tmp_h0_).minLength, (d_0_dt__update__tmp_h0_).maxLength, (d_0_dt__update__tmp_h0_).minItems, (d_0_dt__update__tmp_h0_).maxItems, (d_0_dt__update__tmp_h0_).minProperties, (d_0_dt__update__tmp_h0_).maxProperties, (d_0_dt__update__tmp_h0_).uniqueItems, (d_0_dt__update__tmp_h0_).anyOf, (d_0_dt__update__tmp_h0_).oneOf, (d_0_dt__update__tmp_h0_).allOf, (d_0_dt__update__tmp_h0_).not_, (d_0_dt__update__tmp_h0_).if__, (d_0_dt__update__tmp_h0_).then__, (d_0_dt__update__tmp_h0_).else__, (d_0_dt__update__tmp_h0_).dependentRequired, (d_0_dt__update__tmp_h0_).ref, (d_0_dt__update__tmp_h0_).annotations)
                    return iife3_(_pat_let24_0)
                return iife2_(Schema.Option_Some(_dafny.BigRational('5e0')))
            return iife1_(_pat_let23_0)
        return Schema.Schema_Node(iife0_(Schema.default__.EmptyKeywords))
    @_dafny.classproperty
    def AtLeastThree(instance):
        def iife0_(_pat_let25_0):
            def iife1_(d_0_dt__update__tmp_h0_):
                def iife2_(_pat_let26_0):
                    def iife3_(d_1_dt__update_hminimum_h0_):
                        return Schema.Keywords_Keywords((d_0_dt__update__tmp_h0_).type__, (d_0_dt__update__tmp_h0_).properties, (d_0_dt__update__tmp_h0_).required, (d_0_dt__update__tmp_h0_).additionalProperties, (d_0_dt__update__tmp_h0_).patternProperties, (d_0_dt__update__tmp_h0_).propertyNames, (d_0_dt__update__tmp_h0_).items, (d_0_dt__update__tmp_h0_).prefixItems, (d_0_dt__update__tmp_h0_).contains, (d_0_dt__update__tmp_h0_).enum_, (d_0_dt__update__tmp_h0_).const__, (d_0_dt__update__tmp_h0_).format_, (d_0_dt__update__tmp_h0_).pattern, d_1_dt__update_hminimum_h0_, (d_0_dt__update__tmp_h0_).maximum, (d_0_dt__update__tmp_h0_).exclusiveMinimum, (d_0_dt__update__tmp_h0_).exclusiveMaximum, (d_0_dt__update__tmp_h0_).minLength, (d_0_dt__update__tmp_h0_).maxLength, (d_0_dt__update__tmp_h0_).minItems, (d_0_dt__update__tmp_h0_).maxItems, (d_0_dt__update__tmp_h0_).minProperties, (d_0_dt__update__tmp_h0_).maxProperties, (d_0_dt__update__tmp_h0_).uniqueItems, (d_0_dt__update__tmp_h0_).anyOf, (d_0_dt__update__tmp_h0_).oneOf, (d_0_dt__update__tmp_h0_).allOf, (d_0_dt__update__tmp_h0_).not_, (d_0_dt__update__tmp_h0_).if__, (d_0_dt__update__tmp_h0_).then__, (d_0_dt__update__tmp_h0_).else__, (d_0_dt__update__tmp_h0_).dependentRequired, (d_0_dt__update__tmp_h0_).ref, (d_0_dt__update__tmp_h0_).annotations)
                    return iife3_(_pat_let26_0)
                return iife2_(Schema.Option_Some(_dafny.BigRational('3e0')))
            return iife1_(_pat_let25_0)
        return Schema.Schema_Node(iife0_(Schema.default__.EmptyKeywords))
    @_dafny.classproperty
    def AtMostZero(instance):
        def iife0_(_pat_let27_0):
            def iife1_(d_0_dt__update__tmp_h0_):
                def iife2_(_pat_let28_0):
                    def iife3_(d_1_dt__update_hmaximum_h0_):
                        return Schema.Keywords_Keywords((d_0_dt__update__tmp_h0_).type__, (d_0_dt__update__tmp_h0_).properties, (d_0_dt__update__tmp_h0_).required, (d_0_dt__update__tmp_h0_).additionalProperties, (d_0_dt__update__tmp_h0_).patternProperties, (d_0_dt__update__tmp_h0_).propertyNames, (d_0_dt__update__tmp_h0_).items, (d_0_dt__update__tmp_h0_).prefixItems, (d_0_dt__update__tmp_h0_).contains, (d_0_dt__update__tmp_h0_).enum_, (d_0_dt__update__tmp_h0_).const__, (d_0_dt__update__tmp_h0_).format_, (d_0_dt__update__tmp_h0_).pattern, (d_0_dt__update__tmp_h0_).minimum, d_1_dt__update_hmaximum_h0_, (d_0_dt__update__tmp_h0_).exclusiveMinimum, (d_0_dt__update__tmp_h0_).exclusiveMaximum, (d_0_dt__update__tmp_h0_).minLength, (d_0_dt__update__tmp_h0_).maxLength, (d_0_dt__update__tmp_h0_).minItems, (d_0_dt__update__tmp_h0_).maxItems, (d_0_dt__update__tmp_h0_).minProperties, (d_0_dt__update__tmp_h0_).maxProperties, (d_0_dt__update__tmp_h0_).uniqueItems, (d_0_dt__update__tmp_h0_).anyOf, (d_0_dt__update__tmp_h0_).oneOf, (d_0_dt__update__tmp_h0_).allOf, (d_0_dt__update__tmp_h0_).not_, (d_0_dt__update__tmp_h0_).if__, (d_0_dt__update__tmp_h0_).then__, (d_0_dt__update__tmp_h0_).else__, (d_0_dt__update__tmp_h0_).dependentRequired, (d_0_dt__update__tmp_h0_).ref, (d_0_dt__update__tmp_h0_).annotations)
                    return iife3_(_pat_let28_0)
                return iife2_(Schema.Option_Some(_dafny.BigRational('0e0')))
            return iife1_(_pat_let27_0)
        return Schema.Schema_Node(iife0_(Schema.default__.EmptyKeywords))

class Sides:
    @classmethod
    def default(cls, ):
        return lambda: Sides_Sides(Schema.Root.default()(), Schema.Root.default()(), _dafny.Set({}), _dafny.Set({}), _dafny.Map({}), _dafny.Map({}))
    def __ne__(self, __o: object) -> bool:
        return not self.__eq__(__o)
    @property
    def is_Sides(self) -> bool:
        return isinstance(self, Sides_Sides)

class Sides_Sides(Sides, NamedTuple('Sides', [('r', Any), ('r_k', Any), ('e', Any), ('f', Any), ('ranks', Any), ('ranks_k', Any)])):
    def __dafnystr__(self) -> str:
        return f'Widen.Sides.Sides({_dafny.string_of(self.r)}, {_dafny.string_of(self.r_k)}, {_dafny.string_of(self.e)}, {_dafny.string_of(self.f)}, {_dafny.string_of(self.ranks)}, {_dafny.string_of(self.ranks_k)})'
    def __eq__(self, __o: object) -> bool:
        return isinstance(__o, Sides_Sides) and self.r == __o.r and self.r_k == __o.r_k and self.e == __o.e and self.f == __o.f and self.ranks == __o.ranks and self.ranks_k == __o.ranks_k
    def __hash__(self) -> int:
        return super().__hash__()


class Removal:
    @classmethod
    def default(cls, ):
        return lambda: Removal_Removed(Schema.Root.default()())
    def __ne__(self, __o: object) -> bool:
        return not self.__eq__(__o)
    @property
    def is_Removed(self) -> bool:
        return isinstance(self, Removal_Removed)
    @property
    def is_NotRemovable(self) -> bool:
        return isinstance(self, Removal_NotRemovable)

class Removal_Removed(Removal, NamedTuple('Removed', [('root', Any)])):
    def __dafnystr__(self) -> str:
        return f'Widen.Removal.Removed({_dafny.string_of(self.root)})'
    def __eq__(self, __o: object) -> bool:
        return isinstance(__o, Removal_Removed) and self.root == __o.root
    def __hash__(self) -> int:
        return super().__hash__()

class Removal_NotRemovable(Removal, NamedTuple('NotRemovable', [])):
    def __dafnystr__(self) -> str:
        return f'Widen.Removal.NotRemovable'
    def __eq__(self, __o: object) -> bool:
        return isinstance(__o, Removal_NotRemovable)
    def __hash__(self) -> int:
        return super().__hash__()


class Slot:
    @classmethod
    def default(cls, ):
        return lambda: Slot_SAdditional()
    def __ne__(self, __o: object) -> bool:
        return not self.__eq__(__o)
    @property
    def is_SAdditional(self) -> bool:
        return isinstance(self, Slot_SAdditional)
    @property
    def is_SPropertyNames(self) -> bool:
        return isinstance(self, Slot_SPropertyNames)
    @property
    def is_SItems(self) -> bool:
        return isinstance(self, Slot_SItems)
    @property
    def is_SContains(self) -> bool:
        return isinstance(self, Slot_SContains)
    @property
    def is_SNot(self) -> bool:
        return isinstance(self, Slot_SNot)
    @property
    def is_SIf(self) -> bool:
        return isinstance(self, Slot_SIf)
    @property
    def is_SThen(self) -> bool:
        return isinstance(self, Slot_SThen)
    @property
    def is_SElse(self) -> bool:
        return isinstance(self, Slot_SElse)
    @property
    def is_SAnyOf(self) -> bool:
        return isinstance(self, Slot_SAnyOf)
    @property
    def is_SOneOf(self) -> bool:
        return isinstance(self, Slot_SOneOf)
    @property
    def is_SAllOf(self) -> bool:
        return isinstance(self, Slot_SAllOf)
    @property
    def is_SPrefix(self) -> bool:
        return isinstance(self, Slot_SPrefix)
    @property
    def is_SProperty(self) -> bool:
        return isinstance(self, Slot_SProperty)
    @property
    def is_SPattern(self) -> bool:
        return isinstance(self, Slot_SPattern)

class Slot_SAdditional(Slot, NamedTuple('SAdditional', [])):
    def __dafnystr__(self) -> str:
        return f'Widen.Slot.SAdditional'
    def __eq__(self, __o: object) -> bool:
        return isinstance(__o, Slot_SAdditional)
    def __hash__(self) -> int:
        return super().__hash__()

class Slot_SPropertyNames(Slot, NamedTuple('SPropertyNames', [])):
    def __dafnystr__(self) -> str:
        return f'Widen.Slot.SPropertyNames'
    def __eq__(self, __o: object) -> bool:
        return isinstance(__o, Slot_SPropertyNames)
    def __hash__(self) -> int:
        return super().__hash__()

class Slot_SItems(Slot, NamedTuple('SItems', [])):
    def __dafnystr__(self) -> str:
        return f'Widen.Slot.SItems'
    def __eq__(self, __o: object) -> bool:
        return isinstance(__o, Slot_SItems)
    def __hash__(self) -> int:
        return super().__hash__()

class Slot_SContains(Slot, NamedTuple('SContains', [])):
    def __dafnystr__(self) -> str:
        return f'Widen.Slot.SContains'
    def __eq__(self, __o: object) -> bool:
        return isinstance(__o, Slot_SContains)
    def __hash__(self) -> int:
        return super().__hash__()

class Slot_SNot(Slot, NamedTuple('SNot', [])):
    def __dafnystr__(self) -> str:
        return f'Widen.Slot.SNot'
    def __eq__(self, __o: object) -> bool:
        return isinstance(__o, Slot_SNot)
    def __hash__(self) -> int:
        return super().__hash__()

class Slot_SIf(Slot, NamedTuple('SIf', [])):
    def __dafnystr__(self) -> str:
        return f'Widen.Slot.SIf'
    def __eq__(self, __o: object) -> bool:
        return isinstance(__o, Slot_SIf)
    def __hash__(self) -> int:
        return super().__hash__()

class Slot_SThen(Slot, NamedTuple('SThen', [])):
    def __dafnystr__(self) -> str:
        return f'Widen.Slot.SThen'
    def __eq__(self, __o: object) -> bool:
        return isinstance(__o, Slot_SThen)
    def __hash__(self) -> int:
        return super().__hash__()

class Slot_SElse(Slot, NamedTuple('SElse', [])):
    def __dafnystr__(self) -> str:
        return f'Widen.Slot.SElse'
    def __eq__(self, __o: object) -> bool:
        return isinstance(__o, Slot_SElse)
    def __hash__(self) -> int:
        return super().__hash__()

class Slot_SAnyOf(Slot, NamedTuple('SAnyOf', [('i', Any)])):
    def __dafnystr__(self) -> str:
        return f'Widen.Slot.SAnyOf({_dafny.string_of(self.i)})'
    def __eq__(self, __o: object) -> bool:
        return isinstance(__o, Slot_SAnyOf) and self.i == __o.i
    def __hash__(self) -> int:
        return super().__hash__()

class Slot_SOneOf(Slot, NamedTuple('SOneOf', [('i', Any)])):
    def __dafnystr__(self) -> str:
        return f'Widen.Slot.SOneOf({_dafny.string_of(self.i)})'
    def __eq__(self, __o: object) -> bool:
        return isinstance(__o, Slot_SOneOf) and self.i == __o.i
    def __hash__(self) -> int:
        return super().__hash__()

class Slot_SAllOf(Slot, NamedTuple('SAllOf', [('i', Any)])):
    def __dafnystr__(self) -> str:
        return f'Widen.Slot.SAllOf({_dafny.string_of(self.i)})'
    def __eq__(self, __o: object) -> bool:
        return isinstance(__o, Slot_SAllOf) and self.i == __o.i
    def __hash__(self) -> int:
        return super().__hash__()

class Slot_SPrefix(Slot, NamedTuple('SPrefix', [('i', Any)])):
    def __dafnystr__(self) -> str:
        return f'Widen.Slot.SPrefix({_dafny.string_of(self.i)})'
    def __eq__(self, __o: object) -> bool:
        return isinstance(__o, Slot_SPrefix) and self.i == __o.i
    def __hash__(self) -> int:
        return super().__hash__()

class Slot_SProperty(Slot, NamedTuple('SProperty', [('i', Any)])):
    def __dafnystr__(self) -> str:
        return f'Widen.Slot.SProperty({_dafny.string_of(self.i)})'
    def __eq__(self, __o: object) -> bool:
        return isinstance(__o, Slot_SProperty) and self.i == __o.i
    def __hash__(self) -> int:
        return super().__hash__()

class Slot_SPattern(Slot, NamedTuple('SPattern', [('i', Any)])):
    def __dafnystr__(self) -> str:
        return f'Widen.Slot.SPattern({_dafny.string_of(self.i)})'
    def __eq__(self, __o: object) -> bool:
        return isinstance(__o, Slot_SPattern) and self.i == __o.i
    def __hash__(self) -> int:
        return super().__hash__()

