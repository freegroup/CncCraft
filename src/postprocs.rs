//! The post-processors: the app's own, one file each in a folder, as the plugins. A file can be taken
//! in from elsewhere or given away; the format is [`gcode::PostProcessor::to_file`].

use crate::gcode::{self, PostProcessor};
use std::path::{Path, PathBuf};

/// The post-processors in `dir`, with the shipped ones that are missing; and the files that could not
/// be read, with why.
pub fn read(dir: &Path) -> (Vec<PostProcessor>, Vec<String>) {
    let mut found = vec![];
    let mut problems = vec![];
    for path in json_files(dir) {
        match std::fs::read_to_string(&path).map_err(|e| e.to_string()).and_then(|t| PostProcessor::from_file(&t)) {
            Ok(p) => found.push(p),
            Err(e) => problems.push(format!("{}: {e}", path.display())),
        }
    }
    (gcode::with_builtins(found), problems)
}

/// Put `list` into `dir`: one file each, named after it. The file of one that is gone goes too; a file
/// that is no post-processor is left alone.
pub fn write(dir: &Path, list: &[PostProcessor]) -> std::io::Result<()> {
    std::fs::create_dir_all(dir)?;
    let mut keys: Vec<String> = vec![];
    for p in list {
        let key = cnc_plugins::library::key_for(&p.name, &|k| keys.iter().any(|t| t == k));
        let path = file(dir, &key);
        let text = p.to_file();
        if std::fs::read_to_string(&path).ok().as_deref() != Some(text.as_str()) {
            crate::safefile::write(&path, text.as_bytes())?;
        }
        keys.push(key);
    }
    for path in json_files(dir) {
        let ours = path.file_stem().and_then(|s| s.to_str()).is_some_and(|s| keys.iter().any(|k| k == s));
        let post = std::fs::read_to_string(&path).is_ok_and(|t| PostProcessor::from_file(&t).is_ok());
        if !ours && post {
            std::fs::remove_file(&path)?;
        }
    }
    Ok(())
}

/// The name a file of `p` gets when it is given away.
pub fn file_name(p: &PostProcessor) -> String {
    format!("{}.json", cnc_plugins::library::key_for(&p.name, &|_| false))
}

fn file(dir: &Path, key: &str) -> PathBuf {
    dir.join(format!("{key}.json"))
}

fn json_files(dir: &Path) -> Vec<PathBuf> {
    let mut all: Vec<PathBuf> = std::fs::read_dir(dir).into_iter().flatten().flatten().map(|f| f.path()).filter(|p| p.extension().is_some_and(|e| e == "json")).collect();
    all.sort();
    all
}

#[cfg(test)]
mod tests {
    use super::*;

    fn folder(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("cnccraft-postprocs-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        dir
    }

    #[test]
    fn the_folder_keeps_them_one_file_each_and_leaves_what_it_does_not_know() {
        let dir = folder("keep");
        let (first, problems) = read(&dir);
        assert!(problems.is_empty() && first == gcode::builtins_sorted(), "an empty folder: the shipped ones");
        let mut list = first.clone();
        list.push(PostProcessor { name: "Meine Fräse".into(), builtin: false, ..list[0].clone() });
        write(&dir, &list).unwrap();
        assert!(dir.join("meine-fraese.json").exists());
        std::fs::write(dir.join("notiz.json"), "{ \"was\": 1 }").unwrap();
        assert_eq!(read(&dir).0, list);
        assert_eq!(read(&dir).1.len(), 1, "the note is told");
        list.pop();
        write(&dir, &list).unwrap();
        assert!(!dir.join("meine-fraese.json").exists(), "a deleted one's file goes");
        assert!(dir.join("notiz.json").exists(), "a file that is no post-processor stays");
        let mut same = list[0].clone();
        same.ext = "tap".into();
        list.push(same);
        write(&dir, &list).unwrap();
        assert_eq!(read(&dir).0.len(), list.len(), "two of one name get two files");
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
