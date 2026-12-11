import sys
from typing import Callable, Any, TypeVar, NamedTuple
from math import floor
from itertools import count

import jsinfer.kernel._generated.module_ as module_
import _dafny as _dafny
import System_ as System_
import jsinfer.kernel._generated.Json as Json

# Module: Schema

class default__:
    def  __init__(self):
        pass

    @staticmethod
    def PatternKey(p):
        source0_ = p
        if True:
            d_0_source_ = source0_
            return d_0_source_

    @staticmethod
    def IsTypeName(name):
        return (name) in (default__.TypeNames)

    @staticmethod
    def AllTypeNames(names):
        hresult_: bool = False
        hi0_ = len(names)
        for d_0_i_ in range(0, hi0_):
            if not(default__.IsTypeName((names)[d_0_i_])):
                hresult_ = False
                return hresult_
        hresult_ = True
        return hresult_
        return hresult_

    @staticmethod
    def NoDuplicates(xs):
        hresult_: bool = False
        hi0_ = len(xs)
        for d_0_j_ in range(0, hi0_):
            hi1_ = d_0_j_
            for d_1_i_ in range(0, hi1_):
                if ((xs)[d_1_i_]) == ((xs)[d_0_j_]):
                    hresult_ = False
                    return hresult_
        hresult_ = True
        return hresult_
        return hresult_

    @staticmethod
    def Ascending(keys):
        hresult_: bool = False
        d_0_i_: int
        d_0_i_ = 1
        while (d_0_i_) < (len(keys)):
            if not(Json.default__.StrLess((keys)[(d_0_i_) - (1)], (keys)[d_0_i_])):
                hresult_ = False
                return hresult_
            d_0_i_ = (d_0_i_) + (1)
        hresult_ = True
        return hresult_
        return hresult_

    @staticmethod
    def Names(entries):
        return _dafny.SeqWithoutIsStrInference([((entries)[d_0_i_])[0] for d_0_i_ in range(len(entries))])

    @staticmethod
    def PatternKeys(entries):
        return _dafny.SeqWithoutIsStrInference([default__.PatternKey(((entries)[d_0_i_])[0]) for d_0_i_ in range(len(entries))])

    @staticmethod
    def DependentListsUnique(entries):
        hresult_: bool = False
        hi0_ = len(entries)
        for d_0_i_ in range(0, hi0_):
            if not(default__.NoDuplicates(((entries)[d_0_i_])[1])):
                hresult_ = False
                return hresult_
        hresult_ = True
        return hresult_
        return hresult_

    @staticmethod
    def AllValuesWellFormed(values):
        hresult_: bool = False
        hi0_ = len(values)
        for d_0_i_ in range(0, hi0_):
            if not(Json.default__.WellFormed((values)[d_0_i_])):
                hresult_ = False
                return hresult_
        hresult_ = True
        return hresult_
        return hresult_

    @staticmethod
    def CountOk(bound):
        return ((bound).is_None) or (((bound).value) >= (0))

    @staticmethod
    def BranchesOk(branches):
        return ((branches).is_NoSchemas) or ((len((branches).value)) > (0))

    @staticmethod
    def KeywordsWellFormed(k):
        def lambda0_(forall_var_0_):
            d_0_name_: _dafny.Seq = forall_var_0_
            return not ((d_0_name_) in ((k).annotations)) or (Json.default__.WellFormed(((k).annotations)[d_0_name_]))

        return (((((((((((((((((default__.CountOk((k).minLength)) and (default__.CountOk((k).maxLength))) and (default__.CountOk((k).minItems))) and (default__.CountOk((k).maxItems))) and (default__.CountOk((k).minProperties))) and (default__.CountOk((k).maxProperties))) and (default__.BranchesOk((k).anyOf))) and (default__.BranchesOk((k).oneOf))) and (default__.BranchesOk((k).allOf))) and (not (((k).type__).is_Some) or ((((len(((k).type__).value)) > (0)) and (default__.AllTypeNames(((k).type__).value))) and (default__.NoDuplicates(((k).type__).value))))) and (not (((k).prefixItems).is_Schemas) or ((len(((k).prefixItems).value)) > (0)))) and (not (((k).required).is_Some) or (default__.NoDuplicates(((k).required).value)))) and (not (((k).dependentRequired).is_Some) or ((default__.Ascending(default__.Names(((k).dependentRequired).value))) and (default__.DependentListsUnique(((k).dependentRequired).value))))) and (not (((k).properties).is_Properties) or (default__.Ascending(default__.Names(((k).properties).value))))) and (not (((k).patternProperties).is_Patterns) or (default__.Ascending(default__.PatternKeys(((k).patternProperties).value))))) and (not (((k).enum_).is_Some) or (default__.AllValuesWellFormed(((k).enum_).value)))) and (not (((k).const__).is_Some) or (Json.default__.WellFormed(((k).const__).value)))) and (_dafny.quantifier(((k).annotations).keys.Elements, True, lambda0_))

    @staticmethod
    def WellFormedSchema(s):
        source0_ = s
        if True:
            if source0_.is_True:
                return True
        if True:
            if source0_.is_False:
                return True
        if True:
            d_0_k_ = source0_.keywords
            return ((((((((((((((default__.KeywordsWellFormed(d_0_k_)) and (not (((d_0_k_).properties).is_Properties) or (default__.EntriesWellFormed(((d_0_k_).properties).value)))) and (not (((d_0_k_).patternProperties).is_Patterns) or (default__.EntriesWellFormed(((d_0_k_).patternProperties).value)))) and (not (((d_0_k_).additionalProperties).is_Some) or (default__.WellFormedSchema(((d_0_k_).additionalProperties).value)))) and (not (((d_0_k_).propertyNames).is_Some) or (default__.WellFormedSchema(((d_0_k_).propertyNames).value)))) and (not (((d_0_k_).items).is_Some) or (default__.WellFormedSchema(((d_0_k_).items).value)))) and (not (((d_0_k_).prefixItems).is_Schemas) or (default__.AllWellFormed(((d_0_k_).prefixItems).value)))) and (not (((d_0_k_).contains).is_Some) or (default__.WellFormedSchema(((d_0_k_).contains).value)))) and (not (((d_0_k_).anyOf).is_Schemas) or (default__.AllWellFormed(((d_0_k_).anyOf).value)))) and (not (((d_0_k_).oneOf).is_Schemas) or (default__.AllWellFormed(((d_0_k_).oneOf).value)))) and (not (((d_0_k_).allOf).is_Schemas) or (default__.AllWellFormed(((d_0_k_).allOf).value)))) and (not (((d_0_k_).not_).is_Some) or (default__.WellFormedSchema(((d_0_k_).not_).value)))) and (not (((d_0_k_).if__).is_Some) or (default__.WellFormedSchema(((d_0_k_).if__).value)))) and (not (((d_0_k_).then__).is_Some) or (default__.WellFormedSchema(((d_0_k_).then__).value)))) and (not (((d_0_k_).else__).is_Some) or (default__.WellFormedSchema(((d_0_k_).else__).value)))

    @staticmethod
    def AllWellFormed(schemas):
        hresult_: bool = False
        hi0_ = len(schemas)
        for d_0_i_ in range(0, hi0_):
            if not(default__.WellFormedSchema((schemas)[d_0_i_])):
                hresult_ = False
                return hresult_
        hresult_ = True
        return hresult_
        return hresult_

    @staticmethod
    def EntriesWellFormed(entries):
        hresult_: bool = False
        hi0_ = len(entries)
        for d_0_i_ in range(0, hi0_):
            if not(default__.WellFormedSchema(((entries)[d_0_i_])[1])):
                hresult_ = False
                return hresult_
        hresult_ = True
        return hresult_
        return hresult_

    @staticmethod
    def WellFormedRoot(r):
        def lambda0_(forall_var_0_):
            d_0_name_: _dafny.Seq = forall_var_0_
            return not ((d_0_name_) in ((r).defs)) or (default__.WellFormedSchema(((r).defs)[d_0_name_]))

        return (default__.WellFormedSchema((r).schema)) and (_dafny.quantifier(((r).defs).keys.Elements, True, lambda0_))

    @_dafny.classproperty
    def EmptyKeywords(instance):
        return Keywords_Keywords(Option_None(), PropertyList_NoProperties(), Option_None(), Option_None(), PatternList_NoPatterns(), Option_None(), Option_None(), SchemaList_NoSchemas(), Option_None(), Option_None(), Option_None(), Option_None(), Option_None(), Option_None(), Option_None(), Option_None(), Option_None(), Option_None(), Option_None(), Option_None(), Option_None(), Option_None(), Option_None(), Option_None(), SchemaList_NoSchemas(), SchemaList_NoSchemas(), SchemaList_NoSchemas(), Option_None(), Option_None(), Option_None(), Option_None(), Option_None(), Option_None(), _dafny.Map({}))
    @_dafny.classproperty
    def TypeNames(instance):
        return _dafny.SeqWithoutIsStrInference([_dafny.SeqWithoutIsStrInference(map(_dafny.CodePoint, "null")), _dafny.SeqWithoutIsStrInference(map(_dafny.CodePoint, "boolean")), _dafny.SeqWithoutIsStrInference(map(_dafny.CodePoint, "object")), _dafny.SeqWithoutIsStrInference(map(_dafny.CodePoint, "array")), _dafny.SeqWithoutIsStrInference(map(_dafny.CodePoint, "number")), _dafny.SeqWithoutIsStrInference(map(_dafny.CodePoint, "string")), _dafny.SeqWithoutIsStrInference(map(_dafny.CodePoint, "integer"))])

