fn main() {
    println!("cargo:rerun-if-changed=src/mac_display.m");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("macos") {
        return;
    }
    #[cfg(target_os = "macos")]
    {
        cc::Build::new()
            .file("src/mac_display.m")
            .flag("-fobjc-arc")
            .flag("-fobjc-arc-exceptions")
            .flag("-fobjc-exceptions")
            .compile("luma_mac_display");
        println!("cargo:rustc-link-lib=framework=CoreGraphics");
        println!("cargo:rustc-link-lib=framework=Foundation");
        println!("cargo:rustc-link-lib=objc");
    }
    #[cfg(not(target_os = "macos"))]
    println!("cargo:warning=La verificación cruzada omite el puente de pantalla. Para enlazar usa un Mac con el SDK de Apple.");
}
