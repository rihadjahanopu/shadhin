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
    if let Ok(lp) = env::var("LIBRARY_PATH") {
        for p in lp.split(':').filter(|s| !s.is_empty()) {
            dirs.push(PathBuf::from(p));
        }
    }
    let multiarch: &[&str] = match target_arch {
        "x86_64" => &["x86_64-linux-gnu"],
        "aarch64" => &["aarch64-linux-gnu"],
        "riscv64" => &["riscv64-linux-gnu"],
        _ => &[],
    };
    for arch in multiarch {
        dirs.push(PathBuf::from(format!("/usr/lib/{arch}")));
        dirs.push(PathBuf::from(format!("/lib/{arch}")));
    }
    for base in ["/usr/lib64", "/lib64", "/usr/lib", "/lib", "/usr/local/lib"] {
        dirs.push(PathBuf::from(base));
    }
    dirs
}

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-env-changed=LIBRARY_PATH");

    if env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("linux") {
        return;
    }

    let target_arch = env::var("CARGO_CFG_TARGET_ARCH").unwrap_or_else(|_| "x86_64".to_owned());
    let search_dirs = collect_search_dirs(&target_arch);

    let libs = [
        ("libxcb.so", &["libxcb.so.1", "libxcb.so"][..]),
        ("libxkbcommon.so", &["libxkbcommon.so.0", "libxkbcommon.so"][..]),
        (
            "libxkbcommon-x11.so",
            &["libxkbcommon-x11.so.0", "libxkbcommon-x11.so"][..],
        ),
    ];

    let Ok(out_dir) = env::var("OUT_DIR") else {
        return;
    };
    let shim_dir = Path::new(&out_dir).join("linux-shlib-shims");
    let mut used_shim = false;

    for (unversioned, runtime_names) in libs {
        if find_lib_file(&search_dirs, &[unversioned]).is_some() {
            continue;
        }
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
