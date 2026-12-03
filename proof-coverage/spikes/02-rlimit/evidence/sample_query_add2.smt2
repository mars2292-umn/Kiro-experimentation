;; Spike 2 sample: query of basic::add2 from verus/basic/root.smt2
;; Prelude and module context omitted. Verus limit for this query: 30000000
;; ---- unlabeled (as logged; Verus brackets the check-sat with get-info)
(push)
 (declare-const r! Int)
 (declare-const x! Int)
 (declare-const tmp%1 Bool)
 (declare-const y@ Int)
 (assert fuel_defaults)
 (assert (uInv 32 x!))
 (assert (< x! 100))
 (declare-const %%location_label%%0 Bool)
 (declare-const %%location_label%%1 Bool)
 (declare-const %%location_label%%2 Bool)
 (declare-const %%location_label%%3 Bool)
 (assert
  (not
   (and
    (=> %%location_label%%0 (req%basic!add1. x!))
    (=>
     (ens%basic!add1. x! y@)
     (=>
      (= tmp%1 (< y@ 200))
      (and
       (=> %%location_label%%1 tmp%1)
       (=>
        tmp%1
        (and
         (=> %%location_label%%2 (uInv 32 (Add y@ 1)))
         (=>
          (uInv 32 (Add y@ 1))
          (=> (= r! (uClip 32 (Add y@ 1))) (=> %%location_label%%3 (= r! (Add x! 2)))))))))))))
 (set-option :rlimit 30000000)
 (check-sat)
 (set-option :rlimit 0)
(pop)
;; ---- labeled: 30 global labels (crate axioms/specs before this query) and 8 query labels
;; (set-option :produce-unsat-cores true) is the session's first command
(push)
 (declare-const cov!h9 Bool)
 (declare-const cov!h10 Bool)
 (declare-const cov!h11 Bool)
 (declare-const cov!h12 Bool)
 (declare-const cov!h13 Bool)
 (declare-const cov!h14 Bool)
 (declare-const cov!h15 Bool)
 (declare-const cov!h16 Bool)
 (declare-const r! Int)
 (declare-const x! Int)
 (declare-const tmp%1 Bool)
 (declare-const y@ Int)
 (assert (=> cov!h9 fuel_defaults))
 (assert (=> cov!h10 (uInv 32 x!)))
 (assert (=> cov!h11 (< x! 100)))
 (declare-const %%location_label%%0 Bool)
 (declare-const %%location_label%%1 Bool)
 (declare-const %%location_label%%2 Bool)
 (declare-const %%location_label%%3 Bool)
 (assert
  (not
   (and
    (=> %%location_label%%0 (req%basic!add1. x!))
    (=>
     (=> cov!h12 (ens%basic!add1. x! y@))
     (=>
      (=> cov!h13 (= tmp%1 (< y@ 200)))
      (and
       (=> %%location_label%%1 tmp%1)
       (=>
        (=> cov!h14 tmp%1)
        (and
         (=> %%location_label%%2 (uInv 32 (Add y@ 1)))
         (=>
          (=> cov!h15 (uInv 32 (Add y@ 1)))
          (=> (=> cov!h16 (= r! (uClip 32 (Add y@ 1)))) (=> %%location_label%%3 (= r! (Add x! 2)))))))))))))
 (push)
 (set-option :rlimit 30000000)
 (get-info :all-statistics)   ; rlimit-count c0
 (check-sat-assuming (cov!g1 cov!g2 cov!g3 cov!g4 cov!g5 cov!g6 cov!g7 cov!g8 cov!g9 cov!g10 cov!g11 cov!g12 cov!g13 cov!g14 cov!g15 cov!g16 cov!g17 cov!g18 cov!g19 cov!g20 cov!g21 cov!g22 cov!g23 cov!g24 cov!g25 cov!g26 cov!g27 cov!g28 cov!g29 cov!g30 cov!h9 cov!h10 cov!h11 cov!h12 cov!h13 cov!h14 cov!h15 cov!h16))
 (get-info :all-statistics)   ; rlimit-count c1; consumption = c1 - c0
 (get-unsat-core)
 (set-option :rlimit 0)
 (pop)
(pop)
