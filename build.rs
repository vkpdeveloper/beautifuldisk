use std::path::Path;
use std::process::Command;

fn main() {
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    let out = std::env::var("OUT_DIR").unwrap();
    let obj = Path::new(&out).join("app.res.o");
    // llvm-mingw's windres compiles the .rc to a COFF object the gnu linker
    // picks up. ID 1 is the icon gpui-pre-windows loads for the window.
    let status = Command::new("windres")
        .args(["app.rc", "-O", "coff", "-o"])
        .arg(&obj)
        .status()
        .expect("windres not found");
    assert!(status.success(), "windres failed on app.rc");
    println!("cargo:rerun-if-changed=app.rc");
    println!("cargo:rerun-if-changed=assets/icon/icon.ico");
    println!("cargo:rustc-link-arg={}", obj.display());
}
