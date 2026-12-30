//! Only the disk image crosses the boundary between QEMU boots.
#[path = "../userspace/chert/layout.rs"]
pub(super) mod layout;
#[cfg_attr(not(test), allow(dead_code))] // The proof builder only formats large disks.
#[path = "../userspace/chert/store.rs"]
mod store;
use super::vm;
use crate::fixture;
use std::{fs, io::Write, os::unix::fs::OpenOptionsExt, path::Path};
use store::{Disk, LIMIT, Sector, Store};

pub(super) const DATA_START: usize = store::SECTORS as usize;
const READ: &str = "4 5 current";
const WRITE: &str = "1 2 3";

fn blank(directory: bool) -> Vec<u8> {
    let sectors = if directory {
        store::TREE_SECTORS
    } else {
        store::SECTORS
    };
    let mut image = vec![0; sectors as usize * 512];
    let [marker, root] = store::initial(directory);
    image[..512].copy_from_slice(&marker);
    image[512..1024].copy_from_slice(&root);
    image
}

pub(super) const LARGE_BYTES: u64 = store::LARGE_SECTORS * 512;
pub(super) fn init_large(path: &Path) {
    let mut f = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(path)
        .unwrap();
    f.set_len(store::LARGE_SECTORS * 512).unwrap();
    for block in store::initial_large() {
        f.write_all(&block).unwrap();
    }
    f.sync_all().unwrap();
}

pub(super) fn init_tree(path: &Path) {
    create(path, &blank(true));
}

pub(super) fn create(path: &Path, bytes: &[u8]) {
    let mut f = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(path)
        .expect("choose a new file");
    f.write_all(bytes).unwrap();
    f.sync_all().unwrap();
}

fn boot(image: &Path, rows: &str, input: &str, code: i32) -> Vec<u8> {
    boot_with(image, rows, input, code, "")
}

fn boot_with(image: &Path, rows: &str, input: &str, code: i32, filter: &str) -> Vec<u8> {
    fixture(
        "disk.session",
        format!("QSESSION 1\ndocument disk\n{rows}\n"),
    );
    let cmd = vm(&format!(
        "disk.session,save.gem,../../compositions/save.plan,{input},relay.gem,../../compositions/show.plan,edit-disk.plan,fault-mode"
    ));
    disk_vm(cmd, image, code, filter)
}

pub(super) fn disk_vm(
    cmd: std::process::Command,
    image: &Path,
    code: i32,
    filter: &str,
) -> Vec<u8> {
    let result = disk_output(cmd, image, filter);
    assert_eq!(result.status.code(), Some(code * 2 + 1), "{result:?}");
    result.stdout
}

pub(super) fn disk_output(
    mut cmd: std::process::Command,
    image: &Path,
    filter: &str,
) -> std::process::Output {
    assert!(image.is_file(), "expected a raw disk image");
    let image = image
        .canonicalize()
        .unwrap()
        .to_str()
        .unwrap()
        .replace(',', ",,");
    cmd.args([
        "-drive",
        &format!("file={filter}{image},if=none,format=raw,id=data,werror=report"),
        "-device",
        "virtio-blk-pci,drive=data,disable-legacy=on",
    ]);
    let result = cmd.output().unwrap();
    assert!(result.stderr.is_empty(), "{result:?}");
    result
}

pub fn run(root: &Path, args: &[String]) {
    fixture("edit-disk.plan", "source 1\ntarget replace\nmode 2");
    fixture("fault-mode", "fault");
    match args {
        [] => verify(),
        [op, path] if op == "init" => create(&root.join(path), &blank(false)),
        [op, path, file] if op == "read" => {
            let data = boot(&root.join(path), READ, "fault-mode", 0);
            create(&root.join(file), &data);
        }
        [op, path, file] if op == "write" => {
            let temp = super::Input::open(&root.join(file), LIMIT);
            boot(&root.join(path), WRITE, &temp.0, 0);
        }
        _ => panic!("storage [init IMAGE | write IMAGE INPUT | read IMAGE OUTPUT]"),
    }
}

// Stop after each possible write or flush and mount only durable bytes.
struct Model {
    media: Vec<u8>,
    pending: Vec<u8>,
    remaining: usize,
}

impl Model {
    fn new(media: Vec<u8>) -> Self {
        Self {
            pending: media.clone(),
            media,
            remaining: usize::MAX,
        }
    }
}

// Rebuild the latest recoverable revision without writing to the old volume.
pub(super) fn upgrade(source: &Path, destination: &Path) {
    let input = fs::File::open(source).expect("open source tree");
    input.try_lock_shared().expect("source in use");
    let len = input.metadata().unwrap().len();
    assert!(
        len == store::SECTORS * 512 || len == store::OLD_TREE_SECTORS * 512,
        "expected an inline or legacy indexed tree"
    );
    let mut media = vec![0; len as usize];
    std::io::Read::read_exact(&mut &input, &mut media).unwrap();
    let mut original = vec![0; layout::SNAPSHOT];
    let (_, len) =
        Store::open(&mut Model::new(media), true, &mut original).expect("invalid inline tree");
    let mut target = Model::new(blank(true));
    let mut check = vec![0; layout::SNAPSHOT];
    let (mut root, _) = Store::open(&mut target, true, &mut check).unwrap();
    root.save(&mut target, &original[..len])
        .expect("tree exceeds new volume limits");
    let (_, size) = Store::open(&mut target, true, &mut check).unwrap();
    assert!(check[..size] == original[..len]);
    create(destination, &target.media);
}

