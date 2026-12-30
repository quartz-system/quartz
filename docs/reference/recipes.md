# Build a gem from a Mica recipe

A recipe describes how to build a program. A lock records the inputs you reviewed. A gem contains the program and the files needed to inspect or repeat the build. The installer never needs to evaluate Mica.

## Build the document reader

Run these commands from the Quartz checkout on x86-64 Linux. Use stable Rust with the `x86_64-unknown-none` target, GNU objcopy, Bubblewrap with user namespaces enabled and GNU timeout. No VM or network is needed for compilation.

```sh
cargo fetch --locked  # once on a new host to cache the tar and gzip readers
cargo build --locked --offline
work=$(mktemp -d)
cat >"$work/recipe.mica" <<'MICA'
(recipe "document"
  (version "0.1")
  (source "document.rs")
  (build rust))
MICA
target/debug/proof recipe check "$work"
target/debug/proof recipe lock "$work" tests/gems
cat "$work/build.lock"
target/debug/proof recipe build "$work" tests/gems "$work/document.gem"
target/debug/proof recipe verify "$work" tests/gems "$work/document.gem"
```

The source directory is supplied by the caller. The example reads `tests/gems/document.rs` and `tests/gems/document.imports`. The latter declares the interfaces the program expects. Only the launch plan supplies grants.

With the Linux preview runner built, inspect and run the result.

```sh
target/proof/runner gem contents "$work/document.gem"
target/proof/runner gem run compositions/document.plan "$work/document.gem" README.md
target/proof/runner gem unpack "$work/document.gem" "$work/copy"
target/debug/proof recipe verify "$work/copy/source" "$work/copy/source" "$work/document.gem"
```

## Resolve remote inputs

Add a URL and a reviewed SHA-256 digest to an input. Replace the placeholders below with 64 lowercase hexadecimal characters each.

```lisp
(recipe "combine"
  (version "0.1")
  (source "project.chert" "https://example.org/combine.chert" "<project digest>")
  (dependency "streams" "https://example.org/streams.chert" "<library digest>")
  (build cargo))
```

Run `proof recipe fetch DIR SOURCES` once. The resolver saves each verified file under its digest in SOURCES. Different recipes can share that directory. Local inputs must already be present there under their logical names. During build preparation, only fetch contacts the server for these inputs. HTTPS is required except for test servers on 127.0.0.1 with an explicit HTTP port.

Use `lock` to create a new lock or go straight to `build` with a reviewed lock. Both work offline. They check remote bytes again, including when rebuilding from the logical filenames inside an unpacked gem. A damaged cache entry causes an error. Move it aside and repeat fetch. A digest pins bytes, so obtain the digest from a source you trust.

For the Rust builder, use `(source "demo.rs" "URL" "SHA256")` and optionally `(imports "URL" "SHA256")`. Without a remote imports field, supply demo.imports locally.

## Build a Cargo application

The combine example copies two documents to a terminal. The program depends on streams, which depends on libquartz. From the Quartz checkout, with the preview runner built, run

```sh
work=$(mktemp -d)
mkdir "$work/deps"
recipe=../recipes/combine
for part in project deps/streams; do
    target/proof/runner gem pack "$recipe/$part" "$work/$part.chert"
done
target/debug/proof recipe build "$recipe" "$work" "$work/combine.gem"
target/debug/proof recipe verify "$recipe" "$work" "$work/combine.gem"
```

The project snapshot contains Cargo.toml, Cargo.lock, app.imports and the source. Pack a clean tree without build products, version control data or secrets. Each dependency snapshot has its own Cargo.toml. Within the build directory, project, sdk and deps are siblings. Refer to the SDK from the project as `../sdk` and to a library as `../deps/streams`. From streams the SDK path is `../../sdk`. Include each separate dependency snapshot in the recipe, even when only a library uses it.

Prepare Cargo.lock upstream. For crates.io dependencies include the output of `cargo vendor --locked vendor` inside the project snapshot. The builder uses that vendor directory automatically. It never consults your personal Cargo cache. Git dependencies and custom registries have no automatic Cargo resolver.

During locking, Cargo checks dependency resolution with frozen metadata. The Quartz lock covers the complete snapshots, including Cargo.lock and every vendored file. During compilation, Cargo builds the release binary named by the recipe with `--frozen`. The target is x86_64-unknown-none. Programs need a Quartz entry point and must work without the host standard library. Build scripts run inside the same isolated environment and timeout. The complete gem, including source, must fit in 16 MiB.

## Adapt a Cargo release

