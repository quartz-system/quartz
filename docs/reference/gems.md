# Gems and repositories

**An application belongs to its owner. A repository is an optional source of updates.**

Install a standalone release first. Attaching a repository records where to look for updates. It never swaps the running app. Detaching works offline and keeps your release history.

## Can a self-contained gem use dynamic linking?

**Self-contained describes what travels with an application. Static or dynamic linking describes how its parts fit together.**

Imagine a game that ships with its physics library. With dynamic linking, you could copy the game and swap that library for a compatible mod in the copy. The original game and other applications would keep using their own versions. With static linking, changing the physics code generally means rebuilding the executable.

The design lets developers choose either approach. A gem carries its private dependencies. The host supplies the declared quartz interfaces. An ordinary library inside a gem can be a separate file without becoming a separate system package.

A replacement must match the ABI the game expects. It runs with the game's access, so treat a mod as executable code. An edited library no longer matches the hash in the publisher's signed manifest. Keep the signed original for verification and rollback.

**Preview status.** The current loader relocates a single executable image. Loading private shared libraries from a gem is a design goal.

## Who can publish an update?

The publisher signs the manifest that identifies the application and hashes its files. The repository signs a catalog that selects releases for a channel. A repository key alone cannot authorize new code.

The preview uses the host's `/usr/bin/ssh-keygen` for both Linux and QEMU. Keep a policy directory outside the app and repository. Obtain public keys independently and put them in `signers`, one per line. Replace the placeholders with the public key data.

```text
publisher:quartz namespaces="release@quartz-os.org" ssh-ed25519 PUBLISHER_BASE64
repository:local namespaces="catalog@quartz-os.org" ssh-ed25519 REPOSITORY_BASE64
```

Use different keys and explicit names. Add revoked public keys to an optional file named `revoked` alongside `signers`. Pass the policy each time. The demo generates a disposable pair of signing identities and writes its own sample policy next to the repository. Never reuse those keys for real releases.

## Try it on chert

Run from quartz with fresh paths. The example creates two versions of the same document viewer. Their sample text and documentation differ. Each includes its executable, source, imports, linker script and a copy of the Rust ABI definitions.

```text
cargo run --offline -- fs example sample-repo
cargo run --offline -- fs init gems.img
cargo run --offline -- fs mkdir gems.img Applications
cargo run --offline -- fs install gems.img Book.gem 1 sample-repo/quartz/document/1 --trust sample-repo.trust
cargo run --offline -- fs run-verified gems.img Applications/Book.gem compositions/document.plan quartz/document sample-repo.trust --asset=sample.txt
cargo run --offline -- fs attach gems.img Book.gem sample-repo stable --trust sample-repo.trust
cargo run --offline -- fs verify gems.img Book.gem --trust sample-repo.trust
cargo run --offline -- fs status gems.img Book.gem
cargo run --offline -- fs sync gems.img Book.gem sample-repo --trust sample-repo.trust
cargo run --offline -- fs run-verified gems.img Applications/Book.gem compositions/document.plan quartz/document sample-repo.trust --asset=sample.txt
cargo run --offline -- fs detach gems.img Book.gem
cargo run --offline -- fs export gems.img Book.gem Copy.gem --trust sample-repo.trust
```

Look for “Welcome to release 1.” before sync and “Welcome to release 2.” afterward. The launcher supplies one read-only document from the selected release. The binding plan decides which import receives it. There is no implicit access to the rest of the gem.

The preview tool drives chert through a scoped guest in QEMU. Add `--linux` immediately after `fs` for volume operations on the Linux adapter. The example and manifest generators run in the host tool. Use one writer at a time.

## Try an ordinary Linux folder

With the sibling framework checkout, the build also creates a runner. Create an empty Applications folder first. The commands below use the same repository as above.

```text
target/proof/runner gem install Applications Book.gem 1 sample-repo/quartz/document/1 --trust sample-repo.trust
target/proof/runner gem attach Applications Book.gem sample-repo stable --trust sample-repo.trust
target/proof/runner gem sync Applications Book.gem sample-repo --trust sample-repo.trust
target/proof/runner gem run-verified compositions/document.plan Applications/Book.gem quartz/document sample-repo.trust --asset=sample.txt
target/proof/runner gem detach Applications Book.gem
target/proof/runner gem export Applications Book.gem Portable.gem --trust sample-repo.trust
target/proof/runner gem run-verified compositions/document.plan Portable.gem quartz/document sample-repo.trust --asset=sample.txt
```

