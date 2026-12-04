(set-option :auto_config false)
(set-option :smt.mbqi false)
(set-option :smt.case_split 3)
(set-option :smt.qi.eager_threshold 100.0)
(set-option :smt.delay_units true)
(set-option :smt.arith.solver 2)
(set-option :smt.arith.nl false)
(set-option :pi.enabled false)
(set-option :rewriter.sort_disjunctions false)

;; AIR prelude
(declare-sort %%Function%% 0)

(declare-sort FuelId 0)
(declare-sort Fuel 0)
(declare-const zero Fuel)
(declare-fun succ (Fuel) Fuel)
(declare-fun fuel_bool (FuelId) Bool)
(declare-fun fuel_bool_default (FuelId) Bool)
(declare-const fuel_defaults Bool)
(assert
 (=>
  fuel_defaults
  (forall ((id FuelId)) (!
    (= (fuel_bool id) (fuel_bool_default id))
    :pattern ((fuel_bool id))
    :qid prelude_fuel_defaults
    :skolemid skolem_prelude_fuel_defaults
))))

;; Broadcast lib::axiom_g_mono
(assert
 (=>
  (fuel_bool fuel%lib!axiom_g_mono.)
  (forall ((a! Poly) (b! Poly)) (!
    (=>
     (and
      (has_type a! INT)
      (has_type b! INT)
     )
     (=>
      (<= (%I a!) (%I b!))
      (<= (lib!g.? a!) (lib!g.? b!))
    ))
    :pattern ((lib!g.? a!) (lib!g.? b!))
    :qid user_lib__axiom_g_mono_0
    :skolemid skolem_user_lib__axiom_g_mono_0
))))