The qcat fixture starts as an ordinary Rust command that reads file arguments. Its port replaces the host entry point with two document bindings and a terminal binding. The original source stays unchanged.

```lisp
(recipe "qcat"
  (version "0.1")
  (archive)
  (port "qcat")
  (build cargo))
```

From the Quartz checkout with the sibling recipes and ports checkouts available, run

```sh
work=$(mktemp -d)
../recipes/qcat/archive >"$work/upstream.tar"
proof=target/debug/proof
"$proof" recipe build ../recipes/qcat "$work" "$work/qcat.gem" --ports ../ports
target/proof/runner gem unpack "$work/qcat.gem" "$work/copy"
src=$work/copy/source
"$proof" recipe verify "$src" "$src" "$work/qcat.gem"
```

The last command repeats the transformation from the embedded archive and patches. It requires the matching builder and SDK. It runs offline without a ports checkout.

### Choose one source

| Input | How to supply it |
| --- | --- |
| Prepared Chert project | Use `(source "project.chert")` as above. |
| Local release | Use `(archive)` and place the tar or tar.gz bytes in SOURCES/upstream.tar. |
| Remote release | Use `(archive "URL" "SHA256")`. Pin the exact download, before decompression. |
| Git release | Run `proof recipe git URL COMMIT SOURCES`. Review the cached tar and copy the printed `(git "URL" "COMMIT" "SHA256")` into the recipe. |

Use a full 40-character commit ID for Git. The preparation command fetches one revision into a temporary bare repository, checks the commit and exports it with git archive. No working tree is checked out. The SHA-256 pins the actual export. Preserve that export because upstream availability, Git versions and export attributes can affect subsequent fetches. Use the final HTTPS URL directly. Git redirects, branch names, tags, Git LFS hydration and submodule checkout are outside this preview.

Use `recipe fetch DIR SOURCES --ports PORTS` to populate another cache. Git preparation and fetch are the networked steps in a build. Update checks run separately. Use the same ports option during lock, build and verify, or put port directories under SOURCES/ports. With no port, omit the port field and the option.

### Maintain a port

For a port named qcat, PORTS/qcat/series starts with the SHA-256 of the exact archive. List one patch filename per line after the digest. The series accepts up to 32 UTF-8 text patches totaling 1 MiB. Use Git diffs with a/ and b/ paths. Patches apply in order to fresh scratch copies. A mismatched source digest, repeated filename, offset hunk, failed application or unchanged result stops the build. The lock covers the importer source, original archive, ordered series, patch bytes and resulting Chert snapshot.

A single enclosing source directory is stripped when the archive has no root Cargo.toml. Keep regular files and directories only. Links, duplicate files, unsafe paths and .git metadata are rejected. The reader limits archives to 4,096 entries and gzip expansion to 32 MiB. The 16 MiB gem limit includes both original and prepared sources. This profile is intended for small Cargo projects. Large asset distributions need a separate storage strategy.

## Build a C project

Use the upstream build system to choose the source files. Quartz supplies the compiler flags, linker script and C runtime. This example builds the same two C files with both tools.

```lisp
(recipe "greet"
  (version "0.1")
  (source "project.chert")
  (build cmake))
```

Use `(build make)` for GNU Make. All four C profiles accept the same archive, Git, port and dependency fields as Cargo. Put app.imports in the project root. The recipe name must match the executable target. Additional snapshots are unpacked beside the project in deps/NAME.

| Builder | Project convention |
| --- | --- |
| make | Supply Makefile. Quartz selects it explicitly even if a lowercase makefile exists and runs up to four Make jobs. Honor CC, CFLAGS and LDFLAGS. Produce the named executable in the project root. |
| cmake | Supply CMakeLists.txt with a C project and a named executable in the top-level build directory. Quartz configures a Generic target and uses Unix Makefiles. |
| meson | Supply meson.build. Quartz writes an x86-64 cross file, selects static libraries and runs Ninja for the named executable at the build root. Subproject downloads are disabled. |
| autotools | Supply a release with configure and generated Makefile.in. Quartz runs configure for a freestanding x86-64 target and GNU Make in the source root. Regenerating configure with autoreconf is outside this profile. |

Use x86-64 Linux with GCC, GNU binutils, Make and Bubblewrap. For CMake use /usr/bin/cmake or set QUARTZ_CMAKE to the absolute path of the native cmake executable in its installation prefix. On a fresh host, run `cargo fetch --locked --manifest-path userspace/c/Cargo.toml` once to cache the runtime dependencies.

