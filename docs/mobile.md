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

- The canvas fills the middle. Two fingers (a touchpad) or MobileShell's
  finger slide pan it; the floating **− / fit / +** buttons over its bottom
  right corner zoom.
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

## How it works

- `native/host.cpp`: `BMobileKit::PrepareWindow` on the main window; on
  `B_MOBILE_VIEW_CHANGED` the window hides or shows its `BMenuBar`, lifts or
  restores its size limits and sends `PC_MOBILE_VIEW` to Rust.
  `pc_host_mobile_metrics` (TargetSize, ControlHeight, font size, the kit's
  skin colours), `pc_host_action_sheet` (answers with `PC_SHEET_ANSWER`, the
  item's index or -1) and `pc_host_toast`. `native/mobile-kit/MobileKit.h`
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

In a VM with virtio-vga there is no Vulkan adapter: PhotoCraft draws on the
CPU ("air/OS renderer: CPU"), which works but is slower; filters and the
brush engine run on the CPU too.

## Not done

- No pinch: MobileShell turns one finger into clicks and slides (wheel
  events), so zoom is on buttons, and a finger slide on the canvas pans
  instead of painting. To paint, press and hold, then drag: MobileShell turns
  a held finger into a pressed button. After the hold the shell also shows
  its own Edit menu (Cut, Copy, Paste) over the canvas until the next tap.
- Dialogs (adjustments, New, Export As, Settings) are the desktop's egui
  windows, sized for a mouse; on a phone they are cramped.
- Text fields are egui's: whether MobileShell's keyboard comes up for them
  depends on the shell, not on PhotoCraft.
- Panels other than the five panes (Channels, Paths, Actions, Character…)
  are reachable only from the desktop layout.
