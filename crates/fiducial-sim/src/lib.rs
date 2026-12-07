//! `fiducial-sim` — numerical simulation for the Fiducial platform.
//!
//! # Shape
//!
//! Simulation is just a pipeline: a declared initial state, a step function,
//! and a sequence of snapshots.  The same pipeline runs natively (with rayon
//! parallelism when the `parallel` feature is enabled) and in WASM
//! (single-threaded, `--no-default-features`).
//!
//! # The one real constraint
//!
//! `rayon` does not parallelise in WASM by default — it needs
//! `wasm-bindgen-rayon` plus COOP/COEP headers on the serving origin.
//! Single-threaded WASM is the platform default; a product can opt into
//! parallel WASM by enabling those headers and the `wasm-bindgen-rayon`
//! feature.  The `parallel` feature gate is the declaration; WASM targets
//! disable it.
//!
//! # Provided simulations
//!
//! | Module | What it models |
//! |---|---|
//! | [`rk4`] | General-purpose 4th-order Runge-Kutta ODE integrator |
//! | [`thermal`] | Single-node RC thermal model (junction temperature over time) |
//! | [`ode`] | Trait definition for ODE systems |

// fiducial-sim is a `std` crate (see STACK.md §crate-tree: "fiducial-sim/ std").
// It uses Vec, f64::ceil, and rayon — none of which are available in no_std.
// WASM compilation disables only the `parallel` feature (rayon), not `std`:
//   cargo check -p fiducial-sim --target wasm32-unknown-unknown --no-default-features --features std

pub mod ode;
pub mod rk4;
pub mod thermal;

// Re-export the most-used surface.
pub use ode::OdeSystem;
pub use rk4::{rk4_step, Integrator};
pub use thermal::{ThermalModel, ThermalSnapshot};

/// The README's examples, compiled and run as doctests.
///
/// A README is documentation, and documentation that is not executed drifts
/// from the code it describes. `#[cfg(doctest)]` means this item exists only
/// while doctests are collected, so the README is verified on every
/// `cargo test` without being rendered a second time on docs.rs.
#[cfg(doctest)]
#[doc = include_str!("../README.md")]
pub struct ReadmeDoctests;

/// A simulated board for firmware programs. Needs the `board` feature.
#[cfg(feature = "board")]
pub mod board;
