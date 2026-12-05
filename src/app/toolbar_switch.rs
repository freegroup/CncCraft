//! The on/off switches in the toolbar over the drawing — the "Dekoration" group (origin, grid,
//! dimensions, rulers) and the "Einrasten" group (snap to geometry, centre, equal gap, grid) — as
//! one list. Showing the grid and snapping to it are two switches: a decoration never changes how
//! drawing behaves.
//! The toolbar draws its buttons from it, and the script commands `decoration` and `snap` find the
//! same buttons by it and click them with the visible mouse, so a switch reads, toggles and is found
//! on screen in exactly one way.

use super::App;

/// One switch of the toolbar.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ToolbarSwitch {
    Origin,
    Grid,
    Dimensions,
    Rulers,
    SnapGeometry,
    SnapCenter,
    SnapGap,
    SnapGrid,
}

/// The toolbar group a switch sits in, which is also the script command that sets it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum SwitchGroup {
    /// "Dekoration": what is drawn on the sheet (command `decoration`).
    Decoration,
    /// "Einrasten": what a dragged or drawn shape snaps to (command `snap`).
    Snap,
}

impl ToolbarSwitch {
    pub(crate) const ALL: [ToolbarSwitch; 8] = [Self::Origin, Self::Grid, Self::Dimensions, Self::Rulers, Self::SnapGeometry, Self::SnapCenter, Self::SnapGap, Self::SnapGrid];

    pub(crate) fn group(self) -> SwitchGroup {
        match self {
            Self::Origin | Self::Grid | Self::Dimensions | Self::Rulers => SwitchGroup::Decoration,
            Self::SnapGeometry | Self::SnapCenter | Self::SnapGap | Self::SnapGrid => SwitchGroup::Snap,
        }
    }

    /// Its name in a script, within its group's command (`decoration name=rulers`, `snap name=gap`).
    pub(crate) fn name(self) -> &'static str {
        match self {
            Self::Origin => "origin",
            Self::Grid => "grid",
            Self::Dimensions => "dimensions",
            Self::Rulers => "rulers",
            Self::SnapGeometry => "geometry",
            Self::SnapCenter => "center",
            Self::SnapGap => "gap",
            Self::SnapGrid => "grid",
        }
    }

    /// Where the toolbar reports its button (see `App::control_rects`).
    pub(crate) fn control(self) -> &'static str {
        match self {
            Self::Origin => "toolbar.origin",
            Self::Grid => "toolbar.grid",
            Self::Dimensions => "toolbar.dimensions",
            Self::Rulers => "toolbar.rulers",
            Self::SnapGeometry => "toolbar.snap_geometry",
            Self::SnapCenter => "toolbar.snap_center",
            Self::SnapGap => "toolbar.snap_gap",
            Self::SnapGrid => "toolbar.snap_grid",
        }
    }

    /// The script names of a group's switches, in toolbar order.
    pub(crate) fn names(group: SwitchGroup) -> Vec<&'static str> {
        Self::ALL.iter().filter(|s| s.group() == group).map(|s| s.name()).collect()
    }

    /// The switch of `group` called `name` in a script.
    pub(crate) fn named(group: SwitchGroup, name: &str) -> Option<ToolbarSwitch> {
        let name = name.trim().to_ascii_lowercase();
        Self::ALL.into_iter().find(|s| s.group() == group && s.name() == name)
    }
}

impl App {
    /// Whether `switch` is on now (the origin: in the view that is showing).
    pub(crate) fn switch_on(&mut self, switch: ToolbarSwitch) -> bool {
        match switch {
            ToolbarSwitch::Origin => self.origin_shown(),
            ToolbarSwitch::Grid => self.show_grid,
            ToolbarSwitch::Dimensions => self.show_dims,
            ToolbarSwitch::Rulers => self.rulers_shown(),
            ToolbarSwitch::SnapGeometry => self.snap_to_geometry,
            ToolbarSwitch::SnapCenter => self.snap_to_center,
            ToolbarSwitch::SnapGap => self.snap_to_gap,
            ToolbarSwitch::SnapGrid => self.snap_grid,
        }
    }

    /// Turn `switch` on or off — what a click on its button does.
    pub(crate) fn set_switch(&mut self, switch: ToolbarSwitch, on: bool) {
        match switch {
            ToolbarSwitch::Origin => self.set_origin_shown(on),
            ToolbarSwitch::Grid => self.show_grid = on,
            ToolbarSwitch::Dimensions => self.show_dims = on,
            ToolbarSwitch::Rulers => self.set_rulers_shown(on),
            ToolbarSwitch::SnapGeometry => self.snap_to_geometry = on,
            ToolbarSwitch::SnapCenter => self.snap_to_center = on,
            ToolbarSwitch::SnapGap => self.snap_to_gap = on,
            ToolbarSwitch::SnapGrid => self.snap_grid = on,
        }
    }

    /// Turn a toolbar switch on or off the way a person does: the visible mouse glides to its button
    /// and clicks it. Nothing is clicked when it already is as asked. Returns {"name", "on", "changed"}.
    pub(crate) fn agent_toolbar_switch(&mut self, switch: ToolbarSwitch, on: bool) -> Result<String, String> {
        if self.start_page {
            return Err("no drawing is open: run new_job first".into());
        }
        let changed = self.switch_on(switch) != on;
        if changed {
            if !self.control_rects.contains_key(switch.control()) {
                return Err(format!("the {} button is not on screen", switch.name()));
            }
            let script = super::agent_script::Script::new().move_to_control(switch.control()).click().act(move |app, _| {
                // the click is what switches it; if it did not, say so rather than go on as if
                if app.switch_on(switch) != on {
                    app.abort_script(format!("{}: the click on its button did not switch it", switch.name()));
                }
            });
            self.run_script(script);
        }
        Ok(serde_json::json!({"name": switch.name(), "on": on, "changed": changed}).to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_switch_has_its_own_name_and_button_and_is_found_by_its_name() {
        for (i, a) in ToolbarSwitch::ALL.iter().enumerate() {
            assert_eq!(ToolbarSwitch::named(a.group(), a.name()), Some(*a));
            for b in &ToolbarSwitch::ALL[i + 1..] {
                assert_ne!(a.control(), b.control());
                assert!(a.group() != b.group() || a.name() != b.name());
            }
        }
        assert_eq!(ToolbarSwitch::names(SwitchGroup::Decoration), ["origin", "grid", "dimensions", "rulers"]);
        assert_eq!(ToolbarSwitch::names(SwitchGroup::Snap), ["geometry", "center", "gap", "grid"]);
        // showing the grid and snapping to it are separate switches, one in each group
        assert_eq!(ToolbarSwitch::named(SwitchGroup::Snap, "Grid"), Some(ToolbarSwitch::SnapGrid));
        assert_eq!(ToolbarSwitch::named(SwitchGroup::Decoration, "grid"), Some(ToolbarSwitch::Grid));
        assert_eq!(ToolbarSwitch::named(SwitchGroup::Decoration, " Rulers "), Some(ToolbarSwitch::Rulers));
    }
}