class Option:
    @classmethod
    def default(cls, ):
        return lambda: Option_None()
    def __ne__(self, __o: object) -> bool:
        return not self.__eq__(__o)
    @property
    def is_None(self) -> bool:
        return isinstance(self, Option_None)
    @property
    def is_Some(self) -> bool:
        return isinstance(self, Option_Some)

class Option_None(Option, NamedTuple('None_', [])):
    def __dafnystr__(self) -> str:
        return f'Schema.Option.None'
    def __eq__(self, __o: object) -> bool:
        return isinstance(__o, Option_None)
    def __hash__(self) -> int:
        return super().__hash__()

class Option_Some(Option, NamedTuple('Some', [('value', Any)])):
    def __dafnystr__(self) -> str:
        return f'Schema.Option.Some({_dafny.string_of(self.value)})'
    def __eq__(self, __o: object) -> bool:
        return isinstance(__o, Option_Some) and self.value == __o.value
    def __hash__(self) -> int:
        return super().__hash__()


class Pattern:
    @classmethod
    def default(cls, ):
        return lambda: _dafny.SeqWithoutIsStrInference(map(_dafny.CodePoint, ""))
    def __ne__(self, __o: object) -> bool:
        return not self.__eq__(__o)
    @property
    def is_Opaque(self) -> bool:
        return isinstance(self, Pattern_Opaque)

