use std::{env, path::PathBuf, process::Command};

fn main() {
    println!("cargo:rerun-if-changed=assets/vellum.ico");
    println!("cargo:rerun-if-changed=assets/vellum.rc");
    if env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }

    let out = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    let (mut compiler, resource) = if env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("msvc") {
        let resource = out.join("vellum.res");
        let mut rc = Command::new("rc.exe");
        rc.args(["/nologo", "/fo"]).arg(&resource).arg("vellum.rc");
        (rc, resource)
    } else {
        let arch = env::var("TARGET").unwrap();
        let windres = if cfg!(windows) {
            "windres".to_owned()
        } else {
            format!("{}-w64-mingw32-windres", arch.split('-').next().unwrap())
        };
        let resource = out.join("vellum-icon.o");
        let mut rc = Command::new(windres);
        rc.args(["-i", "vellum.rc", "-O", "coff", "-o"])
            .arg(&resource);
        (rc, resource)
    };

    let status = compiler
        .current_dir("assets")
        .status()
        .expect("Windows resource compiler");
    assert!(status.success(), "Failed to embed the Vellum icon");
    println!("cargo:rustc-link-arg-bin=vellum={}", resource.display());
}
