//! Prepare the trusted SDK before opening any third-party build scripts.
use super::*;
use crate::folders::packages::Temp;
use std::process::Command;

fn headers(dir: &Path, base: &Path, files: &mut BTreeMap<String, Vec<u8>>) -> Result<()> {
    for item in fs::read_dir(dir)? {
        let item = item?;
        let path = item.path();
        if item.file_type()?.is_dir() && item.file_name() != "target" {
            headers(&path, base, files)?;
        } else if path.extension().is_some_and(|ext| ext == "h") {
            let name = path
                .strip_prefix(base)
                .unwrap()
                .to_str()
                .ok_or(Error::other("invalid header name"))?;
            if files
                .insert(format!("include/{name}"), local(base, name, BUNDLE_LIMIT)?)
                .is_some()
            {
                return Err(Error::other("duplicate SDK header"));
            }
        }
    }
    Ok(())
}

pub(super) fn snapshot(sdk: &Path, jpeg: bool) -> Result<Vec<u8>> {
    let scratch = Temp::new()?;
    let mut files = BTreeMap::new();
    for name in ["userspace/c", "userspace/posix"] {
        let dir = sdk.join(name);
        headers(&dir, &dir, &mut files)?;
    }
    let run = |cmd: &mut Command| -> Result<()> {
        if !cmd.current_dir(sdk).status()?.success() {
            return Err(Error::other("C SDK preparation failed"));
        }
        Ok(())
    };
    let target = if jpeg {
        "target/recipe-jpeg"
    } else {
        "target/recipe-crt"
    };
    let mut runtime = crate::dynamic::runtime_build(Path::new("."), target);
    if jpeg {
        runtime.args(["--features", "zune-jpeg"]);
        files.insert(
            "jpeg-LICENSE.txt".into(),
            local(sdk, "userspace/c/jpeg-LICENSE.txt", BUNDLE_LIMIT)?,
        );
    }
    run(&mut runtime)?;
    let args = scratch.0.join("args.o");
    let crt = scratch.0.join("crt.o");
    run(crate::dynamic::cc(sdk)
        .args(["-c", "userspace/c/varargs.c", "-o"])
        .arg(&args))?;
    run(Command::new("ld")
        .args(["-r", "-u", "start", "-o"])
        .arg(&crt)
        .arg(args)
        .arg(Path::new(target).join("release/libquartz_crt.a")))?;
    let mut strip = Command::new("objcopy");
    if jpeg {
        strip.args(["-R", ".eh_frame", "-R", ".gcc_except_table*"]);
    }
    run(strip.arg("-g").arg(&crt))?;
    files.insert("crt.o".into(), fs::read(crt)?);
    files.insert(
        "libm-LICENSE.txt".into(),
        local(sdk, "userspace/c/libm-LICENSE.txt", BUNDLE_LIMIT)?,
    );
    files.insert(
        "inflate-LICENSE.txt".into(),
        local(sdk, "userspace/c/inflate-LICENSE.txt", BUNDLE_LIMIT)?,
    );
    portable::pack_files(&files, BUNDLE_LIMIT)
}