class Pattern_Opaque(Pattern, NamedTuple('Opaque', [('source', Any)])):
    def __dafnystr__(self) -> str:
        return f'Schema.Pattern.Opaque({self.source.VerbatimString(True)})'
    def __eq__(self, __o: object) -> bool:
        return isinstance(__o, Pattern_Opaque) and self.source == __o.source
    def __hash__(self) -> int:
        return super().__hash__()


class Schema:
    @classmethod
    def default(cls, ):
        return lambda: Schema_True()
    def __ne__(self, __o: object) -> bool:
        return not self.__eq__(__o)
    @property
    def is_True(self) -> bool:
        return isinstance(self, Schema_True)
    @property
    def is_False(self) -> bool:
        return isinstance(self, Schema_False)
    @property
    def is_Node(self) -> bool:
        return isinstance(self, Schema_Node)

class Schema_True(Schema, NamedTuple('True_', [])):
    def __dafnystr__(self) -> str:
        return f'Schema.Schema.True'
    def __eq__(self, __o: object) -> bool:
        return isinstance(__o, Schema_True)
    def __hash__(self) -> int:
        return super().__hash__()

class Schema_False(Schema, NamedTuple('False_', [])):
    def __dafnystr__(self) -> str:
        return f'Schema.Schema.False'
    def __eq__(self, __o: object) -> bool:
        return isinstance(__o, Schema_False)
    def __hash__(self) -> int:
        return super().__hash__()

class Schema_Node(Schema, NamedTuple('Node', [('keywords', Any)])):
    def __dafnystr__(self) -> str:
        return f'Schema.Schema.Node({_dafny.string_of(self.keywords)})'
    def __eq__(self, __o: object) -> bool:
        return isinstance(__o, Schema_Node) and self.keywords == __o.keywords
    def __hash__(self) -> int:
        return super().__hash__()


class SchemaList:
    @classmethod
    def default(cls, ):
        return lambda: SchemaList_NoSchemas()
    def __ne__(self, __o: object) -> bool:
        return not self.__eq__(__o)
    @property
    def is_NoSchemas(self) -> bool:
        return isinstance(self, SchemaList_NoSchemas)
    @property
    def is_Schemas(self) -> bool:
        return isinstance(self, SchemaList_Schemas)

