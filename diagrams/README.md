# Diagrams

Pictures of how Cargobay fits together, drawn from the code and the docs as
of roadmap task M3.3 (2026-11-22, version 0.1). Each file is Markdown with
Mermaid blocks, which GitHub draws. Most of Cargobay is still a design, so
the diagrams draw both: what the code has is solid, and what the roadmap
plans is dashed and labelled with the task that builds it (ADR-0029).

| File | Shows |
| :- | :- |
| [`c4-architecture.md`](c4-architecture.md) | C4 views: the containers (the `cargobay` binary and the dev tools, the files they use, the managed tools and agents they drive) and the components inside them: the crates by layer with the dependency matrix's edges, `xtask`'s modules, the fuzz engine and its targets, and the golden frames |
| [`class-diagrams.md`](class-diagrams.md) | UML class diagrams of the types the code has, in `core`, `codec`, `text`, `xtask`, `bench`, `sys`, `platform`, `gfx`, `font`, `gui`, `ui` (its controls, collections, and overlays among them), `editor`, and `workspace` (its buffers, file tree, and sessions among them), and a list of the main types the specs name for the crates still to come |
| [`component-diagrams.md`](component-diagrams.md) | UML component diagrams: each subsystem's crates with the interfaces they provide and the ones they require |
| [`sequence-diagrams.md`](sequence-diagrams.md) | UML sequence diagrams: `cargo xtask ci` and its `golden` step, `fuzz-smoke` and a fuzz run, loading and saving a file, a buffer's save that asks before its rename, an edit with undo and redo, the first frame; and, planned, startup's main loop, a keystroke, an LSP request, a tool install, an agent's proposal, an Android build, and a tooltip's delay, whose `ui` side is built |
| [`data-flow-and-state.md`](data-flow-and-state.md) | Data-flow diagrams of a file and the workspace's buffers, file tree, search, and sessions around it, a tool install, an agent's context and fuzz smoke; state diagrams of a fuzz run, the undo history, a saved file, workspace trust, vim modes, a managed tool, a language session, `ui`'s press guard around a modal, and a toast and the column of toasts |

## Reading them

- Each file starts with its legend. In the flowcharts, blue boxes are what
  is built, grey ones are outside Cargobay, and white boxes with a dashed
  border are planned; a dotted arrow is a planned use. Sequence and state
  diagrams of planned work say so in their titles and notes. A planned
  element names its roadmap task (`planned M5.2`), whose state is in
  [`docs/roadmap.md`](../docs/roadmap.md).
- Crate edges are the dependency matrix's in
  [`docs/01-architecture.md`](../docs/01-architecture.md), and no other.
- Planned parts use the names their specs in
  [`docs/subsystems/`](../docs/subsystems/) give; the specs, not the
  diagrams, are the design.

## Keeping them true

When the code and a diagram disagree, the code is right. A change to what
a diagram draws, such as a crate's dependencies, a type drawn here or a
flow, updates the diagram in the same change, and a task that builds
something drawn as planned makes it solid (`AGENTS.md` → "Definition of
done"). After changing a block, see that it still draws in GitHub's
preview.

The demo site draws the five files above as its Architecture pages, at
<https://jabbott.dev/Cargobay/architecture/> (ADR-0080), with a Mermaid
renderer of its own in `xtask/src/site/diagram.rs`, ported from Nadir's.
That renderer reads only the Mermaid these files use, and `cargo test -p
xtask`, a step of the gate, draws every block: a block it cannot read
fails the gate, naming the file and the line. Draw it with what the
renderer reads, or teach the renderer the new syntax in the same change.
This README is not drawn.
