// SPDX-License-Identifier: Apache-2.0
//! SDK values are generated in OUT_DIR only for an opt-in developer build.
//! Native linking is the responsibility of the CMake game target.
use std::{collections::HashMap, env, fmt::Write, fs, path::PathBuf};
const VARIABLES: &str = include_str!("src/ngx/parameters.txt");

fn main() {
    println!("cargo:rerun-if-env-changed=DLSS_SDK");
    println!("cargo:rerun-if-changed=src/ngx/parameters.txt");
    if env::var_os("CARGO_FEATURE_NGX").is_none() {
        return;
    }
    let root =
        PathBuf::from(env::var_os("DLSS_SDK").expect("Set DLSS_SDK to the local SDK checkout"))
            .canonicalize()
            .unwrap();
    let os = if env::var_os("CARGO_CFG_WINDOWS").is_some() {
        "Windows_x86_64"
    } else {
        "Linux_x86_64"
    };
    let dir = root.join("lib").join(os);
    if env::var("HOST") == env::var("TARGET") {
        println!(
            "cargo:rustc-env=NGX_LIBRARY_DIR={}",
            dir.join("rel").display()
        );
    }
    if env::var_os("CARGO_CFG_WINDOWS").is_some() {
        // Only the hardware test links here. CMake links the game.
        println!(
            "cargo:rustc-link-search=native={}",
            dir.join("x64").display()
        );
    } else {
        println!("cargo:rustc-link-search=native={}", dir.display());
    }
    let mut identifiers = HashMap::new();
    let mut version = None;
    for name in ["nvsdk_ngx_defs.h", "nvsdk_ngx_defs_dlssd.h"] {
        let file = root.join("include").join(name);
        println!("cargo:rerun-if-changed={}", file.display());
        let header = fs::read_to_string(file).unwrap();
        for line in header.lines() {
            let mut tokens = line.split_whitespace();
            if tokens.next() != Some("#define") {
                continue;
            }
            let (Some(define), Some(val)) = (tokens.next(), tokens.next()) else {
                continue;
            };
            if define == "NVSDK_NGX_VERSION_API_MACRO" {
                version = Some(
                    u32::from_str_radix(val.trim_start_matches("0x"), 16).expect("NGX version"),
                );
            }
            if let (Some(key), Some(text)) = (
                define.strip_prefix("NVSDK_NGX_Parameter_"),
                val.strip_prefix('"').and_then(|s| s.strip_suffix('"')),
            ) {
                identifiers.insert(key.to_owned(), text.to_owned());
            }
        }
    }
    let mut rust = String::new();
    writeln!(rust, "pub const API_VERSION:u32={};", version.unwrap()).unwrap();
    let id = |key: &str| {
        identifiers
            .get(key)
            .unwrap_or_else(|| panic!("missing DLSS parameter {key}"))
    };
    for name in VARIABLES.split_whitespace() {
        writeln!(rust, "pub const {name}: &std::ffi::CStr=c{:?};", id(name)).unwrap();
    }
    for mode in ["DLSS", "RayReconstruction"] {
        writeln!(rust, "pub const {mode}_PRESETS:[&std::ffi::CStr;5]=[").unwrap();
        for quality in [
            "DLAA",
            "Quality",
            "Balanced",
            "Performance",
            "UltraPerformance",
        ] {
            writeln!(
                rust,
                "c{:?},",
                id(&format!("{mode}_Hint_Render_Preset_{quality}"))
            )
            .unwrap();
        }
        rust.push_str("];\n");
    }
    fs::write(
        PathBuf::from(env::var_os("OUT_DIR").unwrap()).join("ngx_keys.rs"),
        rust,
    )
    .unwrap();
}
