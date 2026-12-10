//! A guard for the clean-room notice in the README: no comment, text or translation may carry
//! notes that read as if the original program had been taken apart (#82) — machine addresses,
//! names of its internal routines or classes, or the working notes they came from.

/// What is wrong with `text`, one entry per find: what was found.
// WHY the patterns are put together from pieces: so this file does not find itself
fn findings(text: &str) -> Vec<String> {
    let mut found = Vec::new();
    let address = ["0x", "10"].concat();
    for (at, _) in text.match_indices(&address) {
        let hex = text[at + address.len()..].chars().take_while(|c| c.is_ascii_hexdigit()).count();
        if hex >= 5 {
            found.push(text[at..at + address.len() + hex].to_string());
        }
    }
    let routine = ["sub", "_"].concat();
    for (at, _) in text.match_indices(&routine) {
        let hex = text[at + routine.len()..].chars().take_while(|c| c.is_ascii_hexdigit()).count();
        if hex >= 6 {
            found.push(text[at..at + routine.len() + hex].to_string());
        }
    }
    let notes = [["uvs", "::"].concat(), ["MECHANICS", ".md"].concat(), ["PARAMETRIK", ".md"].concat()];
    found.extend(notes.iter().filter(|n| text.contains(n.as_str())).cloned());
    // an internal class name: "vc", "ut" or "Vf" right before a capital, as a word of its own
    let prefixes = [["v", "c"].concat(), ["u", "t"].concat(), ["V", "f"].concat()];
    for word in text.split(|c: char| !(c.is_ascii_alphanumeric() || c == '_')) {
        if let Some(p) = prefixes.iter().find(|p| word.starts_with(p.as_str())) {
            let rest = &word[p.len()..];
            if rest.chars().next().is_some_and(|c| c.is_ascii_uppercase()) && rest.chars().nth(1).is_some_and(|c| c.is_ascii_lowercase()) {
                found.push(word.to_string());
            }
        }
    }
    found
}

/// Every file under `dir` with one of the `kinds` of ending.
fn files(dir: &std::path::Path, kinds: &[&str], out: &mut Vec<std::path::PathBuf>) {
    for entry in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let path = entry.path();
        if path.is_dir() {
            files(&path, kinds, out);
        } else if path.extension().and_then(|e| e.to_str()).is_some_and(|e| kinds.contains(&e)) {
            out.push(path);
        }
    }
}

#[test]
fn notes_of_that_kind_are_found() {
    let at = ["0x", "1004eea4c"].concat();
    assert_eq!(findings(&format!("the text in the program ({at})")), vec![at]);
    let routine = ["sub", "_1004ee574"].concat();
    assert_eq!(findings(&format!("names them `{routine}`")), vec![routine]);
    let class = ["uvs", "::OnScreenHelpBar"].concat();
    assert!(!findings(&class).is_empty());
    let name = ["vc", "SnapGridSpacingMM"].concat();
    assert_eq!(findings(&format!("stored as {name}")), vec![name]);
    // a seed, a hex colour, plain words and our own names are none of that
    assert!(findings("seed + 0x6d2b79f5, 0xff8800, utf8, vcarve, edit_job_setup, Vfx").is_empty());
}

#[test]
fn no_file_carries_notes_on_the_original_programs_inside() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    let mut all = Vec::new();
    files(&root.join("src"), &["rs", "js", "json", "md"], &mut all);
    files(&root.join("crates"), &["rs", "js", "json", "md"], &mut all);
    files(&root.join("locales"), &["json"], &mut all);
    let mut bad: Vec<String> = all
        .iter()
        .flat_map(|f| {
            let text = std::fs::read_to_string(f).unwrap_or_default();
            findings(&text).into_iter().map(move |what| format!("{}: {what}", f.strip_prefix(root).unwrap().display()))
        })
        .collect();
    bad.sort();
    assert!(bad.is_empty(), "{} notes to rewrite as plain behaviour:\n{}", bad.len(), bad.join("\n"));
}
