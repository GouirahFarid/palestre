//! Le corpus de cas de test : lire les cas (`corpus/FORMAT.md`), les rejouer contre une machine, comparer ; et en
//! fabriquer d'autres à partir d'une graine, puis les écrire au même format (D-020).
#![forbid(unsafe_code)]

mod case;
mod check;
mod fuzz;
pub mod toml;
mod write;

pub use case::{
    Answer, Call, Case, CaseError, ExecCase, Expectation, comparable, load_case, load_corpus,
};
pub use check::{
    Backend, BackendError, CaseFailure, Divergence, InProcess, Reason, Remote, Replay, check_case,
    compare,
};
pub use fuzz::{generate, minimize};
pub use write::write_case;
