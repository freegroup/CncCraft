//! The post-processors: a dialect's settings and the G-code hooks that go around and between the
//! toolpaths. The transformers that use them are in [`crate::transform`].

use serde::{Deserialize, Serialize};

/// A complete post-processor definition: dialect settings plus injectable G-code hooks.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(from = "Stored")]
pub struct PostProcessor {
    pub name: String,
    #[serde(default = "default_ext")]
    pub ext: String,
    #[serde(default)]
    pub tool_change: bool,
    #[serde(default)]
    pub job_start: String,
    #[serde(default)]
    pub job_end: String,
    #[serde(default)]
    pub on_tool_change: String,
    #[serde(default)]
    pub before_path: String,
    #[serde(default)]
    pub after_path: String,
    #[serde(default)]
    pub builtin: bool,
    /// The file explains itself: the header, the comments and the blank lines between its parts.
    /// Off: commands only, for controls that stumble over anything else.
    #[serde(default = "yes")]
    pub document: bool,
    /// Every line without spaces (`G0X1.000Y2.000`), as some controls write and expect.
    #[serde(default)]
    pub compress: bool,
    /// Which layout of the post-processor this is ([`VERSION`]): an older one is brought up to
    /// date when it is read.
    #[serde(default)]
    pub version: u32,
}

/// The layout of post-processors this program writes. 1: the job start holds the modal set-up
/// ([`INIT_BLOCK`]), which the G-code writer wrote itself before. 2: the shipped generic post waits
/// for the spindle after each start ([`SPINDLE_DWELL`]).
pub const VERSION: u32 = 2;

/// The wait after the spindle starts, before the first move: a VFD spindle needs seconds to come up
/// to speed, also after the stop at a tool change, where it starts again from standstill (#17).
/// `G4 P` counts in seconds on GRBL, LinuxCNC and Mach3.
pub const SPINDLE_DWELL: &str = "G4 P3            ; Warten, bis die Spindel dreht";

/// The modal set-up at the start of a program: absolute, XY plane, no cutter compensation, no
/// length offset, no canned cycle, feed per minute. One command a line.
// WHY "je Minute" without a unit: G20/G21 further down decide whether that is mm or inches
pub const INIT_BLOCK: &str = "G90\nG17\nG40\nG49\nG80\nG94";

/// [`INIT_BLOCK`] with a comment on each line, for posts whose control takes comments.
pub const INIT_BLOCK_EXPLAINED: &str = "\
G90              ; Absolute Koordinaten
G17              ; Arbeitsebene XY
G40              ; Keine Fräserradiuskorrektur
G49              ; Keine Werkzeuglängenkorrektur
G80              ; Kein Bohrzyklus aktiv
G94              ; Vorschub je Minute";

/// A post-processor as it is read: the fields as stored, of whatever layout.
#[derive(Deserialize)]
struct Stored {
    name: String,
    #[serde(default = "default_ext")]
    ext: String,
    #[serde(default)]
    tool_change: bool,
    #[serde(default)]
    job_start: String,
    #[serde(default)]
    job_end: String,
    #[serde(default)]
    on_tool_change: String,
    #[serde(default)]
    before_path: String,
    #[serde(default)]
    after_path: String,
    #[serde(default)]
    builtin: bool,
    #[serde(default = "yes")]
    document: bool,
    #[serde(default)]
    compress: bool,
    #[serde(default)]
    version: u32,
}

fn yes() -> bool {
    true
}

