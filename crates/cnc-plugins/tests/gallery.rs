//! The plugins of the gallery on the website (`gallery/`): each one loads, and draws with its
//! defaults, with every number field at its least and its most, and with every choice and switch,
//! in the same engine as the program.

use cnc_plugins::{Kind, Plugin, Value, Values};
use std::path::Path;

/// The board the formulas in the defaults see (`platte_d` …).
fn board() -> shape_edit::Resolved {
    shape_edit::Variables::default().resolve(&[("platte_b", 300.0), ("platte_l", 200.0), ("platte_d", 18.0)])
}

/// Every set of values to try: the defaults, and each field changed on its own.
fn tries(plugin: &Plugin) -> Vec<(String, Values)> {
    let mut out = vec![("defaults".to_string(), Values::new())];
    for p in &plugin.params {
        let mut one = |what: String, value: Value| out.push((format!("{} {what}", p.id), Values::from([(p.id.clone(), value)])));
        match p.kind {
            k if k.is_number() => {
                for (what, bound) in [("least", p.min), ("most", p.max)] {
                    if let Some(n) = bound {
                        one(what.into(), Value::Number(n));
                    }
                }
            }
            Kind::Bool => {
                one("on".into(), Value::Bool(true));
                one("off".into(), Value::Bool(false));
            }
            Kind::Choice => {
                for key in p.options.keys() {
                    one(key.clone(), Value::Text(key.clone()));
                }
            }
            _ => {}
        }
    }
    out
}

#[test]
fn every_plugin_of_the_gallery_draws_whatever_it_is_given() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("gallery");
    let mut files: Vec<_> = std::fs::read_dir(&dir).unwrap().flatten().map(|f| f.path()).filter(|p| p.extension().is_some_and(|e| e == "js")).collect();
    files.sort();
    assert!(files.len() >= 20, "the gallery has {} plugins", files.len());
    let board = board();
    for file in files {
        let name = file.file_name().unwrap().to_string_lossy().into_owned();
        let plugin = Plugin::load(&std::fs::read_to_string(&file).unwrap()).unwrap_or_else(|e| panic!("{name}: {}", e.message));
        assert!(!plugin.help.is_empty(), "{name}: a help text for the gallery");
        for (what, values) in tries(&plugin) {
            let worked = plugin.worked_out(&values, &board).unwrap_or_else(|e| panic!("{name} ({what}): {}", e.message));
            let outlines = plugin.draw(&worked).unwrap_or_else(|e| panic!("{name} ({what}): {}", e.message));
            assert!(!outlines.is_empty(), "{name} ({what}): draws nothing");
            for o in &outlines {
                assert!(o.points.iter().all(|v| v.pos[0].is_finite() && v.pos[1].is_finite()), "{name} ({what}): {} has a point that is no number", o.name);
            }
        }
    }
}