class SchemaList_NoSchemas(SchemaList, NamedTuple('NoSchemas', [])):
    def __dafnystr__(self) -> str:
        return f'Schema.SchemaList.NoSchemas'
    def __eq__(self, __o: object) -> bool:
        return isinstance(__o, SchemaList_NoSchemas)
    def __hash__(self) -> int:
        return super().__hash__()

class SchemaList_Schemas(SchemaList, NamedTuple('Schemas', [('value', Any)])):
    def __dafnystr__(self) -> str:
        return f'Schema.SchemaList.Schemas({_dafny.string_of(self.value)})'
    def __eq__(self, __o: object) -> bool:
        return isinstance(__o, SchemaList_Schemas) and self.value == __o.value
    def __hash__(self) -> int:
        return super().__hash__()


class PropertyList:
    @classmethod
    def default(cls, ):
        return lambda: PropertyList_NoProperties()
    def __ne__(self, __o: object) -> bool:
        return not self.__eq__(__o)
    @property
    def is_NoProperties(self) -> bool:
        return isinstance(self, PropertyList_NoProperties)
    @property
    def is_Properties(self) -> bool:
        return isinstance(self, PropertyList_Properties)

class PropertyList_NoProperties(PropertyList, NamedTuple('NoProperties', [])):
    def __dafnystr__(self) -> str:
        return f'Schema.PropertyList.NoProperties'
    def __eq__(self, __o: object) -> bool:
        return isinstance(__o, PropertyList_NoProperties)
    def __hash__(self) -> int:
        return super().__hash__()

class PropertyList_Properties(PropertyList, NamedTuple('Properties', [('value', Any)])):
    def __dafnystr__(self) -> str:
        return f'Schema.PropertyList.Properties({_dafny.string_of(self.value)})'
    def __eq__(self, __o: object) -> bool:
        return isinstance(__o, PropertyList_Properties) and self.value == __o.value
    def __hash__(self) -> int:
        return super().__hash__()


class PatternList:
    @classmethod
    def default(cls, ):
        return lambda: PatternList_NoPatterns()
    def __ne__(self, __o: object) -> bool:
        return not self.__eq__(__o)
    @property
    def is_NoPatterns(self) -> bool:
        return isinstance(self, PatternList_NoPatterns)
    @property
    def is_Patterns(self) -> bool:
        return isinstance(self, PatternList_Patterns)

class PatternList_NoPatterns(PatternList, NamedTuple('NoPatterns', [])):
    def __dafnystr__(self) -> str:
        return f'Schema.PatternList.NoPatterns'
    def __eq__(self, __o: object) -> bool:
        return isinstance(__o, PatternList_NoPatterns)
    def __hash__(self) -> int:
        return super().__hash__()

class PatternList_Patterns(PatternList, NamedTuple('Patterns', [('value', Any)])):
    def __dafnystr__(self) -> str:
        return f'Schema.PatternList.Patterns({_dafny.string_of(self.value)})'
    def __eq__(self, __o: object) -> bool:
        return isinstance(__o, PatternList_Patterns) and self.value == __o.value
    def __hash__(self) -> int:
        return super().__hash__()


class Keywords:
    @classmethod
    def default(cls, ):
        return lambda: Keywords_Keywords(Option.default()(), PropertyList.default()(), Option.default()(), Option.default()(), PatternList.default()(), Option.default()(), Option.default()(), SchemaList.default()(), Option.default()(), Option.default()(), Option.default()(), Option.default()(), Option.default()(), Option.default()(), Option.default()(), Option.default()(), Option.default()(), Option.default()(), Option.default()(), Option.default()(), Option.default()(), Option.default()(), Option.default()(), Option.default()(), SchemaList.default()(), SchemaList.default()(), SchemaList.default()(), Option.default()(), Option.default()(), Option.default()(), Option.default()(), Option.default()(), Option.default()(), _dafny.Map({}))
    def __ne__(self, __o: object) -> bool:
        return not self.__eq__(__o)
    @property
    def is_Keywords(self) -> bool:
        return isinstance(self, Keywords_Keywords)

