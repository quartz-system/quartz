# The Quartz engineering constitution

**Keep it simple. Leave room for the next contributor.** If you add code,
look for something the change makes unnecessary and remove it. Explain any
net growth. Never delete useful tests or make code harder to read to save lines.

## What we protect

1. One competent programmer should be able to understand the system. Prefer
   plain control flow, explicit ownership and small, direct functions. Write
   Zig-style Rust on stable Rust. Keep C at interoperability boundaries and
   C++ out of the core.
2. Demonstrate the problem with a real workload. Reuse an existing operation
   before adding an interface, dependency, service or abstraction. Explain
   why a new responsibility belongs in the core.
3. Keep authority explicit. Preserve the shared application contract across
   hosts. Platform details belong to providers.
4. Preserve released behavior at the interface boundary. Bind each supported
   old revision directly to the current implementation through a tested
   adapter when needed. Keep version checks out of current business logic.
   Never chain adapters. If translation cannot preserve behavior, review an
   isolated historical provider. Never silently weaken security guarantees.
5. Preserve ABI 4's preview layout. Record breaking experiments under new
   revisions. Retain representative old binaries and run them unchanged on
   both hosts. Publish support commitments when interfaces stabilize.

## How we spend lines

Aim for **50,000 nonblank lines per repository**. CI reports growth and
warns above the target. Crossing it calls for review and never fails a
build on its own. Ask what the change simplifies, what can be removed
and whether the added code earns its maintenance cost. Keep the clearer
solution when cutting lines would hurt readability, safety or testing.

Count shared source where it lives. A copy maintained in each tree counts
in each. Treat subsystem allocations as planning guides.

Count comments, tests, tools, workflows and shipped compatibility code.
Review generated output and dependency costs alongside the source count.
Do not hide work in generated files, ignored paths, compressed expressions,
external dependencies or another repository. Keep mature components at
zero net growth by default.

## Review together

Reviewers should ask what can be removed, offer a simpler implementation
when possible and explain tradeoffs respectfully. Challenge design choices
without disparaging contributors. A small patch can still introduce a costly
permanent obligation. A larger patch may be the simplest correct solution.

Changes to these rules, counting logic, exclusions and workflows require
explicit maintainer review.
