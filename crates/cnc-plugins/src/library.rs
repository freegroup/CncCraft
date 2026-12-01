//! The plugins: one file each in a folder, named by the plugin's key. They are all alike; the first
//! ones are put there when the folder is first used.

use crate::{Plugin, Problem};
use std::path::{Path, PathBuf};
use std::time::SystemTime;

/// A plugin's file.
#[derive(Clone, Debug)]
pub struct File {
    pub key: String,
    pub source: String,
    /// When it was written, to see that another program changed it.
    pub written: Option<SystemTime>,
}

pub fn file(dir: &Path, key: &str) -> PathBuf {
    dir.join(format!("{key}.js"))
}

/// The files in `dir`. What can't be read is left out.
pub fn read(dir: &Path) -> Vec<File> {
    let mut out: Vec<File> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|f| {
            let path = f.path();
            let key = path.file_stem()?.to_str()?.to_string();
            let js = path.extension().is_some_and(|e| e == "js") && is_key(&key);
            let source = std::fs::read_to_string(&path).ok().filter(|_| js)?;
            Some(File { key, source, written: f.metadata().and_then(|m| m.modified()).ok() })
        })
        .collect();
    out.sort_by(|a, b| a.key.cmp(&b.key));
    out
}

/// The file that remembers which of the first plugins were put into the folder already: one that was
/// deleted does not come back.
const PLACED: &str = "placed.txt";

/// Put the first plugins into `dir`, those that were never there. A file of that name is left alone.
pub fn place_first(dir: &Path) -> std::io::Result<()> {
    let placed = std::fs::read_to_string(dir.join(PLACED)).unwrap_or_default();
    let new: Vec<_> = crate::FIRST.iter().filter(|(key, _)| placed.lines().all(|l| l != *key)).collect();
    if new.is_empty() {
        return Ok(());
    }
    std::fs::create_dir_all(dir)?;
    for (key, source) in &new {
        if !file(dir, key).exists() {
            std::fs::write(file(dir, key), source)?;
        }
    }
    let all: Vec<&str> = placed.lines().chain(new.iter().map(|(key, _)| *key)).collect();
    std::fs::write(dir.join(PLACED), all.join("\n"))
}

/// The first plugins without a folder.
pub fn first() -> Vec<File> {
    crate::FIRST.iter().map(|(key, source)| File { key: key.to_string(), source: source.to_string(), written: None }).collect()
}

/// Whether it may name a file: no path, nothing hidden.
fn is_key(key: &str) -> bool {
    !key.is_empty() && key.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
}

/// A key made from the plugin's name that is not among `taken`.
pub fn key_for(name: &str, taken: &dyn Fn(&str) -> bool) -> String {
    let mut key = String::new();
    for c in name.to_lowercase().chars() {
        match c {
            'ä' => key.push_str("ae"),
            'ö' => key.push_str("oe"),
            'ü' => key.push_str("ue"),
            'ß' => key.push_str("ss"),
            c if c.is_ascii_alphanumeric() => key.push(c),
            _ if key.ends_with('-') || key.is_empty() => {}
            _ => key.push('-'),
        }
    }
    let key = key.trim_matches('-');
    let key = if key.is_empty() { "plugin" } else { key };
    (1..).map(|n| if n == 1 { key.to_string() } else { format!("{key}-{n}") }).find(|k| !taken(k)).unwrap_or_default()
}

/// What a new plugin starts from.
pub const TEMPLATE: &str = include_str!("../plugins/template.js");

/// Everything there is to know about a text in the editor: the plugin when it loads, and what it
/// draws with `values`.
pub struct Checked {
    pub plugin: Option<Plugin>,
    pub drawn: Vec<crate::Outline>,
    pub problem: Option<Problem>,
}

pub fn check(source: &str, values: &crate::Values, vars: &dyn shape_edit::calc::Lookup) -> Checked {
    let plugin = match Plugin::load(source) {
        Ok(plugin) => plugin,
        Err(problem) => return Checked { plugin: None, drawn: vec![], problem: Some(problem) },
    };
    let drawn = plugin.worked_out(values, vars).and_then(|v| plugin.draw(&v));
    match drawn {
        Ok(drawn) if drawn.is_empty() => Checked { plugin: Some(plugin), drawn, problem: Some(Problem::new(t!("Das Plugin zeichnet nichts"))) },
        Ok(drawn) => Checked { plugin: Some(plugin), drawn, problem: None },
        Err(problem) => Checked { plugin: Some(plugin), drawn: vec![], problem: Some(problem) },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Values;
    use shape_edit::calc::NoVars;

    #[test]
    fn keys_are_plain_file_names_and_never_taken_twice() {
        let none = |_: &str| false;
        assert_eq!(key_for("Größe 2 (Test)", &none), "groesse-2-test");
        assert_eq!(key_for("../../etc/passwd", &none), "etc-passwd");
        assert_eq!(key_for("齿轮", &none), "plugin");
        assert_eq!(key_for("Schild", &|k| k == "schild" || k == "schild-2"), "schild-3");
    }

    #[test]
    fn only_plugin_files_are_read() {
        let dir = std::env::temp_dir().join(format!("cnccraft-plugins-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("folder.js")).unwrap();
        for name in ["b.js", "a.js", ".hidden.js", "notes.txt", "a b.js"] {
            std::fs::write(dir.join(name), name).unwrap();
        }
        let own = read(&dir);
        assert_eq!(own.iter().map(|o| (o.key.as_str(), o.source.as_str())).collect::<Vec<_>>(), [("a", "a.js"), ("b", "b.js")]);
        std::fs::remove_dir_all(&dir).unwrap();
        assert!(read(&dir).is_empty());
    }

    #[test]
    fn the_first_plugins_are_placed_once_and_are_then_like_any_other() {
        let dir = std::env::temp_dir().join(format!("cnccraft-first-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let keys = || read(&dir).into_iter().map(|f| f.key).collect::<Vec<_>>();
        place_first(&dir).unwrap();
        let mut all: Vec<String> = first().into_iter().map(|f| f.key).collect();
        all.sort();
        assert_eq!(keys(), all);
        let key = &first()[0].key;
        std::fs::write(file(&dir, key), "mine").unwrap();
        place_first(&dir).unwrap();
        assert_eq!(std::fs::read_to_string(file(&dir, key)).unwrap(), "mine", "a changed one stays changed");
        std::fs::remove_file(file(&dir, key)).unwrap();
        place_first(&dir).unwrap();
        assert!(!keys().contains(key), "a deleted one stays deleted");
        // one of the person's own that has the name already
        std::fs::remove_dir_all(&dir).unwrap();
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(file(&dir, key), "mine").unwrap();
        place_first(&dir).unwrap();
        assert_eq!(std::fs::read_to_string(file(&dir, key)).unwrap(), "mine");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn the_template_works_and_a_broken_text_says_where() {
        let good = check(TEMPLATE, &Values::new(), &NoVars);
        assert!(good.problem.is_none() && !good.drawn.is_empty() && good.plugin.is_some(), "{:?}", good.problem);
        let broken = check(&TEMPLATE.replace("[width / 2,", "[widht / 2,"), &Values::new(), &NoVars);
        let line = TEMPLATE.lines().position(|l| l.contains("[width / 2,")).unwrap() as u32 + 1;
        assert_eq!(broken.problem.and_then(|p| p.line), Some(line));
        assert!(broken.plugin.is_some(), "its fields and icon are there all the same");
        assert!(check("export default {", &Values::new(), &NoVars).plugin.is_none());
    }
}