impl From<Stored> for PostProcessor {
    fn from(s: Stored) -> PostProcessor {
        let mut job_start = s.job_start;
        // WHY: up to layout 1 the writer put the set-up in front of every job start; now the
        // post-processor writes it, so one of before gets it once, and its files stay the same
        if s.version < 1 {
            // the shipped ones (G-Code, GRBL) take comments and explain each line, as they do now
            let init = if s.builtin { INIT_BLOCK_EXPLAINED } else { INIT_BLOCK };
            job_start = if job_start.trim().is_empty() { init.to_string() } else { format!("{init}\n{job_start}") };
        }
        let mut before_path = s.before_path;
        // WHY: the shipped posts are kept as files, so one written before layout 2 would never get
        // the dwell; only the shipped generic one with its hook still empty, as it was shipped — a
        // hook the user filled in stays theirs
        if s.version < 2 && s.builtin && s.name == "G-Code" && before_path.trim().is_empty() {
            before_path = SPINDLE_DWELL.to_string();
        }
        PostProcessor {
            name: s.name,
            // WHY: a file edited by hand may hold any extension; one that cannot be used falls back
            ext: clean_ext(&s.ext).unwrap_or_else(default_ext),
            tool_change: s.tool_change,
            job_start,
            job_end: s.job_end,
            on_tool_change: s.on_tool_change,
            before_path,
            after_path: s.after_path,
            builtin: s.builtin,
            document: s.document,
            compress: s.compress,
            version: VERSION,
        }
    }
}

