//! Collects the `Package.Object` names written in the app's and the asset crate's sources, so a
//! texture the code asks for by name goes into the phone's copy even if no table names it.

use std::collections::BTreeSet;
use std::path::Path;

fn walk(dir: &Path, out: &mut BTreeSet<String>, objects: &mut BTreeSet<String>) {
    let Ok(entries) = std::fs::read_dir(dir) else { return };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            walk(&path, out, objects);
        } else if path.extension().is_some_and(|e| e == "rs") {
            println!("cargo:rerun-if-changed={}", path.display());
            let text = std::fs::read_to_string(&path).unwrap_or_default();
            for literal in text.split('"').skip(1).step_by(2) {
                let Some((package, rest)) = literal.split_once('.') else { continue };
                let ok = !package.is_empty()
                    && package.len() <= 48
                    && !rest.is_empty()
                    && package.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
                    && package.chars().next().is_some_and(|c| c.is_ascii_alphabetic())
                    && rest.chars().next().is_some_and(|c| c.is_ascii_alphanumeric() || c == '_');
                if ok {
                    out.insert(package.to_lowercase());
                    if literal.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-' || c == '.') {
                        objects.insert(literal.to_string());
                    }
                }
            }
        }
    }
}

fn main() {
    let manifest = std::path::PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap());
    let mut names = BTreeSet::new();
    let mut objects = BTreeSet::new();
    for dir in ["../killer/src", "../../crates/killer-assets/src"] {
        walk(&manifest.join(dir), &mut names, &mut objects);
    }
    let object_list: Vec<String> = objects.iter().map(|n| format!("{n:?}")).collect();
    let list: Vec<String> = names.iter().map(|n| format!("{n:?}")).collect();
    let out = std::path::PathBuf::from(std::env::var("OUT_DIR").unwrap()).join("code_packages.rs");
    std::fs::write(out, format!("pub const CODE_PACKAGES: &[&str] = &[{}];\npub const CODE_OBJECTS: &[&str] = &[{}];\n", list.join(", "), object_list.join(", "))).unwrap();
}
