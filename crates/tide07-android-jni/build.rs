fn main() {
    println!("cargo:rerun-if-env-changed=CONCORD_ANDROID_LIB_DIR");

    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("android") {
        if let Ok(lib_dir) = std::env::var("CONCORD_ANDROID_LIB_DIR") {
            let trimmed = lib_dir.trim();
            if !trimmed.is_empty() {
                println!("cargo:rustc-link-search=native={trimmed}");
            }
        }
        println!("cargo:rustc-link-lib=dylib=concord");
        println!("cargo:rustc-link-lib=log");
        println!("cargo:rustc-cdylib-link-arg=-Wl,-z,max-page-size=16384");
    }
}
