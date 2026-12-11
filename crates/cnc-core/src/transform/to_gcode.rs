//! From the program's toolpaths to G-code: the machine file's envelope (units, job start and end)
//! and the hooks of a post-processor around and between the toolpaths' moves.

use super::frame;
use crate::gcode::PostProcessor;
use crate::toolpath::{Job, Toolpath};

fn expand(s: &str, ctx: &HookCtx) -> String {
    if s.is_empty() {
        return String::new();
    }
    let out = s
        .replace("{tool_number}", &ctx.tool_number.to_string())
        .replace("{rpm}", &ctx.rpm.to_string())
        .replace("{safe_z}", &ctx.fmt(ctx.safe_z))
        .replace("{home_z}", &ctx.fmt(ctx.home_z));
    let mut result = String::new();
    for line in out.lines() {
        let trimmed = line.trim();
        if !trimmed.is_empty() {
            for one in one_command_a_line(&semicolon_comments(line.trim_start())) {
                result.push_str(&one);
                result.push('\n');
            }
        }
    }
    result
}

/// `line` (its comment after a `;`) with each command on a line of its own: a new line starts at
/// every G or M word that follows another G or M word; the words without a command of their own
/// (coordinates, F, S, T, P …) stay with the one before. `G90 G17` becomes two lines, `T1 M6`,
/// `S18000 M3`, `G4 P3` and `G0 X1 Y2` stay one. The comment stays with the last.
// WHY: some controls (RichAuto A11, #140) freeze on several commands in one line; one a line is
// read by every control
fn one_command_a_line(line: &str) -> Vec<String> {
    let (code, comment) = match line.find(';') {
        Some(i) => (&line[..i], Some(&line[i..])),
        None => (line, None),
    };
    // WHY left as it is: a parameter or an expression ([…], #1) is no plain word to be split at
    if code.contains(['[', '#', '(']) {
        return vec![line.to_string()];
    }
    let mut words: Vec<String> = Vec::new();
    for c in code.chars().filter(|c| !c.is_whitespace()) {
        match words.last_mut() {
            Some(w) if !c.is_ascii_alphabetic() => w.push(c),
            _ => words.push(c.to_string()),
        }
    }
    let command = |w: &str| w.starts_with(['G', 'g', 'M', 'm']);
    let mut lines: Vec<Vec<String>> = Vec::new();
    for w in words {
        match lines.last_mut() {
            Some(l) if !(command(&w) && l.iter().any(|x| command(x))) => l.push(w),
            _ => lines.push(vec![w]),
        }
    }
    let mut out: Vec<String> = lines.into_iter().map(|l| l.join(" ")).collect();
    match (out.last_mut(), comment) {
        (Some(last), Some(c)) => *last = format!("{last} {c}"),
        (None, Some(c)) => out.push(c.to_string()),
        _ => {}
    }
    out
}

/// A line with every comment written after a semicolon: a `(comment)` in the post-processor's own
/// text moves behind the code of its line (all comments in the files are `;` comments).
fn semicolon_comments(line: &str) -> String {
    let (code_part, tail) = match line.find(';') {
        Some(i) => (&line[..i], Some(line[i + 1..].trim())),
        None => (line, None),
    };
    let (mut code, mut notes) = (String::new(), Vec::new());
    let mut chars = code_part.chars();
    while let Some(c) = chars.next() {
        if c == '(' {
            let mut note = String::new();
            for d in chars.by_ref() {
                if d == ')' {
                    break;
                }
                note.push(d);
            }
            notes.push(note.trim().to_string());
        } else {
            code.push(c);
        }
    }
    if let Some(t) = tail {
        notes.push(t.to_string());
    }
    let code = code.trim_end();
    let notes: Vec<&str> = notes.iter().map(String::as_str).filter(|n| !n.is_empty()).collect();
    match (code.is_empty(), notes.is_empty()) {
        (_, true) => code.to_string(),
        (true, false) => format!("; {}", notes.join(" ")),
        (false, false) => format!("{code} ; {}", notes.join(" ")),
    }
}

/// A value carried into a G-code comment (a name, a material) made safe: every line break (and any
/// other control character) becomes a space, so a crafted value like "Profil\nG0 X999" cannot start
/// a fresh line and become an executable one. The value always sits after the `;` that opens its
/// comment line, so an inner `;`, `(` or `)` stays harmless text and is kept as written.
fn gcode_comment(name: &str) -> String {
    name.chars().map(|c| if c.is_control() { ' ' } else { c }).collect::<String>().trim().to_string()
}

struct HookCtx {
    tool_number: u32,
    rpm: u32,
    safe_z: f64,
    home_z: f64,
    k: f64,
}

impl HookCtx {
    fn fmt(&self, v: f64) -> String {
        coord(v, self.k)
    }
}

/// The cutter's height (mm, as the moves have it) after `block`, a hook's lines as written, when
/// it was `z_at` before. Unknown after anything that hands the machine to the operator — a pause
/// (M0, M1) or a tool change (M6), after which Z is often zeroed anew — or switches to relative
/// moves (G91); the last Z the block goes to when it names one; else as before.
// WHY (#4): after a tool change the next toolpath's first rapid went X, Y and Z at once from a
// height nothing in the file knew
fn height_after(block: &str, mut z_at: Option<f64>, k: f64) -> Option<f64> {
    for line in block.lines() {
        let code = line.split(';').next().unwrap_or("").to_ascii_uppercase();
        let mut words: Vec<(char, String)> = Vec::new();
        for c in code.chars().filter(|c| !c.is_whitespace()) {
            match words.last_mut() {
                Some((_, n)) if !c.is_ascii_alphabetic() => n.push(c),
                _ => words.push((c, String::new())),
            }
        }
        let number = |n: &str| n.parse::<f64>().ok();
        for (letter, n) in &words {
            match (letter, number(n)) {
                ('M', Some(v)) if [0.0, 1.0, 6.0].contains(&v) => z_at = None,
                ('G', Some(v)) if v == 91.0 => return None,
                ('Z', Some(v)) => z_at = Some(v / k),
                _ => {}
            }
        }
    }
    z_at
}

/// A coordinate as written: millimetres with three decimals, inches (`k` < 1) with four.
fn coord(v: f64, k: f64) -> String {
    let digits = if k < 1.0 { 4 } else { 3 };
    let text = format!("{:.digits$}", v * k);
    // WHY: a value a hair below zero (after taking off the centre datum, say) rounds to "-0.000";
    // it is zero, and a strict controller may refuse the sign
    match text.strip_prefix('-') {
        Some(rest) if rest.bytes().all(|b| b == b'0' || b == b'.') => rest.to_string(),
        _ => text,
    }
}

