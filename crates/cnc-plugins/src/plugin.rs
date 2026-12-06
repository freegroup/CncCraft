//! A plugin: its file, what it asks for, and what it draws.

use crate::{engine, icon, outline, Outline, Param, Problem, Values};
use serde::Deserialize;

#[derive(Clone, Debug, PartialEq)]
pub struct Plugin {
    pub name: String,
    /// One sentence for the tooltip.
    pub help: String,
    pub icon: Vec<icon::Stroke>,
    pub params: Vec<Param>,
    source: String,
}

#[derive(Deserialize)]
struct Declared {
    #[serde(default)]
    name: Option<serde_json::Value>,
    #[serde(default)]
    help: Option<String>,
    icon: Vec<icon::Stroke>,
    params: Vec<serde_json::Value>,
}

impl Plugin {
    /// Read a plugin: run its file once and check what it declares.
    pub fn load(source: &str) -> Result<Plugin, Problem> {
        let declared: Declared = read(&engine::run(source, "__declare()")?)?;
        let name = declared.name.as_ref().and_then(|n| n.as_str()).map(str::trim).unwrap_or_default().to_string();
        if name.is_empty() {
            return Err(Problem::new(t!("„name“ fehlt")));
        }
        let params = declared.params.into_iter().map(Param::read).collect::<Result<_, _>>()?;
        Ok(Plugin { name, help: declared.help.unwrap_or_default(), icon: icon::checked(declared.icon)?, params, source: source.to_string() })
    }

    pub fn source(&self) -> &str {
        &self.source
    }

    /// The values to draw with: those given and the defaults of the rest, with their formulas worked out.
    pub fn worked_out(&self, values: &Values, vars: &dyn shape_edit::calc::Lookup) -> Result<Values, Problem> {
        self.params.iter().map(|p| Ok((p.id.clone(), p.worked_out(values.get(&p.id).unwrap_or(&p.default), vars)?))).collect()
    }

    /// What it draws with `values` (worked out, no formulas). A field not among them gets its default.
    pub fn draw(&self, values: &Values) -> Result<Vec<Outline>, Problem> {
        let mut all = Values::new();
        for p in &self.params {
            let value = values.get(&p.id).unwrap_or(&p.default);
            p.check(value)?;
            all.insert(p.id.clone(), value.clone());
        }
        let json = serde_json::to_string(&all).map_err(|e| Problem::new(e.to_string()))?;
        // as a string literal: what a text field holds can never become code
        let literal = serde_json::to_string(&json).map_err(|e| Problem::new(e.to_string()))?;
        outline::checked(read(&engine::run(&self.source, &format!("__draw(JSON.parse({literal}))"))?)?)
    }
}

