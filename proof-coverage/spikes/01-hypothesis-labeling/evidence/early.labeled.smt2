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
 (declare-const cov%143 Bool)
 (declare-const cov%147 Bool)
 (declare-const cov%228 Bool)
 (declare-const cov%170 Bool)
 (declare-const cov%166 Bool)
 (declare-const cov%177 Bool)
 (declare-const cov%191 Bool)
 (declare-const cov%188 Bool)
 (declare-const cov%186 Bool)
 (declare-const cov%194 Bool)
 (declare-const cov%202 Bool)
 (declare-const cov%199 Bool)
 (declare-const cov%197 Bool)
 (declare-const cov%216 Bool)
 (declare-const cov%213 Bool)
 (declare-const cov%211 Bool)
 (declare-const cov%221 Bool)
 (declare-const cov%226 Bool)
 (assert
  (uInv 32 a!)
 )
 (assert
  (uInv 32 b!)
 )
 (assert
  (=>
   cov%143
   (< a! 100)
 ))
 (assert
  (=>
   cov%147
   (< b! 100)
 ))
 (declare-const %%switch_label%%0 Bool)
 ;; cov-guarded: cov%143=1 cov%147=1 cov%170=3 cov%166=2 cov%177=2 cov%186=2 cov%194=1 cov%202=1 cov%197=1 cov%199=1 cov%211=2 cov%228=1 cov%221=1 cov%226=1
 ;; cov-unguarded-count: 3
 ;; cov-combined-count: 2
 ;; cov-assume-false-count: 1
 ;; cov-unguarded: axiom Var("fuel_defaults")
 ;; cov-unguarded: axiom Apply("uInv", [Const(32), Var("a!")])
 ;; cov-unguarded: axiom Apply("uInv", [Const(32), Var("b!")])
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
      (=>
       cov%170
       (> a! b!)
      )
      (=>
       (=>
        cov%166
        (= r! a!)
       )
       (=>
        %%location_label%%0
        (>= r! a!)
     )))
     (=>
      (=>
       cov%170
       (not (> a! b!))
      )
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
       (=>
        cov%177
        (uInv 32 (Add a! b!))
       )
       (=>
        (=>
         cov%177
         (= c@ (uClip 32 (Add a! b!)))
        )
        (=>
         (=>
          cov%186
          (= tmp%1 (> (Add c@ 1) c@))
         )
         (and
          (=>
           %%location_label%%2
           tmp%1
          )
          (=>
           (=>
            cov%186
            tmp%1
           )
           (=>
            (=>
             cov%194
             (= unused@ b!)
            )
            (=>
             (=>
              (and
               cov%202
               cov%197
               cov%199
              )
              (= d@ (let
                ((t$ c@))
                t$
             )))
             (=>
              (=>
               cov%211
               (= tmp%2 (> (Add d@ 2) d@))
              )
              (and
               (=>
                %%location_label%%3
                tmp%2
               )
               (=>
                (=>
                 cov%211
                 tmp%2
                )
                (=>
                 (=>
                  (and
                   cov%228
                   cov%221
                   cov%226
                  )
                  (= r! (ite
                    (= d@ 0)
                    0
                    d@
                 )))
                 (=>
                  %%location_label%%4
                  (>= r! a!)
 )))))))))))))))))
 (get-info :all-statistics)
 (get-info :version)
 (set-option :rlimit 30000000)
 (check-sat-assuming (cov%40 cov%45 cov%62 cov%98 cov%154 cov%143 cov%147 cov%228 cov%170
   cov%166 cov%177 cov%191 cov%188 cov%186 cov%194 cov%202 cov%199 cov%197 cov%216 cov%213
   cov%211 cov%221 cov%226
 ))
 (set-option :rlimit 0)
 (get-unsat-core)
 ;; cov-core: (cov%197 cov%199 cov%211 cov%166 cov%143 cov%147 cov%202 cov%228 cov%170 cov%186 cov%177 cov%221 cov%226)
 (get-info :all-statistics)
(pop)
