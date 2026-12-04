//! Icons for cleanup items: the real macOS icon of an app or file when there
//! is one, else the tool's logo. Linux always uses the logo.

use std::path::Path;
use std::sync::Arc;

use gpui_kit::{Image, ImageFormat};
#[cfg(target_os = "macos")]
use objc2::AnyThread;
#[cfg(target_os = "macos")]
use objc2_app_kit::{NSBitmapImageFileType, NSBitmapImageRep, NSWorkspace};
#[cfg(target_os = "macos")]
use objc2_foundation::{NSDictionary, NSPoint, NSRect, NSSize, NSString};

/// Tool logos (Simple Icons, recolored to each brand).
#[derive(Clone, Copy)]
pub enum Logo {
    Android,
    Apple,
    Bun,
    Claude,
    CocoaPods,
    Docker,
    Git,
    Go,
    Gradle,
    HomeBrew,
    HuggingFace,
    Node,
    Npm,
    Ollama,
    OpenAi,
    Pnpm,
    Python,
    Rust,
    Uv,
    Yarn,
}

impl Logo {
    fn svg(self) -> &'static [u8] {
        macro_rules! brand {
            ($name:literal) => {
                include_bytes!(concat!("../assets/brand/", $name, ".svg"))
            };
        }
        match self {
            Logo::Android => brand!("android"),
            Logo::Apple => brand!("apple"),
            Logo::Bun => brand!("bun"),
            Logo::Claude => brand!("claude"),
            Logo::CocoaPods => brand!("cocoapods"),
            Logo::Docker => brand!("docker"),
            Logo::Git => brand!("git"),
            Logo::Go => brand!("go"),
            Logo::Gradle => brand!("gradle"),
            Logo::HomeBrew => brand!("homebrew"),
            Logo::HuggingFace => brand!("huggingface"),
            Logo::Node => brand!("nodedotjs"),
            Logo::Npm => brand!("npm"),
            Logo::Ollama => brand!("ollama"),
            Logo::OpenAi => brand!("openai"),
            Logo::Pnpm => brand!("pnpm"),
            Logo::Python => brand!("python"),
            Logo::Rust => brand!("rust"),
            Logo::Uv => brand!("uv"),
            Logo::Yarn => brand!("yarn"),
        }
    }
}

/// Where an item's icon comes from, best first.
#[derive(Clone, Copy)]
pub enum Source {
    /// An installed app by bundle ID, else the logo.
    App(&'static str, Option<Logo>),
    Logo(Logo),
    /// Whatever Finder shows for this file or folder.
    File,
}

pub fn load(source: Source, file: Option<&Path>) -> Option<Arc<Image>> {
    let png = match source {
        Source::App(bundle, logo) => app_icon(bundle).or_else(|| logo.map(svg)),
        Source::Logo(logo) => Some(svg(logo)),
        Source::File => file.and_then(|f| file_icon(&f.to_string_lossy())),
    };
    png.map(Arc::new)
}

fn svg(logo: Logo) -> Image {
    Image::from_bytes(ImageFormat::Svg, logo.svg().to_vec())
}

#[cfg(target_os = "macos")]
fn app_icon(bundle: &str) -> Option<Image> {
    let url = NSWorkspace::sharedWorkspace()
        .URLForApplicationWithBundleIdentifier(&NSString::from_str(bundle))?;
    file_icon(&url.path()?.to_string())
}

/// Finder's icon for `path`, rendered to a PNG big enough for a 2x screen.
#[cfg(target_os = "macos")]
fn file_icon(path: &str) -> Option<Image> {
    if !Path::new(path).exists() {
        return None;
    }
    let image = NSWorkspace::sharedWorkspace().iconForFile(&NSString::from_str(path));
    let mut rect = NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(64.0, 64.0));
    let cg = unsafe { image.CGImageForProposedRect_context_hints(&mut rect, None, None) }?;
    let rep = NSBitmapImageRep::initWithCGImage(NSBitmapImageRep::alloc(), &cg);
    let data = unsafe {
        rep.representationUsingType_properties(NSBitmapImageFileType::PNG, &NSDictionary::new())
    }?;
    Some(Image::from_bytes(ImageFormat::Png, data.to_vec()))
}