fn read<T: serde::de::DeserializeOwned>(json: &str) -> Result<T, Problem> {
    serde_json::from_str(json).map_err(|e| Problem::new(e.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Kind, Value};
    use shape_edit::Shape;

    fn plugin(params: &str, draw: &str) -> Result<Plugin, Problem> {
        Plugin::load(&format!("export default {{\n  name: \"Test\",\n  params: {{ {params} }},\n  draw(v, cad) {{\n{draw}\n  }},\n}};"))
    }

    /// The outline as the shape it becomes.
    fn shape(o: &Outline) -> Shape {
        let g = shape_edit::Generated { plugin: String::new(), values: Values::new(), drawn: Values::new(), outlines: vec![o.clone()], origin: [0.0, 0.0], rotation: 0.0, mirrored: false };
        g.shapes().remove(0)
    }

    fn drawn(draw: &str) -> Result<Vec<Outline>, Problem> {
        plugin("", draw)?.draw(&Values::new())
    }

    #[test]
    fn a_plugin_may_write_to_the_console_which_says_nothing() {
        let plugin = Plugin::load(r#"export default { name: "C", params: {}, draw(v, cad) {
          console.log("drawing", 1, [2, 3]);
          console.warn("careful");
          console.error("oh");
          cad.circle("c", 0, 0, 5);
        } };"#)
        .unwrap();
        assert_eq!(plugin.draw(&Values::new()).unwrap().len(), 1);
    }

    #[test]
    fn the_fields_come_in_the_order_they_are_declared() {
        let p = plugin(r#"teeth: { label: "Zähne", type: "int", default: 20, min: 6, max: 200 }, bore: { label: "Bohrung", type: "length", default: "platte_d / 3" }, kind: { label: "Form", type: "choice", options: { a: "A", b: "B" }, default: "a" }, hub: { label: "Nabe", type: "bool", default: false }"#, "").unwrap();
        assert_eq!(p.params.iter().map(|p| p.id.as_str()).collect::<Vec<_>>(), ["teeth", "bore", "kind", "hub"]);
        assert_eq!((p.params[0].kind, &p.params[0].default, p.params[0].min), (Kind::Int, &Value::Number(20.0), Some(6.0)));
        assert_eq!(p.params[1].default, Value::formula("platte_d / 3"), "a formula is a fine default");
    }

    #[test]
    fn a_field_declared_wrongly_is_refused_and_named() {
        for (params, what) in [
            (r#"teeth: { label: "Z", type: "int" }"#, "teeth"),
            (r#"teeth: { type: "int", default: 1 }"#, "teeth"),
            (r#"teeth: { label: "Z", type: "whole", default: 1 }"#, "teeth"),
            (r#"teeth: { label: "Teeth", type: "int", default: 2, min: 6 }"#, "Teeth"),
            (r#"teeth: { label: "Teeth", type: "int", default: 2.5 }"#, "Teeth"),
            (r#"hub: { label: "Hub", type: "bool", default: 1 }"#, "Hub"),
            (r#"form: { label: "Form", type: "choice", default: "a" }"#, "form"),
            (r#"form: { label: "Form", type: "choice", options: { a: "A" }, default: "b" }"#, "Form"),
            (r#""a b": { label: "X", type: "int", default: 1 }"#, "a b"),
        ] {
            let problem = plugin(params, "").expect_err(params);
            assert!(problem.message.contains(what), "{params}: {}", problem.message);
        }
        assert!(Plugin::load("export default { name: ' ', draw() {} }").is_err(), "no name");
        assert!(Plugin::load("export default { name: 'x' }").is_err(), "no draw");
        assert!(Plugin::load("const x = 1;").is_err(), "no default export");
    }

    #[test]
    fn a_choice_keeps_its_options_in_the_order_the_plugin_gives_them() {
        let p = plugin(r#"look: { label: "L", type: "choice", default: "z", options: { z: "Z", a: "A", m: "M" } }, turn: { label: "T", type: "choice", default: "0", options: { "0": "0°", "180": "180°", "270": "270°", "90": "90°" } }"#, "").unwrap();
        let keys = |i: usize| p.params[i].options.iter().map(|(k, _)| k.as_str()).collect::<Vec<_>>();
        assert_eq!(keys(0), ["z", "a", "m"], "as written, not sorted");
        // JavaScript itself puts keys that are whole numbers first, ascending: that is the order the plugin gives
        assert_eq!(keys(1), ["0", "90", "180", "270"]);
        assert_eq!(p.params[1].option("90"), Some("90°"));
        assert!(plugin(r#"look: { label: "L", type: "choice", default: "a", options: ["a", "b"] }"#, "").is_err(), "options are key: text");
    }

    #[test]
    fn draw_gets_the_values_and_the_default_of_those_not_given() {
        let p = plugin(r#"w: { label: "W", type: "length", default: 10 }, h: { label: "H", type: "length", default: 5, max: 50 }, t: { label: "T", type: "text", default: "" }"#, r#"cad.polygon("a" + v.t, [[0, 0], [v.w, 0], [v.w, v.h]]);"#).unwrap();
        let mut values = Values::from([("w".to_string(), Value::Number(30.0))]);
        assert_eq!(p.draw(&values).unwrap()[0].points[2].pos, [30.0, 5.0]);
        // a text can not become code
        let nasty = "\"}]'`); throw 1; //\u{2028}";
        values.insert("t".into(), Value::Text(nasty.into()));
        assert_eq!(p.draw(&values).unwrap()[0].name, format!("a{nasty}"));
        values.insert("h".into(), Value::Number(51.0));
        assert!(p.draw(&values).is_err(), "beyond its limit");
    }

    #[test]
    fn hard_corners_make_a_path_open_or_closed() {
        let o = drawn(r#"cad.polygon("a", [[0, 0], [10, 0], [10, 10], [0, 0]]); cad.polyline("b", [[0, 0], [5, 5]]);"#).unwrap();
        let Shape::Path(a) = shape(&o[0]) else { panic!("a path") };
        assert!(a.closed && a.points.len() == 3, "the repeated first point is taken out: {:?}", a.points);
        let Shape::Path(b) = shape(&o[1]) else { panic!("a path") };
        assert!(!b.closed && b.points == [[0.0, 0.0], [5.0, 5.0]]);
    }

    #[test]
    fn each_corner_is_hard_or_bezier_on_its_own() {
        let o = drawn(r#"cad.polygon("a", [[0, 0], { x: 10, y: 0, tension: 0.5 }, [10, 10], { x: 0, y: 10, in: [2, 1], out: [0, -3] }]);"#).unwrap();
        let Shape::Spline(s) = shape(&o[0]) else { panic!("a spline") };
        assert!(s.closed);
        assert!(!s.nodes[0].smooth && s.nodes[0].cp_in == s.nodes[0].pos && s.nodes[0].cp_out == s.nodes[0].pos, "hard");
        // along [0, 0] → [10, 10], half of the 10 mm to each neighbour
        let h = 5.0 / 2f64.sqrt();
        let near = |a: [f64; 2], b: [f64; 2]| (a[0] - b[0]).hypot(a[1] - b[1]) < 1e-9;
        assert!(s.nodes[1].smooth && near(s.nodes[1].cp_in, [10.0 - h, -h]) && near(s.nodes[1].cp_out, [10.0 + h, h]), "{:?}", s.nodes[1]);
        assert!(!s.nodes[3].smooth && near(s.nodes[3].cp_in, [2.0, 11.0]) && near(s.nodes[3].cp_out, [0.0, 7.0]), "its own handles: {:?}", s.nodes[3]);
        // the ends of an open line have one neighbour only
        let o = drawn(r#"cad.polyline("a", [{ x: 0, y: 0, tension: 0.3 }, { x: 10, y: 0, tension: 0.3 }]);"#).unwrap();
        let Shape::Spline(s) = shape(&o[0]) else { panic!("a spline") };
        assert!(!s.closed && near(s.nodes[0].cp_out, [3.0, 0.0]) && near(s.nodes[0].cp_in, [0.0, 0.0]), "{:?}", s.nodes[0]);
    }

    #[test]
    fn a_slot_is_the_programs_own_slot() {
        let o = drawn(r#"cad.slot("a", 0, 0, 10, 0, 2);"#).unwrap();
        let Shape::Slot(s) = shape(&o[0]) else { panic!("a slot") };
        assert!(s.radius == 2.0 && s.line.points == [[0.0, 0.0], [10.0, 0.0]]);
        let o = drawn(r#"cad.slot("a", 3, 4, 3, 4, 2);"#).unwrap();
        assert!(matches!(shape(&o[0]), Shape::Spline(_)), "without a length it is a round hole");
    }

    #[test]
    fn what_can_not_be_drawn_is_refused() {
        for draw in [
            r#"cad.polygon("a", [[0, 0], [1, 1]])"#,
            r#"cad.polyline("a", [[0, 0]])"#,
            r#"cad.polyline("a", [[0, 0], [NaN, 1]])"#,
            r#"cad.polyline("a", [[0, 0], [1 / 0, 1]])"#,
            r#"cad.polyline("a", [[0, 0], { x: 1 }])"#,
            r#"cad.polyline("a", [[0, 0], { x: 1, y: 1, tension: 2 }])"#,
            r#"cad.polyline("", [[0, 0], [1, 1]])"#,
            r#"cad.polyline("a", [[0, 0], [1, 1]]); cad.polyline("a", [[0, 0], [1, 1]])"#,
            r#"cad.polyline("a", Array(200000).fill([0, 0]))"#,
            r#"cad.slot("a", 0, 0, 10, 0, 0)"#,
            r#"cad.slot("a", 0, 0, 10, 0, 1 / 0)"#,
        ] {
            assert!(drawn(draw).is_err(), "{draw}");
        }
    }

    #[test]
    fn an_error_names_its_line() {
        // line 5 is the first line of draw's body
        assert_eq!(drawn("let a = 1;\ncad.circel(a);").unwrap_err().line, Some(6));
        let syntax = Plugin::load("export default {\n  name: \"x\",\n  draw(v, cad) {\n    let = ;\n  },\n};").unwrap_err();
        assert_eq!(syntax.line, Some(4), "{syntax:?}");
    }

    #[test]
    fn the_same_values_always_draw_the_same_and_nothing_leaks_between_runs() {
        let p = plugin("", r#"globalThis.n = (globalThis.n ?? 0) + 1; cad.polyline("a", [[0, 0], [Math.random(), globalThis.n]]);"#).unwrap();
        let first = p.draw(&Values::new()).unwrap();
        assert_eq!(p.draw(&Values::new()).unwrap(), first);
        for gone in ["Date", "performance", "require", "process", "fetch", "std", "os"] {
            assert_eq!(drawn(&format!(r#"if (typeof {gone} !== "undefined") throw new Error("there");"#)).unwrap(), vec![], "{gone}");
        }
        assert!(Plugin::load("import fs from 'fs'; export default { name: 'x', draw() {} }").is_err());
    }

    #[test]
    fn the_languages_own_objects_are_there_without_an_import() {
        let o = drawn(
            r#"const points = Array.from({ length: 6 }, (_, i) => [Math.cos(i * Math.PI / 3), Math.sin(i * Math.PI / 3)].map(x => x * 10));
               const all = [Math, JSON, Object, Array, String, Number, Map, Set, RegExp, Symbol, Float64Array];
               if (all.some(x => x === undefined) || JSON.parse("[1]")[0] !== 1) throw new Error("missing");
               cad.polygon("hexagon", points);"#,
        )
        .unwrap();
        assert_eq!(o[0].points[0].pos, [10.0, 0.0]);
        assert!((o[0].points[1].pos[1] - 10.0 * (std::f64::consts::PI / 3.0).sin()).abs() < 1e-12);
    }

    #[test]
    fn an_icon_is_drawn_with_the_pen_and_there_is_always_one() {
        let p = Plugin::load("export default { name: 'x', draw() {}, icon(pen) { pen.solid(pen.disc(0, 0, 9)); pen.line([[0, 0], [5, 5]]); pen.node(1, 2); pen.dot(3, 4); pen.hollow(pen.rrect(0, 0, 10, 8, 2)); pen.outline(pen.polygon(6, 10)); } };").unwrap();
        use icon::Kind::*;
        assert_eq!(p.icon.iter().map(|s| s.kind).collect::<Vec<_>>(), [Solid, Line, Node, Solid, Hollow, Outline]);
        let r = &p.icon[4].points;
        assert!(r.iter().all(|[x, y]| x.abs() <= 5.0001 && y.abs() <= 4.0001) && r.len() == 24);
        assert!(!plugin("", "").unwrap().icon.is_empty(), "one is made up");
        assert!(Plugin::load("export default { name: 'x', draw() {}, icon(pen) { pen.line([[0, NaN], [1, 1]]); } };").is_err());
        assert!(Plugin::load("export default { name: 'x', draw() {}, icon(pen) { for (let i = 0; i < 1000; i++) pen.dot(0, 0); } };").is_err());
    }

    #[test]
    fn each_of_the_first_plugins_draws_with_its_defaults() {
        let all = crate::first();
        assert_eq!(all.keys().collect::<Vec<_>>(), ["gear"]);
        for (key, p) in &all {
            let values = p.worked_out(&Values::new(), &shape_edit::calc::NoVars).unwrap();
            assert!(!p.draw(&values).unwrap().is_empty() && !p.icon.is_empty() && !p.help.is_empty(), "{key}");
        }
    }

    #[test]
    fn plugins_draw_what_they_say() {
        let draw = |key: &str, values: &[(&str, f64)]| {
            let p = &match key {
                "circle" => Plugin::load(include_str!("../testdata/circle.js")).unwrap(),
                "triangle" => Plugin::load(include_str!("../testdata/triangle.js")).unwrap(),
                "house" => Plugin::load(include_str!("../testdata/house.js")).unwrap(),
                _ => crate::first()[key].clone(),
            };
            let values: Values = values.iter().map(|(k, v)| (k.to_string(), Value::Number(*v))).collect();
            p.draw(&p.worked_out(&values, &shape_edit::calc::NoVars).unwrap()).unwrap()
        };
        let names = |o: &[Outline]| o.iter().map(|o| o.name.clone()).collect::<Vec<_>>();
        let size = |o: &Outline| shape(o).bounds().map(|(lo, hi)| (((hi[0] - lo[0]) * 1e6).round() / 1e6, ((hi[1] - lo[1]) * 1e6).round() / 1e6)).unwrap();
        let circle = draw("circle", &[("diameter", 30.0)]);
        assert!(shape(&circle[0]).contours()[0].pts.iter().all(|p| (p[0].hypot(p[1]) - 15.0).abs() < 0.01), "round");
        let triangle = draw("triangle", &[("width", 80.0), ("height", 30.0)]);
        assert_eq!((names(&triangle), size(&triangle[0]), triangle[0].points.len()), (vec!["triangle".into(), "hole".into()], (80.0, 30.0), 3));
        let house = draw("house", &[]);
        assert_eq!((names(&house), size(&house[0])), (vec!["house".into(), "door".into(), "window".into()], (60.0, 65.0)));
        assert!(matches!(shape(&house[1]), Shape::Spline(_)) && matches!(shape(&draw("house", &[("round", 0.0)])[1]), Shape::Path(_)), "the door's arch is round, or not");
        let gear = draw("gear", &[("teeth", 8.0), ("diameter", 60.0), ("depth", 6.0)]);
        assert_eq!((names(&gear), gear[0].points.len()), (vec!["gear".into(), "bore".into()], 32));
        assert!(gear[0].points.iter().all(|v| [24.0, 30.0].iter().any(|r| (v.pos[0].hypot(v.pos[1]) - r).abs() < 1e-9)));
        assert!(drawn("cad.circle('a', 0, 0, 0)").is_err() && drawn("cad.circle('a', 0, 0)").is_err());
    }

    #[test]
    fn the_sign_is_as_large_as_asked_and_its_corners_are_round() {
        let sign = &Plugin::load(include_str!("../testdata/sign.js")).unwrap();
        let draw = |w: f64, h: f64, r: f64, style: &str| {
            let v = Values::from([("width".into(), Value::Number(w)), ("height".into(), Value::Number(h)), ("corner".into(), Value::Number(r)), ("style".into(), Value::Text(style.into()))]);
            sign.draw(&v).unwrap()
        };
        for style in ["round", "cut"] {
            let o = draw(120.0, 60.0, 10.0, style);
            assert_eq!(o.iter().map(|o| o.name.as_str()).collect::<Vec<_>>(), ["plate", "hole 1", "hole 2", "hole 3", "hole 4"]);
            let (lo, hi) = shape(&o[0]).bounds().unwrap();
            assert!((lo[0] + 60.0).abs() < 1e-6 && (hi[0] - 60.0).abs() < 1e-6 && (lo[1] + 30.0).abs() < 1e-6 && (hi[1] - 30.0).abs() < 1e-6, "{style}: {lo:?} {hi:?}");
            // a round corner: every point lies on its arc; a cut one is one straight line between its ends
            let pts = shape(&o[0]).contours()[0].pts.clone();
            let corner: Vec<f64> = pts.iter().filter(|p| p[0] > 50.0 && p[1] > 20.0).map(|p| (p[0] - 50.0).hypot(p[1] - 20.0)).collect();
            if style == "round" {
                assert!(corner.len() > 10 && corner.iter().all(|r| (r - 10.0).abs() < 0.02), "{style}: {corner:?}");
            } else {
                let at = |q: [f64; 2]| pts.iter().position(|p| (p[0] - q[0]).abs() < 1e-9 && (p[1] - q[1]).abs() < 1e-9);
                assert!(corner.is_empty() && at([60.0, 20.0]).zip(at([50.0, 30.0])).is_some_and(|(a, b)| b == a + 1), "{style}: {pts:?}");
            }
            // the hole is round
            assert!(shape(&o[1]).contours()[0].pts.iter().all(|p| ((p[0] + 50.0).hypot(p[1] + 20.0) - 2.5).abs() < 0.01));
        }
        // a radius larger than the sign, and none
        for r in [500.0, 0.0] {
            let (lo, hi) = shape(&draw(40.0, 20.0, r, "round")[0]).bounds().unwrap();
            assert!((hi[0] - lo[0] - 40.0).abs() < 1e-6 && (hi[1] - lo[1] - 20.0).abs() < 1e-6, "{r}");
        }
    }

    #[test]
    fn a_runaway_plugin_is_stopped() {
        let started = std::time::Instant::now();
        assert!(drawn("for (;;) {}").is_err());
        assert!(drawn("try { for (;;) {} } catch (e) { for (;;) {} }").is_err(), "it can not catch that");
        assert!(drawn("const a = []; for (;;) a.push(new Array(1000).fill(1));").is_err());
        assert!(drawn("const f = () => f() + 1; f();").is_err());
        assert!(started.elapsed() < std::time::Duration::from_secs(20));
    }
}
