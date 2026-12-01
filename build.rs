//! Embed Windows version metadata and the application icon.
//!
//! The resource step only runs when the *target* is Windows, so Linux, macOS and
//! Android builds are unaffected.

fn main() {
    println!("cargo:rerun-if-changed=packaging/windows/mvfile.ico");

    #[cfg(windows)]
    embed_windows_resources();
}

/// Only compiled on a Windows host. Cross-compiling a Windows binary from Linux
/// produces a working executable without the icon resource, which is why the
/// release workflow builds on windows-latest.
#[cfg(windows)]
fn embed_windows_resources() {
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }

    let version = std::env::var("CARGO_PKG_VERSION").unwrap_or_else(|_| "0.0.0".to_string());
    let mut resource = winresource::WindowsResource::new();
    resource
        .set_icon("packaging/windows/mvfile.ico")
        .set("ProductName", "mvFile")
        .set(
            "FileDescription",
            "mvFile - direct file transfer for Windows, Linux and Android",
        )
        .set("CompanyName", "mvFile contributors")
        .set("LegalCopyright", "MIT licensed")
        .set("OriginalFilename", "mvfile.exe")
        .set("FileVersion", &version)
        .set("ProductVersion", &version);

    if let Err(err) = resource.compile() {
        // A missing resource compiler should not break a build that would
        // otherwise work; the executable simply has no icon.
        println!("cargo:warning=could not embed Windows resources: {err}");
    }
}
