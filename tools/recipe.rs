//! Declarative recipes use the same sandbox and image format as signed rebuilds.
mod c_sdk;
#[cfg(test)]
mod ports_tests;
#[path = "../userspace/mica/reader.rs"]
mod reader;
mod updates;
mod upstream;
use crate::folders::packages::{
    archive, hash, image, imports,
    manage::{BUNDLE_LIMIT, build, bundle::local, portable, transport},
};
use std::{
    collections::BTreeMap,
    fs,
    io::{Error, Result, Write},
    path::Path,
};

const USAGE: &str = "recipe updates [--audit] DIR ... | git URL COMMIT SOURCES | check DIR | fetch DIR SOURCES | lock DIR SOURCES | build DIR SOURCES OUT.gem | verify DIR SOURCES FILE.gem [--ports DIR]";

#[derive(Debug, PartialEq)]
struct Recipe<'a> {
    name: &'a str,
    version: &'a str,
    entry: &'a str,
    builder: &'a str,
    revision: Option<&'a str>,
    watch: Option<(&'a str, &'a str)>,
    jpeg: bool,
    port: Option<&'a str>,
    inputs: BTreeMap<String, Option<(&'a str, &'a str)>>,
}

fn parse(text: &str) -> Result<Recipe<'_>> {
    use crate::folders::packages::name::release;
    let mut r = reader::Reader::new(text);
    r.expect("(")?;
    if r.symbol()? != "recipe" {
        return Err(Error::other("expected recipe"));
    }
    let name = r.string()?;
    if !release(name) {
        return Err(Error::other("invalid application name"));
    }
    let mut version = None;
    let mut entry = None;
    let mut builder = None;
    let mut revision = None;
    let mut watch = None;
    let mut jpeg = false;
    let mut port = None;
    let mut inputs = BTreeMap::new();
    while !r.at(")") {
        r.expect("(")?;
        match r.symbol()? {
            "codec" if !jpeg && r.symbol()? == "jpeg" => jpeg = true,
            "version" if version.is_none() => {
                let v = r.string()?;
                if !release(v) {
                    return Err(Error::other("invalid version"));
                }
                version = Some(v);
            }
            "build" if builder.is_none() => builder = Some(r.symbol()?),
            "watch" if watch.is_none() => {
                let url = r.string()?;
                let prefix = r.string()?;
                if !url.contains("://") || prefix.len() > 64 || prefix.chars().any(char::is_control)
                {
                    return Err(Error::other("expected watch URL and tag prefix"));
                }
                transport::Repository::new(Path::new("."), url, &[], &transport::host)?;
                watch = Some((url, prefix));
            }
            "port" if port.is_none() => {
                let id = r.string()?;
                if !release(id) {
                    return Err(Error::other("invalid port name"));
                }
                port = Some(id);
            }
            "archive" if entry.is_none() && r.at(")") => {
                entry = Some("project.chert");
                inputs.insert("upstream.tar".into(), None);
            }
            kind @ ("archive" | "git") if entry.is_none() => {
                let url = r.string()?;
                if kind == "git" {
                    let rev = r.string()?;
                    upstream::pin(url, rev, 40)?;
                    revision = Some(rev);
                }
                let sha = r.string()?;
                upstream::pin(url, sha, 64)?;
                entry = Some("project.chert");
                inputs.insert("upstream.tar".into(), Some((url, sha)));
            }
            field @ ("source" | "dependency" | "imports") => {
                let path = match field {
                    "dependency" => {
                        let dep = r.string()?;
                        if !release(dep) {
                            return Err(Error::other("invalid dependency"));
                        }
                        format!("deps/{dep}.chert")
                    }
                    "imports" => "imports".into(),
                    _ if entry.is_none() => {
                        let file = r.string()?;
                        entry = Some(file);
                        file.to_owned()
                    }
                    _ => return Err(Error::other("duplicate source")),
                };
                let origin = if r.at(")") {
                    None
                } else {
                    let url = r.string()?;
                    let sha = r.string()?;
                    upstream::pin(url, sha, 64)?;
                    Some((url, sha))
                };
                if inputs.insert(path, origin).is_some() {
                    return Err(Error::other("duplicate input"));
                }
            }
            field => return Err(Error::other(format!("unknown or duplicate field {field}"))),
        }
        r.expect(")")?;
    }
    r.expect(")")?;
    r.finish()?;
    let builder = builder.ok_or(Error::other("missing build"))?;
    let file = entry.ok_or(Error::other("missing source"))?;
    if port.is_some() && !inputs.contains_key("upstream.tar") {
        return Err(Error::other("port requires archive or git"));
    }
    let entry = match builder {
        "rust" => {
            let stem = file
                .strip_suffix(".rs")
                .ok_or(Error::other("expected Rust source"))?;
            let imports = inputs.remove("imports").flatten();
            if inputs.len() != 1
                || !(1..=64).contains(&stem.len())
                || !stem.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'_')
                || stem == "libquartz"
            {
                return Err(Error::other("invalid Rust entry or dependency"));
            }
            inputs.insert(format!("{stem}.imports"), imports);
            stem
        }
        kind if (kind == "cargo" || build::native_manifest(kind).is_some())
            && file == "project.chert"
            && !name.contains('.')
            && !inputs.contains_key("imports") =>
        {
            name
        }
        _ => {
            return Err(Error::other(
                "expected rust with FILE.rs or a project builder with project.chert",
            ));
        }
    };
    if jpeg && build::native_manifest(builder).is_none() {
        return Err(Error::other("JPEG requires a C SDK builder"));
    }
    Ok(Recipe {
        name,
        version: version.ok_or(Error::other("missing version"))?,
        entry,
        builder,
        revision,
        watch,
        port,
        jpeg,
        inputs,
    })
}

