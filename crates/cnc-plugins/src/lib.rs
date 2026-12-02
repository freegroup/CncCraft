//! Shape plugins: JavaScript that turns a few values into outlines. It knows no window.
//!
//! A plugin is one file, `plugin.js`, with a default export:
//!
//! ```js
//! export default {
//!   name: "Platte",
//!   params: {
//!     width: { label: "Breite", type: "length", default: 60, min: 1 },
//!   },
//!   draw({ width }, cad) {
//!     cad.polygon("outline", [[0, 0], [width, 0], { x: width, y: 40, tension: 0.3 }, [0, 40]]);
//!   },
//! };
//! ```
//!
//! What it draws is always an open polyline or a closed polygon, and every corner is hard or a Bezier
//! point (see [`outline`]). It never makes toolpaths. The same values always give the same outlines:
//! there is no clock, no file and no network, and `Math.random` starts from a fixed seed.

// the same texts as the program's: German is the key, the other languages are in locales/
rust_i18n::i18n!("../../locales", fallback = "de");

macro_rules! t {
    ($($args:tt)*) => {
        ::rust_i18n::t!($($args)*).into_owned()
    };
}

pub mod api;
mod engine;
pub mod icon;
pub mod library;
pub mod outline;
pub mod params;
pub mod plugin;

pub use engine::{MEMORY, TIME};
pub use outline::{Outline, Vertex};
pub use params::{Kind, Param, Value, Values};
pub use plugin::Plugin;

/// The guide for AI agents that write plugins (`agent.md`): what a plugin is, its format, every
/// command, the rules and limits, and examples. The plugin window and the website give it to copy;
/// a test keeps it true to the code.
pub const AGENT_GUIDE: &str = include_str!("../agent.md");

/// The plugins that come with the program, put into the folder when it is first used: their key and
/// their text. Many more are in the gallery on the website.
pub const FIRST: &[(&str, &str)] = &[("gear", include_str!("../plugins/gear.js"))];

/// The same, ready to draw.
pub fn first() -> std::collections::BTreeMap<String, Plugin> {
    FIRST.iter().filter_map(|(key, source)| Some((key.to_string(), Plugin::load(source).ok()?))).collect()
}

/// What is wrong with a plugin, and where in its file when that is known (lines from 1).
#[derive(Clone, Debug, PartialEq)]
pub struct Problem {
    pub message: String,
    pub line: Option<u32>,
}

impl Problem {
    pub(crate) fn new(message: String) -> Problem {
        Problem { message, line: None }
    }
}
