// Count canonical checkouts only. Never follow symlinks into mirrors or archives.
use std::{fs, io::Read, path::Path};

pub const TARGET: usize = 50_000;

fn script(path: &Path) -> bool {
    let mut prefix = [0; 2];
    fs::File::open(path)
        .unwrap()
        .read_exact(&mut prefix)
        .is_ok()
        && prefix == *b"#!"
}

pub fn lines(dir: &Path) -> usize {
    walk(dir, true)
}

fn walk(dir: &Path, root: bool) -> usize {
    if dir.is_symlink() || !dir.is_dir() {
        return 0;
    }
    let mut count = 0;
    for entry in fs::read_dir(dir).unwrap() {
        let entry = entry.unwrap();
        let path = entry.path();
        let kind = entry.file_type().unwrap();
        if kind.is_dir() {
            if entry.file_name() != ".git" && (!root || entry.file_name() != "target") {
                count += walk(&path, false);
            }
        } else if kind.is_file()
            && (matches!(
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
                        | "cpp"
                        | "cc"
                        | "hpp"
                        | "s"
                        | "asm"
                        | "glsl"
                        | "html"
                        | "css"
                        | "js"
                        | "sh"
                        | "py"
                        | "in"
                        | "patch"
                        | "diff"
                        | "yml"
                        | "yaml"
                )
            ) || (path.extension().is_none() && script(&path)))
        {
            let text = fs::read_to_string(&path).unwrap();
            count += text.lines().filter(|line| !line.trim().is_empty()).count();
        }
    }
    count
}

pub fn measure(root: &Path, framework: bool) -> usize {
    let marker = if framework { "main.rs" } else { "Cargo.toml" };
    assert!(
        root.is_dir()
            && !root.is_symlink()
            && root.join(marker).is_file()
            && !root.join(marker).is_symlink(),
        "Missing or invalid checkout: {}",
        root.display()
    );
    lines(root)
}

pub fn report_size(name: &str, total: usize) {
    println!("{name}: {total} nonblank lines (target {TARGET})");
    if total > TARGET {
        let excess = total - TARGET;
        println!(
            "Warning: {name} exceeds the target by {excess}. Review growth and explain tradeoffs."
        );
    }
}
