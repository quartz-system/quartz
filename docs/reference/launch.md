# How a gem gets its documents

A gem names the resources it needs. The host chooses what each name means. The program can use the resulting handles without knowing a filesystem path.

See the [architecture freeze](../architecture.md) for the target contracts and upgrade rules.

## What every composition shares

An application can start with an empty scope. Imagine a small program that calculates a result in its own memory and exits with a status. It needs no console, files, network or desktop. The host still has to start it, enforce its boundaries and collect its result.

A terminal application might require output and accept a document when available. A host without terminal output can still be a quartz host. It cannot satisfy that particular application.

| Question | Who decides? |
| --- | --- |
| What does a document read mean? | The document interface and its revision |
| Is there a document provider here? | The system composition |
| Must this program receive a document? | The program's import declaration |
| Which document may it read? | The authorized binding for this launch |

Interface families group related contracts for readers. Each grant still names a specific interface and its rights. Giving an application a document does not give it the surrounding directory.

## What does a profile guarantee?

A profile tells developers which interfaces a host supports together. The application still lists each role it uses. For example, the assets test declares these imports.

```text
assets directory 1 read required
out terminal 1 write required
saves directory 1 edit optional
```

A small host with a readable directory and terminal output can run this test even if it has no desktop. A desktop host may support writable directories while the owner chooses to withhold a saves folder. The test can still run. If the owner withholds the assets directory, launch fails before entry.

Profile editions are proposed compatibility targets. A conformance test should run the same compiled program on each host, check the results and exercise missing or denied grants. Passing a single example only verifies the behavior it covers.

## What is a reference composition?

A profile describes the behavior you can rely on. A reference composition shows one way to provide it. Consider a gem that opens a window. The desktop can change its decorations, shortcuts and workspace layout while the gem keeps using the same window interface.

| Planned Desktop 1 reference | What it should demonstrate |
| --- | --- |
| Native quartz with Opal | The application contract works on the native system. |
| Quartz framework on Linux | The same binary works on a supported Linux host with its existing desktop. |
| Quartz on Fedora | The installer supplies the framework alongside KDE Plasma by default. Host upgrades and desktop changes preserve installed gems and user data. |

Fedora uses the Linux implementation. Run the shared application tests on the installed image, then test installation and upgrades separately. A change of desktop needs another check of the affected interfaces. It does not create a new profile.

These are targets. The current native and Linux previews run shared test gems. Full Desktop 1 conformance and the Fedora installer remain unverified.

## Which system am I looking at?

Suppose you boot generation A and install B for the next boot. Until you restart, the running system should still show A’s declaration, build record, source and documentation. After a rollback, those records should follow the selected system again.

| Question | Where to look |
| --- | --- |
| What did the author choose? | The composition declaration |
| Which sources, providers, tools and options did the build select? | The resolved build record |
| Which files did that build produce? | The release manifest |
| Which services are available to me now? | The current scope and authorized live queries |

The proposed design gives inspection tools a read-only directory for the running generation. Reading a declaration never evaluates it. An offline copy explains the build even if a service has stopped. It cannot tell you whether that service is running now.

## How a system generation travels

The design uses one uncompressed chert directory format for applications and systems. Opening either directory for inspection runs no code.

| Question | Gem | Native system generation |
| --- | --- | --- |
| What starts? | One application with granted resources | A matched kernel and resolved system plan |
| Who chooses it? | The caller under launch policy | The machine owner under boot policy |
| What changes on update? | The selected application copy | The candidate for the next boot |

A generation includes the declaration, resolved build record, boot inputs, providers, source and matching qdoc. User documents, installed app choices, permissions and the next-boot selection remain outside it. A bundled gem can supply an initial application without owning the user’s installed copy.

For example, changing the default desktop produces a new candidate. You can inspect it while the old desktop is running. If the new session cannot start, the machine should return to the previous kernel and generation together. Any documents saved during the trial stay on the user volume.

The QEMU preview currently starts a Multiboot kernel and separate modules. The generation format and trial boot procedure are design targets.

## What survives composition?

A provider supplies an interface. Its composition describes what it needs and what it supplies. Once those choices are made, the implementation only needs to keep the information it uses.

| Provider | What remains at runtime |
| --- | --- |
| Console output | An authorized binding and the host's output function |
| Open document | A reference to the bytes and a read position |
| Stream | A shared buffer, positions and the state of both ends |

For example, a program can open the same document twice. Each open needs its own position. Both can share the same bytes. Neither needs a copy of the plan that selected the document. The resource owner checks the handle when the program reads.

## What must stay compatible?

Imagine replacing the storage driver while keeping the same gem and its saved documents. Three different things have to work.

| What stays in place? | What must still work? |
| --- | --- |
| The compiled gem | The host must supply the launch layout and document operations the binary expects. |
| The saved documents | Chert must read the existing volume format or provide a migration path. |
| The chert source code | A replacement storage backend can implement the same Rust `Disk` trait and be compiled with chert. |

The gem can depend on how a read behaves, including what happens when access is denied. It has no reason to depend on the size of a disk cache. Changing that cache requires no application interface revision.

## One application

