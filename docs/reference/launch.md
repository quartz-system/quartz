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

Execution is sequential. The producer must finish successfully before the consumer starts. If the producer fails or overflows the buffer, the host discards the partial result and skips dependent rows. Independent rows can still run. The session returns the first failure.

| Preview status | Meaning |
| --- | --- |
| 0 | Success |
| 20 | Invalid image, plan or session |
| 21 | Guest fault |
| 22 | Guest time limit |
| 23 | Capture overflow |

A gem can also supply its own exit code. These numbers are test conventions. They do not authenticate the reason for an exit.

## Where the checks happen

The shared composition code matches at most eight imports per gem. It rejects duplicate roles, unknown interfaces, incompatible rights and missing required resources. The guest receives a copy of the binding descriptions and a C-layout function table. Each provider checks its own records on every operation. Reads and writes transfer up to 4096 bytes per call.

The preview package begins with eight bytes, `QGEM`, byte 2 and `x64`. Three little-endian u32 lengths describe the UTF-8 imports, code image and ELF64 relative relocations that follow. The common loader checks lengths and relocation bounds before applying fixups. There is no external symbol resolution, signature or persistent installation yet.

On native quartz, prism and the Depth enter long mode. lattice clears the user mappings between guests and exposes read-only executable code and a writable non-executable stack. The guest runs in ring 3. The kernel validates buffer ranges, catches user faults and counts 200 timer ticks per launch. Boot modules provide document snapshots. There is no general filesystem or concurrent scheduler yet.

On Linux, the broker snapshots the supplied parts and starts a fresh worker. Only the package and binding descriptions cross the startup pipe. A seccomp filter permits reading the request reply pipe, writing the request pipe and exiting. The worker has a two-second alarm. The broker checks requests against the same scope as native quartz.

The direct open test checks Linux access to a real sibling file. Native quartz rejects that unknown syscall. A separate guest attempts a supervisor-page read. A spin test checks recovery without a cooperative exit. These tests cover selected boundaries. They do not establish safety for arbitrary downloaded code.