fn check_imports(contract: &str, declarations: &[u8]) -> Result<()> {
    if declarations.len() > image::MAX_TEXT {
        return Err(Error::other("imports too large"));
    }
    let text =
        std::str::from_utf8(declarations).map_err(|_| Error::other("invalid imports encoding"))?;
    imports::parse(text).map_err(|e| Error::other(format!("{contract}: {e:?}")))?;
    Ok(())
}

fn publish(path: &Path, bytes: &[u8]) -> Result<()> {
    let tmp = path.with_file_name(format!(".quartz-build-{}", std::process::id()));
    if tmp == path {
        return Err(Error::other("reserved output name"));
    }
    let mut file = fs::File::create_new(&tmp)?;
    let result = file
        .write_all(bytes)
        .and_then(|_| file.sync_all())
        .and_then(|_| fs::hard_link(&tmp, path));
    let _ = fs::remove_file(tmp);
    result
}

pub fn run(args: &[String]) -> Result<()> {
    if let [op, rest @ ..] = args
        && op == "updates"
    {
        return updates::run(rest);
    }
    if let [op, url, rev, root] = args
        && op == "git"
    {
        let bytes = upstream::export(url, rev)?;
        let sha = hash(&bytes);
        let root = Path::new(root);
        fs::create_dir_all(root)?;
        if !root.join(&sha).try_exists()? {
            publish(&root.join(&sha), &bytes)?;
        } else if local(root, &sha, BUNDLE_LIMIT)? != bytes {
            return Err(Error::other("damaged Git cache"));
        }
        println!("(git {url:?} {rev:?} {sha:?})");
        return Ok(());
    }
    let (args, ports) = match args {
        [rest @ .., flag, path] if flag == "--ports" => (rest, Some(Path::new(path))),
        _ => (args, None),
    };
    let [op, dir, rest @ ..] = args else {
        return Err(Error::other(USAGE));
    };
    let dir = Path::new(dir);
    let raw = local(dir, "recipe.mica", 8192)?;
    let recipe = parse(std::str::from_utf8(&raw).map_err(|_| Error::other("expected UTF-8"))?)?;
    let entry = recipe.entry;
    let (root, output) = match (op.as_str(), rest) {
        ("check", []) => {
            println!(
                "{} {} {} {entry}",
                recipe.name, recipe.version, recipe.builder
            );
            return Ok(());
        }
        ("fetch" | "lock", [root]) => (root, None),
        ("build" | "verify", [root, out]) if out.ends_with(".gem") => (root, Some(Path::new(out))),
        _ => return Err(Error::other(USAGE)),
    };
    let root = Path::new(root);
    let sdk = Path::new(env!("CARGO_MANIFEST_DIR"));
    let mut files = BTreeMap::new();
    let mut remaining = BUNDLE_LIMIT;
    for (path, origin) in &recipe.inputs {
        let limit = if path.ends_with(".imports") {
            remaining.min(image::MAX_TEXT)
        } else {
            remaining
        };
        let bytes = if let Some((url, sha)) = origin {
            let cached = local(root, sha, limit);
            let missing = matches!(&cached,Err(e) if e.kind()==std::io::ErrorKind::NotFound);
            let bytes = if !missing {
                cached?
            } else if op == "fetch" {
                if path == "upstream.tar"
                    && let Some(rev) = recipe.revision
                {
                    upstream::export(url, rev)?
                } else {
                    transport::host(url, limit, None)?
                }
            } else {
                // An unpacked gem has logical filenames instead of cache keys.
                local(root, path, limit)?
            };
            if hash(&bytes) != *sha {
                return Err(Error::other(format!("digest mismatch for {path}")));
            }
            if missing && op == "fetch" {
                fs::create_dir_all(root)?;
                publish(&root.join(sha), &bytes)?;
            }
            bytes
        } else {
            local(root, path, limit)?
        };
        remaining -= bytes.len();
        let (path, bytes) = if path == "upstream.tar" {
            let project = upstream::project(
                &bytes,
                recipe.revision,
                recipe.port,
                ports.unwrap_or(&root.join("ports")),
                &mut files,
            )?;
            files.insert("source/upstream.tar".into(), bytes);
            ("project.chert", project)
        } else {
            (path.as_str(), bytes)
        };
        if recipe.builder != "rust" {
            let tree = archive::open(&bytes).ok_or(Error::other("invalid source snapshot"))?;
            let manifest = build::native_manifest(recipe.builder).unwrap_or("Cargo.toml");
            if (path == "project.chert" || recipe.builder == "cargo")
                && archive::file(tree, manifest).is_none()
            {
                return Err(Error::other(format!("missing {manifest}")));
            }
            if path == "project.chert" {
                if recipe.builder == "cargo" && archive::file(tree, "Cargo.lock").is_none() {
                    return Err(Error::other("missing Cargo.lock"));
                }
                check_imports(
                    "app.imports",
                    archive::file(tree, "app.imports")
                        .ok_or(Error::other("missing app.imports"))?,
                )?;
            }
        } else if path.ends_with(".imports") {
            check_imports(path, &bytes)?;
        }
        files.insert(format!("source/{path}"), bytes);
    }
    let imported = recipe.inputs.contains_key("upstream.tar");
    if op == "fetch" {
        return Ok(());
    }
    if recipe.builder == "cargo" {
        files.insert(
            "source/sdk.toml".into(),
            local(sdk, "contracts/libquartz/Cargo.toml", 8192)?,
        );
    }
    let builder_name = recipe.builder;
    let cargo = builder_name == "cargo";
    if build::native_manifest(builder_name).is_some() {
        let bytes = if root.join("sdk.chert").try_exists()? {
            local(root, "sdk.chert", BUNDLE_LIMIT)?
        } else {
            c_sdk::snapshot(sdk, recipe.jpeg)?
        };
        files.insert("source/sdk.chert".into(), bytes);
    } else {
        files.insert(
            "source/libquartz.rs".into(),
            local(sdk, "contracts/libquartz/lib.rs", BUNDLE_LIMIT)?,
        );
    }
    files.insert(
        "source/gem.ld".into(),
        local(sdk, "tests/gems/gem.ld", BUNDLE_LIMIT)?,
    );
    files.insert(
        "source/build".into(),
        build::record(builder_name, entry)?.into_bytes(),
    );
    let builder = hash(include_bytes!("../userspace/gem/manage/build.rs"));
    let mut lock = format!("quartz-lock 1 x86_64-unknown-none\n{builder} {builder_name}-builder\n");
    if imported {
        lock.push_str(&format!(
            "{} upstream-importer\n",
            hash(include_bytes!("recipe/upstream.rs"))
        ));
    }
    files.insert("source/recipe.mica".into(), raw);
    for (name, bytes) in &files {
        lock.push_str(&format!("{} {name}\n", hash(bytes)));
    }
    if lock.len() > 65536 {
        return Err(Error::other("lock too large"));
    }
    if files.values().map(Vec::len).sum::<usize>() + lock.len() >= BUNDLE_LIMIT {
        return Err(Error::other("source inputs exceed gem limit"));
    }
    let Some(path) = output else {
        if cargo {
            build::check_cargo(&files)?;
        }
        return publish(&dir.join("build.lock"), lock.as_bytes());
    };
    if local(dir, "build.lock", 65536)? != lock.as_bytes() {
        return Err(Error::other(
            "build.lock mismatch, review changed inputs before locking again",
        ));
    }
    files.insert("source/build.lock".into(), lock.into_bytes());
    let main = build::compile(&files)?;
    files.insert("main".into(), main);
    let gem = portable::pack_files(&files, BUNDLE_LIMIT)?;
    portable::check(&gem, None)?;
    if op == "verify" {
        let name = path
            .file_name()
            .and_then(|s| s.to_str())
            .ok_or(Error::other("invalid gem path"))?;
        let existing = local(path.parent().unwrap(), name, BUNDLE_LIMIT)?;
        if existing != gem {
            return Err(Error::other("rebuilt gem differs"));
        }
    } else {
        publish(path, &gem)?;
    }
    println!("{} {} sha256 {}", op, path.display(), hash(&gem));
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{fixture, folders::packages::Temp};

    fn command(dir: &Path, output: &str) -> impl Fn(&str) -> Result<()> {
        let root = dir.to_str().unwrap().to_owned();
        let gem = dir
            .join(format!("{output}.gem"))
            .to_str()
            .unwrap()
            .to_owned();
        move |op| {
            let mut args = vec![op.to_owned(), root.clone(), root.clone()];
            if matches!(op, "build" | "verify") {
                args.push(gem.clone());
            }
            run(&args)
        }
    }

    #[track_caller]
    fn rejects(result: Result<()>, reason: &str) {
        let error = result.unwrap_err();
        assert!(
            error.to_string().contains(reason),
            "expected {reason}, got {error}"
        );
    }

    const EXAMPLE: &str = r#"(recipe "demo" (build rust) (version "1.0") (source "demo.rs"))"#;

    #[test]
    fn explicit_data_only() {
        assert_eq!(
            parse(EXAMPLE).unwrap(),
            Recipe {
                name: "demo",
                version: "1.0",
                entry: "demo",
                builder: "rust",
                revision: None,
                watch: None,
                port: None,
                jpeg: false,
                inputs: BTreeMap::from([("demo.rs".into(), None), ("demo.imports".into(), None)])
            }
        );
        for (part, replacement) in [
            ("recipe", "run"),
            ("demo", "../demo"),
            ("1.0", ""),
            ("demo.rs", "../test.rs"),
            ("demo.rs", "libquartz.rs"),
            ("demo.rs", "a/b.rs"),
            ("demo.rs", "a.rs\\x"),
            ("(build rust)", ""),
            ("(build rust)", "(build rust) (build rust)"),
            ("rust", "cargo"),
            ("rust", "rust (run)"),
            ("source", "shell"),
            ("(version \"1.0\")", ""),
            ("(source \"demo.rs\")", ""),
            ("demo.rs\"", "demo.rs"),
            ("))", ")))"),
            ("))", ")"),
            ("))", ")) (recipe \"two\")"),
        ] {
            assert!(
                parse(&EXAMPLE.replace(part, replacement)).is_err(),
                "{replacement}"
            );
        }
    }

    #[test]
    fn optional_codec() {
        let recipe = r#"(recipe "demo" (version "1") (archive) (codec jpeg) (build make))"#;
        assert!(parse(recipe).unwrap().jpeg);
        for bad in ["jpeg) (codec jpeg", "unknown"] {
            assert!(parse(&recipe.replace("jpeg", bad)).is_err());
        }
        assert!(parse(&EXAMPLE.replace("(build rust)", "(build rust) (codec jpeg)")).is_err());
    }

    #[test]
    fn native_projects_require_their_build_files() {
        for (builder, manifest) in [("meson", "meson.build"), ("autotools", "configure")] {
            let tmp = Temp::new().unwrap();
            let recipe = format!(r#"(recipe "demo" (version "1") (archive) (build {builder}))"#);
            fixture(tmp.0.join("recipe.mica"), recipe);
            fixture(
                tmp.0.join("upstream.tar"),
                ports_tests::tar(&[("demo/app.imports", "")]),
            );
            rejects(command(&tmp.0, "demo")("lock"), manifest);
            assert!(!tmp.0.join("build.lock").exists());
        }
    }

    #[test]
    fn invalid_inputs_never_lock() {
        let tmp = Temp::new().unwrap();
        let run = command(&tmp.0, "demo");

        let recipe = tmp.0.join("recipe.mica");
        fixture(&recipe, EXAMPLE);
        fixture(tmp.0.join("demo.rs"), "");
        for contract in [
            "x document 1 read required\nx document 1 read required",
            "x document 99 read required",
            "x directory 1 execute optional",
        ] {
            fixture(tmp.0.join("demo.imports"), contract);
            rejects(run("lock"), "demo.imports");
        }
        fixture(&recipe, vec![b' '; 8193]);
        assert!(run("lock").is_err());
        assert!(!tmp.0.join("build.lock").exists());
    }

    #[test]
    fn locked_rust_gems() {
        let src = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/gems");
        for entry in ["document", "join"] {
            let tmp = Temp::new().unwrap();
            let run = command(&tmp.0, entry);
            for ext in ["rs", "imports"] {
                let name = format!("{entry}.{ext}");
                fs::copy(src.join(&name), tmp.0.join(name)).unwrap();
            }
            let source = tmp.0.join(format!("{entry}.rs"));
            fixture(tmp.0.join("recipe.mica"), EXAMPLE.replace("demo", entry));

            run("lock").unwrap();
            assert_eq!(
                run("lock").unwrap_err().kind(),
                std::io::ErrorKind::AlreadyExists
            );
            let file = tmp.0.join(format!("{entry}.gem"));

            run("build").unwrap();
            run("verify").unwrap();
            fixture(&file, b"modified");
            rejects(run("verify"), "differs");
            assert_eq!(
                run("build").unwrap_err().kind(),
                std::io::ErrorKind::AlreadyExists
            );
            assert_eq!(fs::read(&file).unwrap(), b"modified");
            fixture(&source, "changed");
            rejects(run("build"), "build.lock mismatch");
            fs::remove_file(&source).unwrap();
            std::os::unix::fs::symlink(src.join(format!("{entry}.rs")), &source).unwrap();
            rejects(run("build"), "symlink");
        }
    }
    #[test]
    fn remote_inputs_are_pinned() {
        use std::io::{BufRead, BufReader};
        use std::net::TcpListener;
        let tmp = Temp::new().unwrap();
        let run = command(&tmp.0, "demo");
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/join.rs", listener.local_addr().unwrap());
        let source = include_bytes!("../tests/gems/join.rs");
        let sha = hash(source);
        let recipe = EXAMPLE.replace("\"demo.rs\"", &format!("\"demo.rs\" \"{url}\" \"{sha}\""));
        for bad in [
            recipe.replace("127.0.0.1", "localhost"),
            recipe.replace(&sha, "123"),
            recipe.replace("http:", "file:"),
        ] {
            assert!(parse(&bad).is_err());
        }
        fixture(tmp.0.join("recipe.mica"), &recipe);
        fixture(
            tmp.0.join("demo.imports"),
            include_bytes!("../tests/gems/join.imports"),
        );
        let server = std::thread::spawn(move || {
            for data in [b"wrong".as_slice(), source.as_slice()] {
                let (mut client, _) = listener.accept().unwrap();
                let mut request = String::new();
                let mut reader = BufReader::new(&client);
                loop {
                    let n = reader.read_line(&mut request).unwrap();
                    assert!(n > 0 && request.len() <= 4096);
                    if request.ends_with("\r\n\r\n") {
                        break;
                    }
                }
                assert!(request.starts_with("GET /join.rs "));
                write!(
                    client,
                    "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    data.len()
                )
                .unwrap();
                client.write_all(data).unwrap();
            }
        });

        let cached = tmp.0.join(&sha);
        rejects(run("fetch"), "digest mismatch");
        assert!(!cached.exists());
        run("fetch").unwrap();
        server.join().unwrap();
        run("fetch").unwrap();
        run("lock").unwrap();

        run("build").unwrap();
        fixture(&cached, "tampered");
        assert!(run("fetch").is_err());
        assert!(run("verify").is_err());
        fs::rename(cached, tmp.0.join("bad")).unwrap();
        fixture(tmp.0.join("demo.rs"), source);
        run("verify").unwrap();
    }

    #[test]
    fn cargo_requires_a_complete_lock() {
        let tmp = Temp::new().unwrap();
        let run = command(&tmp.0, "out");
        let recipe = r#"(recipe "demo" (version "1") (build cargo) (source "project.chert") (dependency "streams"))"#;
        for dep in ["../escape", "..", ""] {
            assert!(parse(&recipe.replace("streams", dep)).is_err());
        }
        fixture(tmp.0.join("recipe.mica"), recipe);
        fs::create_dir(tmp.0.join("deps")).unwrap();
        let pack = |path: &str, files: &BTreeMap<String, Vec<u8>>| {
            fixture(
                tmp.0.join(path),
                portable::pack_files(files, BUNDLE_LIMIT).unwrap(),
            );
        };
        let manifest = b"[package]\nname='streams'\nversion='0.1.0'\nedition='2024'\n";
        let mut library = BTreeMap::from([
            ("Cargo.toml".into(), manifest.to_vec()),
            ("src/lib.rs".into(), Vec::new()),
        ]);
        pack("deps/streams.chert", &library);
        let app = b"[package]
name='demo'
version='0.1.0'
edition='2024'
[dependencies]
streams={path='../deps/streams'}
";
        let mut project = BTreeMap::from([
            ("Cargo.toml".into(), app.to_vec()),
            ("src/main.rs".into(), Vec::new()),
            (
                "app.imports".into(),
                include_bytes!("../tests/gems/join.imports").to_vec(),
            ),
        ]);

        pack("project.chert", &project);
        rejects(run("lock"), "missing Cargo.lock");
        project.insert("Cargo.lock".into(), b"version = 4\n".to_vec());
        pack("project.chert", &project);
        assert!(run("lock").is_err());
        assert!(!tmp.0.join("build.lock").exists());
        let graph = b"version=4
[[package]]
name='demo'
version='0.1.0'
dependencies=['streams']
[[package]]
name='streams'
version='0.1.0'
";
        project.insert("Cargo.lock".into(), graph.to_vec());
        pack("project.chert", &project);
        run("lock").unwrap();
        library.insert(
            "src/lib.rs".into(),
            b"// same version, changed source".to_vec(),
        );
        pack("deps/streams.chert", &library);

        rejects(run("build"), "build.lock mismatch");
    }
}
