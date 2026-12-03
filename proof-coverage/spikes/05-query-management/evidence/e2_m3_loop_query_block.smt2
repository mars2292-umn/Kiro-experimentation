;; qm.rs:124:9: 124:20 (#10)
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
  (uInv 64 i@0)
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
        (uInv 64 (Add i@0 1))
       )
       (=>
        (uInv 64 (Add i@0 1))
        (=>
         (= i@1 (uClip 64 (Add i@0 1)))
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
