use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

fn find_windows_rc_exe() -> Option<PathBuf> {
    if Command::new("rc.exe")
        .arg("/?")
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status()
        .is_ok()
    {
        return Some(PathBuf::from("rc.exe"));
    }
    let sdk_arch = match env::var("CARGO_CFG_TARGET_ARCH").as_deref() {
        Ok("aarch64") => "arm64",
        Ok("x86") => "x86",
        _ => "x64",
    };
    let mut roots = Vec::new();
    if let Some(dir) = env::var_os("WindowsSdkDir") {
        roots.push(PathBuf::from(dir).join("bin"));
    }
    roots.push(PathBuf::from(r"C:\Program Files (x86)\Windows Kits\10\bin"));
    roots.push(PathBuf::from(r"C:\Program Files\Windows Kits\10\bin"));

    let mut candidates = Vec::new();
    for root in roots {
        let direct = root.join(sdk_arch).join("rc.exe");
        if direct.is_file() {
            candidates.push(direct);
        }
        if let Ok(entries) = fs::read_dir(&root) {
            for entry in entries.flatten() {
                let p = entry.path().join(sdk_arch).join("rc.exe");
                if p.is_file() {
                    candidates.push(p);
                }
            }
        }
    }
    candidates.sort();
    candidates.pop()
}

fn main() {
    println!("cargo:rerun-if-changed=res/bangla_tsf.rc");
    println!("cargo:rerun-if-changed=res/shadhin.ico");
    println!("cargo:rerun-if-changed=res/bangla_windows_tsf.def");

    if env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }

    let manifest_dir = match env::var("CARGO_MANIFEST_DIR") {
        Ok(dir) => PathBuf::from(dir),
        Err(_) => return,
    };
    let out_dir = match env::var("OUT_DIR") {
        Ok(dir) => PathBuf::from(dir),
        Err(_) => return,
    };

    let rc_file = manifest_dir.join("res").join("bangla_tsf.rc");
    let def_file = manifest_dir.join("res").join("bangla_windows_tsf.def");
    let target_env = env::var("CARGO_CFG_TARGET_ENV").unwrap_or_default();

    if target_env == "msvc" {
        if def_file.is_file() {
            println!("cargo:rustc-link-arg-cdylib=/DEF:{}", def_file.display());
        }
        let res_out = out_dir.join("bangla_tsf.res");
        let rc_tool = find_windows_rc_exe().unwrap_or_else(|| Path::new("rc.exe").to_path_buf());
        let status = Command::new(rc_tool)
            .arg("/fo")
            .arg(&res_out)
            .arg(&rc_file)
            .status();
        if let Ok(st) = status {
            if st.success() {
                println!("cargo:rustc-link-arg-cdylib={}", res_out.display());
            } else {
                println!("cargo:warning=rc.exe failed to compile bangla_tsf.rc");
            }
        } else {
            println!("cargo:warning=rc.exe not found; PE icon resource ID 1 was not embedded");
        }
    } else if target_env == "gnu" {
        let obj_out = out_dir.join("bangla_tsf_res.o");
        for tool in ["x86_64-w64-mingw32-windres", "windres"] {
            if let Ok(st) = Command::new(tool)
                .arg(&rc_file)
                .arg("-O")
                .arg("coff")
                .arg("-o")
                .arg(&obj_out)
                .status()
            {
                if st.success() {
                    println!("cargo:rustc-link-arg-cdylib={}", obj_out.display());
                    break;
                }
            }
        }
    }
}
