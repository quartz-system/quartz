# Gems and repositories

**An application belongs to its owner. A repository is an optional source of updates.**

Install a standalone release first. Attaching a repository records where to look for updates. It never swaps the running app. Detaching works offline and keeps your release history.

To package a local Rust application, start with [Build a gem from a Mica recipe](recipes.md).

## One file, two views

The target design keeps the same uncompressed `.gem` file when you download, install, move or upload an app. Launch opens its entry point. Show Contents opens its chert directory. A file manager can read an optional icon without launching the app. User files, permissions and update subscriptions stay outside the gem.

## Can an application update itself?

Proposed policy. Launching an app gives it access to its code. Replacing the installed copy requires a separate grant from its owner.

For example, a Steam gem could keep a small launcher in the gem and download its client into a private profile. A separate writable library binding would let it manage games on another volume. Neither grant lets it replace the shared launcher for other users.

To update the launcher itself, the owner could authorize updates for that installation. Stage a replacement, verify it against the owner's publisher policy and switch atomically. Keep the previous version for rollback. A local edit changes the signed contents and must be identified as a modified copy. Repository attachment is independent of this permission.

## Installation as a composition

Agreed design. The preview implements parts of this workflow.

Put a gem in a configured Applications directory and that copy is installed. With no other choices saved, the directory entry is enough. A launch from elsewhere can use temporary state. Neither path requires an installer script.

Imagine two people using one installed game. Both get the release selected by the maintainer of that copy. Each chooses a private save directory and decides whether to allow network access. Changing one player's choices leaves the other player's environment alone.

| Who decides | What persists | What happens at launch |
| --- | --- | --- |
| Maintainer of this installation | Gem selection, rollback reference and optional update channel | Resolve the selected release and check its identity |
| Each account | Optional [profile](profiles.md) selection and protected policy | Bind only approved resources that are available now |
| System composition | Available interface providers | Satisfy required imports or explain what is missing |

A scope exists for one execution. An exported declaration can request resources. It cannot transfer a live handle or approve access on another machine.

### When something changes

- **Update** the selected release atomically. Existing sessions finish on their original code. New requirements need fresh authorization. Rolling back code leaves saves alone.
- **Detach** the update source without touching code, profiles or grants.
- **Copy** a gem into another root to create an independent installation. A matching filename cannot inherit private data, grants or an update binding.
- **Move** a gem outside all application roots to remove integration. Keep the portable file and the user's profile. Deleting the gem also leaves the profile intact.
- **Unplug** a volume and its installations become unavailable. Never substitute a same-named copy or create a blank replacement for an unavailable profile.

The launcher can rebuild its list from available roots. Keep choices that a scan cannot recover with their respective owners. The proposed first implementation needs no separate scope file, mandatory installation record for a loose gem, or application-controlled setup hook.

## Take a custom map with you

Suppose you make a map for a game and replace a few textures. Unpack a copy of the gem, add the map and textures under the paths the game expects, then repack it. Copy that one file to another compatible machine and the map travels with the game. Your saves and personal settings stay behind. Keep the original if you want to verify the publisher’s release later.

### Try a single-file gem

Run these commands from quartz with the sibling framework and Depth checkouts. The archive proof builds the runner and checks the same gem on native quartz and Linux.

```sh
cargo run --offline -- archive
work=$(mktemp -d)
mkdir -p "$work/src/assets"
cp target/proof/document.gem "$work/src/main"
echo "hello from chert" > "$work/src/assets/message"
runner=target/proof/runner
"$runner" gem pack "$work/src" "$work/Example.gem"
"$runner" gem contents "$work/Example.gem"
"$runner" gem run compositions/document.plan "$work/Example.gem" --asset=message
"$runner" gem unpack "$work/Example.gem" "$work/edit"
```

Edit the extracted files with ordinary tools. Pack the edited directory to a new file to keep both versions. Packing replaces an existing regular destination atomically. Unpacking requires a fresh directory. Use a trusted parent directory. Only names, directories and regular file bytes travel. Links and special files are rejected.

