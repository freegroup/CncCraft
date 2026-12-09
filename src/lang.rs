//! The languages of the interface. The texts are German in the source and are looked up by that
//! text in `locales/<code>.json` (rust-i18n); the language can be switched at any time because the
//! interface is drawn anew every frame.

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Lang {
    De,
    En,
}

impl Lang {
    pub const ALL: [Lang; 2] = [Lang::De, Lang::En];

    pub fn code(self) -> &'static str {
        match self {
            Lang::De => "de",
            Lang::En => "en",
        }
    }

    /// The language's name in that language.
    pub fn native_name(self) -> &'static str {
        match self {
            Lang::De => "Deutsch",
            Lang::En => "English",
        }
    }

    pub fn from_code(code: &str) -> Option<Lang> {
        let base = code.split(['-', '_']).next().unwrap_or("").to_ascii_lowercase();
        Lang::ALL.into_iter().find(|l| l.code() == base)
    }

    /// The language of the operating system when it is one of ours, else English.
    pub fn system() -> Lang {
        Lang::of_locale(sys_locale::get_locale().as_deref())
    }

    /// The language for a system locale such as `de-AT` or `en_US`: ours when we have it, else
    /// English (more people read it than German).
    pub fn of_locale(locale: Option<&str>) -> Lang {
        locale.and_then(Lang::from_code).unwrap_or(Lang::En)
    }

    /// The language the interface is shown in right now.
    pub fn current() -> Lang {
        Lang::from_code(&rust_i18n::locale()).unwrap_or(Lang::De)
    }

    /// The address of a page of the website in this language; `path` is the page's place in the
    /// English site, e.g. `hilfe/Help/page/home/index.html`.
    pub fn site_url(self, path: &str) -> String {
        // WHY: the English site is the root, the German one is the same tree under `de/`
        let prefix = match self {
            Lang::De => "de/",
            Lang::En => "",
        };
        format!("https://freegroup.github.io/CncCraft/{prefix}{path}")
    }

    pub fn apply(self) {
        rust_i18n::set_locale(self.code());
    }
}

/// A text that is translated when it is shown, not when it is made: it lives in tables and
/// structs as the German original and always reads in the language in use at that moment.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Tr(&'static str);

impl Tr {
    pub const fn new(key: &'static str) -> Tr {
        Tr(key)
    }

    /// The German original, which is also the key.
    pub const fn key(self) -> &'static str {
        self.0
    }

    pub fn get(self) -> String {
        rust_i18n::t!(self.0).into_owned()
    }
}

impl std::fmt::Display for Tr {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.get())
    }
}

impl From<Tr> for String {
    fn from(t: Tr) -> String {
        t.get()
    }
}

impl From<Tr> for egui::WidgetText {
    fn from(t: Tr) -> egui::WidgetText {
        t.get().into()
    }
}

