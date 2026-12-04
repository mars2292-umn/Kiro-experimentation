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
;; Function-Def lib::g_ensures
;; lib.rs:9:1: 9:30 (#0)
(push)
 (get-info :all-statistics)
 (declare-const r! Int)
 (declare-const x! Int)
 (assert
  fuel_defaults
 )
 (assert
  (uInv 8 x!)
 )
 ;; postcondition not satisfied
 (declare-const %%location_label%%0 Bool)
 (assert
  (not (=>
    (= r! x!)
    (=>
     %%location_label%%0
     (= r! x!)
 ))))
 (get-info :all-statistics)
 (get-info :version)
 (set-option :rlimit 30000000)
 (check-sat)
 (set-option :rlimit 0)
 (get-info :all-statistics)
(pop)
;; Function-Def lib::g_assert_proof
;; lib.rs:17:7: 17:32 (#0)
(push)
 (get-info :all-statistics)
 (declare-const x! Int)
 (declare-const tmp%1 Bool)
 (assert
  fuel_defaults
 )
 ;; assertion failed
 (declare-const %%location_label%%0 Bool)
 (assert
  (not (=>
    (= tmp%1 (> (Add x! 1) x!))
    (=>
     %%location_label%%0
     tmp%1
 ))))
 (get-info :all-statistics)
 (get-info :version)
 (set-option :rlimit 30000000)
 (check-sat)
 (set-option :rlimit 0)
 (get-info :all-statistics)
(pop)
;; Function-Def lib::g_assert_exec
;; lib.rs:21:1: 21:24 (#0)
(push)
 (get-info :all-statistics)
 (declare-const x! Int)
 (declare-const tmp%1 Bool)
 (assert
  fuel_defaults
 )
 (assert
  (uInv 8 x!)
 )
 ;; assertion failed
 (declare-const %%location_label%%0 Bool)
 (assert
  (not (=>
    (= tmp%1 (> (Add x! 1) x!))
    (=>
     %%location_label%%0
     tmp%1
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
;; Function-Def lib::g_callee_local
;; lib.rs:45:1: 45:20 (#0)
(push)
 (get-info :all-statistics)
 (declare-const no%param Int)
 (assert
  fuel_defaults
 )
 ;; precondition not satisfied
 (declare-const %%location_label%%0 Bool)
 (assert
  (not (=>
    %%location_label%%0
    (req%lib!local_callee. 3)
 )))
 (get-info :all-statistics)
 (get-info :version)
 (set-option :rlimit 30000000)
 (check-sat)
 (set-option :rlimit 0)
 (get-info :all-statistics)
(pop)
;; Function-Def lib::local_lemma
;; lib.rs:50:7: 50:29 (#0)
(push)
 (get-info :all-statistics)
 (declare-const x! Int)
 (assert
  fuel_defaults
 )
 (assert
  (> x! 0)
 )
 ;; requires not satisfied
 (declare-const %%location_label%%0 Bool)
 ;; postcondition not satisfied
 (declare-const %%location_label%%1 Bool)
 (assert
  (not (and
    (=>
     %%location_label%%0
     (> x! 0)
    )
    (=>
     (> (Mul x! x!) 0)
     (=>
      %%location_label%%1
      (> (Mul x! x!) 0)
 )))))
 (get-info :all-statistics)
 (get-info :version)
 (set-option :rlimit 30000000)
 (check-sat)
 (set-option :rlimit 0)
 (get-info :all-statistics)
(pop)
;; Function-Def lib::g_callee_local_lemma
;; lib.rs:62:7: 62:32 (#0)
(push)
 (get-info :all-statistics)
 (declare-const no%param Int)
 (assert
  fuel_defaults
 )
 ;; precondition not satisfied
 (declare-const %%location_label%%0 Bool)
 (assert
  (not (=>
    %%location_label%%0
    (req%lib!local_lemma. 5)
 )))
 (get-info :all-statistics)
 (get-info :version)
 (set-option :rlimit 30000000)
 (check-sat)
 (set-option :rlimit 0)
 (get-info :all-statistics)
(pop)
;; Function-Def lib::g_callee_vstd_vec
;; lib.rs:67:1: 67:38 (#0)
(push)
 (get-info :all-statistics)
 (declare-const v!@0 Poly)
 (declare-const tmp%1 Poly)
 (declare-const tmp%2 Poly)
 (declare-const tmp%3 Int)
 (declare-const tmp%4 Poly)
 (declare-const _x@ Int)
 (assert
  fuel_defaults
 )
 (assert
  (has_type v!@0 (MUTREF $ (TYPE%alloc!vec.Vec. $ (UINT 8) $ TYPE%alloc!alloc.Global.)))
 )
 (assert
  (> (vstd!std_specs.vec.spec_vec_len.? $ (UINT 8) $ TYPE%alloc!alloc.Global. (mut_ref_current%
     v!@0
    )
   ) 0
 ))
 (declare-const v!@1 Poly)
 ;; precondition not satisfied
 (declare-const %%location_label%%0 Bool)
 (assert
  (not (=>
    (has_type tmp%1 (MUTREF $ (TYPE%alloc!vec.Vec. $ (UINT 8) $ TYPE%alloc!alloc.Global.)))
    (=>
     (= (mut_ref_current% tmp%1) (mut_ref_current% v!@0))
     (=>
      (= tmp%2 tmp%1)
      (=>
       (= tmp%3 0)
       (=>
        (= v!@1 (mut_ref_update_current% v!@0 (mut_ref_future% tmp%1)))
        (=>
         (has_type v!@1 (MUTREF $ (TYPE%alloc!vec.Vec. $ (UINT 8) $ TYPE%alloc!alloc.Global.)))
         (=>
          (has_resolved $ (MUTREF $ (TYPE%alloc!vec.Vec. $ (UINT 8) $ TYPE%alloc!alloc.Global.))
           v!@1
          )
          (=>
           %%location_label%%0
           (req%alloc!vec.impl&%1.remove. $ (UINT 8) $ TYPE%alloc!alloc.Global. tmp%2 tmp%3)
 ))))))))))
 (get-info :all-statistics)
 (get-info :version)
 (set-option :rlimit 30000000)
 (check-sat)
 (set-option :rlimit 0)
 (get-info :all-statistics)
(pop)
;; Function-Def lib::g_callee_vstd_lemma
;; lib.rs:75:7: 75:37 (#0)
(push)
 (get-info :all-statistics)
 (declare-const x! Int)
 (assert
  fuel_defaults
 )
 ;; precondition not satisfied
 (declare-const %%location_label%%0 Bool)
 (assert
  (not (=>
    %%location_label%%0
    (req%vstd!arithmetic.div_mod.lemma_fundamental_div_mod. x! 7)
 )))
 (get-info :all-statistics)
 (get-info :version)
 (set-option :rlimit 30000000)
 (check-sat)
 (set-option :rlimit 0)
 (get-info :all-statistics)
(pop)
;; Function-Def lib::g_arith_add
;; lib.rs:80:1: 80:35 (#0)
(push)
 (get-info :all-statistics)
 (declare-const %return! Int)
 (declare-const a! Int)
 (declare-const b! Int)
 (assert
  fuel_defaults
 )
 (assert
  (uInv 8 a!)
 )
 (assert
  (uInv 8 b!)
 )
 (assert
  (< a! 100)
 )
 (assert
  (< b! 100)
 )
 ;; possible arithmetic underflow/overflow
 (declare-const %%location_label%%0 Bool)
 (assert
  (not (=>
    %%location_label%%0
    (uInv 8 (Add a! b!))
 )))
 (get-info :all-statistics)
 (get-info :version)
 (set-option :rlimit 30000000)
 (check-sat)
 (set-option :rlimit 0)
 (get-info :all-statistics)
(pop)
;; Function-Def lib::g_arith_sub
;; lib.rs:88:1: 88:35 (#0)
(push)
 (get-info :all-statistics)
 (declare-const %return! Int)
 (declare-const a! Int)
 (declare-const b! Int)
 (assert
  fuel_defaults
 )
 (assert
  (uInv 8 a!)
 )
 (assert
  (uInv 8 b!)
 )
 (assert
  (>= a! b!)
 )
 ;; possible arithmetic underflow/overflow
 (declare-const %%location_label%%0 Bool)
 (assert
  (not (=>
    %%location_label%%0
    (uInv 8 (Sub a! b!))
 )))
 (get-info :all-statistics)
 (get-info :version)
 (set-option :rlimit 30000000)
 (check-sat)
 (set-option :rlimit 0)
 (get-info :all-statistics)
(pop)
;; Function-Def lib::g_arith_mul
;; lib.rs:95:1: 95:28 (#0)
(push)
 (get-info :all-statistics)
 (declare-const %return! Int)
 (declare-const a! Int)
 (assert
  fuel_defaults
 )
 (assert
  (uInv 8 a!)
 )
 (assert
  (< a! 100)
 )
 ;; possible arithmetic underflow/overflow
 (declare-const %%location_label%%0 Bool)
 (assert
  (not (=>
    %%location_label%%0
    (uInv 8 (Mul a! 2))
 )))
 (get-info :all-statistics)
 (get-info :version)
 (set-option :rlimit 30000000)
 (check-sat)
 (set-option :rlimit 0)
 (get-info :all-statistics)
(pop)
;; Function-Def lib::g_arith_signed_sub
;; lib.rs:103:1: 103:42 (#0)
(push)
 (get-info :all-statistics)
 (declare-const %return! Int)
 (declare-const a! Int)
 (declare-const b! Int)
 (assert
  fuel_defaults
 )
 (assert
  (iInv 8 a!)
 )
 (assert
  (iInv 8 b!)
 )
 (assert
  (<= 0 a!)
 )
 (assert
  (<= 0 b!)
 )
 ;; possible arithmetic underflow/overflow
 (declare-const %%location_label%%0 Bool)
 (assert
  (not (=>
    %%location_label%%0
    (iInv 8 (Sub a! b!))
 )))
 (get-info :all-statistics)
 (get-info :version)
 (set-option :rlimit 30000000)
 (check-sat)
 (set-option :rlimit 0)
 (get-info :all-statistics)
(pop)
;; Function-Def lib::g_arith_div
;; lib.rs:112:1: 112:35 (#0)
(push)
 (get-info :all-statistics)
 (declare-const %return! Int)
 (declare-const a! Int)
 (declare-const b! Int)
 (assert
  fuel_defaults
 )
 (assert
  (uInv 8 a!)
 )
 (assert
  (uInv 8 b!)
 )
 (assert
  (not (= b! 0))
 )
 ;; possible division by zero
 (declare-const %%location_label%%0 Bool)
 (assert
  (not (=>
    %%location_label%%0
    (not (= b! 0))
 )))
 (get-info :all-statistics)
 (get-info :version)
 (set-option :rlimit 30000000)
 (check-sat)
 (set-option :rlimit 0)
 (get-info :all-statistics)
(pop)
;; Function-Def lib::g_arith_signed_div
;; lib.rs:119:1: 119:42 (#0)
(push)
 (get-info :all-statistics)
 (declare-const %return! Int)
 (declare-const a! Int)
 (declare-const b! Int)
 (assert
  fuel_defaults
 )
 (assert
  (iInv 8 a!)
 )
 (assert
  (iInv 8 b!)
 )
 (assert
  (> b! 0)
 )
 ;; possible overflow case for signed division: cannot prove that (lhs, rhs) != (i8::MIN, -1)
 (declare-const %%location_label%%0 Bool)
 ;; possible division by zero
 (declare-const %%location_label%%1 Bool)
 (assert
  (not (and
    (=>
     %%location_label%%0
     (or
      (not (= a! (iLo 8)))
      (not (= b! (- 1)))
    ))
    (=>
     (or
      (not (= a! (iLo 8)))
      (not (= b! (- 1)))
     )
     (=>
      %%location_label%%1
      (not (= b! 0))
 )))))
 (get-info :all-statistics)
 (get-info :version)
 (set-option :rlimit 30000000)
 (check-sat)
 (set-option :rlimit 0)
 (get-info :all-statistics)
(pop)
;; Function-Def lib::g_arith_shift
;; lib.rs:126:1: 126:40 (#0)
(push)
 (get-info :all-statistics)
 (declare-const %return! Int)
 (declare-const a! Int)
 (declare-const s! Int)
 (assert
  fuel_defaults
 )
 (assert
  (uInv 32 a!)
 )
 (assert
  (uInv 32 s!)
 )
 (assert
  (< s! 32)
 )
 ;; possible bit shift underflow/overflow
 (declare-const %%location_label%%0 Bool)
 (assert
  (not (=>
    %%location_label%%0
    (and
     (<= 0 s!)
     (< s! 32)
 ))))
 (get-info :all-statistics)
 (get-info :version)
 (set-option :rlimit 30000000)
 (check-sat)
 (set-option :rlimit 0)
 (get-info :all-statistics)
(pop)
;; Function-Def lib::g_bounds_vec
;; lib.rs:134:1: 134:45 (#0)
(push)
 (get-info :all-statistics)
 (declare-const %return! Int)
 (declare-const v! alloc!vec.Vec<u8./alloc!alloc.Global.>.)
 (declare-const i! Int)
 (declare-const tmp%1 Poly)
 (assert
  fuel_defaults
 )
 (assert
  (uInv SZ i!)
 )
 (assert
  (< i! (vstd!std_specs.vec.spec_vec_len.? $ (UINT 8) $ TYPE%alloc!alloc.Global. (Poly%alloc!vec.Vec<u8./alloc!alloc.Global.>.
     v!
 ))))
 ;; precondition not satisfied
 (declare-const %%location_label%%0 Bool)
 (assert
  (not (=>
    %%location_label%%0
    (req%vstd!std_specs.vec.vec_index. $ (UINT 8) $ TYPE%alloc!alloc.Global. (Poly%alloc!vec.Vec<u8./alloc!alloc.Global.>.
      v!
     ) i!
 ))))
 (get-info :all-statistics)
 (get-info :version)
 (set-option :rlimit 30000000)
 (check-sat)
 (set-option :rlimit 0)
 (get-info :all-statistics)
(pop)
;; Function-Def lib::g_bounds_slice
;; lib.rs:141:1: 141:44 (#0)
(push)
 (get-info :all-statistics)
 (declare-const %return! Int)
 (declare-const s! slice%<u8.>.)
 (declare-const i! Int)
 (declare-const tmp%1 Int)
 (assert
  fuel_defaults
 )
 (assert
  (uInv SZ i!)
 )
 (assert
  (< i! (vstd!slice.len%returns_clause_autospec.? $ (UINT 8) (Poly%slice%<u8.>. s!)))
 )
 ;; precondition not met: index in bounds for this access
 (declare-const %%location_label%%0 Bool)
 (assert
  (not (=>
    (= tmp%1 i!)
    (=>
     %%location_label%%0
     (and
      (<= 0 tmp%1)
      (< tmp%1 (vstd!slice.spec_slice_len.? $ (UINT 8) (Poly%slice%<u8.>. s!)))
 )))))
 (get-info :all-statistics)
 (get-info :version)
 (set-option :rlimit 30000000)
 (check-sat)
 (set-option :rlimit 0)
 (get-info :all-statistics)
(pop)
;; Function-Def lib::g_bounds_array
;; lib.rs:148:1: 148:47 (#0)
(push)
 (get-info :all-statistics)
 (declare-const %return! Int)
 (declare-const a! %%Function%%)
 (declare-const i! Int)
 (declare-const tmp%1 Int)
 (assert
  fuel_defaults
 )
 (assert
  (has_type (Poly%array%. a!) (ARRAY $ (UINT 8) $ (CONST_INT 4)))
 )
 (assert
  (uInv SZ i!)
 )
 (assert
  (< i! 4)
 )
 ;; precondition not met: index in bounds for this access
 (declare-const %%location_label%%0 Bool)
 (assert
  (not (=>
    (= tmp%1 i!)
    (=>
     %%location_label%%0
     (and
      (<= 0 tmp%1)
      (< tmp%1 (const_int (CONST_INT 4)))
 )))))
 (get-info :all-statistics)
 (get-info :version)
 (set-option :rlimit 30000000)
 (check-sat)
 (set-option :rlimit 0)
 (get-info :all-statistics)
(pop)
;; Function-Def lib::g_decreases_exec
;; lib.rs:156:1: 156:28 (#0)
(push)
 (get-info :all-statistics)
 (declare-const n! Int)
 (declare-const tmp%1 Int)
 (declare-const decrease%init0 Int)
 (assert
  fuel_defaults
 )
 (assert
  (uInv 64 n!)
 )
 (declare-const %%switch_label%%0 Bool)
 ;; possible arithmetic underflow/overflow
 (declare-const %%location_label%%0 Bool)
 ;; could not prove termination
 (declare-const %%location_label%%1 Bool)
 (assert
  (not (=>
    (= decrease%init0 n!)
    (or
     (and
      (=>
       (> n! 0)
       (and
        (=>
         %%location_label%%0
         (uInv 64 (Sub n! 1))
        )
        (=>
         (uInv 64 (Sub n! 1))
         (=>
          (= tmp%1 (uClip 64 (Sub n! 1)))
          (and
           (=>
            %%location_label%%1
            (check_decrease_height (I (let
               ((n!$0 tmp%1))
               n!$0
              )
             ) (I decrease%init0) false
           ))
           %%switch_label%%0
      )))))
      (=>
       (not (> n! 0))
       %%switch_label%%0
     ))
     (not %%switch_label%%0)
 ))))
 (get-info :all-statistics)
 (get-info :version)
 (set-option :rlimit 30000000)
 (check-sat)
 (set-option :rlimit 0)
 (get-info :all-statistics)
(pop)
;; Function-Def lib::g_decreases_proof
;; lib.rs:164:7: 164:35 (#0)
(push)
 (get-info :all-statistics)
 (declare-const n! Int)
 (declare-const tmp%1 Int)
 (declare-const decrease%init0 Int)
 (assert
  fuel_defaults
 )
 (assert
  (<= 0 n!)
 )
 (declare-const %%switch_label%%0 Bool)
 ;; could not prove termination
 (declare-const %%location_label%%0 Bool)
 (assert
  (not (=>
    (= decrease%init0 n!)
    (or
     (and
      (=>
       (> n! 0)
       (=>
        (= tmp%1 (nClip (Sub n! 1)))
        (and
         (=>
          %%location_label%%0
          (check_decrease_height (I (let
             ((n!$0 tmp%1))
             n!$0
            )
           ) (I decrease%init0) false
         ))
         %%switch_label%%0
      )))
      (=>
       (not (> n! 0))
       %%switch_label%%0
     ))
     (not %%switch_label%%0)
 ))))
 (get-info :all-statistics)
 (get-info :version)
 (set-option :rlimit 30000000)
 (check-sat)
 (set-option :rlimit 0)
 (get-info :all-statistics)
(pop)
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
;; Function-Def lib::g_ensures_two_exits
;; lib.rs:199:1: 199:40 (#0)
(push)
 (get-info :all-statistics)
 (declare-const r! Int)
 (declare-const x! Int)
 (assert
  fuel_defaults
 )
 (assert
  (uInv 8 x!)
 )
 (declare-const %%switch_label%%0 Bool)
 ;; postcondition not satisfied
 (declare-const %%location_label%%0 Bool)
 ;; postcondition not satisfied
 (declare-const %%location_label%%1 Bool)
 ;; postcondition not satisfied
 (declare-const %%location_label%%2 Bool)
 ;; postcondition not satisfied
 (declare-const %%location_label%%3 Bool)
 (assert
  (not (or
    (and
     (=>
      (> x! 10)
      (=>
       (= r! 0)
       (and
        (=>
         %%location_label%%0
         (<= r! x!)
        )
        (=>
         %%location_label%%1
         (or
          (= r! x!)
          (= r! 0)
     )))))
     (=>
      (not (> x! 10))
      %%switch_label%%0
    ))
    (and
     (not %%switch_label%%0)
     (=>
      (= r! x!)
      (and
       (=>
        %%location_label%%2
        (<= r! x!)
       )
       (=>
        %%location_label%%3
        (or
         (= r! x!)
         (= r! 0)
 ))))))))
 (get-info :all-statistics)
 (get-info :version)
 (set-option :rlimit 30000000)
 (check-sat)
 (set-option :rlimit 0)
 (get-info :all-statistics)
(pop)
;; Function-Def lib::g_loop_two_invariants
;; lib.rs:214:5: 214:16 (#12)
(push)
 (get-info :all-statistics)
 (declare-const n! Int)
 (declare-const decrease%init0%0 Int)
 (declare-const i@0 Int)
 (declare-const j@0 Int)
 (assert
  fuel_defaults
 )
 (assert
  (uInv 32 n!)
 )
 (assert
  (uInv 32 i@0)
 )
 (assert
  (uInv 32 j@0)
 )
 (declare-const i@1 Int)
 (declare-const j@1 Int)
 ;; possible arithmetic underflow/overflow
 (declare-const %%location_label%%0 Bool)
 ;; possible arithmetic underflow/overflow
 (declare-const %%location_label%%1 Bool)
 ;; invariant not satisfied at end of loop body
 (declare-const %%location_label%%2 Bool)
 ;; invariant not satisfied at end of loop body
 (declare-const %%location_label%%3 Bool)
 ;; decreases not satisfied at end of loop
 (declare-const %%location_label%%4 Bool)
 (assert
  (not (=>
    (<= i@0 n!)
    (=>
     (= j@0 i@0)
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
            (uInv 32 (Add j@0 1))
           )
           (=>
            (uInv 32 (Add j@0 1))
            (=>
             (= j@1 (uClip 32 (Add j@0 1)))
             (and
              (=>
               %%location_label%%2
               (<= i@1 n!)
              )
              (and
               (=>
                %%location_label%%3
                (= j@1 i@1)
               )
               (=>
                %%location_label%%4
                (check_decrease_height (I (Sub n! i@1)) (I decrease%init0%0) false)
 )))))))))))))))
 (get-info :all-statistics)
 (get-info :version)
 (set-option :rlimit 30000000)
 (check-sat)
 (set-option :rlimit 0)
 (get-info :all-statistics)
(pop)
;; Function-Def lib::g_loop_two_invariants
;; lib.rs:211:1: 211:33 (#0)
(push)
 (get-info :all-statistics)
 (declare-const n! Int)
 (declare-const decrease%init0%0 Int)
 (declare-const i@0 Int)
 (declare-const j@0 Int)
 (assert
  fuel_defaults
 )
 (assert
  (uInv 32 n!)
 )
 (declare-const i@1 Int)
 (declare-const j@1 Int)
 ;; invariant not satisfied before loop
 (declare-const %%location_label%%0 Bool)
 ;; invariant not satisfied before loop
 (declare-const %%location_label%%1 Bool)
 (assert
  (not (=>
    (= i@0 0)
    (=>
     (= j@0 0)
     (and
      (=>
       %%location_label%%0
       (<= i@0 n!)
      )
      (=>
       %%location_label%%1
       (= j@0 i@0)
 ))))))
 (get-info :all-statistics)
 (get-info :version)
 (set-option :rlimit 30000000)
 (check-sat)
 (set-option :rlimit 0)
 (get-info :all-statistics)
(pop)
;; Function-Def lib::g_loop_break
;; lib.rs:227:5: 227:9 (#0)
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
 (declare-const %%switch_label%%0 Bool)
 ;; loop invariant not satisfied
 (declare-const %%location_label%%0 Bool)
 ;; possible arithmetic underflow/overflow
 (declare-const %%location_label%%1 Bool)
 ;; invariant not satisfied at end of loop body
 (declare-const %%location_label%%2 Bool)
 ;; decreases not satisfied at end of loop
 (declare-const %%location_label%%3 Bool)
 (assert
  (not (=>
    (<= i@0 n!)
    (=>
     (= decrease%init0%0 (Sub n! i@0))
     (or
      (and
       (=>
        (= i@0 n!)
        (=>
         %%location_label%%0
         (= i@0 n!)
       ))
       (=>
        (not (= i@0 n!))
        %%switch_label%%0
      ))
      (and
       (not %%switch_label%%0)
       (and
        (=>
         %%location_label%%1
         (uInv 32 (Add i@0 1))
        )
        (=>
         (uInv 32 (Add i@0 1))
         (=>
          (= i@1 (uClip 32 (Add i@0 1)))
          (and
           (=>
            %%location_label%%2
            (<= i@1 n!)
           )
           (=>
            %%location_label%%3
            (check_decrease_height (I (Sub n! i@1)) (I decrease%init0%0) false)
 )))))))))))
 (get-info :all-statistics)
 (get-info :version)
 (set-option :rlimit 30000000)
 (check-sat)
 (set-option :rlimit 0)
 (get-info :all-statistics)
(pop)
;; Function-Def lib::g_loop_break
;; lib.rs:225:1: 225:24 (#0)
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
;; Function-Def lib::g_bounds_vec_mut
;; lib.rs:242:1: 242:47 (#0)
(push)
 (get-info :all-statistics)
 (declare-const v!@0 Poly)
 (declare-const i! Int)
 (declare-const tmp%1 Poly)
 (declare-const tmp%2 Poly)
 (declare-const tmp%3 Int)
 (declare-const tmp@0 Poly)
 (assert
  fuel_defaults
 )
 (assert
  (has_type v!@0 (MUTREF $ (TYPE%alloc!vec.Vec. $ (UINT 8) $ TYPE%alloc!alloc.Global.)))
 )
 (assert
  (uInv SZ i!)
 )
 (assert
  (< i! (vstd!std_specs.vec.spec_vec_len.? $ (UINT 8) $ TYPE%alloc!alloc.Global. (mut_ref_current%
     v!@0
 ))))
 (declare-const v!@1 Poly)
 (declare-const tmp@1 Poly)
 (declare-const tmp@2 Poly)
 ;; precondition not satisfied
 (declare-const %%location_label%%0 Bool)
 (assert
  (not (=>
    (= tmp%3 5)
    (=>
     (has_type tmp%1 (MUTREF $ (TYPE%alloc!vec.Vec. $ (UINT 8) $ TYPE%alloc!alloc.Global.)))
     (=>
      (= (mut_ref_current% tmp%1) (mut_ref_current% v!@0))
      (=>
       (= v!@1 (mut_ref_update_current% v!@0 (mut_ref_future% tmp%1)))
       (=>
        (has_type v!@1 (MUTREF $ (TYPE%alloc!vec.Vec. $ (UINT 8) $ TYPE%alloc!alloc.Global.)))
        (=>
         (has_resolved $ (MUTREF $ (TYPE%alloc!vec.Vec. $ (UINT 8) $ TYPE%alloc!alloc.Global.))
          v!@1
         )
         (=>
          %%location_label%%0
          (req%vstd!std_specs.vec.vec_index_mut. $ (UINT 8) $ TYPE%alloc!alloc.Global. tmp%1
           i!
 ))))))))))
 (get-info :all-statistics)
 (get-info :version)
 (set-option :rlimit 30000000)
 (check-sat)
 (set-option :rlimit 0)
 (get-info :all-statistics)
(pop)
;; Function-Def lib::g_bounds_slice_range
;; lib.rs:249:1: 249:43 (#0)
(push)
 (get-info :all-statistics)
 (declare-const %return! slice%<u8.>.)
 (declare-const s! slice%<u8.>.)
 (declare-const tmp%1 Poly)
 (declare-const tmp%2 Poly)
 (assert
  fuel_defaults
 )
 (assert
  (>= (vstd!slice.len%returns_clause_autospec.? $ (UINT 8) (Poly%slice%<u8.>. s!)) 3)
 )
 ;; precondition not satisfied
 (declare-const %%location_label%%0 Bool)
 (assert
  (not (=>
    (= tmp%2 (Poly%core!ops.range.Range. (core!ops.range.Range./Range (I 1) (I 3))))
    (=>
     %%location_label%%0
     (=>
      (not (closure_req (FNDEF%core!ops.index.Index.index. $slice (SLICE $ (UINT 8)) $ (TYPE%core!ops.range.Range.
          $ USIZE
         )
        ) (DST $) (TYPE%tuple%2. (REF $slice) (SLICE $ (UINT 8)) $ (TYPE%core!ops.range.Range.
          $ USIZE
         )
        ) (F fndef_singleton) (Poly%tuple%2. (tuple%2./tuple%2 (Poly%slice%<u8.>. s!) tmp%2))
      ))
      (req%core!ops.index.Index.index. $slice (SLICE $ (UINT 8)) $ (TYPE%core!ops.range.Range.
        $ USIZE
       ) (Poly%slice%<u8.>. s!) tmp%2
 ))))))
 (get-info :all-statistics)
 (get-info :version)
 (set-option :rlimit 30000000)
 (check-sat)
 (set-option :rlimit 0)
 (get-info :all-statistics)
(pop)
;; Function-Def lib::g_assert_by
;; lib.rs:257:7: 257:29 (#0)
(push)
 (get-info :all-statistics)
 (declare-const x! Int)
 (declare-const y@ Int)
 (assert
  fuel_defaults
 )
 (assert
  (> x! 0)
 )
 ;; precondition not satisfied
 (declare-const %%location_label%%0 Bool)
 ;; assertion failed
 (declare-const %%location_label%%1 Bool)
 ;; assertion failed
 (declare-const %%location_label%%2 Bool)
 (assert
  (not (and
    (and
     (=>
      %%location_label%%0
      (req%lib!local_lemma. x!)
     )
     (=>
      (ens%lib!local_lemma. x!)
      (=>
       %%location_label%%1
       (> (Mul x! x!) 0)
    )))
    (=>
     (> (Mul x! x!) 0)
     (=>
      (and
       (= (lib!g_decreases_spec.? (I (nClip y@))) 0)
       (> y@ x!)
      )
      (=>
       %%location_label%%2
       (> y@ 0)
 ))))))
 (get-info :all-statistics)
 (get-info :version)
 (set-option :rlimit 30000000)
 (check-sat)
 (set-option :rlimit 0)
 (get-info :all-statistics)
(pop)
