# Subsystem: `cargobay-gui` and `cargobay-tui`

Two thin frontends over the same `ui` draw lists (ADR-0003). Neither knows
about editors, languages or tools.

## Common interface

```rust
pub trait Frontend {
    fn wait_events(&mut self, deadline: Option<Instant>, out: &mut Vec<InputEvent>) -> Result<(), Error>;
    fn waker(&self) -> Waker;
    fn metrics(&self) -> &dyn TextMetrics;   // GUI: font metrics in logical px; TUI: 1 unit = 1 cell
    fn present(&mut self, frame: &Frame) -> Result<(), Error>;   // draw list + damage
    fn clipboard(&mut self) -> &mut dyn Clipboard;
}
```

`app` picks the frontend: GUI by default, TUI with `cargobay --tui` (or
automatically when no display is available, with a message).

## `cargobay-gui`

- Opens a `platform::Window`, keeps a `gfx::Framebuffer` at device
  resolution, and rasterizes the damaged parts of each draw list with `gfx`
  and `font`.
- **The painter** (M3.5, ADR-0048): `paint::Painter::paint` paints a
  `ui::draw::Frame` into a framebuffer, its damage only. Each damage rect
  is rounded out to whole device pixels, at most 8 kept, and cut to the
  target and a base image (the backdrop, or a flat `bg`), which is copied
  in first; then the whole list is drawn, clipped to the rect. Each
  command's ink is clipped to its own bounds, cut to its clips and rounded
  out, so a frame touches only pixels in its damage and painting the
  damage gives what painting the whole frame gives. Rect edges round to
  the nearest device pixel (the right and bottom summed in `f32`, as
  `ui` places a neighbour); border widths and bracket thickness snap as
  CSS snaps a border width; lines, cuts and pills are anti-aliased; text
  is set on a whole-pixel baseline from a quarter-pixel pen. A layer is a
  framebuffer covering what inks in it, at most 8 nested. Icons are
  outlines in a square viewbox (`icon::Icon`), registered with the
  painter and filled by `font::outline::rasterize` at their device size;
  images are premultiplied framebuffers registered with it and scaled
  bilinearly; the caller damages what draws an id whose registration
  changed. The rustdoc of `gui`'s modules is authoritative.
- **Text metrics** (M3.5): `metrics::FontMetrics` implements
  `TextMetrics` with `font::layout`, in logical units at the scale it is
  made for, as the painter draws: a style takes the bundled face CSS's
  font matching would (italic before weight; no synthesized slant).
- **The window** (M3.8, ADR-0059) shows `ui`'s frames for the main
  loop of `docs/01-architecture.md` (ADR-0012). `Gui::wait_events` waits
  on the window until the loop's deadline, notes the exposes and resizes
  among its events, takes the backdrop's finished builds without
  waiting, and leaves every event for the loop, which routes the input to
  the tree and stops on a close request. `Gui::render` lays the tree out
  at the window's size in logical units (its device size, at most
  16,384 px a side, over its scale), with the painter's `FontMetrics` at
  that scale, paints the frame's damage over the base, and presents that
  with the window's exposes; a resize or a new base repaints the whole
  window through `Tree::invalidate_all`, and an idle tree presents
  nothing.
- **Icons** (M3.4, ADR-0060): `icons` is Cargobay's icon set, hand-made
  outlines until a task builds `assets/icons`. Its first six are the
  shell's activity bar's: `files`, `search`, `branch`, `wrench`,
  `device`, and `spark`, for Explorer, Search, Source Control,
  Toolchains, Devices, and Agents. Each is an `Icon` in a 24-unit
  viewbox, line art drawn as if with a pen 2 units wide. Every straight
  edge is on an even unit, so that it lands on whole device pixels when
  the icon is drawn 24 logical pixels across at scales 1, 1.5, and 2.
  The outlines are computed with IEEE 754 arithmetic and `sqrt` alone,
  never a library function such as `sin`, so their pixels are the same
  on every OS. `Gui::set_icon` registers an icon for a `ui` `IconId`
  with the window's painter and returns the one it replaces. Unless it
  is the same icon, the next render repaints the whole window
  (`Tree::invalidate_all`), as `ui` cannot know which nodes draw an id
  whose registration changed. Which id names which icon is the caller's
  choice.
- **The base** is jabbott.dev's backdrop (`gfx::backdrop`, in
  `BackdropStyle::jabbott_dev()`, whose `bg` a test holds to the
  theme's), built on threads of its own, never on the loop's: asked for
  when the window opens and on each resize, at most two at once, a
  waiting request replaced by a newer one, and a result for a size or
  scale the window no longer has dropped; each finished build wakes the
  window through its `Waker`. Until the backdrop of the window's size
  arrives, the base is the tree's theme's flat `bg`; a build that fails,
  or a thread that cannot start, leaves it there and logs a warning. The
  first present waits for the first backdrop, up to `FIRST_FRAME_WAIT`
  (250 ms) after the window opened, whichever comes first, and
  `Gui::next_deadline` gives the loop that deadline.