Run `../recipes/check --darkplaces` for a large Make project. The recipe pins a compressed upstream source archive. The gem itself stays uncompressed. The linker keeps zero-filled storage out of the file and the builder validates the resulting image through the same parser as both execution hosts.

Run `../recipes/check --upstream` separately to build inih r58 with Meson and libcsv 3.0.3 with Autotools. These are upstream test programs packaged as gems. This check requires the sibling ports checkout, system Python 3.11 or newer, Meson, Ninja and standard GNU build utilities. These tools run only on the build host. For a private Meson install, set `QUARTZ_MESON` to the absolute directory containing mesonbuild. The script also detects `target/meson-host`. The first run downloads pinned archives into `target/recipe-cache`. Later runs can reuse the verified cache. Each test runs on Linux and native Quartz after a byte-for-byte rebuild.

```sh
work=$(mktemp -d)
target/proof/runner gem pack ../recipes/fixtures/greet "$work/project.chert"
for builder in make cmake; do
    target/debug/proof recipe build "../recipes/$builder" "$work" "$work/$builder.gem"
    target/proof/runner gem run ../recipes/fixtures/greet.plan "$work/$builder.gem"
done
```

A fresh build prepares the SDK from the trusted checkout. The gem carries a locked sdk.chert with Quartz headers, a relocatable runtime object and the libm license. If SOURCES already contains sdk.chert, the builder uses that copy. Review its hash before accepting a new lock. The compiler and build system stay on the host. Each configure and build runs with a private workspace and no network. Projects may need a port for unsupported tools, libraries or APIs. These profiles target freestanding C with `int main(void)`. They do not provide a Linux libc or C++ toolchain.

## Check upstream releases

```sh
target/debug/proof recipe updates ../recipes
target/debug/proof recipe updates --audit ../recipes
```

Pass one or more recipe directories or parents of recipe directories. Git inputs automatically follow numeric tags such as 1.9.0 and v1.10.0. For archives add `(watch "https://example.org/project.git" "v")` to the recipe. The second string is the exact tag prefix. Use an empty prefix for bare version tags.

The report lists the directory, application, installed recipe version and status as tab-separated fields. An update includes the tag and object ID. Annotated tags resolve to their target. Comparison uses numeric components, ignores prereleases and treats trailing zero components as equal. A recipe can also be current, ahead or untracked. Missing matching tags, a target mismatch for the pinned version, and transport errors fail the check. A deleted tag alone is not proof that a release was revoked.

Audit additionally downloads each pinned remote input and checks its digest. Neither mode builds, updates the cache, edits a lock, applies patches or publishes anything. Review candidates before changing the recipe. A newer upstream version may need different patches or a different license review.

The sibling recipes/check-updates script prints only updates and failures. Schedule it with your existing CI or cron if desired. For example, a daily cron entry can run `15 6 * * * /absolute/path/to/recipes/check-updates`. The default proof executable is the sibling Quartz debug build. Set QUARTZ_PROOF to override it.

## What the commands check

| Command | Behavior |
| --- | --- |
| `check DIR` | Parse one explicit recipe form up to 8 KiB and validate its fields. No compilation. |
| `fetch DIR SOURCES` | Download pinned inputs and validate local inputs. |
| `lock DIR SOURCES` | Validate the imports against the runtime contract parser and write a new build.lock. |
| `build DIR SOURCES OUT.gem` | Match the lock, compile in isolation and publish one new uncompressed Chert file. |
| `verify DIR SOURCES FILE.gem` | Rebuild from locked inputs and compare every byte, including the embedded source. |

Names and versions follow the Quartz release identifier rules. Supply fields in any order. Only dependency may repeat, with distinct names. For the Rust builder use a single Rust file with a stem of one to 64 ASCII letters, digits or underscores. The SDK reserves `libquartz`. Put the matching .imports file beside it. Recipes cannot supply shell commands.

The lock hashes the exact recipe, source, imports, SDK library source, linker script, builder source and compiler profile. The profile records the versions of rustc, objcopy and the additional tools used by each builder. The toolchain binaries and host libraries are not archived. Retain the matching Quartz checkout and tools for a rebuild. Two matching builds on one machine establish local repeatability only.

Builds use a fresh scratch directory. Input bytes checked against the lock are the bytes passed to the compiler. An unavailable sandbox fails the build. Locks and outputs are created without replacing existing files. To update a recipe, prepare the changed recipe and lock in another directory, review the diff and build to a new destination.

These local gems are unsigned development artifacts. Verification checks byte equality. It does not establish publisher identity, licensing or approval for release. See [Gems and repositories](gems.md) for signed publication.
