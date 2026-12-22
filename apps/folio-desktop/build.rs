//! Build script for platform-specific desktop metadata (Windows executable icon).

fn main() {
    println!("cargo:rerun-if-changed=../../packaging/icons/icon.ico");
    #[cfg(target_os = "windows")]
    {
        if let Err(err) = winresource::WindowsResource::new()
            .set_icon("../../packaging/icons/icon.ico")
            .compile()
        {
            panic!("failed to embed Windows application icon: {err}");
        }
    }
}
