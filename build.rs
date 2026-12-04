//! Windows: embeds the app icon and version info in the exe. Other systems
//! get theirs from the app bundle or the .desktop file.
//!
//! Only when building on Windows, as the release does: it needs the Windows
//! SDK's resource compiler. A cross build from a Mac has no icon.

fn main() {
    println!("cargo:rerun-if-changed=assets/icon/windows/icon.ico");
    #[cfg(windows)]
    {
        let mut res = winresource::WindowsResource::new();
        res.set_icon("assets/icon/windows/icon.ico")
            .set("ProductName", "Beautiful Disk")
            .set("FileDescription", "Beautiful Disk");
        if let Err(err) = res.compile() {
            panic!("could not embed the icon: {err}");
        }
    }
}
