use super::*;
use crate::folders::packages::Temp;

pub(super) fn tar(entries: &[(&str, &str)]) -> Vec<u8> {
    let mut out = tar::Builder::new(Vec::new());
    for (name, text) in entries {
        let mut header = tar::Header::new_ustar();
        header.set_size(text.len() as u64);
        header.as_mut_bytes()[..name.len()].copy_from_slice(name.as_bytes());
        header.set_cksum();
        out.append(&header, text.as_bytes()).unwrap();
    }
    out.into_inner().unwrap()
}

#[test]
fn archive_boundaries() {
    let bad = |data: &[u8]| {
        upstream::project(data, None, None, Path::new("."), &mut BTreeMap::new()).is_err()
    };
    for key in [
        "/absolute",
        "../escape",
        "project/.git/config",
        "project/.gitmodules",
        "a/../b",
    ] {
        assert!(bad(&tar(&[(key, "file")])));
    }
    let mut links = tar::Builder::new(Vec::new());
    links
        .append_link(&mut tar::Header::new_gnu(), "link", "../outside")
        .unwrap();
    assert!(bad(&links.into_inner().unwrap()));
    assert!(bad(&tar(&[("file", "one"), ("file", "two")])));
    assert!(bad(&[31, 139, 0]));
    assert!(parse(r#"(recipe "test" (version "1") (git "https://example.org/g" "main" "abcd") (build cargo))"#).is_err());
}

#[test]
fn ordered_series_and_drift() {
    let tmp = Temp::new().unwrap();
    let dir = tmp.0.join("test");
    fs::create_dir(&dir).unwrap();
    let input = tar(&[("project/main", "a\nb\nc\nd\ne\n")]);
    let series = |data: &[u8], order: &str| {
        fs::write(dir.join("series"), format!("{}\n{order}", hash(data))).unwrap()
    };
    let patch = |name: &str, at: usize, old: &str, new: &str| {
        fs::write(
            dir.join(name),
            format!("--- a/main\n+++ b/main\n@@ -{at},3 +{at},3 @@\n b\n-{old}\n+{new}\n d\n"),
        )
        .unwrap();
    };
    let apply = || upstream::project(&input, None, Some("test"), &tmp.0, &mut BTreeMap::new());
    let order = "first.patch\nsecond.patch\n";
    series(&input, order);
    patch("first.patch", 2, "c", "one");
    patch("second.patch", 2, "one", "two");
    let result = apply().unwrap();
    assert_eq!(
        archive::file(archive::open(&result).unwrap(), "main").unwrap(),
        b"a\nb\ntwo\nd\ne\n"
    );
    series(&input, "second.patch\nfirst.patch");
    assert!(apply().is_err());
    series(b"other", order);
    assert!(apply().is_err());
    series(&input, order);
    patch("first.patch", 3, "c", "one");
    assert!(apply().unwrap_err().to_string().contains("offset"));
    series(&input, "../other.patch");
    assert!(apply().is_err());
}
