// Windows standalone launcher icon (exe icon for Explorer + window icon via WM_SETICON).
// Source of truth is assets/logos/app-logo.svg; the .ico is generated from it with
// @resvg/resvg-js (render at 16/32/48/64/128/256) + Pillow ICO packer. Regenerate the
// .ico if the SVG changes instead of editing the binary.

fn main() {
    println!("cargo:rerun-if-changed=../../assets/logos/app-logo.ico");
    // CARGO_CFG_* describes the target; only Windows has an exe icon. macOS/Linux
    // standalones ship as bare binaries with no bundle/.desktop, so nothing to set.
    if std::env::var("CARGO_CFG_WINDOWS").is_err() {
        return;
    }
    winresource::WindowsResource::new()
        .set_icon("../../assets/logos/app-logo.ico")
        .compile()
        .expect("embed app icon from assets/logos/app-logo.ico");
}
