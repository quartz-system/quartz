// Count canonical checkouts only. Never follow symlinks into mirrors or archives.
use std::{fs, path::Path};

fn lines(dir: &Path) -> usize {
    let mut count = 0;
    for entry in fs::read_dir(dir).unwrap() {
        let entry = entry.unwrap();
        let path = entry.path();
        let kind = entry.file_type().unwrap();
        if kind.is_dir() {
            if !matches!(entry.file_name().to_str(), Some(".git" | "target")) {
                count += lines(&path);
            }
        } else if kind.is_file()
            && matches!(
                path.extension().and_then(|ext| ext.to_str()),
                Some(
                    "rs" | "S"
                        | "ld"
                        | "toml"
                        | "mica"
                        | "plan"
                        | "imports"
                        | "session"
                        | "c"
                        | "h"
                        | "html"
                        | "css"
                        | "js"
                        | "yml"
                        | "yaml"
                )
            )
        {
            let text = fs::read_to_string(&path).unwrap();
            count += text.lines().filter(|line| !line.trim().is_empty()).count();
        }
    }
    count
}

pub fn check(root: &Path) {
    let mut total = lines(root);
    for name in [
        "quartz-framework",
        "depot",
        "depot-web",
        "recipes",
        "website",
        "fedora",
    ] {
        let sibling = root.join("..").join(name);
        if sibling.is_dir() {
            total += lines(&sibling);
        }
    }
    let depth = root.join("../depth");
    println!(
        "Local sources: {total}/50000 nonblank lines. Depth: {} separate.",
        lines(&depth)
    );
    assert!(total <= 50_000, "first-party source budget exceeded");
}
