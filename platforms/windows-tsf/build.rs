use std::env;
use std::path::PathBuf;
use std::process::Command;

fn main() {
    println!("cargo:rerun-if-changed=res/bangla_tsf.rc");
    println!("cargo:rerun-if-changed=res/shadhin.ico");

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
    let target_env = env::var("CARGO_CFG_TARGET_ENV").unwrap_or_default();

    if target_env == "msvc" {
        let res_out = out_dir.join("bangla_tsf.res");
        let status = Command::new("rc.exe")
            .arg("/fo")
            .arg(&res_out)
            .arg(&rc_file)
            .status();
        if let Ok(st) = status {
            if st.success() {
                println!("cargo:rustc-link-arg-cdylib={}", res_out.display());
            }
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