/// The first line of finished G-code with a brace among its commands (before its `;`): a
/// placeholder the post-processor could not fill in.
// WHY: "G0 Z{saef_z}" would stop the controller mid-file (#36); in a comment it does no harm
pub fn brace_in_code(gcode: &str) -> Option<String> {
    gcode.lines().find(|l| l.split(';').next().is_some_and(|code| code.contains(['{', '}']))).map(|l| l.trim().to_string())
}

/// Whether the toolpaths can be written: every coordinate, feed and speed, and the job's heights,
/// must be real numbers. Else why not, naming the toolpath.
// WHY: NaN or infinity would come out as "XNaN" or "Xinf", which stops the controller in the
// middle of the file, the cutter in the material
pub fn check(job: &Job, paths: &[&Toolpath]) -> Result<(), String> {
    if ![job.width, job.height, job.thickness, job.safe_z, job.home_height()].iter().all(|v| v.is_finite()) {
        return Err(t!("Der Job enthält eine ungültige Zahl (NaN oder unendlich): nichts exportiert"));
    }
    for tp in paths {
        let tool = [tp.tool.feed, tp.tool.plunge, tp.tool.rpm as f64, tp.tool.diameter];
        if !tool.iter().chain(tp.moves.iter().flat_map(|m| m.to.iter())).all(|v| v.is_finite()) {
            return Err(t!("„%{name}“ enthält eine ungültige Zahl (NaN oder unendlich): nichts exportiert", name = tp.name));
        }
        // WHY: "S0 M3" would plunge a standing cutter into the material (#16)
        if tp.tool.rpm == 0 {
            return Err(t!("„%{name}“: Drehzahl 0 U/min, die Spindel stünde still: nichts exportiert", name = tp.name));
        }
    }
    Ok(())
}

/// What the header of a file says besides the job and the toolpaths.
#[derive(Default, Clone)]
pub struct ExportMeta {
    /// Which toolpaths were chosen to be exported ("Sichtbare Werkzeugwege (4)").
    pub scope: Option<String>,
    /// This file is number `n` of `m` (one file for each tool).
    pub file: Option<(usize, usize)>,
    /// The tool number of each toolpath, when the file is part of a bigger job (one file for each
    /// tool); else they are counted in this file.
    pub tool_numbers: Option<Vec<u32>>,
    /// The job's material: its name goes into the header, and toolpaths that feed faster than it
    /// takes are warned about. Without it the material's key is written.
    pub material: Option<crate::materials::Material>,
}

#[cfg(test)]
pub fn write(job: &Job, paths: &[&Toolpath], pp: &PostProcessor) -> String {
    write_with_meta(job, paths, pp, &ExportMeta::default())
}

pub fn write_with_meta(job: &Job, paths: &[&Toolpath], pp: &PostProcessor, meta: &ExportMeta) -> String {
    build(job, paths, pp, meta).0
}

/// The G-code, and the line (counted from 0) where each toolpath's own part starts.
pub fn write_with_sections(job: &Job, paths: &[&Toolpath], pp: &PostProcessor) -> (String, Vec<usize>) {
    build(job, paths, pp, &ExportMeta::default())
}

const RULE_WIDTH: usize = 76;
const LABEL_WIDTH: usize = 20;

fn minutes_text(min: f64) -> String {
    let s = (min * 60.0).round() as i64;
    if s >= 3600 {
        format!("{}:{:02}:{:02}", s / 3600, (s / 60) % 60, s % 60)
    } else {
        format!("{}:{:02}", s / 60, s % 60)
    }
}

/// The language the file's comments are written in: the interface's when its letters are Latin,
/// else English.
// WHY: `ascii` turns every other letter into '?' (GRBL takes the bytes from 0x80 up as realtime
// commands), so a Chinese header would be nothing but question marks
fn comment_locale() -> String {
    let current = rust_i18n::locale().to_string();
    if matches!(current.as_str(), "de" | "en") { current } else { "en".into() }
}

/// [`t!`] in the language of the file's comments ([`comment_locale`]).
macro_rules! ct {
    ($key:expr) => {
        t!($key, locale = &comment_locale())
    };
    ($key:expr, $($name:ident = $value:expr),+ $(,)?) => {
        t!($key, locale = &comment_locale(), $($name = $value),+)
    };
}

