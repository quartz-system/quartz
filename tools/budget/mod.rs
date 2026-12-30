mod count;
use count::{lines, measure, report_size};
use std::path::Path;

pub fn report(root: &Path) {
    let host = root.join("../quartz-framework");
    let os = measure(root, false);
    report_size("quartzOS", os);
    let local = |paths: &[&str]| paths.iter().map(|p| lines(&root.join(p))).sum::<usize>();
    let programming = local(&[
        "userspace/c",
        "userspace/posix",
        "userspace/agate",
        "userspace/linker",
        "userspace/mica",
    ]);
    let graphics = local(&["desktop", "userspace/graphics"]);
    let apps = local(&["applications"]);
    let distribution = local(&["userspace/gem", "installer"]);
    let tools = local(&["tools", "tests"]);
    // All other canonical quartz code, including the root manifest, is system code.
    let system = os - programming - graphics - apps - distribution - tools;
    println!("System: {system}/11000");
    println!("Programming: {programming}/8000");
    println!("Graphics: {graphics}/7500");
    println!("Applications: {apps}/6000");
    println!("Gem manager and installer: {distribution}/4000");
    println!("Tools and tests: {tools}/8500");
    if host.exists() {
        let framework = measure(&host, true);
        report_size("quartz-framework", framework);
    }
}
