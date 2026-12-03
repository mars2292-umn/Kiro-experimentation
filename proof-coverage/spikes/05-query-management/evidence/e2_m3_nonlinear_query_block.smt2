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
 ;; assertion failed
 (declare-const %%location_label%%0 Bool)
 (assert
  (not (=>
    %%location_label%%0
    (>= (Mul a! b!) 0)
 )))
 (get-info :all-statistics)
 (get-info :version)
 (set-option :rlimit 30000000)
 (check-sat)
 (set-option :rlimit 0)
 (get-info :all-statistics)
(pop)
