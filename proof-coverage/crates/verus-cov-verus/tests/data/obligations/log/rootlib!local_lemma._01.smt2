;; Function-Def lib::local_lemma
;; lib.rs:56:5: 56:11 (#0)
(push)
 (get-info :all-statistics)
 (declare-const x! Int)
 (assert
  fuel_defaults
 )
 ;; assertion failed
 (declare-const %%location_label%%0 Bool)
 (assert
  (not (=>
    (> x! 0)
    (=>
     %%location_label%%0
     (> (Mul x! x!) 0)
 ))))
 (get-info :all-statistics)
 (get-info :version)
 (set-option :rlimit 30000000)
 (check-sat)
 (set-option :rlimit 0)
 (get-info :all-statistics)
(pop)
