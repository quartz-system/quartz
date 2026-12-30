# How a gem gets its documents

A gem names the resources it needs. The host chooses what each name means. The program can use the resulting handles without knowing a filesystem path.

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
| Anything else | No delegation in this version |

In particular, one-shot inputs, captured output, writable drafts, directories, streams, devices and program grants stay with the parent. A child cannot start grandchildren. The grant list fits in 255 bytes.

A positive spawn result belongs to this parent alone. Each parent has one child slot. The slot stays occupied until a wait consumes its result, even when the child has already exited. A second spawn returns `FULL`. Waiting again on an old ID returns `GONE`. Wait uses the same numeric exit conventions as a session. A parent can handle a child's failure and keep running.

The session waits for unfinished children even if their parent exits or faults. An uncollected child result does not replace the parent's status. The existing host time limits still apply while running a family of processes.

Run `cargo run --offline -- demo` to exercise [the parent](../../tests/gems/parent.rs) and [its child](../../tests/gems/memory.rs) on both hosts.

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

The host matches `out link 1` with `in link 1`. Each link needs one writer and one reader in different guests. A row can contain up to four guests and four links. The next row starts with fresh links once every guest in this one has stopped. If several fail, the first failure in declaration order wins.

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
| LIST | Read-only directory handle |
| CREATE | Write handle for a new or replacement file. Call seal when finished. |
| MKDIR | Stage an empty directory |
| REMOVE | Stage removal of a file or empty directory |
| MOVE | Stage a file or directory move with `Launch::move_entry(dir, from, to)` |
| REMOVE_TREE | Stage removal of a directory and all its descendants |

A move takes two complete relative paths under the same editable handle. The wire request contains byte 6, the source path, one zero byte and the destination path. Each path must fit the 255-byte limit after applying the scope prefix. The destination parent must exist. Moving onto an existing entry, including the source itself, or into a descendant returns CONFLICT. An overlong rewritten descendant returns FULL. Both leave the tree unchanged.

REMOVE_TREE takes byte 7 and one relative path. It rejects a regular file or the scope root. Use REMOVE for individual files. Removing a tree releases its blocks for reuse after publication. It does not securely erase their bytes.

On indexed volumes both operations publish one new directory index. A move preserves block references and the order of descendants. Renamed entries follow their destination parent. Computing the new revision checksum still reads the reachable data.

Initial bindings and opened handles share eight slots for the guest lifetime. Each row permits one editor and one mutation. Successful exit publishes a complete revision. Concurrent readers see the previous snapshot. A failed guest leaves the previous revision intact.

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

### Chert tree volumes

Run `cargo run --offline -- fs init projects.img` to create a 547-sector tree image. Both hosts use the same chert allocator and validation code. Native quartz issues requests through VirtIO. The Linux broker opens a regular image file with an exclusive advisory lock. Use one host at a time. On Linux use `runner --volume projects.img SESSION PART ...` with `directory disk` in the session, omitting the serialized snapshot part.

| 512-byte sectors | Purpose |
| --- | --- |
| 0 | Format marker |
| 1 and 2 through 17 | Even revision header and index |
| 18 and 19 through 34 | Odd revision header and index |
| 35 through 546 | File data |

The index stores a checksum of the logical snapshot, followed by the record headers and paths. Each file has an ordered list of two-byte block numbers in place of inline contents. The index must fit in 8 KiB. A revision can use 256 of the 512 payload blocks, up to 128 KiB. Empty files take no blocks. Each nonempty file rounds up independently to the next 512 bytes.

Chert marks every block in the current index as occupied. An unchanged sector at the same file path and offset keeps its number. Changed bytes go to free sectors. Half the pool stays available so even a full rewrite can finish without touching the mounted revision. Deleted blocks become reusable on the next edit. There is no separate free list to recover.

Chert writes the payload and inactive index, flushes both, then writes and flushes the new header. Mount tries the newest header first. It checks the index checksum, block bounds and uniqueness, then reconstructs and validates the snapshot before returning it. Corruption permits fallback. A device read error stops the mount. The two revisions can share unchanged blocks, so corruption of a shared block can invalidate both. Keep backups separately.

