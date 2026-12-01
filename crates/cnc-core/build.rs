fn main() {
    // the translations are compiled in (rust-i18n): rebuild when they change
    println!("cargo:rerun-if-changed=../../locales");

    // the version in the G-code header is the program's, not this crate's
    println!("cargo:rerun-if-changed=../../Cargo.toml");
    let manifest = std::fs::read_to_string("../../Cargo.toml").expect("the program's Cargo.toml");
    let version = manifest.lines().find_map(|l| l.strip_prefix("version = \"")?.strip_suffix('"')).expect("the program's version");
    println!("cargo:rustc-env=CNCCRAFT_VERSION={version}");
}
