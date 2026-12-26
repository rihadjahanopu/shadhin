use std::env;
use std::fs;
use std::path::{Path, PathBuf};

fn find_lib_file(dirs: &[PathBuf], names: &[&str]) -> Option<PathBuf> {
    for dir in dirs {
        for name in names {
            let candidate = dir.join(name);
            if candidate.exists() {
                return Some(candidate);
            }
        }
    }
    None
}

fn collect_search_dirs(target_arch: &str) -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    for var in ["LIBRARY_PATH", "LD_LIBRARY_PATH"] {
        if let Ok(lp) = env::var(var) {
            for p in lp.split(':').filter(|s| !s.is_empty()) {
                dirs.push(PathBuf::from(p));
            }
        }
    }
    if let Ok(out) = std::process::Command::new("pkg-config")
        .args(["--variable=libdir", "xcb"])
        .output()
        && out.status.success()
    {
        let libdir = String::from_utf8_lossy(&out.stdout).trim().to_owned();
        if !libdir.is_empty() {
            dirs.push(PathBuf::from(libdir));
        }
    }
    let multiarch: &[&str] = match target_arch {
        "x86_64" => &["x86_64-linux-gnu", "x86_64-linux-musl"],
        "aarch64" => &["aarch64-linux-gnu", "aarch64-linux-musl"],
        "riscv64" => &["riscv64-linux-gnu", "riscv64-linux-musl"],
        _ => &[],
    };
    for arch in multiarch {
        dirs.push(PathBuf::from(format!("/usr/lib/{arch}")));
        dirs.push(PathBuf::from(format!("/lib/{arch}")));
    }
    for base in [
        "/usr/lib64",
        "/lib64",
        "/usr/lib",
        "/lib",
        "/usr/local/lib64",
        "/usr/local/lib",
        "/run/current-system/sw/lib",
    ] {
        dirs.push(PathBuf::from(base));
    }
    dirs
}

fn find_windows_rc_exe() -> Option<PathBuf> {
    if std::process::Command::new("rc.exe")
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

fn embed_windows_icon() {
    println!("cargo:rerun-if-changed=res/shadhin.rc");
    println!("cargo:rerun-if-changed=../windows-tsf/res/shadhin.ico");

    let Ok(manifest_dir) = env::var("CARGO_MANIFEST_DIR") else {
        return;
    };
    let Ok(out_dir) = env::var("OUT_DIR") else {
        return;
    };
    let rc_file = PathBuf::from(manifest_dir).join("res").join("shadhin.rc");
    let target_env = env::var("CARGO_CFG_TARGET_ENV").unwrap_or_default();

    if target_env == "msvc" {
        let res_out = PathBuf::from(out_dir).join("shadhin.res");
        let rc_tool = find_windows_rc_exe().unwrap_or_else(|| PathBuf::from("rc.exe"));
        match std::process::Command::new(rc_tool)
            .arg("/fo")
            .arg(&res_out)
            .arg(&rc_file)
            .status()
        {
            Ok(st) if st.success() => {
                println!("cargo:rustc-link-arg-bin=shadhin={}", res_out.display());
            }
            Ok(_) => println!("cargo:warning=rc.exe failed to compile shadhin.rc"),
            Err(_) => {
                println!("cargo:warning=rc.exe not found; PE icon resource ID 1 was not embedded")
            }
        }
    } else if target_env == "gnu" {
        let obj_out = PathBuf::from(out_dir).join("shadhin_res.o");
        for tool in ["x86_64-w64-mingw32-windres", "windres"] {
            if let Ok(st) = std::process::Command::new(tool)
                .arg(&rc_file)
                .arg("-O")
                .arg("coff")
                .arg("-o")
                .arg(&obj_out)
                .status()
                && st.success()
            {
                println!("cargo:rustc-link-arg-bin=shadhin={}", obj_out.display());
                break;
            }
        }
    }
}

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-env-changed=LIBRARY_PATH");

    let target_os = env::var("CARGO_CFG_TARGET_OS").unwrap_or_default();
    if target_os == "windows" {
        embed_windows_icon();
        return;
    }
    if target_os != "linux" {
        return;
    }

    let target_arch = env::var("CARGO_CFG_TARGET_ARCH").unwrap_or_else(|_| "x86_64".to_owned());
    let search_dirs = collect_search_dirs(&target_arch);

    let libs = [
        ("libxcb.so", &["libxcb.so.1", "libxcb.so"][..]),
        (
            "libxkbcommon.so",
            &["libxkbcommon.so.0", "libxkbcommon.so"][..],
        ),
        (
            "libxkbcommon-x11.so",
            &["libxkbcommon-x11.so.0", "libxkbcommon-x11.so"][..],
        ),
    ];

    let Ok(out_dir) = env::var("OUT_DIR") else {
        return;
    };
    let shim_dir = Path::new(&out_dir).join("linux-shlib-shims");
    #[cfg_attr(not(unix), allow(unused_mut))]
    let mut used_shim = false;

    for (unversioned, runtime_names) in libs {
        if find_lib_file(&search_dirs, &[unversioned]).is_some() {
            continue;
        }
        #[cfg_attr(not(unix), allow(unused_variables))]
        let Some(runtime_path) = find_lib_file(&search_dirs, runtime_names) else {
            continue;
        };
        if fs::create_dir_all(&shim_dir).is_ok() {
            let link_path = shim_dir.join(unversioned);
            if link_path.symlink_metadata().is_ok() {
                let _ = fs::remove_file(&link_path);
            }
            #[cfg(unix)]
            if std::os::unix::fs::symlink(&runtime_path, &link_path).is_ok() {
                used_shim = true;
            }
        }
    }

    if used_shim {
        println!("cargo:rustc-link-search=native={}", shim_dir.display());
    }
}
