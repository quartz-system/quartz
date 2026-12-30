# Contributing to Quartz

Read the [engineering constitution](CONSTITUTION.md). Keep it simple. When
adding code, look for something the change lets us remove. Explain growth
in the pull request and keep unrelated cleanup separate.

Run `cargo run --offline -- budget` with both sibling checkouts for the
individual counts. Without private framework access, run the public check from
the directory containing the checkout named `quartz`.

```sh
rustc --edition 2024 quartz/tools/budget/ci.rs -o ./quartz-budget
./quartz-budget quartz
```

CI reports growth and warns above 50,000 nonblank lines per repository. Line count alone never blocks a merge. The framework verifies the public counter against pinned digests before compiling it.
Coordinate counter updates across repositories.
Review changes to the counter and workflow before merging.
