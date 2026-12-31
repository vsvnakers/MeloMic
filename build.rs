use std::{env, path::PathBuf, process::Command};

fn main() {
    if env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }

    println!("cargo:rerun-if-changed=assets/icon.ico");
    println!("cargo:rerun-if-changed=assets/icon.rc");
    let out = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    let (mut compiler, resource) = if env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("gnu") {
        let obj = out.join("icon.o");
        let mut cmd = Command::new("windres");
        cmd.args(["-i", "assets/icon.rc", "-O", "coff", "-o"])
            .arg(&obj);
        (cmd, obj)
    } else {
        let res = out.join("icon.res");
        let mut cmd = Command::new(resource_compiler());
        cmd.args(["/nologo", "/fo"]).arg(&res).arg("assets/icon.rc");
        (cmd, res)
    };
    let status = compiler
        .status()
        .expect("Failed to run Windows resource compiler");
    assert!(status.success(), "Failed to compile MeloMic icon: {status}");
    println!("cargo:rustc-link-arg-bin=MeloMic={}", resource.display());
}

fn resource_compiler() -> PathBuf {
    // Cargo may run outside a Visual Studio developer shell.
    #[cfg(windows)]
    if let Some(sdk) =
        find_msvc_tools::find_windows_sdk(&env::var("CARGO_CFG_TARGET_ARCH").unwrap())
    {
        if let Some(rc) = sdk
            .path()
            .map(|dir| dir.join("rc.exe"))
            .find(|p| p.is_file())
        {
            return rc;
        }
    }
    "rc.exe".into()
}
