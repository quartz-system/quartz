# quartz architecture · Freeze 1

quartz is an operating system architecture. The quartz framework is an implementation of its application contract on another operating system.

Imagine opening a document in an editor. The composition says which document the editor gets and whether it may save. At launch the editor sees a local name, `input`, bound to that document. The same executable can edit a different document on another host without knowing either host's paths.

**A composition describes a scope. A scope is the live set of bindings.** An interface defines operations on a resource. A capability authorizes some of those operations. A binding gives that capability a local name.

These five decisions govern new work. They describe the target design. The [launch reference](reference/launch.md) and [gem guide](reference/gems.md) describe the preview.

## 1. Activate a generation as one unit

Chert serializes an uncompressed directory. A gem satisfies the application contract. A system generation satisfies a separate boot contract. Each generation stands alone and becomes immutable on publication.

1. Stage a complete generation. Its canonical manifest binds the target, contract revision, boot inputs, resolved entry plan, providers, declaration, build lock, matching source and qdoc. Its digest identifies the generation. Keep signatures and boot choices outside that digest.
2. Verify system publisher authority, contents, fallback compatibility and the matching kernel copy. Flush everything before atomically selecting one pending pair alongside the known-good pair. Never infer boot trust from permission to publish apps.
3. Consume the trial durably before handing off to the verified kernel and plan. Early boot runs no recipe interpreter. Require the declared services and selected session, including a headless entry when selected, to become ready within the declared deadline.
4. On success atomically promote the trial and retain the previous pair for rollback. On failure or interruption the next boot uses the known-good pair. First installation requires independent recovery media.

Inspection always describes the running generation. A new default affects the next boot. Linux owns framework activation and Fedora owns its base rollback.

## 2. Keep mutable state separate

| Data | Effect of rollback |
| --- | --- |
| Kernel, providers, defaults, source and qdoc | Switch together |
| Documents, installed gems, subscriptions, settings and secrets | Keep the latest writes |
| Caches and application indexes | Discard and rebuild as needed |

Seed factory apps once. Bind storage by volume identity and delegated directory access. A disk can contain several volumes. A missing volume never authorizes a substitute. Publish atomically within one volume.

Both generations must safely read and write shared state throughout the rollback window. Check before trial and again before rollback. Block incompatible switches. For a breaking migration, stop writers, verify a backup and migrate a private copy. Validate it before an explicit maintenance cutover with a compatible recovery generation. Preserve the original. Never silently send newer data to an older writer.

## 3. Launch with explicit authority

The minimum is isolated execution, a validated launch record, local bindings, interface query, invocation and completion. An empty scope is valid. The host enforces grants even when no interactive policy service is present.

- Match imports by local name, interface, exact supported revision and requested rights. Reject duplicates, malformed wiring, excess authority and unsatisfied required imports before entry. Leave unavailable optional imports absent.
- Query an existing handle for intrinsic interfaces advertised by its provider. A query cannot enlarge authority. Select adapters explicitly in the composition. Opening a nested archive, reading an icon and executing an app are separate operations.
- Give children only explicitly delegated authority. Release scope-owned resources on exit or failure and deliver one completion to the launcher.

Preserve the [x86-64 preview layout](../contracts/libquartz/lib.rs) for ABI 4, including its eight binding slots. Keep interface revisions independent. Incompatible bootstrap changes require a new ABI revision. Preserve old binaries as tests. This freeze sets compatibility rules while the preview is still under development.

## 4. Start providers in dependency order

A provider is a composition that exports interfaces. A function can implement one without a service process. Resolve the graph before launch. Reject ambiguous bindings and dependency cycles. Start providers before consumers, wait for readiness and unwind in reverse order on failure or shutdown.

On provider loss, invalidate affected handles and fail outstanding requests. Stop consumers that lose required bindings. Optional users may continue without them. Never silently replay writes. Restart only under an explicit bounded policy with fresh bindings.

Prepare replacements separately. Once ready, route new scopes to the replacement. Existing scopes retain their original providers until drained or explicitly revoked. A stale handle can never acquire a different target.

## 5. Freeze the boundaries and proof

Share userspace across hosts. Keep hardware support in Depth, native enforcement in quartzOS and Linux integration in the framework. Standardize interfaces where components can be replaced independently. Keep internal calls simple.

| Profile | Minimum service families |
| --- | --- |
| Base 1 | Memory growth, documents, directories, streams, clocks, program launch and terminal I/O |
| Desktop 1 | Base 1 plus networking, windows, display, input and audio |

Profiles specify availability. Applications declare actual imports and still need grants. POSIX, graphics APIs such as OpenGL and widget toolkits remain separately selectable. Every framework installation must include Mica, declarative composition and security policy. Applications can consume resolved bindings without loading Mica. Keep its package client usable from the CLI.

Native Opal and Linux on an existing desktop are reference targets. Fedora defaults to KDE Plasma and allows other sessions. Test each combination independently. A profile claim requires published revisions, operations and limits plus passing fixtures for that target.

Run the same unchanged gem per CPU architecture on both hosts. Check denied access, absent optional imports, provider loss, stale handles and cleanup. Test interrupted boots, mixed kernel pairs, offline rollback with newer documents and an offline rebuild from shipped source. The end-to-end targets are Xonotic (DarkPlaces) and Ladybird. The current shared demo gems establish only partial coverage.

## Philosophy

Use conservative stable Rust, plain control flow and small explicit interfaces. Reopen a frozen decision only with a concrete failing case, a regression test and an account of compatibility and line cost.

Run `cargo run --offline -- budget` from the quartz checkout to measure Quartz and, when present, the sibling framework. Each repository has its own **50,000 nonblank line** planning target. Count comments, official apps, tests, tools and integration where maintained. Exclude Depth, websites, Fedora, independent repository infrastructure, external recipes, upstream sources, prose and assets.

| Area | Planning allocation |
| --- | ---: |
| System and shared services | 11,000 |
| Programming and compatibility | 8,000 |
| Graphics and desktop | 7,500 |
| Official applications | 6,000 |
| Gem manager and installer | 4,000 |
| Tools and tests | 8,500 |
| Reserve | 5,000 |
| **Quartz OS total** | **50,000** |

The framework has its own check. The OS allocations guide review under the [engineering constitution](../CONSTITUTION.md). Preserve readable code and tests.
