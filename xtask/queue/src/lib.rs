//! The turn heavy jobs take ([`turn`]) and running any command in one ([`queue`]). xtask
//! uses both; `cargo queue` (`main.rs`) is `queue` without compiling xtask first.

pub mod queue;
pub mod turn;
