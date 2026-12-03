;; Function-Def lib::early
;; crate/src/lib.rs:75:1: 75:36 (#0)
(push)
 (get-info :all-statistics)
 (declare-const r! Int)
 (declare-const a! Int)
 (declare-const b! Int)
 (declare-const tmp%1 Bool)
 (declare-const tmp%2 Bool)
 (declare-const c@ Int)
 (declare-const unused@ Int)
 (declare-const d@ Int)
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
  (< a! 100)
 )
 (assert
  (< b! 100)
 )
 (declare-const %%switch_label%%0 Bool)
 ;; postcondition not satisfied
 (declare-const %%location_label%%0 Bool)
 ;; possible arithmetic underflow/overflow
 (declare-const %%location_label%%1 Bool)
 ;; assertion failed
 (declare-const %%location_label%%2 Bool)
 ;; assertion failed
 (declare-const %%location_label%%3 Bool)
 ;; postcondition not satisfied
 (declare-const %%location_label%%4 Bool)
 (assert
  (not (or
    (and
     (=>
      (> a! b!)
      (=>
       (= r! a!)
       (=>
        %%location_label%%0
        (>= r! a!)
     )))
     (=>
      (not (> a! b!))
      %%switch_label%%0
    ))
    (and
     (not %%switch_label%%0)
     (and
      (=>
       %%location_label%%1
       (uInv 32 (Add a! b!))
      )
      (=>
       (uInv 32 (Add a! b!))
       (=>
        (= c@ (uClip 32 (Add a! b!)))
        (=>
         (= tmp%1 (> (Add c@ 1) c@))
         (and
          (=>
           %%location_label%%2
           tmp%1
          )
          (=>
           tmp%1
           (=>
            (= unused@ b!)
            (=>
             (= d@ (let
               ((t$ c@))
               t$
             ))
             (=>
              (= tmp%2 (> (Add d@ 2) d@))
              (and
               (=>
                %%location_label%%3
                tmp%2
               )
               (=>
                tmp%2
                (=>
                 (= r! (ite
                   (= d@ 0)
                   0
                   d@
                 ))
                 (=>
                  %%location_label%%4
                  (>= r! a!)
 )))))))))))))))))
 (get-info :all-statistics)
 (get-info :version)
 (set-option :rlimit 30000000)
 (check-sat)
 (set-option :rlimit 0)
 (get-info :all-statistics)
(pop)