The older 35-sector tree format remains readable with its inline storage limit. Run `cargo run --offline -- fs upgrade old.img new.img` to copy the latest valid tree into a fresh volume. The tool verifies the new tree before writing a new file. It leaves the source unchanged.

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

The heap uses the first contiguous run of free blocks that meets the requested alignment. Dropping a vector releases its blocks. Use `try_reserve_exact` to handle exhaustion. The heap, bookkeeping and alignment count toward the image limit. There is no automatic growth. See [the memory gem](../../tests/gems/memory.rs) for an example that reads a document directly into a vector.

The session records an exit code, fault, timeout, deadlock, memory refusal or host failure. Finishing closes the job's streams once so peers can observe closure. Only a successful exit can publish a sealed draft. The command line reduces these outcomes to the numeric codes above.

## Executable format

The x86-64 loader accepts quartz executables. The first eight bytes are `QGEM`, a version byte and `x64`. Version 2 stores three little-endian u32 byte counts for UTF-8 imports, code and ELF64 relative relocations. Version 3 adds two counts for initialized data and total writable storage. The payload order is imports, code, initialized data, then relocations. Stateless gems still use version 2.

In memory, writable data starts at the next 4 KiB boundary after code. The loader zeroes the remaining storage, checks each relative fixup against the two regions and applies it before execution. Code including padding plus writable storage may occupy up to 1 MiB. The stack is separate. There is no external symbol resolution.

## Host enforcement

Both hosts make code executable and read-only. Writable state and the stack are non-executable.

A guest can import `time clock 1 read required` and bind it with `time monotonic`. Each read takes exactly eight bytes and returns an unsigned little-endian millisecond count. Compare readings from the same launch. Native quartz counts 10 ms timer interrupts. The Linux framework measures elapsed time from the start of its broker exchange. Neither value gives the calendar date needed to check certificate validity.

On native quartz, prism and the Depth enter long mode. lattice checks that the row fits in memory before starting it. Each guest gets its own page tables, executable read-only code and a non-executable stack with a guard page (64 KiB normally, 896 KiB for the Ethernet service including its two private pools). A single CPU rotates among runnable guests on timer interrupts and when a guest blocks. Empty Ethernet and blocking serial reads yield until input arrives or the next timer tick. A serial `try-read` returns `WOULD_BLOCK` immediately. When the bridge parks waiting for Ethernet, incoming serial bytes can also wake it. If all runnable work is waiting for devices, the CPU sleeps with the corresponding interrupts enabled. The kernel checks buffer ranges, catches user faults and allows 200 timer ticks per ordinary guest. For a guest with both serial input and Ethernet grants, sending or receiving a frame or parking for the network renews the 200-tick CPU budget. A spin without network progress or a device wait still exhausts it. It reclaims the row together and clears pages before reuse. Boot modules provide snapshots. A disk session can also open a persistent document or a chert tree.

On Linux, the broker snapshots the supplied parts and starts a filtered worker process per guest. Broker threads wake blocked peers on stream progress or closure. Only the package and binding descriptions cross the startup pipe. A seccomp filter permits reading the request reply pipe, writing the request pipe and exiting. The worker has a two-second alarm. The broker checks requests against the same scope as native quartz.

The direct open test checks Linux access to a real sibling file. Native quartz rejects that unknown syscall. A separate guest attempts a supervisor-page read. A spin test checks recovery without a cooperative exit. These tests cover selected boundaries. They do not establish safety for arbitrary downloaded code.

### Launching a gem from a volume

For a single read-only launch, supply the following request as part zero of a mounted volume session.

```text
QSESSION 1
directory disk
launch Applications/Example.gem
```

Part one is a trusted binding plan. Subsequent parts are input documents numbered from one in the plan. The path is relative to the volume root. For an unmanaged folder the launcher reads `main` directly. If `current` exists, the launcher requires a valid selection and reads `<active>/main` instead. A malformed selector never falls back to another executable. It rejects traversal and nested sessions. Missing and malformed executables return status 20.

The executable gets no directory binding from this lookup. It runs from a snapshot through the ordinary image loader. The native preview reserves one 128 KiB buffer for this snapshot. The Linux adapter allocates it only for a launch request. Neither host reloads an executable during a running session.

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
