//! Machine virtuelle `PBC v1` : exécute un tour d'un programme chargé (annexe B).
//!
//! Sans `std` (D-021) : la machine ne peut nommer ni horloge, ni source d'aléa, ni réseau. Tout ce qui vient du
//! monde passe par `Env`. La trace est un `Vec` de `alloc`.
#![no_std]
#![forbid(unsafe_code)]
#![deny(clippy::indexing_slicing, clippy::arithmetic_side_effects)]

extern crate alloc;

mod env;
mod machine;
mod report;

pub use env::{Env, run_with};
pub use machine::{ActCall, Machine, RandCall, SenseCall, Step};
pub use report::{ActKind, ActRecord, Action, Report};

/// Pile de données : 64 emplacements (B.1).
pub const STACK_SIZE: usize = 64;
/// Pile d'appels : 16 adresses de retour (B.1).
pub const CALL_DEPTH: usize = 16;
/// Mémoire d'un agent : 256 cellules, indices `0..=255` (B.1).
pub const MEM_SIZE: usize = 256;

/// La mémoire persistante d'un agent.
pub type Memory = [i64; MEM_SIZE];
