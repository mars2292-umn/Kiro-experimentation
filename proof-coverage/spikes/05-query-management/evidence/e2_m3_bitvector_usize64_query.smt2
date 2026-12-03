
;; MODULE 'module m3'
;; qm.rs:115:9: 115:15 (#0)

;; query spun off because: bitvector

;; Function-Def qm::m3::split_queries
;; qm.rs:115:9: 115:15 (#0)

;; AIR prelude
(declare-sort %%Function%% 0)

(get-info :all-statistics)
(declare-const w! (_ BitVec 64))
(assert
 true
)
;; bitvector assertion not satisfied
(declare-const %%location_label%%0 Bool)
(assert
 (not (=>
   %%location_label%%0
   (bvule (bvlshr w! ((_ zero_extend 63) (_ bv1 1))) w!)
)))
(get-info :all-statistics)
(get-info :version)
(set-option :rlimit 30000000)
(check-sat)
(set-option :rlimit 0)
(get-info :all-statistics)