/// The comment block at the top of every file: where it comes from, the workpiece, the tools
/// with all their settings and the toolpaths. Every line is a `;` comment.
fn header(job: &Job, paths: &[&Toolpath], pp: &PostProcessor, meta: &ExportMeta) -> String {
    let rule = format!("; {}\n", "=".repeat(RULE_WIDTH));
    let thin = format!(";   {}\n", "-".repeat(RULE_WIDTH - 2));
    // every value in a header line goes through gcode_comment, so a name carried in from a project
    // (material, post-processor, tool or toolpath) can never smuggle a newline and a raw G-code line
    // into the file — the sanitising sits here, once, for every comment value
    let row = |label: String, value: String| format!(";     {label:<LABEL_WIDTH$}{}\n", gcode_comment(&value));
    let sub = |label: String, value: String| format!(";         {label:<LABEL_WIDTH$}{}\n", gcode_comment(&value));
    // the header speaks the document's unit, as the moves below do
    let u = job.unit();
    let mm = |v: f64| u.len(v);
    let mut h = String::new();
    h.push_str(&rule);
    h.push_str(&format!(";   CncCraft {}  ·  G-Code\n", env!("CNCCRAFT_VERSION")));
    h.push_str(";   https://github.com/freegroup/CncCraft\n");
    h.push_str(&rule);

    h.push_str(";\n");
    h.push_str(&format!(";   {}\n", ct!("DATEI")));
    h.push_str(&thin);
    h.push_str(&row(ct!("Erstellt"), chrono::Local::now().format("%Y-%m-%d %H:%M:%S").to_string()));
    h.push_str(&row(ct!("Postprozessor"), pp.label()));
    if let Some(scope) = &meta.scope {
        h.push_str(&row(ct!("Export"), scope.clone()));
    }
    if let Some((n, m)) = meta.file {
        h.push_str(&row(ct!("Datei"), ct!("%{n} von %{m}", n = n, m = m)));
    }

    h.push_str(";\n");
    h.push_str(&format!(";   {}\n", ct!("WERKSTÜCK")));
    h.push_str(&thin);
    h.push_str(&row(ct!("Größe (X × Y × Z)"), format!("{} × {} × {}", u.num(job.width), u.num(job.height), u.len(job.thickness))));
    h.push_str(&row(ct!("Material"), meta.material.as_ref().map_or_else(|| job.material.clone(), |m| m.shown_name_in(&comment_locale()))));
    h.push_str(&row(
        ct!("Nullpunkt XY"),
        match job.datum {
            crate::toolpath::Datum::LowerLeft => ct!("unten links"),
            crate::toolpath::Datum::Center => ct!("Mitte"),
        },
    ));
    h.push_str(&row(
        ct!("Nullpunkt Z"),
        match job.z_zero {
            crate::toolpath::ZZero::MaterialSurface => ct!("Materialoberfläche"),
            crate::toolpath::ZZero::MachineBed => ct!("Maschinentisch"),
        },
    ));
    h.push_str(&row(ct!("Sichere Höhe"), mm(job.safe_z)));
    h.push_str(&row(ct!("Referenzhöhe"), mm(job.home_height())));
    h.push_str(&row(ct!("Einheiten"), if job.inches { ct!("Zoll (G20)") } else { ct!("Millimeter (G21)") }));

    // every tool once, in the order it is first used, with its number
    let numbers = tool_numbers(paths, meta);
    let mut tools: Vec<(u32, &crate::tools::Tool)> = vec![];
    for (tp, &nr) in paths.iter().zip(&numbers) {
        if !tools.iter().any(|(n, _)| *n == nr) {
            tools.push((nr, &tp.tool));
        }
    }
    h.push_str(";\n");
    h.push_str(&format!(";   {}\n", ct!("WERKZEUGE")));
    h.push_str(&thin);
    for (n, (nr, tool)) in tools.iter().enumerate() {
        if n > 0 {
            h.push_str(";\n");
        }
        h.push_str(&format!(";     T{nr}  {}\n", gcode_comment(&crate::tools::shown_name_in(&tool.name, &comment_locale()))));
        h.push_str(&sub(ct!("Typ"), ct!(tool.kind.german_group())));
        h.push_str(&sub(ct!("Durchmesser"), mm(tool.diameter)));
        if matches!(tool.kind, crate::tools::ToolKind::VBit | crate::tools::ToolKind::Drill) {
            h.push_str(&sub(ct!("Spitzenwinkel"), format!("{:.0}°", tool.angle)));
        }
        h.push_str(&sub(ct!("Drehzahl"), format!("{} {}", tool.rpm, ct!("U/min"))));
        h.push_str(&sub(ct!("Vorschub"), u.feed(tool.feed)));
        h.push_str(&sub(ct!("Eintauchen"), u.feed(tool.plunge)));
        h.push_str(&sub(ct!("Zustellung"), mm(tool.stepdown)));
        h.push_str(&sub(ct!("Querzustellung"), mm(tool.stepover)));
    }

    h.push_str(";\n");
    h.push_str(&format!(";   {}\n", ct!("WERKZEUGWEGE")));
    h.push_str(&thin);
    // a table: one line for each toolpath, the columns as wide as their longest entry
    let mut table: Vec<[String; 6]> = vec![[ct!("Nr."), ct!("Name"), ct!("Strategie"), ct!("Werkzeug"), ct!("Tiefe (Start → Schnitt)"), ct!("Zeit")]];
    let mut total = 0.0;
    for (n, (tp, nr)) in paths.iter().zip(&numbers).enumerate() {
        let minutes = tp.stats().minutes;
        total += minutes;
        table.push([(n + 1).to_string(), gcode_comment(&tp.name), ct!(tp.strategy.label_key()).to_string(), format!("T{nr}"), format!("{} → {}", u.num(tp.start_depth), u.len(tp.cut_depth)), minutes_text(minutes)]);
    }
    let widths: Vec<usize> = (0..6).map(|c| table.iter().map(|r| r[c].chars().count()).max().unwrap_or(0)).collect();
    for (i, r) in table.iter().enumerate() {
        let cells: Vec<String> = r.iter().zip(&widths).map(|(cell, w)| format!("{cell:<w$}")).collect();
        h.push_str(&format!(";     {}\n", cells.join("   ").trim_end()));
        if i == 0 {
            h.push_str(&format!(";     {}\n", widths.iter().map(|w| "-".repeat(*w)).collect::<Vec<_>>().join("   ")));
        }
    }
    h.push_str(";\n");
    h.push_str(&format!(";     {}  {}\n", ct!("Gesamte Fräszeit:"), minutes_text(total)));
    if let Some(material) = &meta.material {
        let warnings = beyond_material(paths, material, u);
        if !warnings.is_empty() {
            h.push_str(";\n");
            h.push_str(&format!(";   {}\n", ct!("ACHTUNG: ZU SCHNELL ODER ZU TIEF FÜR DAS MATERIAL")));
            h.push_str(&thin);
            h.push_str(&format!(
                ";     {}\n",
                gcode_comment(&ct!("%{material} verträgt höchstens %{max} und %{pct} % des Fräser-Ø je Durchgang.", material = material.shown_name_in(&comment_locale()), max = u.feed(material.max_feed), pct = format!("{:.0}", material.depth_ratio * 100.0)))
            ));
            for w in warnings {
                h.push_str(&format!(";     {w}\n"));
            }
        }
    }
    h.push_str(&rule);
    h
}

/// One line for each toolpath that feeds or plunges faster than `material` takes, or cuts deeper
/// per pass than it takes (only too fast or too deep: slower and shallower are never a problem).
fn beyond_material(paths: &[&Toolpath], material: &crate::materials::Material, u: shape_edit::units::Unit) -> Vec<String> {
    let mut out = vec![];
    for (n, tp) in paths.iter().enumerate() {
        let mut what = vec![];
        if material.feed_exceeded(tp.tool.feed).is_some() {
            what.push(ct!("Vorschub %{v}", v = u.feed(tp.tool.feed)));
        }
        if material.feed_exceeded(tp.tool.plunge).is_some() {
            what.push(ct!("Eintauchen %{v}", v = u.feed(tp.tool.plunge)));
        }
        // a drill's depth per stroke is not a cut along the material
        if tp.tool.kind != crate::tools::ToolKind::Drill {
            if let Some(max) = material.depth_exceeded(tp.tool.stepdown, tp.tool.diameter) {
                what.push(ct!("Zustellung %{v} (höchstens %{max})", v = u.len(tp.tool.stepdown), max = u.len(max)));
            }
        }
        if !what.is_empty() {
            out.push(format!("{} {} „{}“: {}", ct!("Nr."), n + 1, gcode_comment(&tp.name), what.join(", ")));
        }
    }
    out
}

/// The tool number of each toolpath: given by the caller, else every different tool numbered in
/// the order it is first used.
fn tool_numbers(paths: &[&Toolpath], meta: &ExportMeta) -> Vec<u32> {
    match &meta.tool_numbers {
        Some(n) if n.len() == paths.len() => n.clone(),
        _ => crate::toolgroups::numbers(&paths.iter().map(|t| &t.tool).collect::<Vec<_>>()),
    }
}

