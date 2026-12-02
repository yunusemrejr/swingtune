use std::path::PathBuf;

fn main() {
    let manifest = PathBuf::from(
        std::env::var_os("CARGO_MANIFEST_DIR").expect("Cargo supplies CARGO_MANIFEST_DIR"),
    );

    for path in [
        "core/swingtune_core.c",
        "core/swingtune_core.h",
        "ml/swingtune_ml.cpp",
        "ml/swingtune_ml.h",
    ] {
        println!("cargo:rerun-if-changed={path}");
    }

    // The learning code calls the core, and a static linker resolves symbols
    // left to right: the library that uses comes before the one that provides.
    let mut ml = cc::Build::new();
    ml.cpp(true)
        .file("ml/swingtune_ml.cpp")
        .include(manifest.join("core"))
        .include(manifest.join("ml"))
        .flag_if_supported("-std=c++17")
        .warnings(true)
        .extra_warnings(true);
    ml.compile("swingtune_ml");

    cc::Build::new()
        .file("core/swingtune_core.c")
        .include(manifest.join("core"))
        .flag_if_supported("-std=c99")
        .warnings(true)
        .extra_warnings(true)
        .compile("swingtune_core");
}
