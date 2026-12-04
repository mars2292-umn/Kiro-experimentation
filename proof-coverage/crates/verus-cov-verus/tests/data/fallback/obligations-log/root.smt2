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

;; MODULE 'root module'

;; Function-Specs vstd::std_specs::vec::vec_index
(declare-fun req%vstd!std_specs.vec.vec_index. (Dcr Type Dcr Type Poly Int) Bool)
(declare-const %%global_location_label%%11 Bool)
(assert
 (forall ((T&. Dcr) (T& Type) (A&. Dcr) (A& Type) (vec! Poly) (i! Int)) (!
   (= (req%vstd!std_specs.vec.vec_index. T&. T& A&. A& vec! i!) (=>
     %%global_location_label%%11
     (< i! (vstd!seq.Seq.len.? T&. T& (vstd!view.View.view.? $ (TYPE%alloc!vec.Vec. T&. T&
         A&. A&
        ) vec!
   )))))
   :pattern ((req%vstd!std_specs.vec.vec_index. T&. T& A&. A& vec! i!))
   :qid internal_req__vstd!std_specs.vec.vec_index._definition
   :skolemid skolem_internal_req__vstd!std_specs.vec.vec_index._definition
)))
(declare-fun ens%vstd!std_specs.vec.vec_index. (Dcr Type Dcr Type Poly Int Poly) Bool)
(assert
 (forall ((T&. Dcr) (T& Type) (A&. Dcr) (A& Type) (vec! Poly) (i! Int) (element! Poly))
  (!
   (= (ens%vstd!std_specs.vec.vec_index. T&. T& A&. A& vec! i! element!) (and
     (has_type element! T&)
     (= element! (vstd!seq.Seq.index.? T&. T& (vstd!view.View.view.? $ (TYPE%alloc!vec.Vec.
         T&. T& A&. A&
        ) vec!
       ) (I i!)
   ))))
   :pattern ((ens%vstd!std_specs.vec.vec_index. T&. T& A&. A& vec! i! element!))
   :qid internal_ens__vstd!std_specs.vec.vec_index._definition
   :skolemid skolem_internal_ens__vstd!std_specs.vec.vec_index._definition
)))