fn build(job: &Job, paths: &[&Toolpath], pp: &PostProcessor, meta: &ExportMeta) -> (String, Vec<usize>) {
    let numbers = tool_numbers(paths, meta);
    let (k, [dx, dy, dz]) = frame(job);
    let f = |v: f64| coord(v, k);
    let mut sections = Vec::with_capacity(paths.len());
    let mut s = String::new();
    s.push_str(&header(job, paths, pp, meta));
    s.push('\n');
    s.push_str(if job.inches { "G20\n" } else { "G21\n" });

    if let Some(first) = paths.first() {
        let ctx = HookCtx { tool_number: numbers[0], rpm: first.tool.rpm, safe_z: job.safe_z + dz, home_z: job.home_height() + dz, k };
        let block = expand(&pp.job_start, &ctx);
        if !block.is_empty() {
            s.push_str(&ct!("; -- Job Start --\n"));
            s.push_str(&block);
        }
    }

    let mut first = true;
    let mut last_nr: Option<u32> = None;
    // WHY the height is tracked here, over all toolpaths, and starts unknown: before the first
    // move nothing in the file says where the cutter is — most likely where it was zeroed, on the
    // stock — and a post-processor's job start may be empty. So the first move is Z alone (#3).
    let mut z_at: Option<f64> = None;
    let lift = job.home_height() + dz;
    for (tp, &nr) in paths.iter().zip(&numbers) {
        let ctx = HookCtx { tool_number: nr, rpm: tp.tool.rpm, safe_z: job.safe_z + dz, home_z: job.home_height() + dz, k };

        // a tool change only where the tool number really changes — two paths with the same cutter
        // must not emit a second T#/M6 (and the extra stop its post-processor may add)
        let tool_changed = last_nr != Some(nr);
        if !first && pp.tool_change && tool_changed {
            let block = expand(&pp.on_tool_change, &ctx);
            if !block.is_empty() {
                s.push_str(&ct!("; -- Werkzeugwechsel --\n"));
                s.push_str(&block);
                z_at = height_after(&block, z_at, k);
            } else {
                s.push_str("M5\n");
                s.push_str(&format!("T{nr} M6\n"));
                z_at = None;
            }
        } else if first && pp.tool_change {
            s.push_str(&format!("T{nr} M6\n"));
        }
        last_nr = Some(nr);

        sections.push(s.bytes().filter(|b| *b == b'\n').count());
        // the name goes out as a G-code comment: strip anything that could end the comment or start
        // a new line, so a crafted name (e.g. "Profil\nG0 X999") cannot inject an executable move
        s.push_str(&format!("; {} – {}\n", gcode_comment(&tp.name), gcode_comment(&crate::tools::shown_name_in(&tp.tool.name, &comment_locale()))));
        s.push_str(&format!("S{} M3\n", tp.tool.rpm));

        let block = expand(&pp.before_path, &ctx);
        if !block.is_empty() {
            s.push_str(&block);
            z_at = height_after(&block, z_at, k);
        }

        first = false;
        let mut last_f = -1.0;
        let mut prev = [f64::NAN; 3];
        for m in &tp.moves {
            let p = [m.to[0] + dx, m.to[1] + dy, m.to[2] + dz];
            if z_at.is_none() {
                s.push_str(&format!("G0 Z{}\n", f(lift)));
                (z_at, prev[2]) = (Some(lift), lift);
            }
            // a rapid that goes sideways and down at once: sideways first at the height it is at,
            // then down — never a slanted rapid towards the stock
            let sideways = (0..2).any(|i| prev[i].is_nan() || (prev[i] - p[i]).abs() > 1e-6);
            if m.rapid && sideways && z_at.is_some_and(|z| p[2] < z - 1e-6) {
                s.push_str(&format!("G0 X{} Y{}\n", f(p[0]), f(p[1])));
                (prev[0], prev[1]) = (p[0], p[1]);
            }
            let mut line = String::from(if m.rapid { "G0" } else { "G1" });
            for (i, a) in ["X", "Y", "Z"].iter().enumerate() {
                if prev[i].is_nan() || (prev[i] - p[i]).abs() > 1e-6 {
                    line.push_str(&format!(" {a}{}", f(p[i])));
                }
            }
            if line.len() == 2 {
                continue;
            }
            if !m.rapid {
                let rate = tp.feed_rate(prev, p);
                // WHY: a ramp's feed follows its slope (#19) and differs a hair from segment to
                // segment; only a change the file can show is written
                if ((rate - last_f) * k).abs() >= 0.05 {
                    line.push_str(&format!(" F{:.1}", rate * k));
                    last_f = rate;
                }
            }
            s.push_str(&line);
            s.push('\n');
            prev = p;
            z_at = Some(p[2]);
        }

        let block = expand(&pp.after_path, &ctx);
        if !block.is_empty() {
            s.push_str(&block);
            z_at = height_after(&block, z_at, k);
        }
    }

    if let Some(last) = paths.last() {
        let ctx = HookCtx { tool_number: numbers[numbers.len() - 1], rpm: last.tool.rpm, safe_z: job.safe_z + dz, home_z: job.home_height() + dz, k };
        let block = expand(&pp.job_end, &ctx);
        if !block.is_empty() {
            s.push_str(&ct!("; -- Job Ende --\n"));
            s.push_str(&block);
        }
    }

    s.push_str("M30\n");
    let code = finish(&ascii(&s), &mut sections, pp);
    (code, sections)
}

/// `text` as the post-processor wants it: without comments and blank lines unless it documents,
/// without spaces when it compresses, every line ended by CR LF. `sections` (lines of `text`)
/// are moved to where those lines are now.
// WHY CR LF always: the hand-held controls (RichAuto, #140) read DOS files, and every other
// control and G-code sender takes CR LF as well
fn finish(text: &str, sections: &mut [usize], pp: &PostProcessor) -> String {
    let mut out = String::with_capacity(text.len() + text.len() / 16);
    // for each line of `text`, the number of lines kept before it
    let mut kept_before = Vec::new();
    let mut kept = 0;
    for line in text.lines() {
        kept_before.push(kept);
        let (code, comment) = match line.find(';') {
            Some(i) => (line[..i].trim_end(), Some(&line[i..])),
            None => (line, None),
        };
        let code = if pp.compress { code.split_whitespace().collect::<String>() } else { code.to_string() };
        let line = match comment {
            Some(c) if pp.document && code.is_empty() => c.to_string(),
            Some(c) if pp.document => format!("{code} {c}"),
            _ => code,
        };
        if !pp.document && line.is_empty() {
            continue;
        }
        out.push_str(&line);
        out.push_str("\r\n");
        kept += 1;
    }
    kept_before.push(kept);
    for at in sections {
        *at = kept_before[(*at).min(kept_before.len() - 1)];
    }
    out
}

