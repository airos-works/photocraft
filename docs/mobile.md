# PhotoCraft on air/OS Mobile

PhotoCraft declares the Mobile Kit (`MOBV` resource in
`apps/photocraft-haiku/resources/PhotoCraft.rdef`). Under MobileShell the
main window drops its border, its native menu bar and its size limits, and
the editor is drawn with a touch layout after iPhoto for iPad. Back on the
desktop the window gets its frame, menu bar and limits back, and the desktop
layout (toolbar, options bar, dock, status bar) is exactly as it was. The
documents, tools, brush and history are the same objects in both layouts, so
switching keeps everything, unsaved edits included.

The layout comes from the window's width:

- **Phone**: narrower than 18 × `TargetSize()` (810 px at the default 12 pt
  font), for example 720×1280 in portrait.
- **Tablet**: anything wider, for example 1280×800.

## Layout

**Top bar** (both): **‹ Documents** (to the app's Home start screen with its
recent documents), the document's name, then **↶ Undo**, **↷ Redo** and **⋯**. On the
Home screen the bar has **Open** and **New** instead, and Back returns to the
open document. **⋯** is a native action sheet: New, Open and Export As as
activities, then Save, Save As, Quick Export as PNG, Print, Revert, Close,
Settings and About (only what is enabled).

**Phone**

- The canvas fills the middle. A finger on it works the tool in use: it
  paints, erases, clones, selects, crops, moves, places text and shapes,
  in any direction, as a mouse would (see *Painting with a finger* below).
  With the **Hand** or **Zoom** tool a finger slide pans the canvas
  instead (Zoom's tap zooms in); two fingers on a touchpad pan with any
  tool. The floating **− / fit / +** buttons over its bottom right corner
  zoom.
- Bottom bar, two rows: the tools in a strip that scrolls sideways (Move,
  Marquee, Lasso, Quick Selection, Crop, Eyedropper, Healing, Brush, Clone,
  Eraser, Gradient, Blur, Dodge, Type, Shape, Hand, Zoom; a second tap on the
  tool in use takes the next of its group, and a toast names it), and the
  panes as a segmented control: Brush | Layers | Adjust | Color | History.
- A pane opens as a bottom sheet over the lower part of the canvas, with
  **Done**.

**Tablet**

- The tools are a rail down the left side; the pane segments sit in the top
  bar; a pane opens as a column on the right, beside the canvas.

**Panes**

| Pane | Contents |
|------|----------|
| Brush | Size, Opacity, Flow and Hardness as touch sliders (a finger sliding along one moves it; one undo step per gesture), the foreground and background colours, and Brush presets (the desktop's Brushes panel) |
| Layers | the desktop's Layers panel |
| Adjust | Adjustments (a row per image adjustment, which opens its dialog) or Properties of the selected layer |
| Color | the desktop's Color panel |
| History | the desktop's History panel |

## Painting with a finger

PhotoCraft asks MobileShell for direct touch (Mobile Kit 4) on the canvas:
while a tool that paints, selects, moves or places is chosen, a finger that
comes down on the canvas is a mouse there (the press where it lands, the
moves, the release where it lifts), so a brush stroke starts at once and
goes where the finger goes, and a long press neither selects text nor brings
up the shell's Edit menu. The rest of the window (the bars, the tool strip,
the pane sheets and their lists) keeps the shell's finger scrolling. The
Hand and Zoom tools switch direct touch off, so a finger slide pans the
canvas; so does an egui dialog, menu or pop-up open over the canvas that
covers at least three touch targets of it both ways, whose lists a finger
then scrolls (the zoom buttons and other small floating bits do not count).

The whole window is one GPU view, so the canvas's rectangle (the editor's
`last_canvas_rect`, which follows the bars and sheets as they open and
close) goes to the host after each frame (`src/touch/photo.rs`
`direct_rect`, `Shell::update_direct_touch`, `pc_host_direct_touch` →
`BMobileKit::SetDirectTouch(view, rect)`), only when it changed. A shell
without direct touch (MobileShell before Mobile Kit 4) ignores it: there a
finger slide pans the canvas, and painting needs a pen or a mouse.

