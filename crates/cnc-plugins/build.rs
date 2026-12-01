fn main() {
    // the translations are compiled in (rust-i18n): rebuild when they change
    println!("cargo:rerun-if-changed=../../locales");
}
