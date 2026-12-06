fn main() {
    #[cfg(windows)]
    {
        println!("cargo:rerun-if-changed=assets/glyph.ico");
        println!("cargo:rerun-if-changed=assets/glyph-dark.ico");
        println!("cargo:rerun-if-changed=assets/glyph.rc");
        embed_resource::compile("assets/glyph.rc", embed_resource::NONE)
            .manifest_optional()
            .expect("failed to embed the Glyph icon");
        if std::env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("msvc") {
            // The library needs neither Direct3D nor the document layout engine.
            // Load their Windows components on the first call from the editor.
            println!("cargo:rustc-link-lib=delayimp");
            for dll in [
                "dwrite.dll",
                "d3d11.dll",
                "dxgi.dll",
                "dcomp.dll",
                "icuuc.dll",
                "comdlg32.dll",
            ] {
                println!("cargo:rustc-link-arg-bin=glyph=/DELAYLOAD:{dll}");
            }
            if std::env::var_os("CARGO_FEATURE_PACKAGED_LIBRARY").is_some() {
                // These APIs serve file picking, sharing and the Recycle Bin. Activating
                // an existing window only needs USER32.
                for dll in [
                    "comdlg32.dll",
                    "ole32.dll",
                    "oleaut32.dll",
                    "combase.dll",
                    "api-ms-win-core-winrt-l1-1-0.dll",
                    "shell32.dll",
                    "dwmapi.dll",
                    "gdi32.dll",
                ] {
                    println!("cargo:rustc-link-arg-bin=glyph-home=/DELAYLOAD:{dll}");
                }
            }
        }
    }
}
