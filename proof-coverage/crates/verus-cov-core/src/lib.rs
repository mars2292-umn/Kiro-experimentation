//! Solver and driver abstractions and the Core_Analyzer, written against a
//! `SolverSession` so they run with a mock solver and no Verus or Z3.

pub mod analyzer;
pub mod budget;
pub mod check_ids;
pub mod checks;
pub mod driver_api;
pub mod element_status;
pub mod external;
pub mod labeler;
pub mod obligation_status;
pub mod obligations;
pub mod replace;
pub mod shrink;
pub mod solver_api;
pub mod vacuity;
