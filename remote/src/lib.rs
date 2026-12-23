//! Marigold's remote mode: a guest works in the sessions the owner shares. DESIGN.md says how it is put together.
#[cfg(unix)]
pub mod ctl;
pub mod door;
pub mod guest;
#[cfg(unix)]
pub mod keep;
#[cfg(unix)]
pub mod owner;
#[cfg(unix)]
pub mod pages;
#[cfg(unix)]
pub mod rights;
#[cfg(unix)]
pub mod run;
#[cfg(unix)]
pub mod show;
pub mod can;
pub mod frames;
#[cfg(target_os = "linux")]
pub mod help;
pub mod lend;
pub mod wire;
