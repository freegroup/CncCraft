//! The version of the project file format and the converters that bring an older file up to it.
//!
//! The file version is a single number, independent of the app version: it only goes up when the
//! file's layout changes. A file without the field is version 0 (written before it existed).
//! A file of the current version is read as it is; an older one passes, in memory, through one
//! converter per step (`converter_<from>_to_<to>.rs`, each registered in [`registry`]); a newer
//! one is refused, because this app would lose or misread what it does not know yet. Saving
//! always writes the current version.

use serde_json::Value;

mod converter_0_to_1;

/// The file format this app writes and reads.
pub const CURRENT: u32 = 1;

/// The name of the version field at the top of the file.
pub const FIELD: &str = "format_version";

/// One step of the upgrade path: turns a file of version `from()` into one of version `to()`.
pub trait Converter: Sync {
    fn from(&self) -> u32;
    fn to(&self) -> u32;
    fn convert(&self, file: Value) -> Result<Value, String>;
}

/// Every converter there is. A new `converter_<from>_to_<to>.rs` adds itself here.
pub fn registry() -> Vec<&'static dyn Converter> {
    vec![&converter_0_to_1::Converter0To1]
}

/// Why a file could not be read.
#[derive(Debug, PartialEq)]
pub enum FileError {
    /// Written by a newer CncCraft in a format this one does not know yet.
    Newer { file: u32, supported: u32 },
    /// The version field is there but is not a single whole number.
    BadVersion(String),
    /// No converter leads from this version further up.
    NoConverter { from: u32 },
    /// A converter or the reading itself failed.
    Broken(String),
}

impl std::fmt::Display for FileError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let text = match self {
            FileError::Newer { file, supported } => t!(
                "Die Datei wurde mit einer neueren CncCraft-Version gespeichert (Dateiformat %{file}, diese Version kennt bis %{supported}). Bitte CncCraft aktualisieren.",
                file = file,
                supported = supported
            ),
            FileError::BadVersion(v) => t!("Unbekannte Dateiformat-Version: %{v}", v = v),
            FileError::NoConverter { from } => t!("Dateiformat %{from} kann nicht umgewandelt werden.", from = from),
            FileError::Broken(e) => e.clone(),
        };
        f.write_str(&text)
    }
}

/// The version a file says it has. A file without the field is version 0: what the app wrote
/// before the field existed.
pub fn version_of(file: &Value) -> Result<u32, FileError> {
    match file.get(FIELD) {
        None => Ok(0),
        Some(v) => v.as_u64().and_then(|n| u32::try_from(n).ok()).ok_or_else(|| FileError::BadVersion(v.to_string())),
    }
}

/// The file brought to [`CURRENT`], with its version field taken out.
pub fn upgrade(file: Value) -> Result<Value, FileError> {
    upgrade_with(file, CURRENT, &registry())
}

/// [`upgrade`] to `target` with the given converters (tests bring their own).
pub fn upgrade_with(mut file: Value, target: u32, converters: &[&dyn Converter]) -> Result<Value, FileError> {
    let mut version = version_of(&file)?;
    if version > target {
        return Err(FileError::Newer { file: version, supported: target });
    }
    while version < target {
        // WHY: a converter may skip versions, but never beyond the target or backwards, so the
        // walk always ends
        let step = converters.iter().filter(|c| c.from() == version && c.to() > version && c.to() <= target).max_by_key(|c| c.to());
        let Some(step) = step else {
            return Err(FileError::NoConverter { from: version });
        };
        file = step.convert(file).map_err(FileError::Broken)?;
        version = step.to();
    }
    if let Value::Object(map) = &mut file {
        map.remove(FIELD);
    }
    Ok(file)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    /// A test converter that notes each step it took in the file.
    struct Step(u32, u32);
    impl Converter for Step {
        fn from(&self) -> u32 {
            self.0
        }
        fn to(&self) -> u32 {
            self.1
        }
        fn convert(&self, mut file: Value) -> Result<Value, String> {
            file["steps"].as_array_mut().unwrap().push(json!(format!("{}->{}", self.0, self.1)));
            Ok(file)
        }
    }

    #[test]
    fn a_file_without_a_version_is_format_0_and_is_brought_up_to_date() {
        assert_eq!(version_of(&json!({"shapes": []})), Ok(0));
        assert_eq!(upgrade(json!({"shapes": []})), Ok(json!({"shapes": []})));
    }

    #[test]
    fn a_file_of_the_current_version_is_read_as_it_is() {
        let file = json!({"format_version": CURRENT, "shapes": []});
        assert_eq!(upgrade(file), Ok(json!({"shapes": []})));
    }

    #[test]
    fn a_newer_file_is_refused() {
        let file = json!({"format_version": CURRENT + 1});
        assert_eq!(upgrade(file), Err(FileError::Newer { file: CURRENT + 1, supported: CURRENT }));
    }

    #[test]
    fn an_older_file_passes_every_converter_in_turn() {
        let (a, b) = (Step(1, 2), Step(2, 3));
        let file = json!({"format_version": 1, "steps": []});
        let back = upgrade_with(file, 3, &[&b, &a]).unwrap();
        assert_eq!(back, json!({"steps": ["1->2", "2->3"]}));
    }

    #[test]
    fn a_gap_in_the_converters_is_an_error() {
        let a = Step(1, 2);
        assert_eq!(upgrade_with(json!({"format_version": 1, "steps": []}), 3, &[&a]), Err(FileError::NoConverter { from: 2 }));
    }

    #[test]
    fn a_version_that_is_not_a_whole_number_is_an_error() {
        assert!(matches!(version_of(&json!({"format_version": "1.2.0"})), Err(FileError::BadVersion(_))));
        assert!(matches!(version_of(&json!({"format_version": -1})), Err(FileError::BadVersion(_))));
    }

    #[test]
    fn every_registered_converter_goes_one_way_up_to_at_most_the_current_version() {
        for c in registry() {
            assert!(c.from() < c.to() && c.to() <= CURRENT, "converter {} -> {}", c.from(), c.to());
        }
    }

    #[test]
    fn every_older_version_has_a_way_up_to_the_current_one() {
        for v in 0..CURRENT {
            let file = json!({"format_version": v});
            assert!(upgrade(file).is_ok(), "format {v} has no way up");
        }
    }
}
