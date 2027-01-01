# quartz

[Engineering constitution](CONSTITUTION.md) · [Contributing](CONTRIBUTING.md) · [Design Manual](docs/reference/design.html)

quartz is an operating system architecture. The quartz framework is an implementation of its application contract on another operating system.

Read the [architecture freeze and line budget](docs/architecture.md). Run `cargo run --offline -- budget` to see separate counts for Quartz and the framework when present.

[Build a gem from a Mica recipe](docs/reference/recipes.md) with the isolated Rust or Cargo builder. Fetch pinned remote sources once and rebuild offline.

This checkout boots an experimental x86-64 system in QEMU. The same x86-64 gem binaries run on native quartz and Linux.

See [complete gem bundles and repositories](docs/reference/gems.md) to verify a signed app, attach a separately trusted repository, sync releases and detach offline. Use `run-verified` to check identity at launch. Ordinary `run` allows local edits. [Rebuild an export](docs/reference/gems.md#rebuild-an-export) to check its executable byte for byte against the signed release.

[Build a C gem and swap its private library](docs/reference/gems.md#try-a-private-library) without rebuilding the app. The experimental x86-64 linker resolves function and data symbols inside the gem. The demo requires a C compiler and GNU binutils. The [C math runtime](docs/reference/gems.md#numbers-in-a-c-gem) uses Rust libm. On a fresh build machine, cache that dependency once with `cargo fetch --locked --manifest-path userspace/c/Cargo.toml` before running the offline tests.

[Try the graphics, input and sound demo](docs/reference/launch.md#graphics-input-and-sound) on native quartz and Linux with the same C gem. The native test uses QEMU standard VGA, PS/2 and VirtIO sound. [Run continuously](docs/reference/launch.md#interactive-sessions) with a configurable surface and pointer capture.

[Run C11 and pthread workers](docs/reference/gems.md#threads-share-a-scope) in a shared application scope. The preview schedules these threads cooperatively on both hosts. The builder [links the runtime functions used by the gem](docs/reference/gems.md#what-gets-linked-into-a-c-gem).

[Install from source](docs/reference/gems.md#install-from-source) to build an app in isolation and check the binary before installation.

[Share one NIC between applications](docs/reference/launch.md#sharing-a-network-interface) with `cargo run --offline -- network` in QEMU. Each app can [open multiple connections](docs/reference/launch.md#opening-multiple-connections) and choose among [granted destinations](docs/reference/launch.md#changing-destinations). Run `QUARTZ_DOWNLOAD_SECONDS=85 cargo run --offline -- network` to check long downloads [alongside two applications](docs/reference/launch.md#repository-traffic-alongside-applications). TLS uses the optional BearSSL provider. [Measure sustained HTTP or HTTPS throughput](docs/reference/launch.md#measuring-sustained-downloads) with two apps running.

[Try native networking](docs/reference/gems.md#native-depot-test) with a local depot. Tide fetches files over VirtIO Ethernet in QEMU. [Native DNS and HTTPS](docs/reference/gems.md#native-dns-and-https) include a live download check. HTTPS requires an optional BearSSL build and a trust bundle. The Linux client uses `/usr/bin/curl` for HTTPS. Both clients support [mirrors and offline installation](docs/reference/gems.md#remote-repositories-and-mirrors).

[Repository maintenance](docs/reference/gems.md#publish-a-local-catalog) covers signed catalog renewal, replay protection and publisher key rotation. Catalogs require version 2. Preserve the writable trust policy separately from the disposable download cache.

[Serve a signed repository](docs/reference/gems.md#serve-a-promoted-snapshot) with the standalone depot checkout. When present alongside quartz, the integration suite also exercises depot delivery.

## Run the demo

Use x86-64 Linux with stable Rust, GNU objcopy, Bubblewrap with user and network namespaces enabled, OpenSSH with `/usr/bin/ssh-keygen` supporting `-Y sign` and `-Y verify`, timeout and qemu-system-x86_64. Place the depth checkout beside this repository. A sibling quartz-framework checkout enables the Linux run. Without it the tool reports native results only.

From this directory, install the Rust target once and run the demo.

```text
rustup target add x86_64-unknown-none
cargo run --offline -- demo
```

The first gem joins two documents. The second can only read the combined result. Both hosts should print “Hello from two quartz gems.” The next example runs two guests together over a live stream. The final example shows a document before and after a successful save. The original input stays unchanged.

For a file that survives a Linux runner restart, see [publishing a document](docs/reference/launch.md#saving-a-document). For a persistent native document, use a chert disk.

## Run an executable from chert

Use a fresh image. The demo builds a [Rust application](tests/gems/growing.rs) that grows its heap, keeps a live box across an allocation failure and reuses a 1.5 MiB buffer. Both session commands below should print `B` using the same executable on disk.

```sh
cargo run --offline -- demo
cargo run --offline -- fs init heap.img
cargo run --offline -- fs write heap.img example target/proof/growing.gem
printf 'QSESSION 1\ndirectory disk\nexec example\n@1 1\n' > heap.session
printf 'out console\n' > heap.plan
cargo run --offline -- fs session heap.img heap.session heap.plan
cargo run --offline -- fs --linux session heap.img heap.session heap.plan
```

The [launch guide](docs/reference/launch.md#launching-a-gem-from-a-volume) explains how to give a parent a second executable and [share memory](docs/reference/launch.md#sharing-memory) with a child. Only run trusted binaries in this preview.

## Try a scoped directory

Use a new image and a new output filename. Each command after `init` boots native quartz in QEMU.

```text
cargo run --offline -- fs init projects.img
cargo run --offline -- fs mkdir projects.img Projects
cargo run --offline -- fs --scope Projects write projects.img intro.md README.md
cargo run --offline -- fs --scope Projects ls projects.img
cargo run --offline -- fs read projects.img Projects/intro.md copy.md
cargo run --offline -- fs rm projects.img Projects/intro.md
```

The scoped guest sees `intro.md` directly. It cannot reach siblings of `Projects`. Default images hold up to 1.75 MiB in 512-byte blocks. Use `fs init-large` for [large writable volumes](docs/reference/launch.md#large-writable-volumes) with 896 MiB of live capacity. Small disks have an 8 KiB index. New large disks start at 128 KiB per index and verify data on demand. See [profiles](docs/reference/profiles.md#try-a-profile) for backup and restore. To read the same image on Linux with the framework checkout present, run this before the removal step.

```text
cargo run --offline -- fs --linux --scope Projects ls projects.img
```

Use one host at a time. To migrate an older inline tree without modifying it, run `cargo run --offline -- fs upgrade old.img new.img`. See [chert volumes](docs/reference/launch.md#chert-tree-volumes) for allocation and recovery.

## Single-document storage demo

Run the storage checks with `cargo run --offline -- storage`. To keep your own image, choose new filenames for the image and recovered file.

```text
cargo run --offline -- storage init notes.img
cargo run --offline -- storage write notes.img README.md
cargo run --offline -- storage read notes.img recovered.md
```

The write and read commands boot separate VMs. Compare `recovered.md` with this README. Each single-document image holds one document up to 8192 bytes. Another write replaces it. Use disposable data while the format is experimental. See [recovery and disk layout](docs/reference/launch.md#native-disk-storage).

## Check the system

```text
cargo run --offline
```

`cargo test --locked --offline` also runs the unit tests. The launch suite compares output bytes and exit codes, including refused launches. The “Tested” line tells you which hosts ran.

Run these checks one at a time from the quartzOS checkout. The VM checks share `target/proof/`. Cross-host checks need the sibling `quartz-framework` checkout.

| To check | Run |
| --- | --- |
| Recipe parsing, locks and patches without booting a VM | `cargo test --locked --offline --bin proof recipe::` |
| Large archives, profiles and portable gems | `cargo run --locked --offline -- archive` |
| Signed repositories and source rebuilds | `cargo run --locked --offline -- repository` |
| Recipe builds, exported source verification and matching Linux and native output | `../recipes/check` |
| Nonblank lines against each repository’s own target | `cargo run --locked --offline -- budget` |

For a new builder, add a small input to the recipe checks and reuse the existing build, verify and launch steps. Keep standalone Rust inputs self-contained. VM-only Rust fixtures in `tests/gems/` can share `mod panic;`.

## Read your own document

Run two agate commands together on a regular file up to 1 MiB.

```text
cargo run --offline -- count README.md
```

Only `cat` gets the document. It sends bytes through a 4 KiB stream to `wc`, which prints line feeds, words separated by ASCII whitespace, and bytes. With the framework checkout present, the tool compares both hosts before printing the result. Keep the file unchanged during the two runs.

After the demo you can also run a single gem directly on Linux.

```text
target/proof/runner compositions/document.plan target/proof/document.gem README.md
```

Use only the provided test gems. This is an early isolation test with no production sandbox guarantee.

See [launch scopes](docs/reference/launch.md) for the native command, binding rules and known limits.

## Discover gem folders

After building the demo, use a fresh chert image for this example.

```text
cargo run --offline -- fs init apps.img
cargo run --offline -- fs mkdir apps.img Applications
cargo run --offline -- fs mkdir apps.img Applications/Example.gem
cargo run --offline -- fs write apps.img Applications/Example.gem/main target/proof/document.gem
cargo run --offline -- fs --scope Applications apps apps.img
```

The last command boots a read-only guest that prints `Example.gem`. Add `--linux` immediately after `fs` to run the same guest against the same disk on the Linux framework. Discovery only examines direct child directory names. To run that copy, pass a trusted launch plan and the document it may read.

```text
cargo run --offline -- fs run apps.img Applications/Example.gem compositions/document.plan README.md
cargo run --offline -- fs --linux run apps.img Applications/Example.gem compositions/document.plan README.md
```

The first command boots QEMU. The second runs on Linux. Both read the executable from the image. A folder outside Applications works by path too. The plan and input documents still come from the caller. Use only trusted test apps in this preview.

### Move or remove a gem

Continue with the disposable image above. Move the whole folder out of Applications, list the registered gems, then run the portable copy.

```text
cargo run --offline -- fs mv apps.img Applications/Example.gem Example.gem
cargo run --offline -- fs --scope Applications apps apps.img
cargo run --offline -- fs run apps.img Example.gem compositions/document.plan README.md
```

Move it back with `fs mv apps.img Example.gem Applications/Example.gem`. To delete that installed copy and everything inside it, use `fs rm-tree apps.img Applications/Example.gem`. Plain `rm` refuses nonempty directories.

Both paths in a move must be within one writable scope on one volume. The destination must be unused. Each move or recursive removal publishes one revision. The same commands accept `--linux` immediately after `fs`.

For an ordinary Linux directory, use `target/proof/runner gem run PLAN PATH [DOCUMENT ...]`.

### Install, update and roll back

Use the existing `Applications` directory in `apps.img` and a fresh gem name. These commands exercise two different demo binaries so you can see which release runs.

```text
cargo run --offline -- fs install apps.img Demo.gem 1 target/proof/document.gem
cargo run --offline -- fs update apps.img Demo.gem 2 target/proof/join.gem
cargo run --offline -- fs run apps.img Applications/Demo.gem compositions/join.plan README.md Cargo.toml
cargo run --offline -- fs rollback apps.img Demo.gem
cargo run --offline -- fs run apps.img Applications/Demo.gem compositions/document.plan README.md
```

Use `fs --linux` for the same operations on the Linux volume adapter. For another application root use `fs --scope PATH` before the management command. Only use trusted local test executables. See [managed releases](docs/reference/launch.md#managed-releases) for the folder layout and recovery rules.