An export copies the active release to a new folder. It excludes the subscription and inactive versions. To install the copy, give the install command its version and folder. Moving the entire managed directory instead preserves the selection and history. A missing repository never detaches an app.

Use `verify` to inspect the signed identity and manifest digest. Use `run-verified` with the expected publisher and app ID to launch a checked snapshot. Ordinary `run` deliberately accepts local edits. A signature grants no document access. Keep your launch plan outside the bundle.

## Remote repositories and mirrors

Both clients accept local directories, [loopback HTTP](#native-depot-test) and HTTPS URLs. The native preview requires an [explicit TLS provider and CA bundle](#native-dns-and-https) for HTTPS. The repository layout stays the same. A static server can serve a signed repository without running a package service. These URLs are examples. Substitute your server and an independently trusted policy directory.

```text
target/proof/runner gem install-from Applications Book.gem https://repo.example/gems local/stable quartz/document --mirror https://backup.example/gems --cache downloads --trust policy
target/proof/runner gem sync Applications Book.gem https://repo.example/gems --mirror https://backup.example/gems --cache downloads --trust policy
target/proof/runner gem install-from Applications Copy.gem https://repo.example/gems local/stable quartz/document --offline downloads --trust policy
```

The same options work on chert. For example, after the first command above you can use its cache with a prepared volume.

```text
cargo run --offline -- fs install-from gems.img Book.gem https://repo.example/gems local/stable quartz/document --offline downloads --trust policy
```

Supply the primary location and up to seven `--mirror` locations on each invocation. Keep `--trust` last. The first accepted signed catalog selects the release. Each file can come from any listed mirror that supplies bytes matching its digest. A broken file on one mirror does not force you to restart installation. The client does not compare release dates across mirrors.

| Option | Behavior |
| --- | --- |
| Neither cache option | Fetch everything directly. |
| `--cache DIR` | Refresh signed metadata, reuse matching content and replace corrupt files. If refresh fails, stop. |
| `--offline DIR` | Read only cached data. Check both signatures against today's local policy. Missing or corrupted entries stop the operation. |

Keep the cache separate from the trust policy and installed apps. The catalog lookup uses the original primary location, channel and app ID. Use the same spelling offline. Artifacts are shared by SHA-256 digest. Source releases still build locally in offline mode. The cache is disposable and has no automatic eviction. Removing it leaves installed gems alone.

The Linux client uses `/usr/bin/curl` and follows up to four HTTPS redirects. Both clients limit plain HTTP repository URLs to `127.0.0.1` with an explicit port. Keep credentials and query parameters out of repository URLs.

### Native depot test

Build depot in its own checkout with `cargo build --release --offline`. Run these commands from quartz with fresh paths.

```text
cargo run --offline -- fs example target/wire-repo
cargo run --offline -- fs promote target/wire-repo target/wire-store --trust target/wire-repo.trust
../depot/target/release/depot target/wire-store --port 8170
```

Leave depot running. In another terminal, also in quartz, install and launch the signed viewer.

```text
cargo run --offline -- fs init target/wire.img
cargo run --offline -- fs mkdir target/wire.img Applications
cargo run --offline -- fs install-from target/wire.img Book.gem http://127.0.0.1:8170 local/stable quartz/document --cache target/wire-cache --trust target/wire-repo.trust
cargo run --offline -- fs run-verified target/wire.img Applications/Book.gem compositions/document.plan quartz/document target/wire-repo.trust --asset=sample.txt
```

Expect `Welcome to release 2.` Cargo's `--offline` applies to Rust dependencies. The gem client contacts depot unless you replace `--cache` with `--offline`.

A native repository operation uses one Tide guest with one VirtIO link. Two independent requests can run at once. The proof tool tags requests and separates replies by their request slot, even when the second download finishes first. The client fetches a remote catalog and signature together. Once the publisher signature on the manifest checks out, it downloads independent files in pairs. The application size limit still applies to the complete bundle. A pair can temporarily buffer up to twice the remaining byte allowance. Local directory reads stay sequential.

A guest can reuse an HTTP or TLS connection when the server explicitly replies with `Connection: keep-alive`. Reuse requires the same protocol, hostname and port. A separate DNS request retires the connection. A new TLS connection always goes through certificate verification.

The guest reaches the host through QEMU's gateway at `10.0.2.2`. Lattice checks the Ethernet binding and Depth moves frames. Only trusted services should receive this binding because it grants access to the entire link.

Tide accepts HTTP 200 with a single Content-Length or chunked encoding. Headers are limited to 4096 bytes. Chunk extensions and trailers are unsupported. Serve plain HTTP directly on loopback. Only HTTPS can redirect.

Tide finishes a response at the declared length or final chunk. For plain HTTP it can retry a GET once on a stale reused connection only if no response bytes arrived. An incomplete reply fails the request. No bytes carry over to the next download.

Tide measures deadlines through a read-only monotonic clock. TCP retries the oldest unacknowledged data or a connection request every 500 ms. A pending send times out after four seconds without acknowledgement progress. A repository request has eight seconds for initial setup and a four-second idle deadline after sending the GET. A transfer may take longer while data continues to arrive. Duplicate acknowledgements and unrelated frames do not extend the wait. An empty receive queue parks the caller. When no task can run, lattice arms the receive interrupt and checks the queue again before halting the CPU. The 100 Hz timer also wakes the scheduler to check deadlines. On Q35 without a supported PCI interrupt line, receive checks run on timer ticks. Depth copies outgoing frames into two slots on the existing transmit page. A successful write means the frame was queued. When both slots are busy, the sender yields until a device event or timer tick and retries. [Shared TCP streams](launch.md#sharing-a-network-interface) use the same driver.

### Native DNS and HTTPS

`cargo run --offline -- fs resolve example.org` sends a UDP query through QEMU's DNS resolver. Tide follows up to eight aliases in a single answer and uses the first matching IPv4 address. If the resolver marks its reply as truncated, Tide repeats the question over TCP immediately. It also tries TCP after three unanswered UDP attempts. TCP replies are limited to 4096 bytes. Applications and repository workers share a four-entry IPv4 cache. The shortest TTL along the alias chain applies, capped at 60 seconds. A name already being queried shares the pending lookup. The preview uses RDRAND for query IDs, source ports and TLS seeds. IPv6 is still open.

For HTTPS, set these environment variables before running the proof tool. Use absolute paths.

| Variable | Value |
| --- | --- |
| `QUARTZ_BEARSSL` | Path to the [BearSSL 0.6 source archive](https://bearssl.org/bearssl-0.6.tar.gz). The build checks the SHA-256 recorded in [tools/tls.rs](../../tools/tls.rs). |
| `QUARTZ_CA_BUNDLE` | Trusted server CA certificates in PEM format or one DER root. On Fedora the test used `/etc/pki/ca-trust/extracted/pem/tls-ca-bundle.pem`. |
| `QUARTZ_ARTIFACT_HOST` | Optional second HTTPS authority such as `objects.example` or `objects.example:8443`. Only downloads with an expected digest can redirect there. |

The optional build uses tar, GCC and ar. The first run builds BearSSL from the supplied archive. Each build reads the trust bundle again and embeds a snapshot in Tide. Rebuild after changing the bundle. Keep the source archive and the generated `tide.BearSSL-LICENSE.txt` with any copy of the TLS preview.

```text
cargo test --offline --test launch native_https -- --ignored
cargo run --offline -- fs fetch https://example.org/ target/example.html
```

Both commands contact the Internet. The first checks for the example page. The second writes the response to a new file. A raw fetch does no gem signature checks.

Tide uses TLS 1.2 with ECDHE and AES-128-GCM. The same x86-64 gem runs with or without AES-NI and PCLMULQDQ. BearSSL checks CPU features at runtime and uses its software implementations when needed. BearSSL checks the certificate chain, hostname and validity period in the guest. An unavailable provider or failed check stops the request. There is no curl fallback. HTTPS follows up to four redirects to absolute paths or approved HTTPS URLs. Keep catalogs and signatures on the original host.

### Where the work runs

| Component | Responsibility |
| --- | --- |
| Tide guest | DNS, TCP and HTTP, optional TLS, streaming SHA-256 of downloaded artifacts |
| Selector guest | Reads a verified catalog and the requested identity. Checks that the installed version and digest still appear, then chooses the last matching release. Has no NIC or writable directory. |
| Host proof tool | Launches guests, supplies wall time and approved destinations, checks signatures and catalog history, controls redirects and mirrors, verifies returned bytes, caches files and runs isolated builds |
| Chert guest | Stages the verified bundle and publishes the selected release |

The proof tool passes approved requests over a trusted serial stream and receives tagged frames through VirtIO serial port 1. The QEMU preview uses a fixed port and one 4 KiB page for its transmit queue and buffer. The dispatcher submits a whole frame and returns immediately. While the port owns the descriptor, another write returns `WOULD_BLOCK`. Tide keeps one decoded frame and its status records in a 1,514-byte buffer. It stops reading more repository data until the write succeeds. TCP flow control limits incoming data while Tide continues to serve application sockets. After two seconds of unsuccessful retries, Tide closes repository service for both lanes. In a mixed guest the applications can continue until the host retires the guest. Guests without this device keep the debug console. This adapter uses the same nonblocking sockets and resolver as [application grants](launch.md#changing-destinations). By default the preview starts a dedicated guest. The optional mixed plan shares one guest, NIC and resolver with two applications.

To run two applications during a native download, append `--alongside DIR` to the end of `fs install-from`. Use a trusted directory containing `routes` (QNET, QNG1 or QNG2), `left.gem`, `right.gem`, `left.message` and `right.message`. Each guest receives its own message document and a pair of streams named `send` and `receive`. See the [mixed session](launch.md#repository-traffic-alongside-applications). The launcher starts the apps once. If that guest dies, the transfer fails. The host still coordinates installation and verification.

The [host adapter](../../tools/folders/network.rs) expects a `T4` greeting from the [native service](../../userspace/tide/repository.rs). Each request has a one-byte slot number and a two-byte big-endian length. A zero length ends repository service. The host allows about one second for the test VM to exit at shutdown before stopping it. Each reply frame starts with the same slot number and a two-byte length. A zero length precedes the final status byte and a four-byte big-endian payload count. The host accepts success only when that count matches the bytes received. Rebuild the guest and host together when upgrading from T3. The high bit marks a redirect target for the host to check. Only one request per slot can be outstanding. The host discards partial downloads on failure.

A bridge can serve repeated requests for as long as its owner keeps it open. There is no lifetime or request-count limit. Tide still enforces the connection and response deadlines above. The host waits up to 20 seconds for the initial greeting and then up to 20 seconds between reply frames for each outstanding request. Idle lanes have no timer.

If the bridge stops responding, the host retires that guest and discards incomplete bodies on both lanes. A later request can start a fresh dedicated guest. A mixed session fails instead of relaunching its applications.

## Install from source

A source repository omits the executable. The publisher still signs its expected digest. The installer compiles the source on your Linux host and checks the result against that digest before staging any files.

Run from the quartz checkout with fresh paths. The example generator makes two signed releases and removes both copies of `main` from the repository. Use the generated policy only for this demo.

```text
cargo run --offline -- fs source-example src
cargo run --offline -- fs init source.img
cargo run --offline -- fs mkdir source.img Applications
cargo run --offline -- fs install-from source.img Book.gem src local/stable quartz/document --trust src.trust
cargo run --offline -- fs run-verified source.img Applications/Book.gem compositions/document.plan quartz/document src.trust --asset=sample.txt
```

For an ordinary Linux directory, create an empty Applications folder and use the same source repository.

```text
target/proof/runner gem install-from Applications Book.gem src local/stable quartz/document --trust src.trust
target/proof/runner gem verify Applications Book.gem --trust src.trust
target/proof/runner gem sync Applications Book.gem src --trust src.trust
```

Here `src` is a directory, `local/stable` names the expected repository and channel, and `quartz/document` names the expected publisher and app. Both examples install release 2. The resulting folder contains a complete signed gem. You can export it or detach it offline.

The signed catalog header is `source 2 local GENERATION ISSUED EXPIRES` for source and `repo 2 local GENERATION ISSUED EXPIRES` for binary distribution. Both use the same rows and release manifests. To publish source, sign the inventory of a complete reference build, leave the `main` row in the manifest and omit the executable from the repository. The source installer ignores any supplied executable. An attachment remembers the repository type. Changing it requires an explicit attach.

### Build isolation

Both source installs and rebuilds require Bubblewrap and GNU timeout. The host must permit unprivileged user and network namespaces. Each compiler or extraction step gets a private network namespace, a cleared environment and a 30 second timeout. The steps share a fresh writable build directory. The Rust toolchain, system libraries and objcopy are mounted read-only. Keep repositories and trust directories outside those trees.

If sandbox setup fails, the command fails. There is no unrestricted retry. The preview has no per-build memory or disk quota. The Linux host performs the build even when the destination is a native chert image.

## Rebuild an export

A signature tells you who approved the files. To check that the supplied source actually builds the signed executable, use the exported folder from either example. The repository can be offline.

```text
cargo run --offline -- fs rebuild Copy.gem quartz/document --trust sample-repo.trust
```

On Linux the standalone runner can do the same check without the quartz checkout. To keep a copy of the rebuilt executable, give it a fresh filename.

```text
target/proof/runner gem rebuild Portable.gem quartz/document --trust sample-repo.trust --output rebuilt.gem
cmp rebuilt.gem Portable.gem/main
```

Both commands check the signed inventory and expected identity before compiling. They build the shipped ABI library and app in a private temporary directory. The same packer used for the original build combines the imports with the linked code and relocations. The comparison covers every byte of `main`. A mismatch reports both SHA-256 digests and leaves the output path untouched. Neither command launches the app or updates an installation.

The preview supports one profile for single-file Rust apps. The signed `source/build` starts with `rust-x64-v1 document`. The second word selects `document.rs` and `document.imports`. The remaining lines record the output of `rustc -vV` and the first line of `LC_ALL=C objcopy --version`. Install matching tools and the Rust target `x86_64-unknown-none` on the host. The builder refuses a different version record.

This check reproduces the executable on the current toolchain. It does not independently regenerate the assets or establish the provenance of the compiler.

## What ships

```text
Portable.gem/
    manifest
    manifest.sig
    LICENSE
    main
    assets/sample.txt
    docs/index.md
    source/build
    source/document.rs
    source/document.imports
    source/gem.ld
    source/libquartz.rs
```

Use normal files. Only assets are optional among the top-level content directories. Include nonempty source, a license and an offline documentation entry page. Generate the manifest last, once the release is ready.

```text
cargo run --offline -- fs manifest Portable.gem quartz document 3 3
ssh-keygen -Y sign -n release@quartz-os.org -f /path/to/publisher-key Portable.gem/manifest
```

This example assumes a new release without an existing manifest. Arguments after the folder are publisher, application ID, version label and increasing numeric serial. The first line in the manifest is `gem 1 quartz document 3 3`. Each remaining line contains a SHA-256 digest, one space and a relative UTF-8 path. Entries are sorted by path. The generator prints the digest of the completed manifest. Only listed files are installed. A complete bundle cannot be replaced with a bare executable. The earlier single-file demo still works separately.

The preview accepts up to 512 files, a 64 KiB manifest and 16 MiB of total content. The executable has a separate image limit. A chert test volume is much smaller, with 128 KiB of payload and 8 KiB of metadata shared by all releases. Leave room for the old copy. Installation checks file integrity. Rebuilding is a separate, explicit operation.

## Publish and audit a repository

Each release lives under `PUBLISHER/APP/VERSION`. Keep private signing keys and the trust policy outside the served tree. In the staging directory, list the releases in a file named `channels`. Keep the older versions that installed applications may still reference.

```text
stable quartz document 1
stable quartz document 2
```

Use your own repository ID and key. The demo keys are disposable. For example, to publish generation 3 of an existing binary repository and then check its contents, run these commands.

```text
cargo run --offline -- fs publish staging repo local 3 /path/to/repository-key --trust policy
cargo run --offline -- fs audit staging --trust policy
```

The standalone equivalents are `runner gem publish` and `runner gem audit`. Use `source` in place of `repo` for a source repository. Both operations check every listed release, including signatures and file digests. Source audits also rebuild executables. Publication rejects duplicate versions and requires increasing release serials per channel and app. Audit checks the signed catalog, ignoring unpublished changes to `channels`.

Publish again with a higher generation before the seven-day expiry, even if no apps changed. Stage away from the live server and switch the served directory only after audit succeeds. The catalog and its detached signature are replaced separately. If publication is interrupted, republish with a higher generation. Readers reject a mismatched pair.

### Serve a promoted snapshot

Build the sibling depot checkout with `cargo build --release --offline`. From quartz, promote the signed staging tree to a dedicated store and start the origin.

```text
cargo run --offline -- fs promote staging store --trust policy
../depot/target/release/depot store --port 8170
```

The Linux CLI equivalent is `runner gem promote staging store --trust policy`. Promotion audits the releases, stores verified files by digest, and switches a single index. Unlisted files and signing keys stay out of the served tree. A source repository omits the executable even after the promotion check rebuilds it. One store belongs to a single repository ID and type.

Use `http://127.0.0.1:8170` as the repository location for local tests. A running depot picks up later promotions without a restart. Keep the server behind an HTTPS proxy on public hosts. With `--artifacts https://objects.example/quartz`, depot serves metadata and redirects payload requests to the external host by digest. Upload and verify those objects before activating the new index.

### Freshness and replay

The signed first line contains the repository kind, format version 2, repository ID, generation, issue time and expiry. Times are Unix seconds. Clients reject future issue dates, expired catalogs and validity periods longer than 31 days. Version 1 catalogs lack these fields and must be republished. Existing signed releases do not need new manifests.

Keep the policy directory writable and private. Its `history` directory records the highest authenticated generation and catalog digest for each repository ID across mirrors, caches and channels. A repeated generation must match byte for byte. A newer authenticated catalog advances history even if a later download fails. Keep this directory when clearing the cache or moving the policy.

Offline installs enforce the same checks. If the cache expires, reconnect to refresh it. Existing gems can still launch, detach and roll back without fetching a catalog. A first visit relies on the host clock and can accept a still-valid older generation. These checks cannot tell you whether a mirror is hiding a newer release.

### Rotate a publisher key

Obtain the new Ed25519 public key independently and confirm its fingerprint with the publisher before changing policy. For example, to trust it for `quartz/document` starting at release serial 12, run the following.

```text
cargo run --offline -- fs rotate policy quartz/document 12 next.pub
```

The Linux equivalent is `runner gem rotate policy quartz/document 12 next.pub`. This is an explicit local policy change. Apply it to each client and maintainer policy. The repository cannot change trusted keys. The serial is the increasing number in the signed manifest, independent of the version label and catalog generation.

Below the first threshold, the original publisher rule in `signers` still applies. From each threshold onward only its replacement key is accepted until the next threshold. Keep the records in `keys/PUBLISHER/APP` with your history. If a key was compromised, also add it to `revoked`. Revocation blocks historical signatures too. Rotation alone preserves them.

## Manage subscriptions

Keep earlier rows. The last row for a channel and application is its candidate. Attach requires a matching hash for the installed release. Sync rechecks that match, the repository ID, the candidate manifest and all listed files. It refuses a lower or equal serial for a different version, and refuses changed interface imports. A changed contract needs a manual review and update. The plan remains under the caller's control.

The repository ID and channel live in the same atomic `current` record as the release selection. Pass the repository location explicitly on each sync. Applications cannot configure mirrors. Serial checks prevent normal sync from downgrading an installed release.

| Command before the root and gem name | Effect |
| --- | --- |
| `attach` with a repository and channel | Verify identity and record the subscription without switching versions |
| `sync` with a repository | Stage a verified update and replace the selection |
| `detach` | Clear the subscription offline |
| `pin` or `unpin` | Block or permit sync |
| `rollback` | Switch to the previous release and pin it |
| `status` | Print the selection record |
| `export` with a new directory | Copy a verified release without subscription state |

If a listed file was edited locally, verification stops. You can still detach and run the local copy. Keep edits separately before restoring a publisher release. See [publication and recovery](launch.md#managed-releases) for the failure model.
