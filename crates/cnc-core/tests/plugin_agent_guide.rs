//! The guide for AI agents that write plugins (`crates/cnc-plugins/agent.md`) stays true to the code:
//! it names every command, key and type a plugin has, the project's variables and the real limits,
//! and every plugin in it loads and draws a valid shape with whatever its fields allow. When the
//! plugin interface grows or changes, this fails until the guide says so too.

use cnc_core::document::JOB_VARS;
use cnc_plugins::{api, icon, outline, Kind, Plugin, Value, Values, AGENT_GUIDE, MEMORY, TIME};

/// The JavaScript blocks of the guide.
fn code_blocks() -> Vec<String> {
    AGENT_GUIDE.split("```js\n").skip(1).map(|rest| rest.split("```").next().unwrap().to_string()).collect()
}

/// The board the formulas in the defaults see.
fn board() -> shape_edit::Resolved {
    let job: Vec<(&str, f64)> = JOB_VARS.iter().copied().zip([300.0, 200.0, 18.0]).collect();
    shape_edit::Variables::default().resolve(&job)
}

/// Every set of values to try: the defaults, and each field on its own at its least and its most,
/// with each of its options, on and off.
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
fn the_guide_names_every_command_key_and_type() {
    let missing = |what: String| !AGENT_GUIDE.contains(&what);
    for e in api::CAD {
        assert!(!missing(format!("`cad.{}(", e.name)), "cad.{} is not in the guide", e.name);
    }
    for e in api::PEN {
        assert!(!missing(format!("`pen.{}(", e.name)), "pen.{} is not in the guide", e.name);
    }
    for e in api::PLUGIN.iter().chain(api::PARAM) {
        assert!(!missing(format!("`{}", e.name)), "the key {} is not in the guide", e.name);
    }
    for e in api::TYPES {
        assert!(!missing(format!("`\"{}\"`", e.name)), "the type {} is not in the guide", e.name);
    }
    for e in api::POINT {
        let written = match e.name {
            "x" | "y" => "{ x, y".to_string(),
            name => format!("`{name}"),
        };
        assert!(!missing(written.clone()) || !missing(format!("{}:", e.name)), "the point key {} is not in the guide", e.name);
    }
    for name in JOB_VARS {
        assert!(!missing(format!("`{name}`")), "the variable {name} is not in the guide");
    }
}

#[test]
fn the_guide_gives_the_real_limits() {
    for limit in [
        format!("at most {} points.", outline::MAX_VERTICES),
        format!("at most {} points in all", icon::MAX_POINTS),
        format!("within **{} seconds**", TIME.as_secs()),
        format!("at most **{} MB**", MEMORY / (1024 * 1024)),
    ] {
        assert!(AGENT_GUIDE.contains(&limit), "the guide does not say: {limit}");
    }
    // the handle length of a quarter circle, as `cad.circle` draws it
    assert!(include_str!("../../cnc-plugins/src/prelude.js").contains("r * 0.5522847498") && AGENT_GUIDE.contains("0.5523"));
}

#[test]
fn a_key_with_an_umlaut_is_refused_as_the_guide_says() {
    assert!(AGENT_GUIDE.contains("ASCII letters"));
    let with = |key: &str| Plugin::load(&format!("export default {{ name: 'x', params: {{ {key}: {{ label: 'L', type: 'int', default: 1 }} }}, draw(v, cad) {{ cad.circle('c', 0, 0, 1); }} }};"));
    assert!(with("slotWidth").is_ok() && with("slot_2").is_ok());
    assert!(with("'größe'").is_err() && with("'slot-width'").is_err() && with("'2nd'").is_err());
}

#[test]
fn every_plugin_in_the_guide_draws_whatever_its_fields_allow() {
    let blocks: Vec<String> = code_blocks().into_iter().filter(|b| b.contains("export default")).collect();
    assert!(blocks.len() >= 4, "the guide has {} plugins", blocks.len());
    let board = board();
    for block in blocks {
        let plugin = Plugin::load(&block).unwrap_or_else(|e| panic!("{e:?} in\n{block}"));
        assert!(!plugin.help.is_empty() && !plugin.icon.is_empty(), "{}: help and icon, as the guide asks", plugin.name);
        for (what, values) in tries(&plugin) {
            let name = &plugin.name;
            let worked = plugin.worked_out(&values, &board).unwrap_or_else(|e| panic!("{name} ({what}): {}", e.message));
            let outlines = plugin.draw(&worked).unwrap_or_else(|e| panic!("{name} ({what}): {}", e.message));
            assert!(!outlines.is_empty(), "{name} ({what}): draws nothing");
            for o in &outlines {
                assert!(o.points.iter().all(|v| v.pos[0].is_finite() && v.pos[1].is_finite()), "{name} ({what}): {} has a point that is no number", o.name);
                let n = o.points.len();
                let pairs = if o.closed { n } else { n - 1 };
                let twice = (0..pairs).any(|i| o.points[i].pos == o.points[(i + 1) % n].pos);
                assert!(!twice, "{name} ({what}): {} has the same point twice in a row", o.name);
            }
        }
    }
}