- **The first frame** (M2.6, ADR-0045) is what the window showed until
  the binary showed `editor`'s shell (M3.4, ADR-0060), and what `gui`'s
  window test shows: `first_frame::tree()`, a `ui` tree whose one
  node paints a line in each bundled face, its name in `text-3` and a
  sample in `text`, from the typography table
  (`docs/subsystems/ui-and-theme.md`), in the tree's theme's colors
  (M3.2, ADR-0047). It is idle after its first frame.
- Draws the jabbott.dev look in full (`docs/subsystems/ui-and-theme.md`).
- HiDPI: logical units × scale factor; integer and fractional scales.
- Clipboard: the window's, from `platform::clipboard`. A paste is asked
  for and answered by a later `Event::Pasted`, so the GUI's `Clipboard`
  hands the text over when it comes, not when it is asked (ADR-0042).
  Built in M4.3 (ADR-0082) as `Gui::set_selection` and
  `Gui::request_selection`, for the `CLIPBOARD` and `PRIMARY`
  selections, with no `Clipboard` trait yet; and `Gui::waker`, which the
  binary's workers end a wait with, and `Gui::metrics`, the painter's
  metrics at the window's scale, which the binary gives the workbench to
  measure with between renders.

## `cargobay-tui`

- Uses `platform::terminal`: raw mode, alternate screen, resize events,
  stdin reader. The terminal is restored on exit, panic and signals.
- **Rendering:** maps draw-list primitives onto a cell grid: fills → cell
  backgrounds, text runs → cells (East Asian Wide = 2 cells), borders and
  bracket corners → box-drawing characters, icons → single-cell symbols.
  Diffs against the previous grid and writes the minimum escape sequences.
- **Color:** truecolor when `COLORTERM` says so, else 256 colors with the
  theme's fallback indices.
- **Input decoding:** UTF-8 text; CSI and SS3 keys with modifiers; kitty
  keyboard protocol when the terminal answers the query (distinguishes
  `Ctrl-i` from `Tab`, `Esc` without delay); SGR mouse (1006); bracketed
  paste; focus events. Plain `Esc` uses a short configurable timeout (default
  25 ms) when the kitty protocol is not available, so vim mode feels right.
- **Clipboard:** OSC 52 write (and read where the terminal allows it); falls
  back to an internal register.
- **Cursor shape:** DECSCUSR block/bar to match vim mode.
- Works over SSH and inside tmux (passthrough rules for OSC 52 documented).

## Tests

- GUI: golden frames of each draw command, clips and layers included,
  at scale 1 and 2, and a mix at 1.5 (`crates/gui/tests/golden.rs`,
  `ui_*`, compared exactly, M3.5), of each of `ui`'s controls in each
  state, rest, hover, focus, pressed and disabled, at scale 1 and 2
  (`crates/gui/tests/controls/mod.rs`, M3.6, ADR-0049), of each of M3.7's
  components, the list, tree view, table, tab strip, splitter, card, and
  code block, in each state at scale 1 and 2
  (`crates/gui/tests/components/mod.rs`, M3.7, ADR-0052), of the modal
  dialog over a window it makes inert, the tooltip, the toast, and the
  command palette, in each state at scale 1 and 2
  (`crates/gui/tests/overlays/mod.rs`, M3.3, ADR-0052), and of the shell,
  which `cargobay`'s `crates/app/tests/golden.rs` paints with the
  painter (M3.4, ADR-0060); unit tests of the icons (each builds in its
  viewbox and inks inside it at 24, 36, and 48 px, is line art and not
  a solid block, has its strokes and holes where it draws them, and
  differs from the others; straight edges are crisp at scale 1.5) and
  of `Gui::set_icon` through the screen (the whole window repainted with
  the icon, nothing for the same icon again) (M3.4); property tests
  that a painted frame changes only pixels inside its damage, and that
  painting the damage gives what painting the whole frame gives, idle
  frames included (`crates/gui/tests/paint.rs`, M3.5); unit tests,
  without a window or threads, of the backdrop's builds (at most two at
  once, a waiting request replaced, a stale result dropped, a failure
  logged) and of the screen at scales 1, 1.5 and 2 (laid out in logical
  units and painted in device pixels, a resize or a new base repainting
  the whole window, an idle tree presenting nothing, the first present's
  wait) (M3.8); and an Xvfb smoke test, `crates/gui/tests/window.rs`,
  that opens the window, sees the first frame presented and the backdrop
  arrive from its thread, and an idle window present nothing, gated by
  `CARGOBAY_IT_X11` and run by Linux CI's gate (M2.6, M3.8, ADR-0041).
- TUI: cell-grid snapshots (`tests/golden/tui/`) for the shell, vim mode
  chips, popups and resize; input decoder tables for xterm, kitty, tmux and
  the Linux console sequences; a pseudo-terminal integration test runs
  `cargobay --tui` inside a PTY, types, saves and exits.