impl Disk for Model {
    fn sectors(&self) -> u64 {
        self.media.len() as u64 / 512
    }
    fn read(&mut self, n: u64) -> Option<Sector> {
        let start = n as usize * 512;
        self.media.get(start..start + 512)?.try_into().ok()
    }
    fn write(&mut self, n: u64, data: &Sector) -> Option<()> {
        self.remaining = self.remaining.checked_sub(1)?;
        let start = n as usize * 512;
        self.pending
            .get_mut(start..start + 512)?
            .copy_from_slice(data);
        Some(())
    }
    fn flush(&mut self) -> Option<()> {
        self.remaining = self.remaining.checked_sub(1)?;
        self.media.copy_from_slice(&self.pending);
        Some(())
    }
}

// Failed streams may touch unpublished sectors. The root slots and every
// reachable document must survive byte-for-byte, including on a fresh mount.
pub(super) fn check_unpublished(before: &[u8], after: &[u8]) {
    let end = DATA_START * 512;
    assert!(before[..end] == after[..end]);
    check_visible(before, after);
}

pub(super) fn check_visible(before: &[u8], after: &[u8]) {
    let snapshot = |bytes: &[u8]| {
        let mut buf = vec![0; layout::SNAPSHOT];
        let (_, n) = Store::open(&mut Model::new(bytes.to_vec()), true, &mut buf).unwrap();
        buf.truncate(n);
        buf
    };
    assert!(snapshot(before) == snapshot(after));
}

pub(super) fn check_allocator(first: &[u8]) {
    let mut disk = Model::new(first.to_vec());
    let mut buf = vec![0; layout::SNAPSHOT];
    let (mut root, len) = Store::open(&mut disk, true, &mut buf).unwrap();
    let original = &buf[..len];
    let mut next = original.to_vec();
    let start = len - layout::PAYLOAD;
    let mut recovered = vec![0; layout::SNAPSHOT];
    for byte in 1..=5 {
        next[start..].fill(byte);
        root.save(&mut disk, &next).unwrap();
        let (mounted, n) = Store::open(&mut disk, true, &mut recovered).unwrap();
        assert!(recovered[..n] == next);
        root = mounted;
    }
    println!("PASS reclaim across five full volume replacements");
    root.save(&mut disk, &[]).unwrap();
    let (mut root, empty) = Store::open(&mut disk, true, &mut recovered).unwrap();
    assert_eq!(empty, 0);
    root.save(&mut disk, original).unwrap();
    let (_, n) = Store::open(&mut disk, true, &mut recovered).unwrap();
    assert!(recovered[..n] == *original);
    println!("PASS deleted blocks available after remount");
    let mut entries = [0; LIMIT];
    let (mut streamed, count) = Store::mount(&mut disk, true, &mut entries).unwrap();
    assert!(streamed.indexed());
    streamed.publish(&mut disk, &entries[..count]).unwrap();
    let (_, size) = Store::open(&mut disk, true, &mut recovered).unwrap();
    assert!(recovered[..size] == *original);
    println!("PASS streaming mount and publish preserve the snapshot");

    // One edit spans many sectors, the index and both flush barriers.
    next.copy_from_slice(original);
    next[start..start + 32 * 512].fill(0xfa);
    let writes = 32 + (count + 4).div_ceil(512) + 3;
    for cut in 0.. {
        disk.media.copy_from_slice(first);
        disk.pending.copy_from_slice(first);
        disk.remaining = cut;
        let (mut root, _) = Store::open(&mut disk, true, &mut recovered).unwrap();
        let saved = root.save(&mut disk, &next).is_some();
        let (_, n) = Store::open(&mut disk, true, &mut recovered).unwrap();
        assert!(&recovered[..n] == if saved { &next[..] } else { original });
        if saved {
            assert_eq!(cut, writes);
            println!(
                "PASS recovery at {} allocation and publication boundaries",
                cut + 1
            );
            break;
        }
        assert!(cut < writes);
    }
}

fn interruptions(media: &[u8], old: &[u8]) {
    let new = [0x55; LIMIT];
    let mut buf = [0; LIMIT];
    for cut in 0..=19 {
        let mut disk = Model {
            media: media.to_vec(),
            pending: media.to_vec(),
            remaining: cut,
        };
        let (mut store, len) = Store::open(&mut disk, false, &mut buf).unwrap();
        assert_eq!(&buf[..len], old);
        assert_eq!(store.save(&mut disk, &new).is_some(), cut == 19);
        let (_, len) = Store::open(&mut disk, false, &mut buf).unwrap();
        assert_eq!(&buf[..len], if cut == 19 { &new[..] } else { old });
    }
    println!("PASS chert recovery at 20 write and flush boundaries");
}