## How it works

- `native/host.cpp`: `BMobileKit::PrepareWindow` on the main window; on
  `B_MOBILE_VIEW_CHANGED` the window hides or shows its `BMenuBar`, lifts or
  restores its size limits and sends `PC_MOBILE_VIEW` to Rust.
  `pc_host_mobile_metrics` (TargetSize, ControlHeight, font size, the kit's
  skin colours), `pc_host_action_sheet` (answers with `PC_SHEET_ANSWER`, the
  item's index or -1), `pc_host_toast` and `pc_host_direct_touch`.
  `native/mobile-kit/MobileKit.h`
  is a pinned copy of the header-only kit (see its `UPSTREAM.md`).
- `src/touch/`: `kit.rs` draws the kit's materials with egui (bars, metal
  buttons, segmented controls, sliders, sheets); it is the same file in every
  Craft. `mod.rs` holds the presentation flag, the metrics in egui points and
  the native sheets. `photo.rs` is this layout. `src/shell.rs` switches to it
  on `PC_MOBILE_VIEW`.
- `crates/ui-egui/src/touch_api.rs`: the two editor internals the layout
  needs (a dock panel's body, selecting a tool). The touch code is kept in
  these files so merges from upstream stay easy.

## Testing

Build with `tools/haiku/build.sh`, give the binary its resources (as
`tools/haiku/package.sh` does) and copy it to
`~/config/non-packaged/apps/PhotoCraft` after quitting the installed copy
(single launch goes to the running copy). Start
`/Data/MobileShell` (from `build/mobile/bin`), then PhotoCraft with an image;
quit the shell (`hey application/x-vnd.airOS-MobileShell quit`) to come back
to the desktop. Phone and tablet were tested at 720×1280 and 1280×800 screen modes (in a
VM, start it with that mode: `screenmode` may refuse a portrait mode live).

Direct touch was tested the same way under MobileShell built from the Haiku
branch `mobile-direct-touch`, with its `mobile_touch` filter copied to
`~/config/non-packaged/add-ons/input_server/filters/` (input_server loads it
in place of the system's at once): brush strokes in both diagonals, a long
press (a dab, no Edit menu), a marquee, the Size slider and the lists in the
sheets, the tool rail and strip scrolling, panning with the Hand tool after
zooming in, a Curves dialog over the canvas (the finger pans there), the
canvas growing back when a sheet closes, at 1280×800 and 720×1280; the
desktop afterwards; and the image's own shell, where a finger pans as
before.

In a VM with virtio-vga there is no Vulkan adapter: PhotoCraft draws on the
CPU ("air/OS renderer: CPU"), which works but is slower; filters and the
brush engine run on the CPU too.

## Not done

- No pinch: MobileShell has no multi-touch, so zoom is on the buttons and
  the Zoom tool, and panning while painting means choosing the Hand tool
  (or the scroll of a touchpad's two fingers).
- A finger has no pressure: a stroke paints at the brush's full size and
  opacity.
- With direct touch, panning while a painting tool is chosen takes the Hand
  tool (or the zoom buttons); there is no two-finger pan on a touch screen.
- Dialogs over the canvas (Curves, Levels…) take a finger as a slide while
  they are open, so dragging a curve's point needs a mouse or a pen.
- Dialogs (adjustments, New, Export As, Settings) are the desktop's egui
  windows, sized for a mouse; on a phone they are cramped.
- Text fields are egui's: whether MobileShell's keyboard comes up for them
  depends on the shell, not on PhotoCraft.
- Panels other than the five panes (Channels, Paths, Actions, Character…)
  are reachable only from the desktop layout.
