//! The modules a source file declares with a `mod` line and the files they name,
//! read from source as text, for a guard that checks which files cargo compiles.

use std::path::{Path, PathBuf};

use regex::Regex;

/// One `mod name;` line, with the path its `#[path]` attribute gives, if any.
pub struct Declared {
    pub name: String,
    pub path: Option<String>,
}

/// The modules `source` declares with `mod name;`. An inline `mod name { }`
/// names no file and is not listed.
pub fn declared(source: &str) -> Vec<Declared> {
    let path_attribute =
        Regex::new(r#"^#\[path\s*=\s*"([^"]+)"\]\s*(.*)$"#).expect("the attribute pattern");
    let declaration =
        Regex::new(r"^(?:pub(?:\([^)]*\))?\s+)?mod\s+(\w+)\s*;").expect("the declaration pattern");
    let mut found = Vec::new();
    let mut path = None;
    for line in source.lines() {
        let mut rest = line.trim();
        if let Some(attribute) = path_attribute.captures(rest) {
            path = Some(attribute[1].to_string());
            rest = attribute.get(2).map_or("", |after| after.as_str());
        }
        if let Some(module) = declaration.captures(rest) {
            found.push(Declared {
                name: module[1].to_string(),
                path: path.take(),
            });
        } else if !(rest.is_empty() || rest.starts_with("#[") || rest.starts_with("//")) {
            path = None;
        }
    }
    found
}

/// The directory the `mod` lines of `declaring` resolve in: its own for a
/// `mod.rs`, `lib.rs`, or `main.rs`, and one named for the file otherwise.
pub fn module_dir(declaring: &Path) -> PathBuf {
    let dir = declaring.parent().expect("a file has a directory");
    match declaring.file_stem().and_then(|stem| stem.to_str()) {
        Some("mod" | "lib" | "main") | None => dir.to_path_buf(),
        Some(stem) => dir.join(stem),
    }
}

/// The file `module`, declared in `declaring`, names, or `None` when there is no
/// such file.
pub fn file_of(declaring: &Path, module: &Declared) -> Option<PathBuf> {
    let candidates = match &module.path {
        Some(path) => vec![
            declaring
                .parent()
                .expect("a file has a directory")
                .join(path),
        ],
        None => {
            let base = module_dir(declaring);
            vec![
                base.join(format!("{}.rs", module.name)),
                base.join(&module.name).join("mod.rs"),
            ]
        }
    };
    candidates.into_iter().find(|candidate| candidate.is_file())
}
