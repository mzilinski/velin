# Vendored crates

## mermaid-rs-renderer

Copy of [mermaid-rs-renderer](https://github.com/1jehuang/mermaid-rs-renderer)
0.3.1 from crates.io (MIT, see `mermaid-rs-renderer/LICENSE`), used through
`[patch.crates-io]` in the top-level `Cargo.toml`. Binaries, examples, tests
and benches of the original are left out.

Velin's changes (search for `Velin:` in the sources):

- Sequence diagrams: a self-message (`A->>A: text`) gets room for its loop
  below it; the loop used to run into the next message or the actor boxes.
- Gantt charts: a task label that does not fit its bar is placed next to the
  bar, not at the left edge of the chart.
- ER diagrams: entity ranks are at least 80 px apart, so a relationship
  line has room for its end symbols beside the centred label.

When updating to a newer upstream release, check whether these are fixed
there before porting them again.
