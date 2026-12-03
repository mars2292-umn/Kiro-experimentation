; Satisfiable twin of contra_spec.min.smt2 (s->w == 2 instead of 0).
;   requires s is Rect, s->w == 2, area(s) > 0   (s = Rect{w:2,h:1} satisfies it)
; Every line is copied from logs/root.smt2 (Verus 426d8b0); only what the
; contradiction needs is kept.  Expected: sat; Z3 answers unknown (incomplete quantifiers).
; Groups: [P] Prelude (vir/src/prelude.rs), [D] datatype declarations and
; axioms of Shape, [S] the spec fn definition of `area`, [L] the query's own
; asserts: fuel switch, parameter type constraint, requires clauses.
(set-option :auto_config false)
(set-option :smt.mbqi false)
(set-option :smt.case_split 3)
(set-option :smt.qi.eager_threshold 100.0)
(set-option :smt.delay_units true)
(set-option :smt.arith.solver 2)
(set-option :smt.arith.nl false)
(set-option :pi.enabled false)
(set-option :rewriter.sort_disjunctions false)
; [P] fuel mechanism
(declare-sort FuelId 0)
(declare-fun fuel_bool (FuelId) Bool)
(declare-fun fuel_bool_default (FuelId) Bool)
(declare-const fuel_defaults Bool)
(assert
 (=> fuel_defaults
  (forall ((id FuelId)) (!
    (= (fuel_bool id) (fuel_bool_default id))
    :pattern ((fuel_bool id))
    :qid prelude_fuel_defaults
))))
; [P] boxing and arithmetic
(declare-sort Poly 0)
(declare-sort Type 0)
(declare-fun has_type (Poly Type) Bool)
(declare-fun nClip (Int) Int)
(assert
 (forall ((i Int)) (!
   (and (<= 0 (nClip i)) (=> (<= 0 i) (= i (nClip i))))
   :pattern ((nClip i))
   :qid prelude_nat_clip
)))
(declare-fun Mul (Int Int) Int)
(assert
 (forall ((x Int) (y Int)) (!
   (= (Mul x y) (* x y))
   :pattern ((Mul x y))
   :qid prelude_mul
)))
; [D] the datatype Shape and its boxing
(declare-datatypes ((lib!Shape. 0))
 (((lib!Shape./Circle (lib!Shape./Circle/?r Int))
   (lib!Shape./Rect (lib!Shape./Rect/?w Int) (lib!Shape./Rect/?h Int)))))
(declare-fun lib!Shape./Circle/r (lib!Shape.) Int)
(declare-fun lib!Shape./Rect/w (lib!Shape.) Int)
(declare-fun lib!Shape./Rect/h (lib!Shape.) Int)
(declare-const TYPE%lib!Shape. Type)
(declare-fun Poly%lib!Shape. (lib!Shape.) Poly)
(declare-fun %Poly%lib!Shape. (Poly) lib!Shape.)
(assert
 (forall ((x lib!Shape.)) (!
   (= x (%Poly%lib!Shape. (Poly%lib!Shape. x)))
   :pattern ((Poly%lib!Shape. x))
   :qid internal_lib__Shape_box_axiom_definition
)))
(assert
 (forall ((x lib!Shape.)) (!
   (= (lib!Shape./Rect/w x) (lib!Shape./Rect/?w x))
   :pattern ((lib!Shape./Rect/w x))
   :qid internal_lib!Shape./Rect/w_accessor_definition
)))
(assert
 (forall ((x lib!Shape.)) (!
   (= (lib!Shape./Rect/h x) (lib!Shape./Rect/?h x))
   :pattern ((lib!Shape./Rect/h x))
   :qid internal_lib!Shape./Rect/h_accessor_definition
)))
; [S] spec fn area: declaration, fuel id, reveal switch, definition
(declare-fun lib!area.? (Poly) Int)
(declare-const fuel%lib!area. FuelId)
(assert (fuel_bool_default fuel%lib!area.))
(assert
 (=> (fuel_bool fuel%lib!area.)
  (forall ((s! Poly)) (!
    (= (lib!area.? s!) (ite
      (is-lib!Shape./Circle (%Poly%lib!Shape. s!))
      (let ((r$ (lib!Shape./Circle/r (%Poly%lib!Shape. s!))))
       (nClip (Mul (nClip (Mul 3 r$)) r$)))
      (let ((w$ (lib!Shape./Rect/w (%Poly%lib!Shape. s!))))
       (let ((h$ (lib!Shape./Rect/h (%Poly%lib!Shape. s!))))
        (nClip (Mul w$ h$))))))
    :pattern ((lib!area.? s!))
    :qid internal_lib!area.?_definition
))))
; [L] the function's query, without the negated goal
(declare-const s! lib!Shape.)
(assert fuel_defaults)
(assert (has_type (Poly%lib!Shape. s!) TYPE%lib!Shape.))
(assert (is-lib!Shape./Rect s!))
(assert (= (lib!Shape./Rect/w (%Poly%lib!Shape. (Poly%lib!Shape. s!))) 2))
(assert (> (lib!area.? (Poly%lib!Shape. s!)) 0))
(set-option :rlimit 30000000)
(check-sat)
