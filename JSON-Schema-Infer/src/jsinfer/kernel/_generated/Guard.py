import sys
from typing import Callable, Any, TypeVar, NamedTuple
from math import floor
from itertools import count

import jsinfer.kernel._generated.module_ as module_
import _dafny as _dafny
import System_ as System_
import jsinfer.kernel._generated.Json as Json
import jsinfer.kernel._generated.Schema as Schema

# Module: Guard

class default__:
    def  __init__(self):
        pass

    @staticmethod
    def Refs(s, unguardedOnly):
        source0_ = s
        if True:
            if source0_.is_True:
                return _dafny.Set({})
        if True:
            if source0_.is_False:
                return _dafny.Set({})
        if True:
            d_0_k_ = source0_.keywords
            return ((((((((((_dafny.Set({((d_0_k_).ref).value}) if ((d_0_k_).ref).is_Some else _dafny.Set({}))) | ((default__.RefsOfSchemas(((d_0_k_).anyOf).value, unguardedOnly) if ((d_0_k_).anyOf).is_Schemas else _dafny.Set({})))) | ((default__.RefsOfSchemas(((d_0_k_).oneOf).value, unguardedOnly) if ((d_0_k_).oneOf).is_Schemas else _dafny.Set({})))) | ((default__.RefsOfSchemas(((d_0_k_).allOf).value, unguardedOnly) if ((d_0_k_).allOf).is_Schemas else _dafny.Set({})))) | ((default__.Refs(((d_0_k_).not_).value, unguardedOnly) if ((d_0_k_).not_).is_Some else _dafny.Set({})))) | ((default__.Refs(((d_0_k_).if__).value, unguardedOnly) if ((d_0_k_).if__).is_Some else _dafny.Set({})))) | ((default__.Refs(((d_0_k_).then__).value, unguardedOnly) if ((d_0_k_).then__).is_Some else _dafny.Set({})))) | ((default__.Refs(((d_0_k_).else__).value, unguardedOnly) if ((d_0_k_).else__).is_Some else _dafny.Set({})))) | ((default__.Refs(((d_0_k_).propertyNames).value, unguardedOnly) if ((d_0_k_).propertyNames).is_Some else _dafny.Set({})))) | ((_dafny.Set({}) if unguardedOnly else ((((((default__.RefsOfEntries(((d_0_k_).properties).value, False) if ((d_0_k_).properties).is_Properties else _dafny.Set({}))) | ((default__.RefsOfEntries(((d_0_k_).patternProperties).value, False) if ((d_0_k_).patternProperties).is_Patterns else _dafny.Set({})))) | ((default__.Refs(((d_0_k_).additionalProperties).value, False) if ((d_0_k_).additionalProperties).is_Some else _dafny.Set({})))) | ((default__.Refs(((d_0_k_).items).value, False) if ((d_0_k_).items).is_Some else _dafny.Set({})))) | ((default__.RefsOfSchemas(((d_0_k_).prefixItems).value, False) if ((d_0_k_).prefixItems).is_Schemas else _dafny.Set({})))) | ((default__.Refs(((d_0_k_).contains).value, False) if ((d_0_k_).contains).is_Some else _dafny.Set({})))))

    @staticmethod
    def RefsOfSchemas(schemas, unguardedOnly):
        hresult_: _dafny.Set = _dafny.Set({})
        d_0_found_: _dafny.Set
        d_0_found_ = _dafny.Set({})
        hi0_ = len(schemas)
        for d_1_n_ in range(0, hi0_):
            d_2_refs_: _dafny.Set
            d_2_refs_ = default__.Refs((schemas)[d_1_n_], unguardedOnly)
            d_0_found_ = (d_0_found_) | (d_2_refs_)
        hresult_ = d_0_found_
        return hresult_
        return hresult_

    @staticmethod
    def RefsOfEntries(entries, unguardedOnly):
        hresult_: _dafny.Set = _dafny.Set({})
        d_0_found_: _dafny.Set
        d_0_found_ = _dafny.Set({})
        hi0_ = len(entries)
        for d_1_n_ in range(0, hi0_):
            d_2_refs_: _dafny.Set
            d_2_refs_ = default__.Refs(((entries)[d_1_n_])[1], unguardedOnly)
            d_0_found_ = (d_0_found_) | (d_2_refs_)
        hresult_ = d_0_found_
        return hresult_
        return hresult_

    @staticmethod
    def Resolves(root):
        d_0_names_ = ((root).defs).keys
        def lambda0_(forall_var_0_):
            d_1_e_: _dafny.Seq = forall_var_0_
            return not ((d_1_e_) in ((root).defs)) or ((default__.Refs(((root).defs)[d_1_e_], False)).issubset(d_0_names_))

        return ((default__.Refs((root).schema, False)).issubset(d_0_names_)) and (_dafny.quantifier(((root).defs).keys.Elements, True, lambda0_))

    @staticmethod
    def RootRank(root):
        return len((root).defs)

    @staticmethod
    def Ready(deps, remaining, ranked):
        def iife0_():
            coll0_ = _dafny.Set()
            compr_0_: _dafny.Seq
            for compr_0_ in (remaining).Elements:
                d_0_e_: _dafny.Seq = compr_0_
                if ((d_0_e_) in (remaining)) and (((deps)[d_0_e_]).issubset(ranked)):
                    coll0_ = coll0_.union(_dafny.Set([d_0_e_]))
            return _dafny.Set(coll0_)
        return iife0_()
        

    @staticmethod
    def Assign(names, rank):
        def iife0_():
            coll0_ = _dafny.Map()
            compr_0_: _dafny.Seq
            for compr_0_ in (names).Elements:
                d_0_e_: _dafny.Seq = compr_0_
                if (d_0_e_) in (names):
                    coll0_[d_0_e_] = rank
            return _dafny.Map(coll0_)
        return iife0_()
        

    @staticmethod
    def Layer(deps, done, remaining, round_):
        while True:
            with _dafny.label():
                d_0_ready_ = default__.Ready(deps, remaining, (done).keys)
                if (d_0_ready_) == (_dafny.Set({})):
                    if (remaining) == (_dafny.Set({})):
                        return Schema.Option_Some(done)
                    elif True:
                        return Schema.Option_None()
                elif True:
                    in0_ = deps
                    in1_ = (done) | (default__.Assign(d_0_ready_, round_))
                    in2_ = (remaining) - (d_0_ready_)
                    in3_ = (round_) + (1)
                    deps = in0_
                    done = in1_
                    remaining = in2_
                    round_ = in3_
                    raise _dafny.TailCall()
                break

    @staticmethod
    def UnguardedDeps(root):
        def iife0_():
            coll0_ = _dafny.Map()
            compr_0_: _dafny.Seq
            for compr_0_ in ((root).defs).keys.Elements:
                d_0_e_: _dafny.Seq = compr_0_
                if (d_0_e_) in ((root).defs):
                    coll0_[d_0_e_] = default__.Refs(((root).defs)[d_0_e_], True)
            return _dafny.Map(coll0_)
        return iife0_()
        

    @staticmethod
    def GuardRanks(root):
        if not(default__.Resolves(root)):
            return Schema.Option_None()
        elif True:
            d_0_deps_ = default__.UnguardedDeps(root)
            return default__.Layer(d_0_deps_, _dafny.Map({}), (d_0_deps_).keys, 0)

    @staticmethod
    def Guard(root):
        d_0_result_ = default__.GuardRanks(root)
        if (d_0_result_).is_Some:
            return d_0_result_
        elif True:
            return d_0_result_

    @staticmethod
    def Ranks(root):
        return (default__.Guard(root)).value

