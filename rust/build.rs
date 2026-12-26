use std::{env, fs, path::PathBuf, process::Command};
fn main() {
    let kits = PathBuf::from(env::var_os("ProgramFiles(x86)").unwrap()).join("Windows Kits/10/bin");
    let rc = fs::read_dir(kits)
        .unwrap()
        .flatten()
        .map(|d| d.path().join("x64/rc.exe"))
        .filter(|p| p.is_file())
        .max()
        .expect("Install Windows SDK");
    let out = PathBuf::from(env::var_os("OUT_DIR").unwrap()).join("lite.res");
    println!("cargo:rerun-if-changed=lite.rc");
    println!("cargo:rerun-if-changed=assets/local-ops.ico");
    assert!(Command::new(rc)
        .args(["/nologo", "/fo"])
        .arg(&out)
        .arg("lite.rc")
        .status()
        .unwrap()
        .success());
    println!("cargo:rustc-link-arg-bin=local-ops-lite={}", out.display());
    println!("cargo:rustc-link-arg-bin=local-ops-lite=/MANIFEST:EMBED");
    println!("cargo:rustc-link-arg-bin=local-ops-lite=/MANIFESTDEPENDENCY:type='win32' name='Microsoft.Windows.Common-Controls' version='6.0.0.0' processorArchitecture='*' publicKeyToken='6595b64144ccf1df' language='*'");
}
