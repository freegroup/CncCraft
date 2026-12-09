//! Which camera the scan window starts with: the one last chosen from the same set of cameras.
//! The set differs from place to place (the laptop alone, at the docking station, a camera
//! plugged in), so the choice is kept for each set, by the cameras' names.

use std::collections::BTreeMap;

/// The camera chosen for each set of cameras: the set (its names sorted, one per line) to the
/// name of the one chosen from it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct CameraChoices(BTreeMap<String, String>);

impl CameraChoices {
    /// As kept by [`CameraChoices::to_json`]; empty when it can't be read.
    pub fn from_json(json: &str) -> CameraChoices {
        CameraChoices(serde_json::from_str(json).unwrap_or_default())
    }

    pub fn to_json(&self) -> String {
        serde_json::to_string(&self.0).unwrap_or_default()
    }

    /// Where in `names` (the cameras there are now) the one chosen last from this very set is;
    /// None for a set not seen before, or when that camera is no longer in it.
    pub fn pick(&self, names: &[String]) -> Option<usize> {
        let chosen = self.0.get(&set_of(names))?;
        names.iter().position(|n| n == chosen)
    }

    /// The person chose `names[at]` from `names`: the next time this set is there, it is taken.
    pub fn remember(&mut self, names: &[String], at: usize) {
        if let Some(name) = names.get(at) {
            self.0.insert(set_of(names), name.clone());
        }
    }
}

/// The key of a set of cameras: their names sorted, so the order the system lists them in doesn't
/// count. // WHY names and not numbers: a camera's number changes as others come and go.
fn set_of(names: &[String]) -> String {
    let mut sorted: Vec<&str> = names.iter().map(String::as_str).collect();
    sorted.sort_unstable();
    sorted.join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names(n: &[&str]) -> Vec<String> {
        n.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn the_camera_chosen_from_a_set_is_taken_again_for_that_set_only() {
        let mut c = CameraChoices::default();
        let desk = names(&["FaceTime", "Logitech Brio", "Dock Cam"]);
        let alone = names(&["FaceTime"]);
        assert_eq!(c.pick(&desk), None);
        c.remember(&desk, 1);
        // the same set, listed in another order
        assert_eq!(c.pick(&names(&["Dock Cam", "FaceTime", "Logitech Brio"])), Some(2));
        assert_eq!(c.pick(&alone), None);
        // a new choice from the set replaces the old one, and survives being kept
        c.remember(&desk, 2);
        let kept = CameraChoices::from_json(&c.to_json());
        assert_eq!(kept.pick(&desk), Some(2));
        assert_eq!(CameraChoices::from_json("not json"), CameraChoices::default());
    }
}
