;; qm.rs:71:5: 71:31 (#0)
(push)
 (get-info :all-statistics)
 (declare-const x! Int)
 (declare-const tmp%1 Bool)
 (declare-const y@ Int)
 (assert
  fuel_defaults
 )
 (assert
  (> x! 1)
 )
 (assert
  (< x! 1000)
 )
 ;; assertion failed
 (declare-const %%location_label%%0 Bool)
 ;; postcondition not satisfied
 (declare-const %%location_label%%1 Bool)
 (assert
  (not (=>
    (= y@ (Add x! 1))
    (=>
     (= tmp%1 (> y@ x!))
     (and
      (=>
       %%location_label%%0
       tmp%1
      )
      (=>
       tmp%1
       (=>
        %%location_label%%1
        (> (qm!m1.double.? (I x!)) x!)
 )))))))
 (get-info :all-statistics)
 (get-info :version)
 (set-option :rlimit 30000000)
 (check-sat)
 (set-option :rlimit 0)
 (get-info :all-statistics)
(pop)