[document.gem's imports](../../tests/gems/document.imports) describe two roles.

```text
input document 1 read optional
display terminal 1 write required
```

Each line gives a local name, interface, revision, operation and requirement. The [host plan](../../compositions/document.plan) supplies these bindings.

```text
display console
input 1
```

Here 1 selects the first document that the host supplied. Reversing the lines changes the assigned handles. Removing the input line leaves the gem with a terminal alone, even when documents are available to the host. The test modifier `once` limits an input to one byte and then reports provider loss.

Both hosts take the same ordered parts. For one launch, supply the plan first, then the gem and any documents. The preview runner's earlier implicit document argument has been retired. From the quartz repository after building, run this native example.

```text
qemu-system-x86_64 -machine q35 -cpu max -display none -nodefaults -no-reboot -debugcon stdio -device isa-debug-exit,iobase=0xf4,iosize=1 -kernel target/proof/kernel.boot -initrd compositions/document.plan,target/proof/document.gem,README.md
```

The QEMU debug exit device reports guest success as host status 1. The test harness checks the exact output as well.

## Starting a child

A parent can decide when to run a gem. The host decides which executable it can start. The parent declares a role in its imports.

```text
run program 1 execute required
```

The host supplies `run program 1` in its plan. Here 1 selects the first supplied input as an executable. The host checks the image before starting the parent. An ordinary readable document gives no launch authority.

Suppose the parent has a document at handle 3 and a terminal at handle 2. It can give the child those resources under the names the child expects.

```rust
let program = env.lookup(b"run").unwrap().handle;
let child = env.spawn(program, "mode 3\nout 2");
if child > 0 {
    let status = env.wait(child as u32);
    // Handle the child's result here.
}
```

Each line maps a child role to a parent handle. These numbers are local to this example. Look up the parent's bindings when the host plan can vary. The child receives fresh handles and private memory. The same import checks apply at every launch. The host rejects missing required roles, duplicate roles, mismatched rights and references outside the parent scope.

| Parent resource | What the child receives |
| --- | --- |
| Regular input document | An independent cursor starting at the parent's current position |
| Monotonic clock | A clock for the child's launch |
| Uncaptured console | Permission to write to that console |
| Program | Authority to launch that executable and explicitly delegate it again |
| Shared region | Read access or the same edit access held by the parent |
| Stream endpoint | Exclusive ownership of that end, including unread bytes |
| Anything else | No delegation in this version |

Document, program, clock and console grants leave the parent's handle intact. Stream endpoints move. A successful spawn invalidates the parent's copy of each delegated endpoint. A rejected spawn leaves all endpoints in place. Each endpoint has a single owner, so two child roles cannot receive the same endpoint. One-shot inputs, captured output, writable drafts, directories and devices stay with the parent. The grant list fits in 255 bytes.

### Process trees

A row has up to four initial jobs and a shared pool of four additional slots for descendants. A parent may use all four or share them with siblings and grandchildren. When the pool is full, spawn returns `FULL`. A child can launch a program only if the parent explicitly passed a program grant.

- `spawn` returns a positive ID. Only the caller can use it. IDs remain unique for the row even after slot reuse.
- `wait(id)` waits for the direct child and its descendants. It returns the direct child's numeric status and frees the branch's slots. An old ID or another parent's ID returns `GONE`.
- `terminate(id)` stops the live members of that branch and closes their stream ends. It returns zero if it stopped anything. Call `wait` to collect the result. A stopped child reports `TERMINATED` (29). A child that had already finished keeps its original status.

A parent's exit or fault closes its own endpoints. Its descendants can finish independently. The session waits for every remaining process before advancing to the next row. Uncollected child results do not change the parent's status.

### Passing a stream

The host can give a parent both ends of a link. Suppose handle 5 is a reader and handle 6 is a writer for a second link. The parent can start a relay with `env.spawn(relay, "in 5\nout 6")`. It can keep the other ends or pass them to another child. Drain the output before waiting if the child could fill the buffer.

Run `cargo run --offline -- demo` to exercise [private child memory](../../tests/gems/parent.rs) and [a process tree](../../tests/gems/tree.rs). The second example sends 12 KiB through two 4 KiB links, terminates a branch and checks that the relay drains and exits normally.

## More than one application

The [demo session](../../compositions/demo.session) reads as follows.

```text
QSESSION 1
1 2 3 4 |
5 6 previous
```

Number the parts after the session file starting at 1. Within a row the first number chooses an executable and the second chooses its plan. Remaining entries select the documents that plan can reference.

| Row | Executable | Plan | Input |
| --- | --- | --- | --- |
| First | 1, join.gem | 2, join.plan | Parts 3 and 4 |
| Second | 5, document.gem | 6, document.plan | The first row's output |

The host validates every row before starting the first. A trailing pipe captures up to 4096 bytes of terminal output. Only the immediate successor can bind that transcript as a read-only document using `previous`. Each row gets a fresh scope. The consumer has no handles for the original inputs.

Rows run in sequence. A transcript connects two single-guest rows. The producer must finish successfully before the consumer starts. If the producer fails or overflows the buffer, the host discards the partial result and skips dependent rows. Independent rows can still run. The session returns the first failure.

## A live stream

The [count session](../../compositions/count.session) puts two guests in one row.

```text
QSESSION 1
1 2 3 & 4 5
```

| Guest | Plan | What it can access |
| --- | --- | --- |
| 1, cat | 2, [producer](../../compositions/producer.plan) | Read document 3 and write link 1 |
| 4, wc | 5, [consumer](../../compositions/consumer.plan) | Read link 1 and write the terminal |

The host matches `out link 1` with `in link 1`. Each link needs one writer and one reader. A guest with a program grant can hold both ends for delegation. A row can start with four guests and four links. The next row starts with fresh links once every guest in this one has stopped. If several fail, the first failure in declaration order wins.

A link holds 4096 bytes at a time. A full link puts the writer to sleep until the reader makes room. An empty link puts the reader to sleep until more data arrives or the writer exits. The reader drains any remaining bytes before seeing EOF. If the reader exits early, the writer gets `GONE`.

A guest can also call `seal` to close one stream end while keeping its other links open. A service handling multiple links can import `stream 1 try-read` or `stream 1 try-write`. When an operation would sleep it returns `WOULD_BLOCK` instead. A successful write can be partial.

## Sharing a network interface

Run `cargo run --offline -- network` to boot the [network session](../../compositions/network.session) in QEMU. The first guest runs Tide. The other two are separate instances of a test application.

| Plan | Sends on | Receives on | Other grants |
| --- | --- | --- | --- |
| [Tide](../../compositions/bridge.plan) | 2 and 4 | 1 and 3 | Ethernet, clock, routes |
| [Left application](../../compositions/left.plan) | 1 | 2 | Message A, terminal |
| [Right application](../../compositions/right.plan) | 3 | 4 | Message B, terminal |

Only one Ethernet grant is allowed per row. The launcher supplies a routes document with one six-byte record per stream pair in left-to-right order. Each record contains four IPv4 octets and a nonzero TCP port in network byte order. Omit both right bindings for one client. Only Tide can read the routes. Applications exchange ordinary bytes and cannot redirect a connection.

Each pair gets one outgoing TCP connection. Tide holds up to 2,920 bytes in each direction. The [transmit queue](../../userspace/tide/transmit.rs) keeps sent bytes until the peer acknowledges them. A partial acknowledgement frees just that prefix. Tide can send more data while earlier bytes are in flight, within the peer’s advertised window. If the window closes, Tide probes with one byte every 500 ms. Four seconds without acknowledgement progress ends a pending send. Queuing more bytes cannot postpone that deadline.

The receive queue holds in-order bytes. ACKs advertise the remaining space. A full buffer advertises zero until the reader makes room. When a full segment fits again, Tide sends a window update. Retransmissions contribute only missing bytes. A gap gets a repeat ACK and the sender must resend the missing data. Connection setup times out after four seconds. Idle time alone leaves an established connection open. Finish reading replies before closing the send stream. Closing it ends the whole connection. Clients see EOF on disconnect or timeout and must check for incomplete replies.

### Opening multiple connections

For a game with a lobby and a match on the same server, the launcher can grant one route. The game can keep slot 0 connected to the lobby while it closes and reopens slot 1 between matches. A second application gets its own slots 0 and 1. Both use the existing pair of streams per application.

The launcher selects this protocol with a routes document beginning with `QNET`, followed by an eight-byte big-endian Unix timestamp in seconds at guest boot. Append one record per application in plan order. Each record has the same six address bytes as above plus a 254-byte field containing a NUL-terminated DNS name padded with zeroes. An all-zero name selects plain TCP. A name requires TLS with that identity at the supplied IPv4 address. The launcher supplies trusted time. For a named grant, an all-zero address tells Tide to resolve the name. A fixed address bypasses DNS and still requires certificate verification. The QEMU preview maps `localhost` to the host gateway.

### Changing destinations

Use `QNG1` in place of `QNET` with the same timestamp. For each application, write a one-byte count followed by zero to 255 records in the format above. Grant numbers start at zero and belong to that application. For example, a game could receive a lobby at grant 0 and a match server at grant 1. Any socket in the same scope can use either grant. Tide reads one record at a time.

For more than 255 destinations use `QNG2`. It widens the count and the grant number in control updates to four unsigned big-endian bytes. Records stay 260 bytes. All three plan formats use the same application protocol.

A trusted launcher can bind the optional `grants` input to a separate stream. In QNET and QNG1 each update contains an application index (one byte), a grant number (one byte) and a 260-byte record. An all-zero record revokes that grant. Tide applies only complete records. A changed grant closes its existing sockets. Other sockets continue running. Revocation cannot recall bytes already delivered. Keep this input private to the authority that chooses destinations.

OPEN and RESOLVE accept a one-byte or four-byte big-endian grant number as payload. Omitting it selects grant 0. Tide checks the grant before consulting DNS. A lookup in progress returns BUSY. Retry the same operation or use the other connection.

Use the [Rust client](../../userspace/tide/client.rs) with blocking stream ends. The first byte carries an operation on request and a status on reply. Its high bit selects a four-byte socket ID when set and a one-byte ID otherwise. A two-byte payload length and 256 bytes of padded data follow the ID. All integers are big-endian. The reply echoes the width and ID. Existing 260-byte messages still work. Wide messages take 263 bytes. Keep one caller per pair.

| Operation | Result |
| --- | --- |
| OPEN (1) | Start connecting in a vacant slot. Success means the request was accepted. |
| WRITE (2) | Queue 1 to 256 bytes. BUSY accepts nothing. Success means local acceptance. TLS authenticates before accepting plaintext. |
| READ (3) | Return up to 256 bytes. Reads can be short. |
| CLOSE (4) | Retry on BUSY until pending writes drain. Release the slot on success. |
| RESOLVE (5) | Return the four IPv4 octets of the selected grant without opening a socket. |

Status 0 means success. BUSY (1) allows work on another slot before retrying. CLOSED (2) means the slot is closed. INVALID (3) rejects a bad request. FAILED (4) reports connection or provider failure. Opening again uses a fresh local port. Tide rotates through four TCP port ranges of 8,192 ports each. Each application gets a range. The repository workers share the third and DNS uses the fourth for TCP fallback. Live ports stay reserved. After close, Tide waits at least two minutes before reusing a port. An application gets BUSY if all its ports are live or cooling down.

An established socket can stay idle until its owner closes it, the peer disconnects or the session ends. Connection attempts and unacknowledged writes still time out after four seconds. TLS handshakes have a 15-second deadline. Repository requests retain their own deadlines.

Socket and grant IDs range from 0 to 4,294,967,295. Tide searches live entries by ID, so large numbers cost no extra storage. Each application has a private 288 KiB pool. Live grants, TCP state and optional TLS engines draw from it in 512-byte units. Capacity depends on the mix of plain and encrypted connections. If there is insufficient contiguous space, OPEN returns FAILED. Closing a socket releases its storage. If a control update runs out of space, Tide closes only the affected client. Malformed control data stops the service.

The optional [BearSSL build](gems.md#native-dns-and-https) shares trust anchors across connections. Each slot has its own handshake, record buffers and certificate verifier. The x86-64 preview requires RDRAND for fresh entropy. Missing support fails the TLS open. No plaintext fallback is attempted. [Repository downloads](gems.md#native-dns-and-https) use the same connection, DNS and TLS code through a trusted serial adapter.

### Repository traffic alongside applications

The [mixed session](../../compositions/mixed.session) starts Tide and two independent applications in one guest. A single receive loop delivers each frame to the resolver, the repository workers and both clients. Tide alone holds the NIC and the trusted repository stream. The explicit `serial-console` binding pairs serial input with console output for a `try-duplex` import. Plain `serial` stays read-only. All eight launch bindings are in use, so this plan uses launch-time grants. The bridge runs until its owner closes the session or a failure ends it. A long transfer can keep using the same guest.

The network proof holds two HTTP replies until both apps have exchanged bytes on six sockets each with 300 grants per application. It then delivers the HTTP responses in reverse order. For a longer run, use `QUARTZ_DOWNLOAD_SECONDS=85 cargo run --offline -- network`. Each second, both apps must answer an echo before either server sends another 1 KiB. Tide checks each body against its expected SHA-256, and the host compares every byte. Values from 65 to 255 also exercise 1,025 chunked replies on a separate keep-alive connection. See [native repository setup](gems.md#native-dns-and-https) for the installation option.

The [test applications](../../tests/gems/channels.rs) leave a TCP socket idle for 18 guest seconds while opening and closing 32 others, then exchange data over the original connection. A separate unit test advances a simulated clock through eight complete port rotations while one port remains active. To include the TLS checks, set `QUARTZ_TEST_TLS_PORT` to a loopback TLS echo server port before running `cargo run --offline -- network`. Its certificate must cover `localhost` and chain to the configured test CA. The TLS test uses twelve sockets and checks 256-byte messages before and after an idle interval. Set `QUARTZ_TLS_IDLE_SECONDS=125` for a longer run (18 to 255 guest seconds). The next test deliberately supplies a different name for one client. The final TLS check supplies a verification time before the certificate became valid.

### Measuring sustained downloads

Run `cargo run --offline -- network` for the upload check. Two applications each write 256 KiB and close their sockets. One host reader pauses for 150 ms. Both readers check every byte and require EOF at the exact length. To repeat over TLS, configure the relay and trust bundle below, set `QUARTZ_BENCH_TLS=32468,32469` and leave `QUARTZ_BENCH_MIB` unset.

Run `QUARTZ_BENCH_MIB=16 cargo run --offline -- network` for two simultaneous loopback HTTP downloads of 16 MiB each. Choose 1 to 64 MiB per lane. The benchmark splits each body into 64 blocks. Both apps must answer an echo between blocks. Only these test apps receive a monotonic clock to bound their waits.

For repeatable comparisons, keep the guest CPU model and application workload fixed. The QEMU preview uses `-cpu max`. Virtual CPU features affect TLS throughput. These loopback results measure the guest, emulated devices and relay together.

For HTTPS, start a loopback TLS relay with a certificate for `localhost` in one terminal. The example uses Ncat at `/usr/bin/ncat`.

```text
ncat -l 127.0.0.1 32469 -k --ssl --ssl-cert leaf.pem --ssl-key leaf.key -e '/usr/bin/ncat 127.0.0.1 32468'
```

In another terminal set [the BearSSL archive and CA bundle](gems.md#native-dns-and-https) to absolute paths. Use the test CA that issued the relay certificate. Run the following command with the local origin port first and the TLS listener second.

```text
QUARTZ_BENCH_MIB=64 QUARTZ_BENCH_TLS=32468,32469 cargo run --offline -- network
```

Add `QUARTZ_BENCH_STALL=1` with `QUARTZ_BENCH_MIB=16` to test backpressure. The host pauses on the fourth frame, waits 150 ms for the pipe to fill, then requires both apps to echo before it resumes reading. A 1.5 second guard fails the test if either app stalls. The reader pauses another 100 ms every 1,024 frames. Both downloads must still match their expected bytes. Leave it unset for throughput measurements. Repeat the same workload on an otherwise idle machine and compare median rates.

Timing starts with the first response headers and ends when both workers have received the verified bodies. The combined rate includes app exchanges, guest TLS processing, SHA-256 and output to the host. Fixture generation, connection setup and the final host byte comparison fall outside the timer. Host memory grows with the fixture size. The guest streams both bodies through fixed buffers.

## Saving a document

A writer gets permission to replace one document. Reading its old contents requires a separate grant. The [save example](../../compositions/save.session) uses these parts.

```text
QSESSION 1
document 3
4 5 current
1 2 6
4 5 current
```

Part 3 supplies the initial bytes. The first reader gets those bytes as `current`. The writer gets part 6 as its source. Its [plan](../../compositions/save.plan) binds the write-only import `target document 1 write required` to `target replace`. The last reader gets the new snapshot. Asking for part 3 by number always selects the original.

The host allows one replaceable document per session and one writer per row. With launch ABI revision 4, the writer appends to a private draft using `write` and calls `seal` when finished. Sealing an empty draft produces an empty document. The draft accepts up to 8192 bytes. Overflow invalidates the whole draft. Writes after sealing return `GONE`.

The host publishes at the row boundary after a successful writer exit. Readers in the same row keep their previous snapshot. A fault, timeout or nonzero writer exit discards even a sealed draft. Exiting without sealing cancels the edit. A separate guest's failure does not undo a successful writer's save.

## Directory grants

The host selects one tree with `directory disk` on native quartz or the Linux runner with `--volume IMAGE` or `directory 5` for a serialized tree in part 5. The storage selector occupies the line after `QSESSION 1`. A guest cannot select that part as a raw document or use `current` or `replace` to bypass its grant.

| Import | Host plan | Access |
| --- | --- | --- |
| `root directory 1 read required` | `root view Projects` | List and open descendants of Projects |
| `writer directory 1 edit required` | `writer edit Projects` | Read and stage one change below Projects |

The host uses `/` for the tree root. Other plan roots are existing paths without spaces. A guest only supplies relative paths. Names are case-sensitive UTF-8. Empty components, control characters, backslashes, `.` and `..` are invalid. A stored path including its prefix can occupy up to 255 bytes. There are no links.

Use `Launch::read` on a directory handle to receive one immediate name per call. A trailing slash marks a directory. Zero means the listing is complete. Use `Launch::resolve` for operations below that handle.

| Operation | Result |
| --- | --- |
| OPEN | Read handle for an existing file |
| LIST | Read-only directory handle. An empty path opens a fresh listing of the grant itself. |
| CREATE | Write handle for a new or replacement file. Call seal when finished. |
| MKDIR | Stage an empty directory |
| REMOVE | Stage removal of a file or empty directory |
| MOVE | Stage a file or directory move with `Launch::move_entry(dir, from, to)` |
| REMOVE_TREE | Stage removal of a directory and all its descendants |

A move takes two complete relative paths under the same editable handle. The wire request contains byte 6, the source path, one zero byte and the destination path. Each path must fit the 255-byte limit after applying the scope prefix. The destination parent must exist. Moving onto an existing entry, including the source itself, or into a descendant returns CONFLICT. An overlong rewritten descendant returns FULL. Both leave the tree unchanged.

REMOVE_TREE takes byte 7 and one relative path. It rejects a regular file or the scope root. Use REMOVE for individual files. Removing a tree releases its blocks for reuse after publication. It does not securely erase their bytes.

On indexed volumes both operations publish one new directory index. A move preserves block references and the order of descendants. Renamed entries follow their destination parent. Only legacy volumes reread all reachable data to compute a revision checksum.

Initial bindings and opened handles share eight slots. Send `RELEASE` (9) on
a derived read handle to return its slot. Later opens may reuse its number.
Initial grants and draft writers cannot be released this way.

`Launch::seek(handle, offset, origin)` uses `SEEK` (8), a one-byte origin and
a signed little-endian 64-bit offset. Origins 0, 1 and 2 count from the
start, current cursor and end. Success returns the absolute byte position.
A negative result leaves the cursor unchanged. Only ordinary readable
documents and chert files support seeking. A child delegated a partially
consumed document sees the remaining suffix as its entire snapshot.

Each row permits one editor and one mutation. Successful exit publishes a complete revision. Concurrent readers see the previous snapshot. A failed guest leaves the previous revision intact.

After building the preview, the Linux runner can mount a serialized tree from an ordinary file. An empty file represents an empty root. This example uses part 5 as both the initial snapshot and the host publication destination.

```text
target/proof/runner --publish tree.bin folder.session target/proof/folder.gem folder.plan request.bin input.txt tree.bin
```

For this example, put these three lines in `folder.session`.

```text
QSESSION 1
directory 5
1 2 3 4
```

Put the following in `folder.plan`. For a write, `request.bin` contains byte 2 followed by the UTF-8 destination path without a newline. The input bytes come from `input.txt`.

```text
writer edit /
request 1
input 2
display console
```

A hosted snapshot contains a sequence of records in parent-first order. Each has a kind byte, a one-byte path length, a little-endian content length, a full path and inline bytes. Directories (kind 1) and legacy files (kind 0) use a two-byte length. New files (kind 2) use four bytes. Directories have zero content length. Inline sessions still buffer snapshots. Native inline edits have an 8 KiB draft limit.

Mounted tree-v2 volumes stream document data through four 512-byte cache slots on both hosts. Mount checks the full reachable payload, so larger trees still take longer to verify. A writer buffers one partial sector and reuses unchanged blocks. Changed sectors can reach free space before the application exits. Only a sealed edit followed by successful completion can publish a new root. After a failure the old root still selects the previous data.

### Large writable volumes

Create a fresh sparse image with `cargo run --offline -- fs init-large storage.img`. The tree-v4 format keeps the two alternating indexes, 512-byte transfers and four-sector cache of tree-v2. Its indexed file records use kind 3 with a four-byte length. Each two-byte allocation number covers 512 sectors (256 KiB). Folders still use kind 1. Portable archives keep the ordinary inline format.

There are 7,168 clusters after the 35 metadata sectors. Up to 3,584 clusters (896 MiB) can be live. The rest allow copy-on-write replacement. Each nonempty file consumes at least one cluster. Only sectors containing file data have to be written. A replacement allocates fresh clusters. A large image needs about 1.75 GiB of logical space and can grow to that physical size. After the payload, one checksum sector covers each group of 128 data sectors. Two interleaved index copies follow, starting with 128 KiB per revision. Growing the offline image by 1,024 bytes adds 512 bytes per revision without relocating existing pages. Allow memory for both the index and edit buffers. Keep backups before moving images between hosts.

Mount checks the header, index CRC and allocation map. It can fall back to the other valid root. Publication flushes new sectors, checksums and index before committing the header. Neither operation scans file contents. Each uncached read checks the whole 512-byte sector against its CRC32. A mismatch fails the read without silently switching revisions. CRC detects accidental damage and provides no publisher authentication.

Older tree images retain their original 8 KiB indexes and eager verification. To migrate, export the old profile and import it into a fresh image.

The proof CLI accepts up to 64 MiB per large-volume write with a short VM timeout. For larger initial loads, pack a directory using `runner gem pack DIR tree.chert` and use `runner profile import tree.chert NEW.img`. This copies the ordinary directory into a fresh writable image without loading the whole tree into memory. See [profiles](profiles.md#try-a-profile).

### Chert tree volumes

Run `cargo run --offline -- fs init projects.img` to create a 7,203-sector tree image. Both hosts use the same chert allocator and validation code. Native quartz issues requests through VirtIO. The Linux broker opens a regular image file with an exclusive advisory lock. Use one host at a time. On Linux use `runner --volume projects.img SESSION PART ...` with `directory disk` in the session, omitting the serialized snapshot part.

| 512-byte sectors | Purpose |
| --- | --- |
| 0 | Format marker |
| 1 and 2 through 17 | Even revision header and index |
| 18 and 19 through 34 | Odd revision header and index |
| 35 through 7202 | File data |

The index stores a checksum of the logical snapshot, followed by the record headers and paths. Each file has an ordered list of two-byte block numbers in place of inline contents. The index must fit in 8 KiB. A revision can use 3,584 of the 7,168 payload blocks, up to 1.75 MiB. Empty files take no blocks. Each nonempty file rounds up independently to the next 512 bytes.

Chert marks every block in the current index as occupied. An unchanged sector at the same file path and offset keeps its number. Changed bytes go to free sectors. Half the pool stays available so even a full rewrite can finish without touching the mounted revision. Deleted blocks become reusable on the next edit. There is no separate free list to recover.

Chert writes the payload and inactive index, flushes both, then writes and flushes the new header. Mount tries the newest header first. It checks the index checksum, block bounds and uniqueness, then streams the payload through a checksum before returning the index. Corruption permits fallback. A device read error stops the mount. The two revisions can share unchanged blocks, so corruption of a shared block can invalidate both. Keep backups separately.

The older 35-sector inline format remains readable. Upgrade a 547-sector indexed image before mounting it with the new launcher. Run `cargo run --offline -- fs upgrade old.img new.img` to copy the latest valid tree into a fresh volume. The tool verifies the new tree before writing a new file. It leaves the source unchanged.

### Inspect a gem on disk

Use a fresh image and a local packed file. The guest lists the contents under a read-only directory grant without executing the application.

```sh
cargo run --offline -- fs init apps.img
cargo run --offline -- fs write apps.img Example.gem Example.gem
cargo run --offline -- fs contents apps.img Example.gem
```

The directory scanner seeks past file bodies. Mount still verifies all allocated sectors. Inspection and single-app launch can handle archives larger than the launch buffer as long as the requested launch data fits. The CLI and package manager still buffer their inputs.

### Native disk storage

The separate `storage` demo still uses a 35-sector single-document image. Its session uses `document disk` instead of `document 3`. The same `current` and `replace` bindings apply. Only the host selects the disk. This format retains its 8192-byte document limit.

The existing Multiboot loader boots the kernel separately. The Q35 preview expects one modern VirtIO block function on PCI bus zero with writable media and flush support. Depth drives one request at a time. Lattice polls with a bounded spin count. This trusted driver runs inside the kernel and assumes coherent, identity-mapped DMA.

A failed storage operation stops publication and the VM. If the final flush fails, the next mount determines which complete revision survived. The tests inject device errors at a payload sector and the header, and simulate interruptions at each write and flush. They do not establish behavior under power loss on real hardware.

The image contains plaintext. Old bytes can remain in unused sectors after replacement. There is no partition handling or secure erase yet.

### Linux file output

By default both hosts keep changes in memory. After running the demo, try this from the quartz checkout with the Linux framework available.

```text
target/proof/runner --publish target/proof/saved.txt compositions/save.session target/proof/save.gem compositions/save.plan target/proof/old.txt target/proof/relay.gem compositions/show.plan target/proof/new.txt
target/proof/runner compositions/show.plan target/proof/relay.gem target/proof/saved.txt
```

The first command replaces the named output file if present. The second opens it in a fresh process and prints “After save”. Only the broker receives the output path. Choose a trusted directory. The broker writes a private temporary file beside the destination, syncs it and renames it over the old file. Existing file permissions and metadata are not copied. A directory sync failure after rename produces a warning because the new name is already visible. A host crash can leave a temporary file. Separate runners do not coordinate simultaneous edits.

## Results

| Preview status | Meaning |
| --- | --- |
| 0 | Success |
| 20 | Invalid image, plan or session |
| 21 | Guest fault |
| 22 | Guest time limit |
| 23 | Capture overflow |
| 24 | Every remaining guest is blocked |
| 25 | Insufficient native guest memory for the row |
| 26 | Replacement exceeded the draft limit |
| 27 | Host could not confirm publication |
| 28 | Native disk unavailable or invalid |

A gem can also supply its own exit code. These numbers are test conventions. They do not authenticate the reason for an exit.

## Where the checks happen

The shared composition code matches at most eight imports per gem. It rejects duplicate roles, unknown interfaces, incompatible rights and missing required resources. The guest receives a copy of the binding descriptions and a C-layout function table. Each provider checks its own records on every operation. Reads and writes transfer up to 4096 bytes per call.

## What each launch owns

Two instances of the same gem can share the same executable file. Each gets its own writable globals, zeroed storage, stack and bindings. A later launch starts fresh even if the last one crashed. To keep data across launches, publish it through a writable document.

A Rust gem can opt into a private heap. This example reserves 128 KiB of usable storage in 2,048 blocks of 64 bytes.

```rust
extern crate alloc;

#[global_allocator]
static HEAP: libquartz::Heap<2048> = libquartz::Heap::EMPTY;
```

The heap uses the first contiguous run of free blocks that meets the requested alignment. Dropping a vector releases its blocks. Use `try_reserve_exact` to handle exhaustion. The heap, bookkeeping and alignment count toward the image limit. This allocator has a fixed capacity. See [the memory gem](../../tests/gems/memory.rs) for an example that reads a document directly into a vector.

### Growing private memory

`env.grow(n)` appends n zeroed 4 KiB pages and returns the first new address. Earlier addresses stay valid. The preview allows up to 65,536 pages (256 MiB) per process in addition to the image and stack. Zero pages returns `INVALID`. A request beyond capacity returns `FULL` and leaves the previous allocation intact. Pages are writable and non-executable. Ordinary reads and writes can use private pages as buffers.

For a Rust app with large buffers, choose the page allocator and initialize it at entry before allocating.

```rust
#[global_allocator]
static HEAP: libquartz::GrowingHeap = libquartz::GrowingHeap::EMPTY;

// Inside start, using the host-supplied launch table.
unsafe { HEAP.start(env) }
```

Give the allocator exclusive use of growth. It rounds each allocation up to whole pages, reuses freed ranges and keeps committed pages until exit. The fixed heap is more economical for tiny objects. See [the growing vector example](../../tests/gems/growing.rs).

### Sharing memory

A row can share one 64 KiB region. Each participating process declares one role such as `buffer shared 1 edit required` or `buffer shared 1 read required`. The host binds it with `buffer shared`. A child receives access only through an explicit grant. A writer can delegate read access. A reader cannot grant writes.

`env.shared(b"buffer")` returns the local address. Use atomic operations or an agreed synchronization protocol. Store offsets inside the region and keep process-private pointers out of it. Copy data into a private buffer before using it for host I/O. A region lasts for one row and starts zeroed. A child may close without erasing data that another process still reads. See [the shared counter example](../../tests/gems/arena.rs).

The session records an exit code, fault, timeout, deadlock, memory refusal or host failure. Finishing closes the job's streams once so peers can observe closure. Only a successful exit can publish a sealed draft. The command line reduces these outcomes to the numeric codes above.

## Executable format

The x86-64 loader accepts quartz executables. The first eight bytes are `QGEM`, a version byte and `x64`. Version 2 stores three little-endian u32 byte counts for UTF-8 imports, code and ELF64 relative relocations. Version 3 adds two counts for initialized data and total writable storage. The payload order is imports, code, initialized data, then relocations. Stateless gems still use version 2.

In memory, writable data starts at the next 4 KiB boundary after code. The loader zeroes the remaining storage, checks each relative fixup against the two regions and applies it before execution. Code including padding plus writable storage may occupy up to 64 MiB. The stack is separate.

Version 4 adds private dynamic linking. The header contains the imports length and module count as little-endian u32 values, then the imports and up to eight modules. A `QMOD` record starts with six u32 lengths for code, initialized state, total writable space, ELF64 RELA, dynamic symbols and symbol strings. Its payload follows that order, omitting the zero-filled portion of writable space. The first module starts at offset zero. Each module has separate page-aligned code and writable state. The combined image including padding fits in 64 MiB. The stored executable still has a separate byte limit, so zero-filled data does not enlarge downloads.

The loader accepts `R_X86_64_RELATIVE` within a module and zero-addend `R_X86_64_GLOB_DAT` and `R_X86_64_64` across modules. It resolves function and data references against strong definitions in the snapshot. Missing or ambiguous references reject the image before execution. The preview limits a package to 4096 symbol entries, 127 bytes per symbol name and 16,384 relocations. The stored size limit is 4 MiB plus space for the relocation budget, 1 KiB of imports and a 20-byte header. There is no host library search, lazy binding or general ELF import.

A directory gem can store a `QLINK 1` list in `main`. Each following line names a file under `assets/lib/` relative to `assets/`. The first file includes the QGEM header. The loader concatenates the listed bytes in order. The same bytes can also travel as a standalone executable. See [the C example](gems.md#try-a-private-library).

## Host enforcement

Both hosts make code executable and read-only. Writable state and the stack are non-executable.

A guest can import `time clock 1 read required` and bind it with `time monotonic`. Each read takes exactly eight bytes and returns an unsigned little-endian millisecond count. Compare readings from the same launch. Native quartz counts 10 ms timer interrupts. The Linux framework measures elapsed time from the start of its broker exchange. Neither value gives the calendar date needed to check certificate validity.

On native quartz, prism and the Depth enter long mode. lattice checks that the row fits in memory before starting it. Each guest gets its own page tables, executable read-only code and a non-executable stack with a guard page (384 KiB normally, 896 KiB for the Ethernet service including its two private pools). A single CPU rotates among runnable guests on timer interrupts and when a guest blocks. Empty Ethernet and blocking serial reads yield until input arrives or the next timer tick. A serial `try-read` returns `WOULD_BLOCK` immediately. When the bridge parks waiting for Ethernet, incoming serial bytes can also wake it. If all runnable work is waiting for devices, the CPU sleeps with the corresponding interrupts enabled. The kernel checks buffer ranges, catches user faults and allows 200 timer ticks per ordinary guest. For a guest with both serial input and Ethernet grants, sending or receiving a frame or parking for the network renews the 200-tick CPU budget. A spin without network progress or a device wait still exhausts it. Private frames and page tables return to a common pool on exit. The pool uses available RAM between 8 MiB and 1 GiB. Image loading and heap growth check capacity before mapping and clear pages before user access. Boot modules provide snapshots. A disk session can also open a persistent document or a chert tree.

On Linux, the broker snapshots the supplied parts and starts a filtered worker process per guest. The broker polls a private socket per worker and retries blocked requests as peers make progress. Only the package and binding descriptions cross the socket at startup. A seccomp filter permits reading and writing the designated descriptors and exiting. The worker has a two-second alarm. The broker checks requests against the same scope as native quartz.

The direct open test checks Linux access to a real sibling file. Native quartz rejects that unknown syscall. A separate guest attempts a supervisor-page read. A spin test checks recovery without a cooperative exit. These tests cover selected boundaries. They do not establish safety for arbitrary downloaded code.

### Launching a gem from a volume

For a single read-only launch, supply the following request as part zero of a mounted volume session.

```text
QSESSION 1
directory disk
launch Applications/Example.gem
```

Part one is a trusted binding plan. Subsequent parts are input documents numbered from one in the plan. The path is relative to the volume root. For an unmanaged folder the launcher reads `main` directly. If `current` exists, the launcher requires a valid selection and reads `<active>/main` instead. A malformed selector never falls back to another executable. It rejects traversal and nested sessions. Missing and malformed executables return status 20.

The executable gets no directory binding from this lookup. It runs from a snapshot through the ordinary image loader. Both hosts allocate a bounded launch buffer for disk sessions that request executable snapshots. Its size is the maximum executable image size. A single packed launch scans the directory headers and copies the selected executable or modules and any requested asset into that buffer. Neither host reloads an executable during a running session.

A launch can also name a regular QGEM file at any valid relative path. Each `exec` line accepts the same raw image, directory gem or single-file gem as a launch. The session snapshots each executable before the first row runs. The caller still supplies the grants.

For example, the DarkPlaces check stores the packed gem and a separate game directory on one Chert volume. Its session uses the first external part as the plan.

```text
QSESSION 1
directory disk
exec darkplaces.gem
@1 1
```

The plan grants `assets view game`, `out console` and `time monotonic` on separate lines. The engine can read game/data/quake.rc without gaining access to the rest of the volume.

```text
QSESSION 1
directory disk
exec Applications/Example.gem
exec tools/worker
@1 1 @2
```

Run this with `cargo run --offline -- fs session apps.img example.session parent.plan`. Insert `--linux` immediately after `fs` to use the Linux framework. The first gem receives host plan 1 and the worker image as its first input. A plan entry such as `run program 1` authorizes it to spawn the worker. Use `@2` at the start of a row to run the second executable directly.

The loader checks all named images before the first row runs. Up to 32 entries share the executable snapshot buffer. An invalid path, malformed image or exhausted buffer rejects the session with status 20. The host supplies binding plans separately. These ordinary launches do not check publisher signatures.

### Managed releases

A managed gem carries its own release history. This is the complete layout after an update from version 1 to version 2.

```text
Example.gem/
    current
    1/main
    2/main
```

The ordinary UTF-8 file `current` holds the active release on the first line and the previous release on the optional second line. Optional lines follow in this order, `@bundle`, `@repo ID CHANNEL`, `@pin`. Each line ends in LF. Use a release ID of up to 64 ASCII letters, digits, dots, underscores or hyphens, beginning with a letter or digit. The names `main` and `current` are reserved. Managed directory names including the suffix are limited to 175 bytes and must fit the volume's full path limits.

Install builds a hidden sibling directory and publishes it by renaming it into the application root. Update creates a fresh release directory, checks the executable against the input bytes, then atomically replaces `current`. Rollback checks the previous release, swaps the two IDs and pins the selection. Running processes keep their original image. Moving a managed directory carries its history with it.

A release ID cannot be reused. The manager never overwrites a release or deletes older releases. This protects local edits and consumes space. Inspect abandoned staging directories after interruption. Move them aside before retrying the same name. Keep the selected and rollback directories intact.

The preview accepts one QGEM executable per release, either alone for a test or within a [complete gem bundle](gems.md). It checks image structure and relocations. For signed bundles, use `--trust POLICY` for management and `run-verified` for authenticated launch. Ordinary launches and bare test executables do not verify identity. A valid signature cannot guarantee compatibility with a given plan. Supply trusted binaries and keep the launch plan separate. Use one writer per volume. The host tool orchestrates the operations through the scoped directory guest. No resident package service is required.

#### After an interruption

Check whether the final folder exists and inspect its `current` file before retrying. A failed sync may have happened after publication. For example, to inspect the selector on chert, choose a fresh output filename.

```text
cargo run --offline -- fs read apps.img Applications/Demo.gem/current inspected.txt
```

If an initial install never became visible and `Applications/.stage-Demo.gem` remains, move that hidden directory to a spare name outside Applications before retrying. For a failed update, retain both IDs named in `current`. If the new ID appears on neither line, move its directory aside before using that ID again. On a regular Linux filesystem the same checks work with a file manager and text editor. Avoid editing while a package command is in progress.

## Graphics, input and sound

The [media gem](../../tests/c/media.c) draws a moving floor, moves a crosshair with the arrow keys or mouse and sends a short test tone. It exits after about 1.2 seconds or on Escape. Use low volume. Run `cargo run --offline -- demo` to build it and test the guest without opening a window or playing sound on the host.

To try the same binary on a Linux desktop with X11 or XWayland and a PulseAudio-compatible server, run from the quartz checkout.

```sh
cd target/proof
./runner media.plan media.gem
```

For a native window in QEMU, run from that same directory.

```sh
qemu-system-x86_64 -machine q35 -cpu max -nodefaults -no-reboot \
  -kernel kernel.boot -initrd media.plan,media.gem -debugcon stdio \
  -device isa-debug-exit,iobase=0xf4,iosize=1 -device VGA \
  -audiodev pa,id=snd -device virtio-sound-pci,streams=1,audiodev=snd
```

QEMU returns status 1 when the guest exits successfully through the debug port.

The [imports](../../tests/c/media.imports) request three independent grants. A program that draws a picture needs only the display grant. The [plan](../../tests/c/media.plan) selects the providers. Each call in [quartz.h](../../userspace/c/quartz.h) uses the existing scoped read and write operations.

| Binding | Interface | Provider | Revision 1 |
| --- | --- | --- | --- |
| screen | display duplex | video | Defaults to 320 × 200 pixels, XRGB8888, top row first |
| controls | input duplex | events capture | One 8-byte event or zero bytes if idle |
| sound | audio write | playback | 480 stereo frames per write, signed little-endian 16-bit at 48 kHz |

The original write-only display and read-only input grants still work. The demo now uses duplex grants so it can read the surface size and ask for capture. The C helper sends as many whole rows per 4 KiB request as will fit. A write crossing the end of a frame fails. The next frame starts at row zero. Linux presents a completed frame. Native VGA updates as rows arrive and can tear.

Events begin with kind, key, pressed and button mask, followed by signed little-endian 16-bit X and Y deltas. Kind 1 uses physical set-1 keyboard codes with bit 7 for extended keys. Escape is 1 and the arrows are 200, 203, 205 and 208 for up, left, right and down. Kind 2 reports movement right and down as positive. Button bits 0, 1 and 2 mean left, right and middle. Kind 3 requests window close. Kind 4 signals focus loss. Linux assumes common evdev keycodes and tracks motion within the window. This is a basic physical key subset without text input.

Poll and audio return 1 for an event or accepted period and 0 for empty or busy. Retry the same audio period later on 0. Acceptance means queued. Playback can stop at process exit. Presentation returns 0 on success. All three report errors with -1.

Only one application per concurrent group may own media. The short demo uses the normal time limits. It has no compositor, mixer, GPU interface or accelerated renderer. The test checks device delivery and capability checks. Running a game requires further work.

## Interactive sessions

Use the [interactive plan](../../tests/c/interactive.plan) to run the same gem until you press Escape. From `target/proof` run `./runner interactive.plan media.gem` on Linux. For QEMU substitute `interactive.plan,media.gem` in the command above. The tone ends after 1.2 seconds. The moving floor continues.

```text
screen video 640x480 interactive
controls events capture
sound playback
time monotonic
out console
```

* **Resolution.** The host chooses the surface at launch. Width must be 320–1920 in multiples of eight. Height must be 200–1080. Use `quartz_mode` to read the width, height and interactive flag, then `quartz_frame` to submit a matching pixel buffer. The mode reply contains two little-endian 16-bit dimensions and a 32-bit flag. Omitting `interactive` keeps the normal deadline. A write-only display still takes 320 × 200 via `quartz_present`.
* **Native display.** On Q35 with `virtio-gpu-pci`, Depth presents XRGB pixels through scanout zero. Quartz renders geometry on the CPU. Only the completed frame is transferred and flushed. Standard VGA remains available on machines without this device.
* **Native 3D.** On Q35 with `virtio-gpu-gl-pci` and a GL display, Depth translates QG1 batches into VirGL commands. The client transforms vertices. Depth supplies fixed shaders, uploads textures and vertices, submits draws and flushes the scanout. The guest waits for a fence before reusing vertex storage. QEMU handles the virtual GPU through virglrenderer and the host GL driver.
* **Limits.** One display uses one fixed mode per session. The 3D path reserves 16 MiB for expanded vertices and charges textures against 256 MiB, rounding each allocation up to a power of two with a 4 KiB minimum. It accepts base textures up to 4096 × 4096 and up to two texture units with modulate, replace, add and decal modes. The guest exposes the contiguous chain of supplied mip levels, starting at level zero. The application chooses nearest or linear filtering within and between levels. A gamma table applies to the final scanout. The shared client clips against user planes and sends the resulting lines or triangles over QG1.
* **Pixel reads.** A duplex QG1 display accepts a separate four-word request `[9, attachment, offset, length]` in little-endian order. Attachment 2 contains BGRA bytes before gamma. Attachment 3 packs 24-bit depth above eight stencil bits. Byte offsets start at the upper left. Read exactly the requested length (1–4096 bytes) on the same handle. The provider reuses the snapshot until the attachment changes or a new command arrives. Reads never count as presentations. Invalid native batches or exhausted budgets stop the display session.
* **Optional GPU commands.** A host can select `screen video 1280x720 gpu` for interactive fixed-function rendering. The display accepts ordinary pixels until the client writes the three bytes `QG1` at a frame boundary. If acceleration is unavailable or the provider rejects that request the client continues with pixels. Pixel writes may cross scanlines and must contain whole pixels. In command mode the client sends batches of up to 4 KiB. A separate zero word presents a frame. Only successful presentation renews the deadline.
* **Lifetime.** Only the host plan can select interactive execution. Each completed frame renews the watchdog. Partial frames, input polls and audio writes cannot keep a stalled renderer alive. Linux counts two seconds of wall time, extended to ten seconds once per interval after 256 KiB of reads. Native quartz starts with 200 scheduled timer ticks. After a complete frame, the next budget scales with pixel count from 200 ticks at 320×200 to 6,480 at 1920×1080. An interactive job reading at least 256 KiB gets 800 additional ticks once per frame, including before its first presentation. Further reads cannot extend that deadline. A timeout returns status 22. This policy suits continuous rendering. A desktop program that sleeps between events needs a different policy.
* **Pointer.** Press C to toggle capture. The crosshair turns green while captured. A duplex input grant requires the explicit `events capture` provider. Write a single byte, 1 to capture or 0 to release, using `quartz_capture`. Linux requires a focused window and uses an X11 grab with a hidden, recentered pointer. Focus loss releases the grab. Native quartz uses relative PS/2 motion and removes edge limits during capture. QEMU controls its own host mouse grab separately.

### Separate assets and user files

Use `assets archive 1 /` to bind the first selected document as a read-only inline chert tree. The broker validates record lengths, parent paths and uniqueness within the available scratch space. It borrows file bytes from the launch snapshot. Native boot reserves those pages until the session ends. Linux reads the inputs into memory with a 768 MiB total limit.

Use `saves edit /` on a dedicated private volume. Sequential creates and replacements can share one transaction. Close each file before opening the next writer. Reads see the original snapshot until successful exit. Directory mutations still take a separate transaction. Choose a small or large image according to expected save size.

### On-demand assets

On Linux use `runner --volume saves.img --mount SESSION APP.gem PLAN base.tree`. The session selects the executable and trusted plan with `1 2` after the usual `directory disk` line. The plan can bind `assets mounted /` and `saves edit /`. The asset must be a parent-first inline chert tree. Only the headers are collected up front. The broker reads a file range from the open gem when the application requests it. Keep the gem unchanged while open. Publish replacements atomically.

Both hosts can also mount a gem stored on an indexed chert volume. This example selects a private tree and launches the gem as program 1 with an external plan in part 1.

```
QSESSION 1
directory disk
mount Applications/Example.gem
asset base.tree
@1 1
```

Grant `saves edit profiles/example` on that shared volume so the app cannot edit its own code. Create that directory first. Use `assets mounted baseoa` to expose only a subtree. The preview accepts one mounted asset per session, with signed 32-bit seek positions. Mounted archive headers share the session scratch budget. New large volumes verify payload sectors on demand.

### Launch from a read-only gem volume

Native quartz accepts a single serialized gem as a raw VirtIO volume. Pad a copy to the next 512-byte sector boundary without changing the archive length field. The external session selects the volume root and optionally one asset.

```
QSESSION 1
directory disk
launch /
asset message
```

Supply the trusted application plan separately. The loader seeks over unselected entries. The selected asset and executable must fit together in launch scratch. This mode does not mount a writable saves disk or verify a publisher signature. Use trusted inputs. The archive proof launches a document reader beyond a sparse 1 GiB entry.

For a large directory on the same read-only image, replace `asset message` with `mount base.tree` and bind `assets mounted /` in the trusted plan. The selected entry under `assets/` contains the inline directory records without the 16-byte archive header. The native loader indexes the headers and reads ranges from the guest disk on demand. The image must be padded to the next sector boundary. This mode has no writable profile.

For a Linux application with a private writable volume, use `runner --volume SAVES.img --packed SESSION APP.gem PLAN ASSET`. The caller supplies the session and plan. Only the chosen asset under `assets/` and the executable enter the launch snapshot. The session uses the ordinary disk directory form with parts 1, 2 and 3.