/// The text in plain ASCII: GRBL takes every byte from 0x80 up as a realtime command (feed and
/// spindle overrides, safety door), even inside a comment. The line breaks stay, so line numbers do.
fn ascii(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            c if c.is_ascii() => out.push(c),
            'ä' => out.push_str("ae"),
            'ö' => out.push_str("oe"),
            'ü' => out.push_str("ue"),
            'Ä' => out.push_str("Ae"),
            'Ö' => out.push_str("Oe"),
            'Ü' => out.push_str("Ue"),
            'ß' => out.push_str("ss"),
            '×' => out.push('x'),
            '·' | '–' | '—' => out.push('-'),
            '→' => out.push_str("->"),
            '°' => out.push_str("deg"),
            'Ø' => out.push('D'),
            '…' => out.push_str("..."),
            '„' | '“' | '”' => out.push('"'),
            '‚' | '‘' | '’' => out.push('\''),
            _ => out.push('?'),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use shape_edit::Guid;
    use super::*;
    use crate::gcode::builtins;
    use crate::toolpath::{self, Move, Strategy};
    use crate::tools::{Tool, ToolKind};

    fn job() -> Job {
        Job::default()
    }

    fn tool() -> Tool {
        Tool { name: "Test".into(), kind: ToolKind::EndMill, diameter: 6.0, angle: 0.0, feed: 1000.0, plunge: 300.0, rpm: 18000, stepdown: 2.0, stepover: 2.4 }
    }

    fn simple_toolpath() -> Toolpath {
        Toolpath {
            name: "Profil".into(),
            strategy: Strategy::Profile { side: toolpath::Side::Outside, climb: true, tabs: false, tab_count: 0 },
            tool: tool(),
            start_depth: 0.0,
            cut_depth: 3.0,
            start_expr: None,
            cut_expr: None,
            shape_ids: vec![],
            parts: vec![],
            visible: true,
            ramp_angle: 0.0,
            moves: vec![
                Move { to: [0.0, 0.0, 10.0], rapid: true },
                Move { to: [0.0, 0.0, 5.0], rapid: true },
                Move { to: [50.0, 30.0, 5.0], rapid: true },
                Move { to: [50.0, 30.0, 0.5], rapid: true },
                Move { to: [50.0, 30.0, -2.0], rapid: false },
                Move { to: [80.0, 30.0, -2.0], rapid: false },
                Move { to: [80.0, 30.0, 5.0], rapid: true },
                Move { to: [0.0, 0.0, 5.0], rapid: true },
                Move { to: [0.0, 0.0, 10.0], rapid: true },
            ],
            problems: vec![],
            open_shapes: vec![],
        }
    }

    /// A profile toolpath around a 20 × 10 rectangle at `centre`, worked out for real.
    fn profile_around(id: Guid, centre: [f64; 2], items: &mut Vec<shape_edit::Item>, job: &Job) -> Toolpath {
        items.push(shape_edit::Item::new(id, shape_edit::Rect::new(centre, 20.0, 10.0)));
        let mut tp = simple_toolpath();
        tp.shape_ids = vec![id];
        tp.compute(job, items);
        tp
    }


    #[test]
    fn toolpaths_never_visit_home_and_only_travel_at_safe_z() {
        let j = job();
        let mut items = vec![];
        let a = profile_around(Guid::from(1), [50.0, 50.0], &mut items, &j);
        let b = profile_around(Guid::from(2), [150.0, 100.0], &mut items, &j);
        for tp in [&a, &b] {
            assert!(!tp.moves.is_empty());
            assert!(tp.moves[0].rapid && (tp.moves[0].to[2] - j.safe_z).abs() < 1e-9, "starts by going to safe_z over the first cut: {:?}", tp.moves[0]);
            assert!(tp.moves.iter().all(|m| m.to[0].hypot(m.to[1]) > 1.0), "no move to 0/0");
            // sideways rapids happen at safe_z or above, never lower
            let mut prev = tp.moves[0].to;
            for m in &tp.moves {
                if m.rapid && (m.to[0] != prev[0] || m.to[1] != prev[1]) {
                    assert!(prev[2] >= j.safe_z - 1e-9 && m.to[2] >= j.safe_z - 1e-9, "sideways rapid below safe_z: {prev:?} -> {:?}", m.to);
                }
                prev = m.to;
            }
            let (last, before) = (tp.moves[tp.moves.len() - 1], tp.moves[tp.moves.len() - 2]);
            assert!(last.rapid && (last.to[2] - j.safe_z).abs() < 1e-9 && last.to[..2] == before.to[..2], "ends lifting straight up to safe_z: {last:?}");
        }
        // then the file: from one toolpath to the next, and at the end, the machine never goes to 0/0
        let code = write(&j, &[&a, &b], &builtins()[1]);
        assert!(!code.contains("X0.000 Y0.000"), "{code}");
        let lines: Vec<&str> = code.lines().collect();
        let travel = lines.iter().position(|l| l.starts_with("G0 X")).expect("a first travel move");
        // home height first, then over the first toolpath at it (#3), then down to safe_z
        assert!(!lines[travel].contains('Z'), "home to the first toolpath runs at home height: {}", lines[travel]);
        assert_eq!(lines[travel + 1], format!("G0 Z{:.3}", j.safe_z), "then down to safe_z");
        let home = lines.iter().position(|l| l.starts_with(&format!("G0 Z{:.3}", j.home_z))).expect("the start hook goes to home height");
        assert!(home < travel, "home height first, then the travel to the first toolpath");
    }

    #[test]
    fn the_written_code_read_back_shows_home_and_the_travel() {
        use crate::transform::from_gcode::{trace_job, Kind};
        let mut j = job();
        let mut items = vec![];
        let a = profile_around(Guid::from(1), [50.0, 50.0], &mut items, &j);
        let b = profile_around(Guid::from(2), [150.0, 100.0], &mut items, &j);
        let (code, sections) = write_with_sections(&j, &[&a, &b], &builtins()[1]);
        assert_eq!(sections.len(), 2);
        assert!(code.lines().nth(sections[1]).is_some_and(|l| l.starts_with("; Profil")), "the section starts at the toolpath's own comment");

        let steps = trace_job(&code, &j);
        // the first move: from home (work origin, home height) over the first cut at home height,
        // then straight down to safe_z (#3)
        let (first, down) = (steps[0], steps[1]);
        assert_eq!((first.kind, first.from), (Kind::Rapid, [0.0, 0.0, j.home_z]));
        assert!((first.to[2] - j.home_z).abs() < 1e-9 && first.to[0].hypot(first.to[1]) > 1.0, "{first:?}");
        assert!(down.kind == Kind::Rapid && down.from == first.to && down.to[..2] == first.to[..2] && (down.to[2] - j.safe_z).abs() < 1e-9, "{down:?}");
        // travelling sideways never happens below safe_z
        for s in steps.iter().filter(|s| s.kind == Kind::Rapid && (s.from[..2] != s.to[..2])) {
            assert!(s.from[2] >= j.safe_z - 1e-9 && s.to[2] >= j.safe_z - 1e-9, "{s:?}");
        }
        // between the two toolpaths the cutter goes from the end of the first to the start of the second
        let between = steps.iter().find(|s| s.line >= sections[1] && s.kind == Kind::Rapid && s.from[..2] != s.to[..2]).expect("a travel move to the second toolpath");
        assert!(between.from[0].hypot(between.from[1]) > 1.0, "not from 0/0: {between:?}");
        assert!((between.to[0] - 150.0).abs() < 25.0 && (between.to[1] - 100.0).abs() < 25.0, "{between:?}");

        // the datum in the middle and inches change the numbers in the file, not what is drawn
        j.datum = crate::toolpath::Datum::Center;
        j.inches = true;
        let (code, _) = write_with_sections(&j, &[&a, &b], &builtins()[1]);
        assert!(code.contains("G20"));
        let steps2 = trace_job(&code, &j);
        assert_eq!(steps2.len(), steps.len());
        assert!((steps2[0].from[0] - 150.0).abs() < 1e-9 && (steps2[0].from[1] - 100.0).abs() < 1e-9, "home is the middle of the plate: {:?}", steps2[0]);
        // four decimals of an inch are 0.0025 mm, so the rounding may be off by half of that
        assert!((steps2[0].to[0] - first.to[0]).abs() < 0.002 && (steps2[0].to[1] - first.to[1]).abs() < 0.002, "the same first cut: {:?} and {:?}", steps2[0].to, first.to);
    }


    #[test]
    fn every_comment_is_a_semicolon_comment_and_the_header_tells_the_job() {
        rust_i18n::set_locale("de");
        let mut j = job();
        j.datum = crate::toolpath::Datum::Center;
        let tp = simple_toolpath();
        let mut pp = builtins()[0].clone();
        pp.before_path = "( Vor dem Weg )\nM8 (Kühlung)".into();
        let meta = ExportMeta { scope: Some("Sichtbare Werkzeugwege (1)".into()), file: Some((1, 2)), tool_numbers: None, material: None };
        let code = write_with_meta(&j, &[&tp], &pp, &meta);
        println!("{code}");
        assert!(code.lines().all(|l| !l.contains('(') || l.trim_start().starts_with(';') || l.contains(" ; ")), "a parenthesis comment is left:\n{code}");
        for needle in ["https://github.com/freegroup/CncCraft", env!("CNCCRAFT_VERSION"), "Erstellt", "300 x 200 x 18 mm", "Mitte", "T1", "Drehzahl", "18000", "1 von 2", "Sichtbare Werkzeugwege (1)"] {
            assert!(code.contains(needle), "header lacks {needle}:\n{code}");
        }
        assert!(code.contains("M8 ; Kuehlung") && code.contains("\r\n; Vor dem Weg\r\n"), "{code}");
        // an inch job's header speaks inches like its moves (#40)
        j.inches = true;
        let code = write_with_meta(&j, &[&tp], &pp, &meta);
        assert!(code.contains("11.811 x 7.874 x 0.7087 in") && code.contains("in/min") && !code.contains(" mm"), "{code}");
    }

    #[test]
    fn the_times_of_the_moves_add_up_to_the_milling_time() {
        let tp = simple_toolpath();
        let sum: f64 = (0..tp.moves.len()).map(|i| tp.move_seconds(i)).sum();
        assert!(sum > 0.0 && (sum - tp.stats().minutes * 60.0).abs() < 1e-6, "{sum} s against {} min", tp.stats().minutes);
    }

    #[test]
    fn a_tiny_negative_number_is_written_as_zero_without_a_sign() {
        assert_eq!(coord(-1e-5, 1.0), "0.000");
        assert_eq!(coord(-1e-6, 1.0 / 25.4), "0.0000");
        assert_eq!(coord(-0.0005, 1.0), "-0.001");
        assert_eq!(coord(-2.5, 1.0), "-2.500");
    }

    #[test]
    fn a_brace_left_in_the_commands_is_found_but_not_in_a_comment() {
        assert_eq!(brace_in_code("G0 Z5.000\r\n; {safe_z} as a comment\r\nM5 ; ok {x}\r\n"), None);
        assert_eq!(brace_in_code("G0 Z5.000\r\nG0 Z{nonsense}\r\nM30\r\n"), Some("G0 Z{nonsense}".to_string()));
        let mut pp = builtins()[0].clone();
        pp.after_path = "G0 Z{nonsense}".into();
        let code = write(&job(), &[&simple_toolpath()], &pp);
        assert!(brace_in_code(&code).is_some(), "{code}");
    }

    #[test]
    fn a_toolpath_with_the_spindle_standing_still_is_not_exported() {
        let mut still = simple_toolpath();
        still.name = "Tasche".into();
        still.tool.rpm = 0;
        let err = check(&job(), &[&still]).expect_err("S0 M3 must never be written");
        assert!(err.contains("Tasche"), "{err}");
    }

    #[test]
    fn a_toolpath_with_an_impossible_number_is_not_exported() {
        let j = job();
        let good = simple_toolpath();
        assert_eq!(check(&j, &[&good]), Ok(()));
        let mut bad = simple_toolpath();
        bad.name = "Kontur".into();
        let last = bad.moves.len() - 1;
        bad.moves[last].to[0] = f64::NAN;
        let err = check(&j, &[&good, &bad]).expect_err("NaN must stop the export");
        assert!(err.contains("Kontur"), "the message names the toolpath: {err}");
        let mut fast = simple_toolpath();
        fast.tool.feed = f64::INFINITY;
        assert!(check(&j, &[&fast]).is_err());
        let mut high = j.clone();
        high.safe_z = f64::NAN;
        assert!(check(&high, &[&good]).is_err());
    }

    #[test]
    fn the_file_is_plain_ascii() {
        let mut tp = simple_toolpath();
        tp.name = "Ärger – süß „90°“ 中".into();
        for pp in builtins() {
            let code = write(&job(), &[&tp], &pp);
            assert!(code.is_ascii(), "{code}");
            // the name goes with the comments of a post that does not document
            assert!(!pp.document || code.contains("; Aerger - suess \"90deg\" ?"), "{code}");
        }
    }

    #[test]
    fn every_line_ends_with_cr_lf() {
        let code = write(&job(), &[&simple_toolpath()], &builtins()[0]);
        assert!(code.ends_with("M30\r\n"));
        assert_eq!(code.matches('\n').count(), code.matches("\r\n").count());
    }

    #[test]
    fn undocumented_and_compressed_the_file_is_commands_only_without_spaces() {
        let mut pp = builtins()[0].clone();
        (pp.document, pp.compress) = (false, true);
        pp.before_path = "M8 ; Kühlung an\n\n(Kommentar)".into();
        let j = job();
        let (code, sections) = write_with_sections(&j, &[&simple_toolpath(), &simple_toolpath()], &pp);
        for l in code.lines() {
            assert!(!l.is_empty() && !l.contains([';', '(', ' ']), "{l:?} in\n{code}");
        }
        assert!(code.lines().any(|l| l.starts_with("G1X") || l.starts_with("G0X")), "{code}");
        // each toolpath's part still starts at its S … M3 (its name went with the comments)
        let lines: Vec<&str> = code.lines().collect();
        for at in sections {
            assert!(lines[at].starts_with('S') && lines[at].ends_with("M3"), "{:?}", lines[at]);
        }
        // read back, the moves are those of the file written with spaces and comments
        let plain = write(&j, &[&simple_toolpath(), &simple_toolpath()], &builtins()[0]);
        let ends = |c: &str| crate::transform::from_gcode::trace(c).iter().map(|s| s.to).collect::<Vec<_>>();
        assert_eq!(ends(&code), ends(&plain));
    }

    #[test]
    fn documented_and_compressed_only_the_commands_lose_their_spaces() {
        let mut pp = builtins()[0].clone();
        pp.compress = true;
        let code = write(&job(), &[&simple_toolpath()], &pp);
        assert!(code.lines().any(|l| l.starts_with(";   CncCraft ")), "the header keeps its spaces");
        assert!(code.lines().any(|l| l.starts_with("G54 ; ")), "{code}");
    }

    #[test]
    fn the_richauto_file_holds_commands_only_one_a_line_without_spaces() {
        let pp = builtins().into_iter().find(|p| p.name.starts_with("RichAuto")).unwrap();
        assert_eq!(pp.ext, "tap");
        let code = write(&job(), &[&simple_toolpath(), &simple_toolpath()], &pp);
        let lines: Vec<&str> = code.lines().collect();
        assert_eq!(lines[..4], ["G21", "G90", "G17", "T1M6"], "{code}");
        assert!(lines[4].starts_with("G0Z"), "{code}");
        assert!(code.ends_with("G0X0.000Y0.000\r\nM30\r\n"), "{code}");
        for l in &lines {
            assert!(!l.is_empty() && !l.contains([';', '(', ' ']), "{l:?}");
            // one G or M command a line
            assert!(l.matches(['G', 'M']).count() <= 1, "{l:?}");
        }
    }

    #[test]
    fn several_commands_in_a_line_go_on_lines_of_their_own_and_a_command_keeps_its_words() {
        assert_eq!(one_command_a_line("G90 G17 G40"), ["G90", "G17", "G40"]);
        assert_eq!(one_command_a_line("G90G17"), ["G90", "G17"]);
        assert_eq!(one_command_a_line("T1 M6"), ["T1 M6"]);
        assert_eq!(one_command_a_line("S18000 M3 M8 ; an"), ["S18000 M3", "M8 ; an"]);
        assert_eq!(one_command_a_line("G0 X1.000 Y2.000"), ["G0 X1.000 Y2.000"]);
        assert_eq!(one_command_a_line("G4 P3"), ["G4 P3"]);
        assert_eq!(one_command_a_line("; nur ein Kommentar"), ["; nur ein Kommentar"]);
        assert_eq!(one_command_a_line("G0 Z[#1 + 2]"), ["G0 Z[#1 + 2]"]);
    }

    #[test]
    fn the_set_up_comes_from_the_job_start_one_command_a_line() {
        let j = job();
        let code = write(&j, &[&simple_toolpath()], &builtins()[0]);
        let commands: Vec<&str> = code.lines().map(|l| l.split(';').next().unwrap().trim()).collect();
        let at = commands.iter().position(|l| *l == "G90").expect("G90 alone");
        assert_eq!(commands[at..at + 6], ["G90", "G17", "G40", "G49", "G80", "G94"]);
        // the built-in posts explain each line
        assert!(code.lines().any(|l| l.starts_with("G17 ") && l.contains("; ")), "{code}");
        // and a job start written in one line is still split
        let mut pp = builtins()[0].clone();
        pp.job_start = "G90 G17 G21".into();
        let code = write(&j, &[&simple_toolpath()], &pp);
        assert!(code.contains("\nG90\r\nG17\r\nG21\r\n"), "{code}");
    }

    /// The motion lines of `code` (G0/G1 with an axis), in order.
    fn motion_lines(code: &str) -> Vec<&str> {
        // without a trailing comment: the built-in posts explain their lines
        code.lines().map(|l| l.split(';').next().unwrap_or("").trim_end()).filter(|l| (l.starts_with("G0 ") || l.starts_with("G1 ")) && l.contains(['X', 'Y', 'Z'])).collect()
    }

    #[test]
    fn with_an_empty_job_start_the_machine_first_lifts_alone_then_travels_then_comes_down() {
        // a post-processor of one's own: nothing in its job start lifts the cutter, which stands
        // where it was zeroed, on the stock
        let j = job();
        let mut pp = builtins()[0].clone();
        pp.job_start = String::new();
        let code = write(&j, &[&simple_toolpath()], &pp);
        let lines = motion_lines(&code);
        let home = format!("Z{:.3}", j.home_height());
        assert_eq!(lines[0], format!("G0 {home}"), "first Z alone, up to home height:\n{code}");
        assert!(lines[1].starts_with("G0 X") && !lines[1].contains('Z'), "then over the first cut at that height: {}", lines[1]);
        assert_eq!(lines[2], format!("G0 Z{:.3}", j.safe_z), "then down to safe height");
    }

    #[test]
    fn the_built_in_posts_lift_only_once_more_at_the_start() {
        // their job start goes to home height already: one more Z-only line, nothing else changes
        let j = job();
        let code = write(&j, &[&simple_toolpath()], &builtins()[0]);
        let lines = motion_lines(&code);
        let home = format!("G0 Z{:.3}", j.home_height());
        assert_eq!(lines.iter().take_while(|l| **l == home).count(), 2, "{code}");
        assert!(lines[2].starts_with("G0 X") && !lines[2].contains('Z'), "{}", lines[2]);
    }

    fn two_tools() -> (Toolpath, Toolpath) {
        let a = simple_toolpath();
        let mut b = simple_toolpath();
        b.tool.name = "Zweiter".into();
        b.tool.diameter = 3.0;
        (a, b)
    }

    #[test]
    fn after_a_tool_change_the_machine_first_lifts_alone_then_travels() {
        let j = job();
        let (a, b) = two_tools();
        let code = write(&j, &[&a, &b], &builtins()[0]);
        let lines: Vec<&str> = code.lines().map(|l| l.split(';').next().unwrap().trim_end()).collect();
        let m0 = lines.iter().position(|l| *l == "M0").expect("a pause at the tool change");
        let after = motion_lines(&code[code.find("\nM0").unwrap()..]);
        assert_eq!(after[0], format!("G0 Z{:.3}", j.home_height()), "{code}");
        assert!(after[1].starts_with("G0 X") && !after[1].contains('Z'), "{}", after[1]);
        assert!(m0 > 0);
        // so too where the post has no hook of its own and the writer changes the tool
        let mut pp = builtins()[0].clone();
        pp.on_tool_change.clear();
        let code = write(&j, &[&a, &b], &pp);
        let after = motion_lines(&code[code.rfind("M6").unwrap()..]);
        assert_eq!(after[0], format!("G0 Z{:.3}", j.home_height()), "{code}");
    }

    #[test]
    fn a_hook_that_pauses_makes_the_height_unknown_one_that_only_waits_does_not() {
        let j = job();
        let (a, _) = two_tools();
        let lifts = |pp: &PostProcessor| {
            let code = write(&j, &[&a, &a], pp);
            motion_lines(&code).iter().filter(|l| **l == format!("G0 Z{:.3}", j.home_height())).count()
        };
        let mut pp = builtins()[1].clone();
        let waits = lifts(&pp);
        pp.before_path = "M0 ; Spannung prüfen".into();
        assert_eq!(lifts(&pp), waits + 1, "the second toolpath starts with a lift of its own");
    }

    #[test]
    fn the_height_after_a_hook() {
        assert_eq!(height_after("G0 Z5.000", None, 1.0), Some(5.0));
        assert_eq!(height_after("G0Z5.000\nM0", Some(5.0), 1.0), None);
        assert_eq!(height_after("T2 M6", Some(5.0), 1.0), None);
        assert_eq!(height_after("M6 T2\nG0 Z20.000", Some(5.0), 1.0), Some(20.0));
        assert_eq!(height_after("G4 P3 ; M0 im Kommentar", Some(5.0), 1.0), Some(5.0));
        assert_eq!(height_after("M5\nM9", Some(5.0), 1.0), Some(5.0));
        assert_eq!(height_after("G91\nG0 Z5", Some(5.0), 1.0), None);
        assert_eq!(height_after("G0 Z0.2000", None, 1.0 / 25.4), Some(0.2 * 25.4));
    }

    #[test]
    fn the_job_never_starts_below_the_safe_height() {
        let mut j = job();
        j.home_z = 1.0;
        let code = write(&j, &[&simple_toolpath()], &builtins()[1]);
        assert!(!code.contains("G0 Z1.000") && code.contains("G0 Z5.000"), "{code}");
    }

    #[test]
    fn hooks_are_injected() {
        let j = job();
        let tp = simple_toolpath();
        let mut pp = builtins()[0].clone();
        pp.job_start = "M8 (Kühlung an)".into();
        pp.job_end = "M9 (Kühlung aus)".into();
        let code = write(&j, &[&tp], &pp);
        assert!(code.contains("M8 ; Kuehlung an"), "job_start hook missing");
        assert!(code.contains("M9 ; Kuehlung aus"), "job_end hook missing");
    }

    #[test]
    fn placeholders_are_expanded() {
        let j = job();
        let tp = simple_toolpath();
        let mut pp = builtins()[0].clone();
        pp.before_path = "G0 Z{safe_z}\n( Werkzeug {tool_number}, {rpm} U/min )".into();
        let code = write(&j, &[&tp], &pp);
        assert!(code.contains("G0 Z5.000"), "safe_z placeholder not expanded");
        assert!(code.contains("Werkzeug 1, 18000 U/min"), "tool/rpm placeholder not expanded");
    }

    #[test]
    fn travel_uses_separate_z_and_xy() {
        let j = job();
        let tp = simple_toolpath();
        let code = write(&j, &[&tp], &builtins()[0]);
        assert!(code.contains("G0 Z5.000\r\n"), "must lower to safe_z first");
        assert!(code.contains("G0 X50.000 Y30.000\r\n"), "then travel XY at safe_z");
    }
    #[test]
    fn header_warns_when_feeding_faster_or_cutting_deeper_than_the_material_takes() {
        let lib = crate::materials::MaterialLibrary::load();
        let alu = lib.get("Aluminium").unwrap().clone();
        let tp = simple_toolpath();
        let meta = ExportMeta { material: Some(alu.clone()), ..Default::default() };
        let text = write_with_meta(&job(), &[&tp], &builtins()[0], &meta);
        assert!(text.contains(&alu.shown_name()));
        assert!(text.contains("ZU SCHNELL") && text.contains("Vorschub 1000 mm/min"), "{text}");
        assert!(text.contains("Zustellung 2 mm (hoechstens 1.5 mm)"), "2 mm with a 6 mm cutter is too deep for aluminium: {text}");
        assert!(!text.contains("Eintauchen 300"), "a plunge within the limit is not named");
        let mut slow = simple_toolpath();
        slow.tool.feed = 500.0;
        slow.tool.stepdown = 1.0;
        let text = write_with_meta(&job(), &[&slow], &builtins()[0], &meta);
        assert!(!text.contains("ACHTUNG"), "slower and shallower than allowed is never warned about");
    }

    #[test]
    fn a_name_with_a_newline_cannot_inject_an_executable_line() {
        let mut tp = simple_toolpath();
        tp.name = "Profil\nG0 X999 Y999 ".into();
        // the standard post-processor (Mach3/GRBL dialect) writes the name as a comment
        let text = write(&job(), &[&tp], &builtins()[0]);
        // every line that moves starts with G0/G1; the injected one must not appear as its own line
        assert!(!text.lines().any(|l| l.trim_start().starts_with("G0 X999")), "the name must not become a move:\n{text}");
        assert!(text.contains("Profil G0 X999 Y999"), "the name stays, flattened into the comment: {text}");
    }

    #[test]
    fn a_material_name_with_a_newline_cannot_inject_an_executable_line() {
        // a material carried in from a project file could hold a newline in its (non-builtin) name
        let lib = crate::materials::MaterialLibrary::load();
        let mut nasty = lib.get("Aluminium").unwrap().clone();
        nasty.builtin = false;
        nasty.name = "Alu\nG0 X999 Y999 ".into();
        nasty.max_feed = 100000.0; // high enough that nothing is flagged, so only the header row names it
        nasty.depth_ratio = 1.0;
        let tp = simple_toolpath();
        let meta = ExportMeta { material: Some(nasty), ..Default::default() };
        let text = write_with_meta(&job(), &[&tp], &builtins()[0], &meta);
        assert!(!text.lines().any(|l| l.trim_start().starts_with("G0 X999")), "the material name must not become a move:\n{text}");
        assert!(text.contains("Alu G0 X999 Y999"), "the material name stays, flattened into the comment: {text}");
    }

    #[test]
    fn two_paths_with_the_same_tool_change_the_tool_only_once() {
        let a = simple_toolpath();
        let b = simple_toolpath(); // same tool
        // a post-processor that does tool changes (the one with on_tool_change / tool_change = true)
        let pp = builtins().into_iter().find(|p| p.tool_change).expect("a tool-change post-processor");
        let text = write(&job(), &[&a, &b], &pp);
        assert_eq!(text.matches("M6").count(), 1, "one tool change for two paths on the same tool:\n{text}");
        // two paths on DIFFERENT tools do change the tool between them
        let mut c = simple_toolpath();
        c.tool.name = "Anderer".into();
        c.tool.diameter = 3.0;
        let text2 = write(&job(), &[&a, &c], &pp);
        assert_eq!(text2.matches("M6").count(), 2, "a real tool change happens when the tool differs:\n{text2}");
    }

}