/// `ext` as a file extension: without a leading `*.` or `.`, as it is often typed; None when
/// nothing is left or it holds anything but letters, digits, `_` and `-` (a `/` would make a
/// folder of it).
pub fn clean_ext(ext: &str) -> Option<String> {
    let ext = ext.trim().trim_start_matches(['*', '.']);
    (!ext.is_empty() && ext.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')).then(|| ext.to_string())
}

fn default_ext() -> String {
    "nc".into()
}

/// What a post-processor's file says it is.
pub const FILE_FORMAT: &str = "cnccraft-postprocessor";

/// A post-processor's file: the post-processor, marked as one.
#[derive(Serialize, Deserialize)]
struct PostFile {
    #[serde(default)]
    format: Option<String>,
    #[serde(flatten)]
    post: PostProcessor,
}

/// The placeholders a hook may hold, written `{name}`.
pub const PLACEHOLDERS: [&str; 4] = ["safe_z", "home_z", "tool_number", "rpm"];

/// What in `text` looks like a placeholder but is none of ours: `{name}` with another name, or a
/// brace left open or standing alone. Each once, in the order found.
pub fn unknown_placeholders(text: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut add = |s: String| {
        if !out.contains(&s) {
            out.push(s);
        }
    };
    for line in text.lines() {
        let mut rest = line;
        while let Some(i) = rest.find(['{', '}']) {
            if rest[i..].starts_with('}') {
                add("}".into());
                rest = &rest[i + 1..];
                continue;
            }
            let after = &rest[i + 1..];
            match after.find(['{', '}']) {
                Some(end) if after[end..].starts_with('}') => {
                    let name = &after[..end];
                    if !PLACEHOLDERS.contains(&name) {
                        add(format!("{{{name}}}"));
                    }
                    rest = &after[end + 1..];
                }
                _ => {
                    add("{".into());
                    rest = after;
                }
            }
        }
    }
    out
}

impl PostProcessor {
    /// The placeholders in its hooks that it can't fill in (see [`unknown_placeholders`]).
    pub fn unknown_placeholders(&self) -> Vec<String> {
        unknown_placeholders(&[&self.job_start, &self.on_tool_change, &self.before_path, &self.after_path, &self.job_end].map(|s| s.as_str()).join("\n"))
    }

    /// The post-processor as a file of its own (JSON).
    pub fn to_file(&self) -> String {
        serde_json::to_string_pretty(&PostFile { format: Some(FILE_FORMAT.into()), post: self.clone() }).unwrap_or_default()
    }

    /// A post-processor from its file. One written by hand may leave the mark and the texts out.
    pub fn from_file(text: &str) -> Result<PostProcessor, String> {
        let file: PostFile = serde_json::from_str(text).map_err(|e| t!("Keine Postprozessor-Datei: %{e}", e = e))?;
        match file.format.as_deref() {
            None | Some(FILE_FORMAT) => Ok(file.post),
            Some(other) => Err(t!("Keine Postprozessor-Datei: %{e}", e = other)),
        }
    }
}

impl PostProcessor {
    pub fn label(&self) -> String {
        format!("{} (*.{})", self.name, self.ext)
    }
}

pub fn builtins() -> Vec<PostProcessor> {
    vec![
        PostProcessor {
            name: "G-Code".into(),
            ext: "nc".into(),
            tool_change: true,
            job_start: format!("{INIT_BLOCK_EXPLAINED}\nG54              ; Werkstück-Koordinatensystem 1\nG0 Z{{home_z}}     ; Eilgang zur Referenzhöhe"),
            job_end: "G0 Z{safe_z}     ; Eilgang zur Sicherheitshöhe\nM5               ; Spindel AUS\nM9               ; Kühlmittel AUS".into(),
            on_tool_change: "G0 Z{safe_z}       ; Eilgang zur Sicherheitshöhe\nM5                 ; Spindel AUS\nT{tool_number} M6  ; Werkzeugwechsel\nM0                 ; Halt – weiter mit Cycle Start".into(),
            before_path: SPINDLE_DWELL.into(),
            after_path: "G0 Z{safe_z}     ; Eilgang zur Sicherheitshöhe".into(),
            builtin: true,
            document: true,
            compress: false,
            version: VERSION,
        },
        PostProcessor {
            name: "GRBL".into(),
            ext: "gcode".into(),
            tool_change: false,
            job_start: format!("{INIT_BLOCK_EXPLAINED}\nG54              ; Werkstück-Koordinatensystem 1\nG0 Z{{home_z}}     ; Eilgang zur Referenzhöhe"),
            job_end: "G0 Z{safe_z}     ; Eilgang zur Sicherheitshöhe\nM5               ; Spindel AUS".into(),
            on_tool_change: String::new(),
            before_path: SPINDLE_DWELL.into(),
            after_path: "G0 Z{safe_z}     ; Eilgang zur Sicherheitshöhe".into(),
            builtin: true,
            document: true,
            compress: false,
            version: VERSION,
        },
        // WHY so bare: the RichAuto DSP (A11) hand-held control freezes on what ArtCAM's .tap files
        // do not hold — comments, blank lines, several commands in a line (#140)
        PostProcessor {
            name: "RichAuto DSP (A11)".into(),
            ext: "tap".into(),
            tool_change: false,
            // T…M6 as the .tap files that run on it start
            job_start: "G90\nG17\nT{tool_number}M6\nG0Z{home_z}".into(),
            job_end: "G0Z{home_z}\nG0X0.000Y0.000".into(),
            on_tool_change: String::new(),
            before_path: String::new(),
            after_path: "G0Z{safe_z}".into(),
            builtin: true,
            document: false,
            compress: true,
            version: VERSION,
        },
    ]
}

/// Backwards compatibility: deserialize the old Project format that stored `Post` enum + `PostHooks`.
/// The post-processors the app has, with the shipped ones that are missing (a newer version brings
/// them); the shipped ones first, then by name.
/// The shipped post-processors, in the order the app lists them.
pub fn builtins_sorted() -> Vec<PostProcessor> {
    with_builtins(vec![])
}

pub fn with_builtins(mut list: Vec<PostProcessor>) -> Vec<PostProcessor> {
    for b in builtins() {
        if !list.iter().any(|p| p.builtin && p.name == b.name) {
            list.push(b);
        }
    }
    list.sort_by_key(|p| (!p.builtin, p.name.to_lowercase()));
    list
}

/// Take into `own` the post-processors that are not there yet (from imported files). One with the
/// name of another gets a name of its own. Returns how many were taken.
pub fn adopt_postprocs(own: &mut Vec<PostProcessor>, from_file: Vec<PostProcessor>) -> usize {
    let mut taken = 0;
    for mut p in from_file {
        p.builtin = false;
        let same = |a: &PostProcessor, b: &PostProcessor| PostProcessor { builtin: false, ..a.clone() } == *b;
        if own.iter().any(|o| same(o, &p)) {
            continue;
        }
        if own.iter().any(|o| o.name == p.name) {
            p.name = t!("%{name} (importiert)", name = p.name);
            if own.iter().any(|o| same(o, &p)) {
                continue;
            }
        }
        own.push(p);
        taken += 1;
    }
    taken
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn placeholders_that_are_not_ours_are_named() {
        assert!(unknown_placeholders("G0 Z{safe_z}\nT{tool_number} M6 S{rpm} ; {home_z}").is_empty());
        assert_eq!(unknown_placeholders("G0 Z{saef_z}\nF{feed} ; {feed}"), ["{saef_z}", "{feed}"]);
        assert_eq!(unknown_placeholders("G0 Z{safe_z\nM5 }"), ["{", "}"]);
        let mut pp = builtins()[0].clone();
        assert!(pp.unknown_placeholders().is_empty(), "the shipped ones use only ours");
        pp.after_path = "G0 Z{nonsense}".into();
        assert_eq!(pp.unknown_placeholders(), ["{nonsense}"]);
    }

    #[test]
    fn the_app_keeps_its_post_processors_and_gets_the_shipped_ones() {
        assert_eq!(with_builtins(vec![]).len(), builtins().len());
        let mut own = builtins();
        own[0].job_start = "G90".into();
        own.remove(1);
        own.insert(0, PostProcessor { name: "Meine".into(), builtin: false, ..builtins()[0].clone() });
        let back = with_builtins(own);
        assert_eq!(back.len(), builtins().len() + 1);
        assert!(back.iter().any(|p| p.builtin && p.job_start == "G90"), "a changed shipped one stays changed");
        assert_eq!(back.last().unwrap().name, "Meine", "the shipped ones first");
    }

    #[test]
    fn a_post_processor_file_goes_there_and_back_and_may_be_written_by_hand() {
        let p = PostProcessor { name: "Meine".into(), builtin: false, ..builtins()[0].clone() };
        let text = p.to_file();
        assert!(text.contains(FILE_FORMAT));
        assert_eq!(PostProcessor::from_file(&text), Ok(p));
        let by_hand = PostProcessor::from_file(r#"{ "name": "Kurz", "job_end": "M30" }"#).unwrap();
        assert_eq!((by_hand.ext.as_str(), by_hand.job_end.as_str(), by_hand.builtin), ("nc", "M30", false));
        assert!(PostProcessor::from_file(r#"{ "format": "cnccraft-plugin", "name": "x" }"#).is_err());
        assert!(PostProcessor::from_file(r#"{ "ext": "nc" }"#).is_err(), "a name it needs");
        assert!(PostProcessor::from_file("kaputt").is_err());
    }

    #[test]
    fn an_import_brings_only_the_post_processors_that_are_new() {
        let mut own = builtins();
        let mine = PostProcessor { name: "Meine".into(), builtin: false, ..builtins()[0].clone() };
        let changed = PostProcessor { job_start: "G91".into(), ..builtins()[0].clone() };
        let file = vec![builtins()[0].clone(), mine.clone(), changed.clone()];
        assert_eq!(adopt_postprocs(&mut own, file.clone()), 2);
        assert_eq!(own.len(), builtins().len() + 2);
        let renamed = own.last().unwrap();
        assert!(renamed.name != changed.name && renamed.name.starts_with(&changed.name) && renamed.job_start == "G91" && !renamed.builtin);
        assert_eq!(adopt_postprocs(&mut own, file), 0, "the same file again brings nothing");
    }

    #[test]
    fn only_grbl_has_no_tool_change() {
        let b = builtins();
        assert!(b[0].tool_change);
        assert!(!b[1].tool_change);
    }

    #[test]
    fn a_post_processor_of_before_gets_the_set_up_in_front_of_its_job_start_once() {
        let old = r#"{"name": "Alt", "job_start": "G54\nG0 Z{home_z}"}"#;
        let p = PostProcessor::from_file(old).unwrap();
        assert_eq!(p.job_start, format!("{INIT_BLOCK}\nG54\nG0 Z{{home_z}}"));
        assert_eq!(p.version, VERSION);
        // written and read again, it is not given the set-up a second time
        assert_eq!(PostProcessor::from_file(&p.to_file()).unwrap(), p);
        // one that had no job start gets just the set-up
        assert_eq!(PostProcessor::from_file(r#"{"name": "Leer"}"#).unwrap().job_start, INIT_BLOCK);
    }

    #[test]
    fn a_file_extension_is_taken_without_its_dot_and_only_of_letters_digits_and_dashes() {
        assert_eq!(clean_ext("gcode").as_deref(), Some("gcode"));
        assert_eq!(clean_ext(".nc").as_deref(), Some("nc"));
        assert_eq!(clean_ext(" *.tap ").as_deref(), Some("tap"));
        assert_eq!(clean_ext("my_post-1").as_deref(), Some("my_post-1"));
        for bad in ["", ".", "a/b", "a b", "n\\c", "ä"] {
            assert_eq!(clean_ext(bad), None, "{bad:?}");
        }
        // one read from a file that cannot be used falls back
        assert_eq!(PostProcessor::from_file(r#"{"name": "X", "ext": "a/b"}"#).unwrap().ext, "nc");
        assert_eq!(PostProcessor::from_file(r#"{"name": "X", "ext": ".tap"}"#).unwrap().ext, "tap");
    }

    #[test]
    fn the_generic_post_waits_for_the_spindle_after_each_start() {
        use crate::toolpath::{Job, Move, Side, Strategy, Toolpath};
        use crate::tools::{Tool, ToolKind};
        use crate::transform::to_gcode::write;
        let tool = Tool { name: "Erster".into(), kind: ToolKind::EndMill, diameter: 6.0, angle: 0.0, feed: 1000.0, plunge: 300.0, rpm: 18000, stepdown: 2.0, stepover: 2.4 };
        let tp = Toolpath {
            name: "Profil".into(),
            strategy: Strategy::Profile { side: Side::Outside, climb: true, tabs: false, tab_count: 0 },
            tool: tool.clone(),
            start_depth: 0.0,
            cut_depth: 2.0,
            start_expr: None,
            cut_expr: None,
            shape_ids: vec![],
            parts: vec![],
            visible: true,
            ramp_angle: 0.0,
            moves: vec![
                Move { to: [10.0, 10.0, 5.0], rapid: true },
                Move { to: [10.0, 10.0, -2.0], rapid: false },
                Move { to: [40.0, 10.0, -2.0], rapid: false },
                Move { to: [40.0, 10.0, 5.0], rapid: true },
            ],
            problems: vec![],
            open_shapes: vec![],
        };
        // a second cutter: the generic post stops for the change and the spindle starts anew
        let second = Toolpath { tool: Tool { name: "Zweiter".into(), diameter: 3.0, ..tool }, ..tp.clone() };
        let code = write(&Job::default(), &[&tp, &second], &builtins()[0]);
        let lines: Vec<&str> = code.lines().map(|l| l.split(';').next().unwrap().trim_end()).collect();
        let starts: Vec<usize> = lines.iter().enumerate().filter(|(_, l)| l.starts_with('S') && l.ends_with("M3")).map(|(i, _)| i).collect();
        assert_eq!(starts.len(), 2, "{code}");
        assert!(lines.contains(&"M0"), "the second spindle start comes after a pause: {code}");
        for at in starts {
            assert_eq!(lines[at + 1], "G4 P3", "a dwell right after each spindle start: {code}");
        }
    }

    #[test]
    fn a_shipped_generic_post_of_before_gets_the_dwell_an_own_one_does_not() {
        let mut old = builtins()[0].clone();
        old.before_path.clear();
        old.version = 1;
        let text = old.to_file();
        assert_eq!(PostProcessor::from_file(&text).unwrap().before_path, SPINDLE_DWELL);
        // one of the user's, and a shipped one whose hook the user filled in, stay as they are
        let own = PostProcessor { name: "Meine".into(), builtin: false, ..old.clone() };
        assert_eq!(PostProcessor::from_file(&own.to_file()).unwrap().before_path, "");
        let filled = PostProcessor { before_path: "M8".into(), ..old.clone() };
        assert_eq!(PostProcessor::from_file(&filled.to_file()).unwrap().before_path, "M8");
        // and one of this version whose hook was emptied on purpose keeps it empty
        let emptied = PostProcessor { before_path: String::new(), ..builtins()[0].clone() };
        assert_eq!(PostProcessor::from_file(&emptied.to_file()).unwrap().before_path, "");
    }

    #[test]
    fn a_shipped_post_processor_of_before_gets_the_set_up_with_its_comments() {
        let old = r#"{"name": "GRBL", "builtin": true, "job_start": "G54"}"#;
        assert_eq!(PostProcessor::from_file(old).unwrap().job_start, format!("{INIT_BLOCK_EXPLAINED}\nG54"));
    }
}