Use a .chert destination for ordinary data. A .gem destination also requires a loadable main image or private module list. Listing never executes code. The plan and document grants stay outside the archive. The preview accepts unsigned local apps. Packing makes no publisher claim. Signed single-file releases support [repository updates](#who-can-publish-an-update).

### Install a packed release

Continue the example above. Choose an ordinary applications directory and keep your editable copy separate.

```sh
mkdir "$work/Applications"
"$runner" gem install "$work/Applications" Example.gem "$work/Example.gem"
echo "second edition" > "$work/edit/assets/message"
"$runner" gem pack "$work/edit" "$work/Second.gem"
"$runner" gem update "$work/Applications" Example.gem "$work/Second.gem"
"$runner" gem rollback "$work/Applications" Example.gem --file
```

The visible file is the installed app. A hidden local rollback copy records the expected contents of both versions. Rollback refuses to replace a modified app. Copying the visible file leaves that history behind. Only the active file replacement is atomic. A failed update can displace older rollback history. Avoid concurrent edits during updates.

For signed releases, append `--trust DIR` to each operation. Use `gem verify ROOT NAME.gem --file --trust DIR` to check a packed installation. Verified launch checks the expected publisher and application and executes the checked bytes. A new map outside the signed inventory fails verification. An update must preserve publisher and application and advance the release serial.

The native `fs` commands take the image in place of ROOT and default to the Applications directory. The preview package manager caps inputs at 16 MiB on Linux. On native chert the active gem and rollback copy must fit on the volume together.

The Linux CLI bridges the gap until desktops can offer Show Contents directly. No GNOME or KDE changes or mounts are required to run the example.

## How a directory fits in one file

Imagine saving a project folder as one file. Open it and you can list the folder or read a single drawing. Chert handles paths and bytes. If the folder also meets the quartz application contract, the launcher can run it as a gem. Renaming a project to `.gem` cannot supply a missing entry point or grant access to your files.

The preview writes ASCII `QCHERT`, bytes 1 and 0, then an unsigned little-endian 64-bit payload length and one inline chert snapshot. Entries use sorted sibling names with parents first. Opening validates the length, record boundaries, unique paths and parent directories. Linux packing grows the header buffer as needed. The preview guest contents command reserves 128 KiB for headers. Linux streams packing and unpacking. Listing and local launch read the headers first, then launch reads only the executable, private modules and requested asset. Each file can occupy up to 4 GiB minus one byte. The Linux launch budget is still 768 MiB for selected inputs combined. An inline nested tree counts in full. [Mounted assets](launch.md#on-demand-assets) use range reads instead. Repository operations can have smaller limits. Small and large writable disks hold up to 1.75 MiB and 896 MiB respectively. [Inspect a gem on disk](launch.md#inspect-a-gem-on-disk) without loading the whole archive into launch memory. Incremental publication and direct desktop browsing remain future work.

| Question | Chert | Gem loader |
| --- | --- | --- |
| What is inside? | Names, directories and file ranges | Entry point, private libraries, optional icon and other assets |
| Is it valid? | Check paths, bounds and directory structure | Check the manifest, executable and declared interfaces |
| Who can use it? | A caller holding a directory capability | Launch policy decides which requested capabilities to grant |

### Opening a directory inside a file

Suppose you receive a directory grant called `assets`. It contains a file called `maps.chert`. You can copy the whole file or open its current contents as a directory. The proposed operations look like this in pseudocode.

```text
file = open(assets, "maps.chert")
maps = open_directory(file)
level = open(maps, "training.map")
```

The path `maps.chert/training.map` does not cross the archive boundary automatically. If a second archive appears inside `maps`, repeat the same operation. Listing a directory never opens the archives it contains.

Nested archive views are read-only in this design. To change a nested archive, prepare a new copy and replace the whole entry through a writable parent. Ordinary folders inside the outer archive need no such step. It keeps the selected revision alive even if you close the original file or another writer publishes a change. Reopen the updated file to see the new revision. If you give another application only `maps`, it can read the current entries without receiving the enclosing gem or the raw archive history.

### Who answers a query?

In the proposed design the resource provider answers for the interfaces it supplies directly. The composition can add an adapter, a small provider that uses one interface to offer another. For example, a file manager can use chert to view a file as a directory. The gem reader can then inspect that directory as an application. A backup tool can copy the same file without either adapter.

Asking for an application description never launches code. The launcher must obtain execution authority separately. A directory grant can expose selected contents while withholding the original file and its history.

### Planned incremental edits

Today packing writes a complete snapshot. The following design applies to future incremental editing. A writer appends new bytes and a new index that still points to unchanged files. It flushes both before publishing the new root. Existing readers finish against their original index. A new open selects the newest valid committed root. This follows the recovery pattern in chert's volume store.

**An append-only archive can retain removed files.** A direct copy includes old bytes. Export a compact copy to share only the current directory. Compaction requires space for a fresh copy. It does not restore publisher trust after an edit.

## Can a self-contained gem use dynamic linking?

**Self-contained describes what travels with an application. Static or dynamic linking describes how its parts fit together.**

Imagine a game that ships with its physics library. With dynamic linking, you could copy the game and swap that library for a compatible mod in the copy. The original game and other applications would keep using their own versions. With static linking, changing the physics code generally means rebuilding the executable.

The design lets developers choose either approach. A gem carries its private dependencies. The host supplies the declared quartz interfaces. An ordinary library inside a gem can be a separate file without becoming a separate system package.

A replacement must match the ABI the game expects. It runs with the game's access, so treat a mod as executable code. An edited library no longer matches the hash in the publisher's signed manifest. Keep the signed original for verification and rollback.

### Try a private library

The x86-64 preview runs a small freestanding C program with a Rust startup module and one private C library. From the quartz checkout with the Linux framework alongside it, use a new destination directory.

```sh
cargo run --offline -- c Hello.gem tests/c/main.c tests/c/greeting.c
printf 'out console\n' > hello.plan
target/proof/runner gem run hello.plan Hello.gem
```

The program prints `Hello from C`. Each C source becomes a separate position-independent module. The first defines `int main(void)`. The second defines `greeting` and a writable counter called `calls`. The runtime supplies `puts` and `strlen`. It writes to a terminal binding called `out`. The builder uses the host C compiler and GNU binutils. This is a local development gem. Distribution through a signed repository still requires a complete release inventory.

Run `cargo run --offline -- demo` to generate an alternative library, then replace just the second module in your local copy.

```sh
cp target/proof/greeting-v2.qmod Hello.gem/assets/lib/module-1
target/proof/runner gem run hello.plan Hello.gem
```

The next launch prints `Replacement library`. The app module and runtime stay unchanged. Each launch reads its own snapshot. An already running instance keeps the code it started with.

The [executable format](launch.md#executable-format) documents the supported relocations. C programs that depend on a full libc, POSIX or Linux shared objects still need additional runtime support.

### External builds and the C runtime

The C builder also accepts an x86-64 PIC relocatable object with an `.o` extension. Compile with the quartz C and POSIX headers, `-ffreestanding -fPIC -fno-plt -fno-stack-protector` and no host libc. Use `ld -r` to combine several objects before packaging. Place a matching `.imports` file beside the first input. The existing linker checks and per-gem library rules still apply.

C programs can request three clock roles independently. All use the `clock 1 read` interface.

| Role and plan | C operation | Meaning |
| --- | --- | --- |
| `time monotonic` | clock_gettime | Milliseconds since guest boot or Linux worker start |
| `cpu process-time` | clock | Per-worker CPU time in milliseconds, sampled in 10 ms ticks on native quartz |
| `wall epoch 951782400` | time | Unix seconds at the monotonic origin plus elapsed time |

The epoch above is a test value. The launcher supplies the origin. No clock is inferred from an application manifest. Missing clock roles yield an error. The preview formats calendar times in UTC for 1970–9999. The shared result of ctime is overwritten on the next call.

A writable directory grant permits rename within that grant or remove of one entry. A launch can stage multiple sequential file writes or one directory mutation. Cross-grant moves and overwriting another entry fail. Streams are unbuffered. fflush does not commit a draft. Use fclose and a successful exit for publication. A C longjmp must target a live setjmp in the same C thread and must never cross a Rust frame.

### What gets linked into a C gem?

The builder collects unresolved symbols from the application and each private
module. The linker keeps the runtime functions those symbols require and
their dependencies. The result travels in `assets/lib/start`. The host
doesn't need a matching libc. An updated private module can use the exports
already in the gem. Adding a new runtime import requires rebuilding the
runtime with the new module present.

The demo prints the size of each startup module, including its imports.
These are example x86-64 builds. Toolchain versions can change the numbers.

| Workload | Startup module |
| --- | ---: |
| Hello and a private library using `puts` | 675 bytes |
| C11 workers and synchronization using `puts` | 3,244 bytes |
| Nested pthreads using `printf` | 29,436 bytes |
| Math and decimal conversions | 69,288 bytes |

The complete bundle also includes the application's modules, its manifest,
and license notices. A call to `printf` brings in decimal formatting because
the format string can change at runtime. Use `puts` for plain lines.

### C programs and their grants

The builder looks for an imports file beside the first source. For example,
[the runtime test](../../tests/c/runtime.c) uses [runtime.imports](../../tests/c/runtime.imports).
Without that file the builder requests only the writable terminal named `out`.

```sh
cargo run --offline -- c Runtime.gem tests/c/runtime.c
cargo run --offline -- demo
```

The demo packs the same program for both hosts. Its launch plan binds `input`
to document 1, `save` to a replacement draft and `time` to the monotonic clock.
The program reads 5,000 bytes, changes the first five and saves the result.
A second application reads the published document. When the writer exits
with an error after closing the file, the reader still sees the original.

| C interface | What the program gets |
| --- | --- |
| `malloc`, `calloc`, `realloc`, `free` | A shared process heap that grows by pages up to the guest limit of 256 MiB. Blocks have 16-byte alignment. Zero-size allocation returns null. |
| [string.h](../../userspace/c/string.h) | Byte operations, overlapping moves and NUL-terminated string operations. |
| `fopen`, `fread`, `fwrite`, `feof`, `ferror`, `fclose` | One cursor per direct document grant per launch. Open a local role such as `input` with `r` or `rb`, or a replacement role with `w` or `wb`. Closing a successful writer seals the draft. |
| `clock_gettime(CLOCK_MONOTONIC, &ts)` | Elapsed time from the `time` binding, with millisecond units converted to seconds and nanoseconds. Returns −1 without a grant. |

### File descriptors

Files and datagram sockets share a process-local descriptor namespace. Use `open` with `O_RDONLY` for reading or `O_WRONLY | O_CREAT | O_TRUNC` for a staged replacement. Unsupported modes, including append and read/write, fail before the file changes. File duplicates share a cursor. The last close seals a successful replacement and normal process exit publishes it.

Use `stat` and `access` for paths under a granted directory. The mode describes the type and available directory rights. Quartz has no ambient working directory. See the [scoped file tests](../../tests/c/assets.c).

### Creating a directory

With a writable directory bound as `saves`, use `mkdir("saves/new", 0700)`.
Chert checks the directory grant and has no UNIX mode bits. A successful call
stages one directory change for publication on successful exit. A later launch
can open it with `opendir`. See the [four-launch example](../../tests/c/edit.c).

### Process-local sockets

A C application can send UDP datagrams between its own threads using IPv4
`127.0.0.1` or IPv6 `::1`. Each process has a private loopback interface,
even when two copies of a gem use the same port. Binding a wildcard address
keeps that boundary. External destinations fail with `ENETUNREACH`.
The adapter has no Tide grant, host network access, TCP, broadcast delivery
or multicast membership. Name resolution accepts numeric addresses and
`localhost`.

Use `socket`, `bind`, `getsockname`, `sendto`, `recvfrom` and `close`.
A connected UDP socket also supports `send` and `recv`. The descriptor set
covers 0 through 1023, with socket allocation starting at 3. Each receive
queue holds up to 256 KiB including packet headers. A full queue returns
`EAGAIN`. Reads consume one datagram even when the buffer truncates it.
Use `ioctl(fd, FIONBIO, &on)` for nonblocking reads. Each thread has its own
`errno`. Blocking reads and `select` yield cooperatively. A positive timeout
requires a `time` clock binding. A zero timeout polls immediately.

The [socket example](../../tests/c/socket.c) exercises both address families
and thread handoff. C calendar functions use UTC. The host environment stays
private, and `umask` records a process preference without changing grants.
Diagnostics through `stderr` share the application's `out` console.

### Threads share a scope

A process owns the memory and the grants. Its threads share both. For example,
a rendering worker can read the same frame as the main thread. To give a
worker fewer permissions, launch a child process and delegate specific grants.

Quartz currently schedules C threads **cooperatively**. One thread runs
until it yields, waits for another thread or finishes. A long computation
must call `thrd_yield()` periodically. Blocking host I/O can stall the whole
process. Threads in one process cannot run on separate cores yet.

```c
#include <threads.h>

static int render(void *data) {
    int *pixels = data;
    *pixels *= 2;
    return 0;
}

int main(void) {
    int pixels = 320;
    thrd_t worker;
    if (thrd_create(&worker, render, &pixels) != thrd_success) return 1;
    int result;
    if (thrd_join(worker, &result) != thrd_success) return 2;
    return result || pixels != 640;
}
```

- [The C11 example](../../tests/c/threads.c) exercises plain and recursive
  mutexes, condition waits, signal, broadcast and `call_once`. Check the
  condition in a loop while holding the mutex. Waiting releases the mutex
  and reacquires it before returning.
- [The pthread example](../../tests/c/pthread.c) uses the same scheduler
  through [a POSIX adapter](../../userspace/posix/pthread.h). It supports
  default attributes and pointer results. Timed waits, cancellation and
  compiler-managed thread-local storage are outside this subset.
- Each worker uses a 64 KiB stack from the guest heap. There is no separate
  guard page per worker. Join once to consume a result and reclaim storage,
  or detach to reclaim it automatically after exit. Creation reports
  exhaustion. Returning from `main` ends the process. If all remaining
  threads are parked, the runtime ends the process with status 24.

Run `cargo run --offline -- demo` to exercise both APIs on native quartz
and, with the framework checkout present, on Linux.

### Read a game asset from C

Suppose your gem imports `assets directory 1 read required`. The plan
`assets view game` gives it the contents of the chert directory `game`.
The program sees the local name `assets`. A different plan can give it
another directory without changing the program.

```c
FILE *f = fopen("assets/maps/config", "rb");
if (!f) return 1;
char name[32];
int score;
int ok = fseek(f, -12, SEEK_END) == 0 &&
         fscanf(f, "%31s %d", name, &score) == 2;
if (fclose(f) || !ok) return 2;
printf("%s %d\n", name, score);
```

The [asset test](../../tests/c/assets.c) reads a 522-byte file whose last
12 bytes begin two bytes before a sector boundary. The reader moves its
cursor inside the snapshot. It never needs a second copy of the file.

- Use `opendir`, `readdir` and `closedir` from `dirent.h` to discover files.
  Copy an entry before reading the next one. Close derived files and
  directories to free their handle slots. Absolute paths and `..` are rejected.
- Use `fseek`, `ftell`, `rewind`, `fgetc` and `fgets` on readable snapshots.
  Offsets must stay between zero and EOF. A failed seek preserves position.
  Writers append to a new draft. They support `ftell` and sequential writes.
  Creating or replacing a file requires an editable directory grant.
- Output supports `printf`, `fprintf`, `snprintf` and `vsnprintf`. Use
  `sscanf` or `fscanf` for input. Common conversions are `%s`, `%c`, `%d`,
  `%u`, `%x`, `%X` and `%%`. Bound string input with a field width that
  leaves room for the terminating zero. Numeric widths, zero-padded output
  and integer lengths `l` and `z` are supported. Positional arguments and full libc compatibility remain outside this subset.
  The C adapter handles variadic arguments. Rust parses the format and moves bytes.

### Numbers in a C gem

The [math test](../../tests/c/math.c) converts a 30-degree angle into a
direction, checks the vector length and recovers the angle with `atan2`.
Run it with `cargo run --offline -- demo`. Both hosts should print the
same line when launched directly with the math plan.

```sh
target/proof/runner target/proof/math.plan target/proof/math.gem
# yaw 30: 0.866 0.500
```

Include [math.h](../../userspace/c/math.h) for single and double precision
trigonometry, powers, logarithms, rounding and vector lengths. Angles are
in radians. The gem carries Rust libm 0.2.16, built with the x86-64 C calling
convention. The builder copies [its license](../../userspace/c/libm-LICENSE.txt)
into the gem's assets. Keep this notice with redistributed builds.

- `printf` and its variants support `%f`, `%e`, `%g` and uppercase forms.
  Precision defaults to six. Use `%.3f` or `%.*f` to choose precision up
  to 64. Unsupported conversions and excessive precision return −1.
- Use `%f` to scan into a `float` and `%lf` for a `double`. The scanner
  handles decimal tokens up to 384 bytes. `strtof` and `strtod` return the
  end of the numeric prefix through their second argument. For example,
  parsing `"320.5fps"` leaves the pointer at `"fps"`.
- The runtime uses a decimal point. Hexadecimal floats, long double,
  locale-specific formatting and math error reporting through `errno` are
  outside this subset.

## Who can publish an update?

The publisher signs the manifest that identifies the application and hashes its files. The repository signs a catalog that selects releases for a channel. A repository key alone cannot authorize new code.

The preview uses the host's `/usr/bin/ssh-keygen` for both Linux and QEMU. Keep a policy directory outside the app and repository. Obtain public keys independently and put them in `signers`, one per line. Replace the placeholders with the public key data.

```text
publisher:quartz namespaces="release@quartz-os.org" ssh-ed25519 PUBLISHER_BASE64
repository:local namespaces="catalog@quartz-os.org" ssh-ed25519 REPOSITORY_BASE64
```

Use different keys and explicit names. Add revoked public keys to an optional file named `revoked` alongside `signers`. Pass the policy each time. The demo generates a disposable pair of signing identities and writes its own sample policy next to the repository. Never reuse those keys for real releases.

### What travels with a gem?

Installing from a repository assembles one uncompressed gem from the verified inventory. A source repository also requires a matching local rebuild. Both use the same signed publisher and catalog checks.

| Action | Application file | Local state |
| --- | --- | --- |
| Attach | Check the installed release against the channel, leave bytes unchanged | Record the repository identity, channel and kind |
| Sync | Verify and replace with a newer release if available | Save one rollback copy |
| Pin | Leave unchanged | Refuse sync until unpinned |
| Roll back | Recover the previous file | Pin a tracked release |
| Detach | Leave unchanged, even offline | Forget the repository |
| Export | Copy checked bytes into a new file | Leave subscription and history behind |

### Updating a customized gem

The shared repository manager stores the digest of the accepted signed inventory and the digest of the approved imports in `.track-NAME.gem` beside the installed file. The signed manifest inside the gem supplies the baseline. Keep both it and `manifest.sig` when editing. The receipt stays with the installation. Older receipts still require an exact file match until you attach the clean release again or sync to a newer release.

Suppose you add `mods/arena.map` to a game. If both releases allow additions there, sync carries the map forward while updating the engine. The map remains local and receives no publisher endorsement. A nested archive such as a PK3 counts as a single file.

| Change since the baseline | Result on upgrade |
| --- | --- |
| Publisher alone changed a file | Take the new file or deletion |
| Owner alone edited or deleted a listed data file | Preserve the edit or deletion |
| Both sides produced the same result | Accept it once |
| Both changed a file differently, including edit versus deletion | Stop for a choice |
| Local change to `main` or `assets/lib/`, or an addition outside the allowed location | Stop for review |

A plain sync lists unresolved paths and leaves the installation unchanged. Repeat the command with one decision per conflict after any transport options. For example, keep your edited sample and take the new documentation.

```text
target/proof/runner gem status Applications Book.gem --trust sample-repo.trust
target/proof/runner gem sync Applications Book.gem sample-repo --keep assets/sample.txt --take docs/index.md --trust sample-repo.trust
```

Use `--save PATH` to copy the local file into the command's working directory before taking the incoming version. Copies use `quartz-local-0`, `quartz-local-1` and so on in path order. Existing copies block replacement. A failed sync can leave saved copies. New empty directories and conflicting file/directory layouts require manual cleanup.

With a trust policy, status distinguishes **verified** (matches the signed inventory), **extended** (only permitted additions), **modified** (other differences) and **unverified** (no authenticated inventory available). Exact verification, verified launches, export and initial attachment still require a clean release. Use ordinary file copy to share a customized gem.

The active gem is published before the tracking record. An interruption between them can leave a detached gem. Keep one writer per installation. Sync refuses changes to declared imports, repository identity or repository kind. Rollback checks both file digests and pins the restored release. Profiles stay separate.

Run `cargo run --offline -- repository` with the framework checkout to test a modded copy, offline detachment, reattachment, source builds and mirrors.

## Try it on chert

Run from quartz with fresh paths and the sibling framework checkout for the packing command. The example creates two versions of the same document viewer. Their sample text and documentation differ. Each includes its executable, source, imports, linker script and a copy of the Rust ABI definitions.

```text
cargo run --offline -- fs example sample-repo
cargo run --offline -- fs init gems.img
cargo run --offline -- fs mkdir gems.img Applications
target/proof/runner gem pack sample-repo/quartz/document/1 First.gem
cargo run --offline -- fs install gems.img Book.gem First.gem --trust sample-repo.trust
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
target/proof/runner gem install Applications Book.gem First.gem --trust sample-repo.trust
target/proof/runner gem attach Applications Book.gem sample-repo stable --trust sample-repo.trust
target/proof/runner gem sync Applications Book.gem sample-repo --trust sample-repo.trust
target/proof/runner gem run-verified compositions/document.plan Applications/Book.gem quartz/document sample-repo.trust --asset=sample.txt
target/proof/runner gem detach Applications Book.gem
target/proof/runner gem export Applications Book.gem Portable.gem --trust sample-repo.trust
target/proof/runner gem run-verified compositions/document.plan Portable.gem quartz/document sample-repo.trust --asset=sample.txt
```

An export copies the signed gem to a new file. Older managed directories remain compatible and export as directories. A missing repository never detaches an app.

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

Here `src` is a directory, `local/stable` names the expected repository and channel, and `quartz/document` names the expected publisher and app. Both examples install release 2. The result is a complete signed gem file. You can export it or detach it offline.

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

This example assumes a new release without an existing manifest. Arguments after the folder are publisher, application ID, version label and increasing numeric serial. The first line in the manifest is `gem 1 quartz document 3 3`. Pass `--mods` after the serial to include the signed second line `extend mods/`. This reserves one location for owner additions. Each inventory entry contains a SHA-256 digest, one space and a relative UTF-8 path. Entries are sorted by path. The generator prints the digest of the completed manifest. Only listed files are installed. A complete bundle cannot be replaced with a bare executable. The earlier single-file demo still works separately.

The preview accepts up to 512 files, a 64 KiB manifest and 16 MiB of total content. The executable has a separate image limit. The default small test volume is much smaller, with 1.75 MiB of payload and 8 KiB of metadata shared by all releases. Leave room for the old copy. Installation checks file integrity. Rebuilding is a separate, explicit operation.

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

## Portable graphics

A C gem can use the same fixed-function graphics code on native quartz and the Linux framework. Grant a duplex display named `screen`. Query its dimensions with `quartz_mode`, then call `quartz_gl_open(width, height)` from `quartz_gl.h`. Zero means success. A missing display, mismatched dimensions, insufficient memory or an already open context returns -1.

Issue GL calls from one thread. Call `quartz_gl_present()` to display a frame and check for a nonzero result. Close with `quartz_gl_close()`. The software renderer uses 13 bytes per pixel plus texture storage. An accelerated display can accept QG1 draws through the same interface. Check `glGetString(GL_RENDERER)` for the selected renderer.

Upload textures starting with level zero. Each successive mip level halves both dimensions, rounding down to at least one texel. Choose the minification filter with `GL_TEXTURE_MIN_FILTER`. The application supplies the mip images. Software rendering estimates the level per primitive.

`quartz_gl_gamma` takes three 256-byte channel tables. Gamma affects presentation only. `glReadPixels` reads the original surface with a lower-left origin and four-byte row alignment by default. Supported results are unsigned-byte RGB, BGR, RGBA, BGRA or stencil, and floating-point depth. Use `glPixelStorei` to set `GL_PACK_ALIGNMENT` for reads or `GL_UNPACK_ALIGNMENT` for texture uploads to 1, 2, 4 or 8 bytes. The accelerated provider synchronizes outstanding draws before a snapshot. Group reads together to avoid repeated transfers.

### Clipping a view

Use `glClipPlane` to keep geometry on one side of a plane. For example, a mirror can exclude geometry behind it. A vertex stays visible when its eye-space coordinates satisfy `ax + by + cz + dw >= 0`. Quartz transforms the supplied equation using the model-view matrix in effect when you define the plane. Later matrix changes leave the stored equation alone.

```c
const double plane[4] = {1, 0, 0, 0};
glClipPlane(GL_CLIP_PLANE0, plane);
glEnable(GL_CLIP_PLANE0);
draw_scene();
glDisable(GL_CLIP_PLANE0);
```

Define and enable planes outside `glBegin` and `glEnd`. Query `GL_MAX_CLIP_PLANES` for the limit (currently six), `glGetClipPlane` for the stored equation and `glIsEnabled` for its state. Software and accelerated sessions share the clipping code. New edge vertices interpolate color and texture coordinates. Flat shading preserves the primitive’s selected color.

This is a fixed-function subset for older 3D applications. It has one synchronous context per process and a shared front/back surface. See [display providers and limits](launch.md) for host requirements.

See [Application profiles](profiles.md) for the proposed lifetime of settings, saves and grants.
