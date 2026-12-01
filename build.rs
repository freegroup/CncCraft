fn main() {
    // the translations in locales/ are compiled into the program (rust-i18n): rebuild when they change
    println!("cargo:rerun-if-changed=locales");

    // macOS: the camera/media frameworks link Apple's Swift libraries through @rpath. Apple Silicon
    // builds target macOS 11+, where the linker refers to /usr/lib/swift directly; the Intel build
    // (x86_64) defaults to an older macOS and keeps @rpath, so without a search path the program
    // aborts at start ("Library not loaded: @rpath/libswiftCoreMedia.dylib"). /usr/lib/swift is
    // where macOS keeps them (since 10.14.4, the system's own copies).
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("macos") {
        println!("cargo:rustc-link-arg=-Wl,-rpath,/usr/lib/swift");
    }
}
