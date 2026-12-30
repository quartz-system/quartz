// Standalone so CI never needs to build the operating system or fetch dependencies.
mod count;
use count::{measure, report_size};
use std::path::Path;

fn main() {
    let args: Vec<_> = std::env::args().collect();
    let framework = match args[1].as_str() {
        "quartz" => false,
        "quartz-framework" => true,
        _ => panic!("unknown repository"),
    };
    let current = measure(Path::new(&args[1]), framework);
    report_size(&args[1], current);
    if let Some(base) = args.get(2) {
        let before = measure(Path::new(base), framework);
        println!("Base {before}, change {:+}", current as i64 - before as i64);
    }
}
