//! Embeds the brand icon, manifest, and `VS_VERSION_INFO` into `messenger-desktop.exe`.
//! Uses `windres` (MinGW-w64) or `rc.exe` (MSVC) with zero external build dependencies.

use std::env;
use std::fs;
use std::path::PathBuf;
use std::process::Command;

fn main() {
    let target_os = env::var("CARGO_CFG_TARGET_OS").unwrap_or_default();
    if target_os != "windows" {
        return;
    }

    let manifest_dir = match env::var("CARGO_MANIFEST_DIR") {
        Ok(v) => PathBuf::from(v),
        Err(err) => {
            println!("cargo:warning=CARGO_MANIFEST_DIR missing: {err}");
            return;
        }
    };
    let out_dir = match env::var("OUT_DIR") {
        Ok(v) => PathBuf::from(v),
        Err(err) => {
            println!("cargo:warning=OUT_DIR missing: {err}");
            return;
        }
    };

    let assets_dir = manifest_dir.join("assets").join("icons");
    let rc_template_path = assets_dir.join("app.rc");
    let ico_path = assets_dir.join("app.ico");
    let manifest_path = assets_dir.join("app.manifest");

    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed={}", rc_template_path.display());
    println!("cargo:rerun-if-changed={}", ico_path.display());
    println!("cargo:rerun-if-changed={}", manifest_path.display());

    let ver_major = env::var("CARGO_PKG_VERSION_MAJOR").unwrap_or_else(|_| "0".to_owned());
    let ver_minor = env::var("CARGO_PKG_VERSION_MINOR").unwrap_or_else(|_| "1".to_owned());
    let ver_patch = env::var("CARGO_PKG_VERSION_PATCH").unwrap_or_else(|_| "0".to_owned());
    let ver_str = env::var("CARGO_PKG_VERSION").unwrap_or_else(|_| "0.1.0".to_owned());

    let Ok(template) = fs::read_to_string(&rc_template_path) else {
        println!(
            "cargo:warning=Failed to read Windows RC template: {}",
            rc_template_path.display()
        );
        return;
    };
    let rendered = template
        .replace("@VER_MAJOR@", &ver_major)
        .replace("@VER_MINOR@", &ver_minor)
        .replace("@VER_PATCH@", &ver_patch)
        .replace("@VER_STR@", &ver_str);

    let gen_rc = out_dir.join("messenger_desktop.rc");
    if let Err(err) = fs::write(&gen_rc, rendered) {
        println!("cargo:warning=Failed to write generated RC file: {err}");
        return;
    }

    compile_rc("messenger-desktop", &assets_dir, &gen_rc, &out_dir);
}

fn compile_rc(
    bin_name: &str,
    include_dir: &std::path::Path,
    rc_path: &std::path::Path,
    out_dir: &std::path::Path,
) {
    let target_env = env::var("CARGO_CFG_TARGET_ENV").unwrap_or_default();
    if target_env == "gnu" {
        let windres = env::var("WINDRES").unwrap_or_else(|_| "windres".to_owned());
        let out_obj = out_dir.join(format!("{bin_name}_res.o"));
        let status = Command::new(&windres)
            .arg("-c")
            .arg("65001")
            .arg("-I")
            .arg(include_dir)
            .arg("-i")
            .arg(rc_path)
            .arg("-o")
            .arg(&out_obj)
            .arg("-O")
            .arg("coff")
            .status();
        match status {
            Ok(s) if s.success() => {
                println!("cargo:rustc-link-arg-bin={bin_name}={}", out_obj.display());
            }
            Ok(s) => {
                println!("cargo:warning={windres} failed with exit status {s}; skipping resources");
            }
            Err(err) => {
                println!("cargo:warning=Could not run {windres}: {err}; skipping resources");
            }
        }
    } else if target_env == "msvc" {
        let out_res = out_dir.join(format!("{bin_name}.res"));
        let rc_exe = env::var("RC").unwrap_or_else(|_| "rc.exe".to_owned());
        let status = Command::new(&rc_exe)
            .arg("/nologo")
            .arg("/c")
            .arg("65001")
            .arg("/DINCLUDE_APP_MANIFEST")
            .arg(format!("/i{}", include_dir.display()))
            .arg(format!("/fo{}", out_res.display()))
            .arg(rc_path)
            .status();
        match status {
            Ok(s) if s.success() => {
                println!("cargo:rustc-link-arg-bin={bin_name}={}", out_res.display());
            }
            Ok(s) => {
                println!("cargo:warning={rc_exe} failed with exit status {s}; skipping resources");
            }
            Err(err) => {
                println!("cargo:warning=Could not run {rc_exe}: {err}; skipping resources");
            }
        }
    }
}