;; Function-Def lib::Small::measure
;; lib.rs:133:5: 133:33 (#0)
(push)
 (get-info :all-statistics)
 (declare-const %return! Poly)
 (declare-const self! Poly)
 (assert
  fuel_defaults
 )
 (assert
  (has_type self! TYPE%lib!Small.)
 )
 (assert
  (< (%I (lib!Measure.size.? $ TYPE%lib!Small. self!)) 100)
 )
 ;; postcondition not satisfied
 (declare-const %%location_label%%0 Bool)
 (assert
  (not (=>
    (= %return! (I (uClip 64 (lib!Small./Small/n (%Poly%lib!Small. self!)))))
    (=>
     %%location_label%%0
     (= %return! (lib!Measure.size.? $ TYPE%lib!Small. self!))
 ))))
 (get-info :all-statistics)
 (get-info :version)
 (set-option :rlimit 30000000)
 (check-sat)
 (set-option :rlimit 0)
 (get-info :all-statistics)
(pop)

;; Broadcast lib::lemma_sum_to_ge
(assert
 (=>
  (fuel_bool fuel%lib!lemma_sum_to_ge.)
  (forall ((n! Poly)) (!
    (=>
     (has_type n! NAT)
     (>= (lib!sum_to.? n!) (%I n!))
    )
    :pattern ((lib!sum_to.? n!))
    :qid user_lib__lemma_sum_to_ge_0
    :skolemid skolem_user_lib__lemma_sum_to_ge_0
))))

;; Function-Specs lib::lemma_sum_to_mono
(declare-fun req%lib!lemma_sum_to_mono. (Int Int) Bool)
(declare-const %%global_location_label%%8 Bool)
(assert
 (forall ((a! Int) (b! Int)) (!
   (= (req%lib!lemma_sum_to_mono. a! b!) (=>
     %%global_location_label%%8
     (<= a! b!)
   ))
   :pattern ((req%lib!lemma_sum_to_mono. a! b!))
   :qid internal_req__lib!lemma_sum_to_mono._definition
   :skolemid skolem_internal_req__lib!lemma_sum_to_mono._definition
)))
(declare-fun ens%lib!lemma_sum_to_mono. (Int Int) Bool)
(assert
 (forall ((a! Int) (b! Int)) (!
   (= (ens%lib!lemma_sum_to_mono. a! b!) (<= (lib!sum_to.? (I a!)) (lib!sum_to.? (I b!))))
   :pattern ((ens%lib!lemma_sum_to_mono. a! b!))
   :qid internal_ens__lib!lemma_sum_to_mono._definition
   :skolemid skolem_internal_ens__lib!lemma_sum_to_mono._definition
)))

;; Broadcast lib::lemma_sum_to_mono
(assert
 (=>
  (fuel_bool fuel%lib!lemma_sum_to_mono.)
  (forall ((a! Poly) (b! Poly)) (!
    (=>
     (and
      (has_type a! NAT)
      (has_type b! NAT)
     )
     (=>
      (<= (%I a!) (%I b!))
      (<= (lib!sum_to.? a!) (lib!sum_to.? b!))
    ))
    :pattern ((lib!sum_to.? a!) (lib!sum_to.? b!))
    :qid user_lib__lemma_sum_to_mono_0
    :skolemid skolem_user_lib__lemma_sum_to_mono_0
))))

;; Function-Specs lib::sat_mut
(declare-fun req%lib!sat_mut. (Dcr Type Poly Poly) Bool)
(declare-const %%global_location_label%%31 Bool)
(declare-const %%global_location_label%%32 Bool)
(assert
 (forall ((T&. Dcr) (T& Type) (v! Poly) (t! Poly)) (!
   (= (req%lib!sat_mut. T&. T& v! t!) (and
     (=>
      %%global_location_label%%31
      (< (%I (mut_ref_current% v!)) 100)
     )
     (=>
      %%global_location_label%%32
      (< (%I (lib!Measure.size.? T&. T& t!)) 10)
   )))
   :pattern ((req%lib!sat_mut. T&. T& v! t!))
   :qid internal_req__lib!sat_mut._definition
   :skolemid skolem_internal_req__lib!sat_mut._definition
)))
(declare-fun ens%lib!sat_mut. (Dcr Type Poly Poly) Bool)
(assert
 (forall ((T&. Dcr) (T& Type) (v! Poly) (t! Poly)) (!
   (= (ens%lib!sat_mut. T&. T& v! t!) (<= (%I (mut_ref_future% v!)) 100))
   :pattern ((ens%lib!sat_mut. T&. T& v! t!))
   :qid internal_ens__lib!sat_mut._definition
   :skolemid skolem_internal_ens__lib!sat_mut._definition
)))

;; Function-Def lib::sat_mut
;; lib.rs:277:1: 277:47 (#0)
(push)
 (get-info :all-statistics)
 (declare-const T&. Dcr)
 (declare-const T& Type)
 (declare-const v!@0 Poly)
 (declare-const t! Poly)
 (assert
  fuel_defaults
 )
 (assert
  (sized T&.)
 )
 (assert
  (tr_bound%lib!Measure. T&. T&)
 )
 (assert
  (has_type v!@0 (MUTREF $ (UINT 64)))
 )
 (assert
  (has_type t! T&)
 )
 (assert
  (< (%I (mut_ref_current% v!@0)) 100)
 )
 (assert
  (< (%I (lib!Measure.size.? T&. T& t!)) 10)
 )
 (declare-const v!@1 Poly)
 ;; possible arithmetic underflow/overflow
 (declare-const %%location_label%%0 Bool)
 ;; postcondition not satisfied
 (declare-const %%location_label%%1 Bool)
 (assert
  (not (and
    (=>
     %%location_label%%0
     (uInv 64 (Add (%I (mut_ref_current% v!@0)) 1))
    )
    (=>
     (uInv 64 (Add (%I (mut_ref_current% v!@0)) 1))
     (=>
      (= v!@1 (mut_ref_update_current% v!@0 (I (uClip 64 (Add (%I (mut_ref_current% v!@0)) 1)))))
      (=>
       (has_type v!@1 (MUTREF $ (UINT 64)))
       (=>
        (has_resolved $ (MUTREF $ (UINT 64)) v!@1)
        (=>
         %%location_label%%1
         (<= (%I (mut_ref_future% v!@0)) 100)
 ))))))))
 (get-info :all-statistics)
 (get-info :version)
 (set-option :rlimit 30000000)
 (check-sat)
 (set-option :rlimit 0)
 (get-info :all-statistics)
(pop)

;; Function-Specs lib::contra_nat
(declare-fun req%lib!contra_nat. (Int Int) Bool)
(declare-const %%global_location_label%%33 Bool)
(declare-const %%global_location_label%%34 Bool)
(assert
 (forall ((n! Int) (i! Int)) (!
   (= (req%lib!contra_nat. n! i!) (and
     (=>
      %%global_location_label%%33
      (<= 0 i!)
     )
     (=>
      %%global_location_label%%34
      (< n! 0)
   )))
   :pattern ((req%lib!contra_nat. n! i!))
   :qid internal_req__lib!contra_nat._definition
   :skolemid skolem_internal_req__lib!contra_nat._definition
)))

;; Function-Def lib::contra_nat
;; lib.rs:289:1: 289:40 (#0)
(push)
 (get-info :all-statistics)
 (declare-const n! Int)
 (declare-const i! Int)
 (assert
  fuel_defaults
 )
 (assert
  (<= 0 n!)
 )
 (assert
  (<= 0 i!)
 )
 (assert
  (< n! 0)
 )
 (assert
  (not true)
 )
 (get-info :all-statistics)
 (get-info :version)
 (set-option :rlimit 30000000)
 (check-sat)
 (set-option :rlimit 0)
 (get-info :all-statistics)
(pop)
