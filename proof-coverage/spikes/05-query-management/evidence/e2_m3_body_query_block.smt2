;; qm.rs:106:5: 106:70 (#0)
(push)
 (get-info :all-statistics)
 (declare-const r! Int)
 (declare-const a! Int)
 (declare-const b! Int)
 (declare-const n! Int)
 (declare-const w! Int)
 (declare-const decrease%init0%0 Int)
 (declare-const i@0 Int)
 (assert
  fuel_defaults
 )
 (assert
  (uInv 32 a!)
 )
 (assert
  (uInv 32 b!)
 )
 (assert
  (uInv 64 n!)
 )
 (assert
  (uInv SZ w!)
 )
 (assert
  (< n! 100)
 )
 (declare-const i@1 Int)
 ;; requires not satisfied
 (declare-const %%location_label%%0 Bool)
 ;; requires not satisfied
 (declare-const %%location_label%%1 Bool)
 ;; requires not satisfied
 (declare-const %%location_label%%2 Bool)
 ;; assertion failed
 (declare-const %%location_label%%3 Bool)
 ;; assertion failed
 (declare-const %%location_label%%4 Bool)
 ;; invariant not satisfied before loop
 (declare-const %%location_label%%5 Bool)
 ;; postcondition not satisfied
 (declare-const %%location_label%%6 Bool)
 (assert
  (not (and
    (=>
     %%location_label%%0
     true
    )
    (=>
     (>= (Mul a! b!) 0)
     (and
      (=>
       %%location_label%%1
       true
      )
      (=>
       (<= (uClip 32 (bitshr (I a!) (I 1))) a!)
       (and
        (=>
         %%location_label%%2
         true
        )
        (=>
         (<= (uClip SZ (bitshr (I w!) (I 1))) w!)
         (and
          (=>
           %%location_label%%3
           true
          )
          (=>
           (= (qm!m3.sum_to.? (I 3)) 6)
           (and
            (=>
             (fuel_bool fuel%qm!m3.sum_to.)
             (=>
              (exists ((fuel% Fuel)) (= fuel_nat%qm!m3.sum_to. (succ fuel%)))
              (=>
               %%location_label%%4
               (= (qm!m3.sum_to.? (I 1)) 1)
            )))
            (=>
             (= (qm!m3.sum_to.? (I 1)) 1)
             (=>
              (= i@0 0)
              (and
               (=>
                %%location_label%%5
                (<= i@0 n!)
               )
               (=>
                (uInv 64 i@1)
                (=>
                 (<= i@1 n!)
                 (=>
                  (not (< i@1 n!))
                  (=>
                   (= r! i@1)
                   (=>
                    %%location_label%%6
                    (= r! n!)
 )))))))))))))))))))
 (get-info :all-statistics)
 (get-info :version)
 (set-option :rlimit 30000000)
 (check-sat)
 (set-option :rlimit 0)
 (get-info :all-statistics)
(pop)