#[cfg(not(target_os = "macos"))]
fn app_icon(_bundle: &str) -> Option<Image> {
    None
}

/// The icon Windows shows for `path`, rendered to a PNG.
#[cfg(windows)]
fn file_icon(path: &str) -> Option<Image> {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::Graphics::Gdi::{
        BI_RGB, BITMAPINFO, BITMAPINFOHEADER, CreateCompatibleDC, CreateDIBSection,
        DeleteDC, DeleteObject, DIB_RGB_COLORS, GetDC, ReleaseDC, SelectObject,
    };
    use windows_sys::Win32::UI::Shell::{SHGFI_ICON, SHGFI_LARGEICON, SHFILEINFOW, SHGetFileInfoW};
    use windows_sys::Win32::UI::WindowsAndMessaging::{DI_NORMAL, DestroyIcon, DrawIconEx};

    if !Path::new(path).exists() {
        return None;
    }
    const S: i32 = 64;
    let wide: Vec<u16> = std::ffi::OsStr::new(path)
        .encode_wide()
        .chain(std::iter::once(0))
        .collect();
    let mut shfi: SHFILEINFOW = unsafe { std::mem::zeroed() };
    let got = unsafe {
        SHGetFileInfoW(
            wide.as_ptr(),
            0,
            &mut shfi,
            std::mem::size_of::<SHFILEINFOW>() as u32,
            SHGFI_ICON | SHGFI_LARGEICON,
        )
    };
    if got == 0 || shfi.hIcon.is_null() {
        return None;
    }
    let hicon = shfi.hIcon;

    let rgba = unsafe {
        let mut bmi: BITMAPINFO = std::mem::zeroed();
        bmi.bmiHeader.biSize = std::mem::size_of::<BITMAPINFOHEADER>() as u32;
        bmi.bmiHeader.biWidth = S;
        bmi.bmiHeader.biHeight = -S;
        bmi.bmiHeader.biPlanes = 1;
        bmi.bmiHeader.biBitCount = 32;
        bmi.bmiHeader.biCompression = BI_RGB;
        let mut bits: *mut std::ffi::c_void = std::ptr::null_mut();
        let screen = GetDC(std::ptr::null_mut());
        let mem = CreateCompatibleDC(screen);
        let bmp = CreateDIBSection(mem, &bmi, DIB_RGB_COLORS, &mut bits, std::ptr::null_mut(), 0);
        if bmp.is_null() || bits.is_null() {
            DeleteDC(mem);
            ReleaseDC(std::ptr::null_mut(), screen);
            DestroyIcon(hicon);
            return None;
        }
        let old = SelectObject(mem, bmp);
        std::ptr::write_bytes(bits as *mut u8, 0, (S * S * 4) as usize);
        DrawIconEx(mem, 0, 0, hicon, S, S, 0, std::ptr::null_mut(), DI_NORMAL);
        let px = std::slice::from_raw_parts(bits as *const u8, (S * S * 4) as usize);
        // BGRA, unpremultiplied where the icon has alpha.
        let mut rgba = Vec::with_capacity(px.len());
        for p in px.chunks_exact(4) {
            let a = p[3] as u16;
            let un = |c: u8| {
                if a == 0 {
                    0
                } else {
                    ((c as u16 * 255 + a / 2) / a).min(255) as u8
                }
            };
            rgba.extend_from_slice(&[un(p[2]), un(p[1]), un(p[0]), p[3]]);
        }
        SelectObject(mem, old);
        DeleteObject(bmp);
        DeleteDC(mem);
        ReleaseDC(std::ptr::null_mut(), screen);
        DestroyIcon(hicon);
        rgba
    };

    let buf = image::RgbaImage::from_raw(S as u32, S as u32, rgba)?;
    let mut out = std::io::Cursor::new(Vec::new());
    image::DynamicImage::ImageRgba8(buf)
        .write_to(&mut out, image::ImageFormat::Png)
        .ok()?;
    Some(Image::from_bytes(ImageFormat::Png, out.into_inner()))
}

#[cfg(all(not(target_os = "macos"), not(windows)))]
fn file_icon(_path: &str) -> Option<Image> {
    None
}