/// The reason a formula could not be worked out, in the language in use (the calculator itself
/// only knows what went wrong).
pub fn calc_message(e: &shape_edit::calc::CalcError) -> String {
    use shape_edit::calc::CalcError;
    match e {
        CalcError::Syntax => t!("ungültige Formel"),
        CalcError::Unknown(n) => t!("Unbekannte Variable: %{name}", name = n),
        CalcError::MissingBrace => t!("Fehlende '}' nach dem Namen der Variablen"),
        CalcError::Cycle(n) => t!("„%{name}“ hängt von sich selbst ab", name = n),
        CalcError::NotFinite => t!("kein endliches Ergebnis"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_help_opens_in_the_language_of_the_interface() {
        let page = "hilfe/Help/page/home/index.html";
        assert_eq!(Lang::De.site_url(page), "https://freegroup.github.io/CncCraft/de/hilfe/Help/page/home/index.html");
        assert_eq!(Lang::En.site_url(page), "https://freegroup.github.io/CncCraft/hilfe/Help/page/home/index.html");
    }

    #[test]
    fn the_system_language_is_taken_when_it_is_ours_else_english() {
        assert_eq!(Lang::of_locale(Some("de-AT")), Lang::De);
        assert_eq!(Lang::of_locale(Some("en_US")), Lang::En);
        assert_eq!(Lang::of_locale(Some("fr-FR")), Lang::En);
        assert_eq!(Lang::of_locale(None), Lang::En);
    }

    /// The keys of locales/en.json.
    fn english() -> std::collections::HashSet<String> {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("locales/en.json");
        let json: serde_json::Map<String, serde_json::Value> = serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
        json.keys().cloned().collect()
    }

    /// Every `.rs` file under `dir`.
    fn rust_files(dir: &std::path::Path, out: &mut Vec<std::path::PathBuf>) {
        for entry in std::fs::read_dir(dir).unwrap().flatten() {
            let path = entry.path();
            if path.is_dir() {
                rust_files(&path, out);
            } else if path.extension().is_some_and(|e| e == "rs") {
                out.push(path);
            }
        }
    }

    /// The string literal at the start of `rest` (after its opening quote), unescaped, or None
    /// when it doesn't end.
    fn literal(rest: &str) -> Option<String> {
        let mut out = String::new();
        let mut chars = rest.chars();
        while let Some(c) = chars.next() {
            match c {
                '"' => return Some(out),
                '\\' => match chars.next()? {
                    'n' => out.push('\n'),
                    't' => out.push('\t'),
                    'u' => {
                        let hex: String = chars.by_ref().skip(1).take_while(|&c| c != '}').collect();
                        out.push(char::from_u32(u32::from_str_radix(&hex, 16).ok()?)?);
                    }
                    '\n' => {
                        // a backslash at the end of a line: the line break and the next line's indent go
                        let rest: String = chars.collect();
                        return literal(rest.trim_start()).map(|tail| out + &tail);
                    }
                    other => out.push(other),
                },
                c => out.push(c),
            }
        }
        None
    }

    /// The German texts given to `t!` and `tr!` as literals in one source file.
    fn keys_in(source: &str) -> Vec<String> {
        let mut keys = Vec::new();
        for (at, _) in source.match_indices("t!(\"") {
            // WHY: only `t!(` and `tr!(` themselves, not a macro whose name ends in t (`assert!`, `print!` …)
            let before = source[..at].chars().next_back();
            let named = match before {
                Some('r') => !source[..at - 1].chars().next_back().is_some_and(|c| c.is_alphanumeric() || c == '_'),
                Some(c) => !(c.is_alphanumeric() || c == '_'),
                None => true,
            };
            let line = &source[source[..at].rfind('\n').map_or(0, |n| n + 1)..at];
            if named && !line.trim_start().starts_with("//") {
                keys.extend(literal(&source[at + 4..]));
            }
        }
        keys
    }

    #[test]
    fn every_text_of_the_program_has_an_english_translation() {
        let english = english();
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        let mut files = Vec::new();
        rust_files(&root.join("src"), &mut files);
        for krate in std::fs::read_dir(root.join("crates")).unwrap().flatten() {
            if krate.path().join("src").is_dir() {
                rust_files(&krate.path().join("src"), &mut files);
            }
        }
        let mut missing: Vec<String> = files
            .iter()
            .flat_map(|f| keys_in(&std::fs::read_to_string(f).unwrap()).into_iter().map(move |k| (f, k)))
            .filter(|(_, k)| !english.contains(k))
            .map(|(f, k)| format!("{}: {k:?}", f.strip_prefix(root).unwrap().display()))
            .collect();
        missing.sort();
        missing.dedup();
        assert!(missing.is_empty(), "{} texts without an English translation:\n{}", missing.len(), missing.join("\n"));
    }

    #[test]
    fn every_plugin_that_comes_with_the_program_or_the_gallery_reads_in_english() {
        let english = english();
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("crates/cnc-plugins");
        let mut missing = Vec::new();
        for dir in ["plugins", "gallery"] {
            let mut files: Vec<_> = std::fs::read_dir(root.join(dir)).unwrap().flatten().map(|f| f.path()).filter(|p| p.extension().is_some_and(|e| e == "js")).collect();
            files.sort();
            for file in files {
                let name = file.file_name().unwrap().to_string_lossy().into_owned();
                let plugin = cnc_plugins::Plugin::load(&std::fs::read_to_string(&file).unwrap()).unwrap();
                let mut texts = vec![plugin.name.clone(), plugin.help.clone()];
                for p in &plugin.params {
                    texts.extend([p.label.clone(), p.help.clone()]);
                    texts.extend(p.options.iter().map(|(_, shown)| shown.clone()));
                }
                missing.extend(texts.into_iter().filter(|t| !t.is_empty() && !english.contains(t)).map(|t| format!("{dir}/{name}: {t:?}")));
            }
        }
        missing.dedup();
        assert!(missing.is_empty(), "{} plugin texts without an English translation:\n{}", missing.len(), missing.join("\n"));
    }
}