class Keywords_Keywords(Keywords, NamedTuple('Keywords', [('type__', Any), ('properties', Any), ('required', Any), ('additionalProperties', Any), ('patternProperties', Any), ('propertyNames', Any), ('items', Any), ('prefixItems', Any), ('contains', Any), ('enum_', Any), ('const__', Any), ('format_', Any), ('pattern', Any), ('minimum', Any), ('maximum', Any), ('exclusiveMinimum', Any), ('exclusiveMaximum', Any), ('minLength', Any), ('maxLength', Any), ('minItems', Any), ('maxItems', Any), ('minProperties', Any), ('maxProperties', Any), ('uniqueItems', Any), ('anyOf', Any), ('oneOf', Any), ('allOf', Any), ('not_', Any), ('if__', Any), ('then__', Any), ('else__', Any), ('dependentRequired', Any), ('ref', Any), ('annotations', Any)])):
    def __dafnystr__(self) -> str:
        return f'Schema.Keywords.Keywords({_dafny.string_of(self.type__)}, {_dafny.string_of(self.properties)}, {_dafny.string_of(self.required)}, {_dafny.string_of(self.additionalProperties)}, {_dafny.string_of(self.patternProperties)}, {_dafny.string_of(self.propertyNames)}, {_dafny.string_of(self.items)}, {_dafny.string_of(self.prefixItems)}, {_dafny.string_of(self.contains)}, {_dafny.string_of(self.enum_)}, {_dafny.string_of(self.const__)}, {_dafny.string_of(self.format_)}, {_dafny.string_of(self.pattern)}, {_dafny.string_of(self.minimum)}, {_dafny.string_of(self.maximum)}, {_dafny.string_of(self.exclusiveMinimum)}, {_dafny.string_of(self.exclusiveMaximum)}, {_dafny.string_of(self.minLength)}, {_dafny.string_of(self.maxLength)}, {_dafny.string_of(self.minItems)}, {_dafny.string_of(self.maxItems)}, {_dafny.string_of(self.minProperties)}, {_dafny.string_of(self.maxProperties)}, {_dafny.string_of(self.uniqueItems)}, {_dafny.string_of(self.anyOf)}, {_dafny.string_of(self.oneOf)}, {_dafny.string_of(self.allOf)}, {_dafny.string_of(self.not_)}, {_dafny.string_of(self.if__)}, {_dafny.string_of(self.then__)}, {_dafny.string_of(self.else__)}, {_dafny.string_of(self.dependentRequired)}, {_dafny.string_of(self.ref)}, {_dafny.string_of(self.annotations)})'
    def __eq__(self, __o: object) -> bool:
        return isinstance(__o, Keywords_Keywords) and self.type__ == __o.type__ and self.properties == __o.properties and self.required == __o.required and self.additionalProperties == __o.additionalProperties and self.patternProperties == __o.patternProperties and self.propertyNames == __o.propertyNames and self.items == __o.items and self.prefixItems == __o.prefixItems and self.contains == __o.contains and self.enum_ == __o.enum_ and self.const__ == __o.const__ and self.format_ == __o.format_ and self.pattern == __o.pattern and self.minimum == __o.minimum and self.maximum == __o.maximum and self.exclusiveMinimum == __o.exclusiveMinimum and self.exclusiveMaximum == __o.exclusiveMaximum and self.minLength == __o.minLength and self.maxLength == __o.maxLength and self.minItems == __o.minItems and self.maxItems == __o.maxItems and self.minProperties == __o.minProperties and self.maxProperties == __o.maxProperties and self.uniqueItems == __o.uniqueItems and self.anyOf == __o.anyOf and self.oneOf == __o.oneOf and self.allOf == __o.allOf and self.not_ == __o.not_ and self.if__ == __o.if__ and self.then__ == __o.then__ and self.else__ == __o.else__ and self.dependentRequired == __o.dependentRequired and self.ref == __o.ref and self.annotations == __o.annotations
    def __hash__(self) -> int:
        return super().__hash__()


class Root:
    @classmethod
    def default(cls, ):
        return lambda: Root_Root(Schema.default()(), _dafny.Map({}))
    def __ne__(self, __o: object) -> bool:
        return not self.__eq__(__o)
    @property
    def is_Root(self) -> bool:
        return isinstance(self, Root_Root)

class Root_Root(Root, NamedTuple('Root', [('schema', Any), ('defs', Any)])):
    def __dafnystr__(self) -> str:
        return f'Schema.Root.Root({_dafny.string_of(self.schema)}, {_dafny.string_of(self.defs)})'
    def __eq__(self, __o: object) -> bool:
        return isinstance(__o, Root_Root) and self.schema == __o.schema and self.defs == __o.defs
    def __hash__(self) -> int:
        return super().__hash__()

