# quartz

quartz is an operating system architecture. The quartz framework is an implementation of its application contract on another operating system.

This checkout boots an experimental x86-64 system in QEMU. Two test applications run unchanged on native quartz and Linux.

## Run the demo

Use x86-64 Linux with stable Rust, GNU objcopy, timeout and qemu-system-x86_64. Place the depth checkout beside this repository. A sibling quartz-framework checkout enables the Linux run. Without it the tool reports native results only.

From this directory, install the Rust target once and run the demo.

```text
rustup target add x86_64-unknown-none
cargo run --offline -- demo
```

The first gem joins two documents. The second can only read the combined result. Both hosts should print “Hello from two quartz gems.”

## Check the system

```text
cargo run --offline
```

`cargo test --offline` runs the same checks. The suite compares output bytes and exit codes, including refused launches. The final line tells you which hosts ran. Outputs live in `target/proof/`. The line counter covers recognized source extensions in local canonical projects. It excludes standalone mirrors and reports the Depth separately.

## Read your own document

With the framework checkout present, try a small text file on Linux.

```text
target/proof/runner compositions/document.plan target/proof/document.gem README.md
```

Use only the provided test gems. This is an early isolation test with no production sandbox guarantee.

See [launch scopes](docs/reference/launch.md) for the native command, binding rules and known limits.
