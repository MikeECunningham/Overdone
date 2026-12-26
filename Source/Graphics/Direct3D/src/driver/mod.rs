// SPDX-License-Identifier: Apache-2.0
#[cfg(windows)]
mod adapter;
#[cfg(windows)]
pub mod api;
#[cfg(windows)]
mod d11;
#[cfg(windows)]
mod d12;
#[cfg(windows)]
mod formats;
#[cfg(windows)]
mod fxc;
#[cfg(windows)]
mod gl;
#[cfg(windows)]
mod images;
#[cfg(windows)]
mod scene;
#[cfg(windows)]
mod screen;
pub mod shader;
#[cfg(any(windows, test))]
mod startup;
#[cfg(all(test, windows))]
pub(crate) mod tests;
#[cfg(windows)]
mod types;
#[cfg(windows)]
pub mod upscale;