pub(super) fn fail_at(sector: usize) -> &'static str {
    fixture(
        "fault.ini",
        format!("[inject-error]\nevent = \"write_aio\"\nerrno = \"5\"\nsector = \"{sector}\"\n"),
    );

    "blkdebug:fault.ini:"
}

fn verify() {
    let path = format!("chert-{}.img", std::process::id());
    let image = Path::new(&path);
    create(image, &blank(false));
    let input = "replacement";
    let old = b"saved in quartz\n";
    fixture(input, old);
    boot(image, WRITE, input, 0);
    let first = fs::read(image).unwrap();
    let new: Vec<u8> = (0..LIMIT).map(|i| i as u8).collect();
    fixture(input, &new);
    assert_eq!(boot(image, READ, input, 0), old);
    println!("PASS native cold boot recovered saved document");
    boot(image, "1 6 3 7", input, 21);
    assert_eq!(fs::read(image).unwrap(), first);
    println!("PASS native failed writer left disk unchanged");
    // The next payload occupies sectors 2..17. Sector 1 publishes it.
    for sector in [9, 1] {
        boot_with(image, WRITE, input, 27, fail_at(sector));
        let partial = fs::read(image).unwrap();
        assert_ne!(partial, first);
        assert_eq!(&partial[..1024], &first[..1024]);
        assert_eq!(boot(image, READ, input, 0), old);
        println!("PASS native cold boot after sector {sector} write failure");
    }
    boot(image, WRITE, input, 0);
    let second = fs::read(image).unwrap();
    fixture(input, "");
    assert_eq!(boot(image, READ, input, 0), new);
    println!("PASS native full binary revision");
    interruptions(&second, &new);
    for (name, index) in [("payload", 1024), ("header", 520)] {
        let mut damaged = second.clone();
        damaged[index] ^= 1;
        fixture(image, damaged);
        assert_eq!(boot(image, READ, input, 0), old);
        println!("PASS native fallback after damaged {name}");
    }
    boot(image, WRITE, input, 0);
    assert!(boot(image, READ, input, 0).is_empty());
    println!("PASS native empty revision after recovery");
    let mut damaged = second.clone();
    damaged[512] ^= 1;
    damaged[18 * 512] ^= 1;
    for (name, bytes) in [
        ("two broken headers", damaged),
        ("unknown format", vec![0; second.len()]),
        ("undersized disk", vec![0; 512]),
    ] {
        fixture(image, &bytes);
        boot(image, WRITE, input, 28);
        assert_eq!(fs::read(image).unwrap(), bytes);
        println!("PASS native refused {name}");
    }
    fs::remove_file(image).unwrap();
}

#[test]
fn lazy_payload() {
    #[derive(Default)]
    struct Sparse(std::collections::BTreeMap<u64, Sector>, usize);
    impl Disk for Sparse {
        fn sectors(&self) -> u64 {
            store::LARGE_SECTORS
        }
        fn read(&mut self, n: u64) -> Option<Sector> {
            if (store::SECTORS..store::SECTORS + 2 * (layout::LIVE * layout::CLUSTER) as u64)
                .contains(&n)
            {
                self.1 += 1;
            }
            Some(self.0.get(&n).copied().unwrap_or([0; 512]))
        }
        fn write(&mut self, n: u64, s: &Sector) -> Option<()> {
            self.0.insert(n, *s);
            Some(())
        }
        fn flush(&mut self) -> Option<()> {
            Some(())
        }
    }
    let mut disk = Sparse::default();
    for (i, s) in store::initial_large().iter().enumerate() {
        disk.write(i as u64, s).unwrap();
    }
    let mut root = [0; LIMIT];
    let (mut volume, _) = Store::mount(&mut disk, true, &mut root).unwrap();
    let n = store::SECTORS;
    store::payload(&mut disk, n, Some(&[7; 512]), true).unwrap();
    let index = b"\x03\x01\x00\x02\0\0a\0\0";
    volume.publish(&mut disk, index).unwrap();
    let (_, len) = Store::mount(&mut disk, true, &mut root).unwrap();
    assert_eq!(&root[..len], index);
    assert_eq!(disk.1, 0);
    assert_eq!(store::payload(&mut disk, n, None, true), Some([7; 512]));
    assert_eq!(disk.1, 1);
    disk.write(n, &[8; 512]).unwrap();
    assert!(store::payload(&mut disk, n, None, true).is_none());
    // The only written index page belongs to the new revision.
    let page = *disk.0.keys().next_back().unwrap();
    disk.write(page, &[0; 512]).unwrap();
    let (_, len) = Store::mount(&mut disk, true, &mut root).unwrap();
    assert_eq!(len, 0);
    assert_eq!(disk.1, 2);
}
