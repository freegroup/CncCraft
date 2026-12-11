//! The document core of CncCraft: everything that decides what is milled and what goes into the
//! file. It knows no window, so all of it can be tested without one.

// the same texts as the program's: German is the key, the other languages are in locales/
rust_i18n::i18n!("../../locales", fallback = "de");

macro_rules! t {
    ($($args:tt)*) => {
        ::rust_i18n::t!($($args)*).into_owned()
    };
}

pub mod document;
pub mod history;
pub mod issues;
pub mod gcode;
pub mod geom;
pub mod guides;
pub mod layers;
pub mod materials;
pub mod pattern;
pub mod toolgroups;
pub mod toolpath;
pub mod tools;
pub mod transform;

#[cfg(test)]
mod tests {
    #[test]
    fn the_programs_translations_and_version_are_used() {
        assert_eq!(rust_i18n::t!("Bohren", locale = "en"), "Drilling");
        let manifest = include_str!("../../../Cargo.toml");
        assert!(manifest.contains(&format!("version = \"{}\"", env!("CNCCRAFT_VERSION"))));
    }
}