;; Spec-Termination lib::g_decreases_spec
;; lib.rs:172:6: 172:40 (#0)
(push)
 (get-info :all-statistics)
 (declare-const n! Poly)
 (declare-const tmp%1 Int)
 (declare-const tmp%2 Poly)
 (declare-const tmp%3 Int)
 (declare-const decrease%init0 Int)
 (assert
  fuel_defaults
 )
 (assert
  (has_type n! NAT)
 )
 (declare-const %%switch_label%%0 Bool)
 ;; could not prove termination
 (declare-const %%location_label%%0 Bool)
 (assert
  (not (=>
    (= decrease%init0 (%I n!))
    (or
     (and
      (=>
       (= (%I n!) 0)
       (=>
        (= tmp%3 0)
        %%switch_label%%0
      ))
      (=>
       (not (= (%I n!) 0))
       (=>
        (= tmp%2 (I (nClip (Sub (%I n!) 1))))
        (and
         (=>
          %%location_label%%0
          (check_decrease_height (I (let
             ((n!$0 (%I tmp%2)))
             n!$0
            )
           ) (I decrease%init0) false
         ))
         (=>
          (<= 0 tmp%1)
          (=>
           (= tmp%1 (lib!g_decreases_spec.? (I (nClip (Sub (%I n!) 1)))))
           (=>
            (= tmp%3 tmp%1)
            %%switch_label%%0
     )))))))
     (not %%switch_label%%0)
 ))))
 (get-info :all-statistics)
 (get-info :version)
 (set-option :rlimit 30000000)
 (check-sat)
 (set-option :rlimit 0)
 (get-info :all-statistics)
(pop)

;; Function-Def lib::g_loop
;; lib.rs:29:5: 29:16 (#11)
(push)
 (get-info :all-statistics)
 (declare-const n! Int)
 (declare-const decrease%init0%0 Int)
 (declare-const i@0 Int)
 (assert
  fuel_defaults
 )
 (assert
  (uInv 32 n!)
 )
 (assert
  (uInv 32 i@0)
 )
 (declare-const i@1 Int)
 ;; possible arithmetic underflow/overflow
 (declare-const %%location_label%%0 Bool)
 ;; invariant not satisfied at end of loop body
 (declare-const %%location_label%%1 Bool)
 ;; decreases not satisfied at end of loop
 (declare-const %%location_label%%2 Bool)
 (assert
  (not (=>
    (<= i@0 n!)
    (=>
     (= decrease%init0%0 (Sub n! i@0))
     (=>
      (< i@0 n!)
      (and
       (=>
        %%location_label%%0
        (uInv 32 (Add i@0 1))
       )
       (=>
        (uInv 32 (Add i@0 1))
        (=>
         (= i@1 (uClip 32 (Add i@0 1)))
         (and
          (=>
           %%location_label%%1
           (<= i@1 n!)
          )
          (=>
           %%location_label%%2
           (check_decrease_height (I (Sub n! i@1)) (I decrease%init0%0) false)
 ))))))))))
 (get-info :all-statistics)
 (get-info :version)
 (set-option :rlimit 30000000)
 (check-sat)
 (set-option :rlimit 0)
 (get-info :all-statistics)
(pop)

;; Function-Def lib::g_loop
;; lib.rs:27:1: 27:18 (#0)
(push)
 (get-info :all-statistics)
 (declare-const n! Int)
 (declare-const decrease%init0%0 Int)
 (declare-const i@0 Int)
 (assert
  fuel_defaults
 )
 (assert
  (uInv 32 n!)
 )
 (declare-const i@1 Int)
 ;; invariant not satisfied before loop
 (declare-const %%location_label%%0 Bool)
 (assert
  (not (=>
    (= i@0 0)
    (=>
     %%location_label%%0
     (<= i@0 n!)
 ))))
 (get-info :all-statistics)
 (get-info :version)
 (set-option :rlimit 30000000)
 (check-sat)
 (set-option :rlimit 0)
 (get-info :all-statistics)
(pop)

;; Function-Specs lib::local_callee
(declare-fun req%lib!local_callee. (Int) Bool)
(declare-const %%global_location_label%%47 Bool)
(assert
 (forall ((x! Int)) (!
   (= (req%lib!local_callee. x!) (=>
     %%global_location_label%%47
     (< x! 10)
   ))
   :pattern ((req%lib!local_callee. x!))
   :qid internal_req__lib!local_callee._definition
   :skolemid skolem_internal_req__lib!local_callee._definition
)))

;; Function-Def lib::local_callee
;; lib.rs:39:1: 39:23 (#0)
(push)
 (get-info :all-statistics)
 (declare-const x! Int)
 (assert
  fuel_defaults
 )
 (assert
  (uInv 8 x!)
 )
 (assert
  (< x! 10)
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

;; Function-Specs lib::g_mixed
(declare-fun req%lib!g_mixed. (alloc!vec.Vec<u8./alloc!alloc.Global.>. Int Int) Bool)
(declare-const %%global_location_label%%62 Bool)
(declare-const %%global_location_label%%63 Bool)
(assert
 (forall ((v! alloc!vec.Vec<u8./alloc!alloc.Global.>.) (i! Int) (a! Int)) (!
   (= (req%lib!g_mixed. v! i! a!) (and
     (=>
      %%global_location_label%%62
      (< i! (vstd!std_specs.vec.spec_vec_len.? $ (UINT 8) $ TYPE%alloc!alloc.Global. (Poly%alloc!vec.Vec<u8./alloc!alloc.Global.>.
         v!
     ))))
     (=>
      %%global_location_label%%63
      (< a! 100)
   )))
   :pattern ((req%lib!g_mixed. v! i! a!))
   :qid internal_req__lib!g_mixed._definition
   :skolemid skolem_internal_req__lib!g_mixed._definition
)))
(declare-fun ens%lib!g_mixed. (alloc!vec.Vec<u8./alloc!alloc.Global.>. Int Int Int)
 Bool
)
(assert
 (forall ((v! alloc!vec.Vec<u8./alloc!alloc.Global.>.) (i! Int) (a! Int) (r! Int))
  (!
   (= (ens%lib!g_mixed. v! i! a! r!) (and
     (uInv 8 r!)
     (>= r! a!)
   ))
   :pattern ((ens%lib!g_mixed. v! i! a! r!))
   :qid internal_ens__lib!g_mixed._definition
   :skolemid skolem_internal_ens__lib!g_mixed._definition
)))

;; Function-Def lib::g_mixed
;; lib.rs:183:1: 183:51 (#0)
(push)
 (get-info :all-statistics)
 (declare-const r! Int)
 (declare-const v! alloc!vec.Vec<u8./alloc!alloc.Global.>.)
 (declare-const i! Int)
 (declare-const a! Int)
 (declare-const tmp%1 Poly)
 (declare-const tmp%2 Bool)
 (declare-const x@ Int)
 (declare-const y@ Int)
 (assert
  fuel_defaults
 )
 (assert
  (uInv SZ i!)
 )
 (assert
  (uInv 8 a!)
 )
 (assert
  (< i! (vstd!std_specs.vec.spec_vec_len.? $ (UINT 8) $ TYPE%alloc!alloc.Global. (Poly%alloc!vec.Vec<u8./alloc!alloc.Global.>.
     v!
 ))))
 (assert
  (< a! 100)
 )
 ;; precondition not satisfied
 (declare-const %%location_label%%0 Bool)
 ;; assertion failed
 (declare-const %%location_label%%1 Bool)
 ;; possible arithmetic underflow/overflow
 (declare-const %%location_label%%2 Bool)
 ;; precondition not satisfied
 (declare-const %%location_label%%3 Bool)
 ;; postcondition not satisfied
 (declare-const %%location_label%%4 Bool)
 (assert
  (not (and
    (=>
     %%location_label%%0
     (req%vstd!std_specs.vec.vec_index. $ (UINT 8) $ TYPE%alloc!alloc.Global. (Poly%alloc!vec.Vec<u8./alloc!alloc.Global.>.
       v!
      ) i!
    ))
    (=>
     (ens%vstd!std_specs.vec.vec_index. $ (UINT 8) $ TYPE%alloc!alloc.Global. (Poly%alloc!vec.Vec<u8./alloc!alloc.Global.>.
       v!
      ) i! tmp%1
     )
     (=>
      (= x@ (%I tmp%1))
      (=>
       (= tmp%2 (= x@ (%I (vstd!seq.Seq.index.? $ (UINT 8) (vstd!view.View.view.? $ (TYPE%alloc!vec.Vec.
             $ (UINT 8) $ TYPE%alloc!alloc.Global.
            ) (Poly%alloc!vec.Vec<u8./alloc!alloc.Global.>. v!)
           ) (I i!)
       ))))
       (and
        (=>
         %%location_label%%1
         tmp%2
        )
        (=>
         tmp%2
         (and
          (=>
           %%location_label%%2
           (uInv 8 (Add a! 1))
          )
          (=>
           (uInv 8 (Add a! 1))
           (=>
            (= y@ (uClip 8 (Add a! 1)))
            (and
             (=>
              %%location_label%%3
              (req%lib!local_callee. 3)
             )
             (=>
              (= r! y@)
              (=>
               %%location_label%%4
               (>= r! a!)
 ))))))))))))))
 (get-info :all-statistics)
 (get-info :version)
 (set-option :rlimit 30000000)
 (check-sat)
 (set-option :rlimit 0)
 (get-info :all-statistics)
(pop)
