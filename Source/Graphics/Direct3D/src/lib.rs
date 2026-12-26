// SPDX-License-Identifier: Apache-2.0
#[cfg(feature = "ngx")]
mod bridge;
#[cfg(feature = "d3d")]
pub mod driver;
#[cfg(feature = "ngx")]
mod ngx;
#[cfg(feature = "ngx")]
const PROJECT: &std::ffi::CStr = c"6d1f3a92-5c4e-4b8a-9e07-2f6b8c1d4a53";
#[cfg(feature = "ngx")]
const ENGINE: &std::ffi::CStr = c"0.40";
// Ship one Rust runtime in the native Windows game.
#[path = "../../../MapGen/ffi.rs"]
mod mapgen;
