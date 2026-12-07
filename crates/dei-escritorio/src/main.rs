// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! `dei-escritorio.exe` (T4.1): ventana propia sobre la pagina local. Solo existe en Windows.
#![cfg_attr(windows, windows_subsystem = "windows")]

#[cfg(windows)]
mod escritorio;

fn main() {
    #[cfg(windows)]
    escritorio::principal();
    #[cfg(not(windows))]
    eprintln!("dei-escritorio solo existe en Windows");
}
