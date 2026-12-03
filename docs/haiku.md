# PhotoCraft on air/OS

This independent fork of PhotoCraft 0.20.1 (upstream `d93e65d00186`) runs the full
Rust editor on air/OS / Haiku x86_64. It retains the document engine, layers,
brushes, masks, adjustments, codecs, colour management, 8/16/32-bit documents,
recovery, preferences and authenticated automation. The native Be API host,
input mapping and software rasterizer reuse the existing *craft ports.

## Rendering

The native host uses wgpu/Vulkan for both egui and PhotoCraft's existing tiled
GPU canvas/compositor. Frames are drawn in BGRA (the screen's and a `B_RGB32`
bitmap's byte order, so nothing is swizzled on the processor) into the
presenter's frame texture (`apps/photocraft-haiku/src/present.rs`), which gets
them onto the window. `PHOTOCRAFT_PRESENT` picks how:

- `readback` (the default): a compute pass compares the frame with the one
  app_server already has, 64 px tile by tile. Only the changed tiles, joined
  into a few rectangles (`damage.rs`), are copied back and drawn into the
  window's `BBitmap`; a frame identical to the last one copies nothing.
- `full`: the whole frame is read back and drawn every time (the first host).
- `direct` (experimental): the window is a `BDirectWindow` with air/OS's
  `B_DIRECT_DEVICE_PIXELS`, the screen's frame buffer is imported into Vulkan
  with the drivers' private `VkImportScanoutMemoryHAIKU` (`scanout.rs`, as
  Summit does), and the GPU copies each frame into the visible parts of the
  window: nothing is read back and the processor does not wait. app_server's
  own copy of the screen catches up through a readback a quarter of a second
  after the screen changed. The window's direct daemon thread waits for the
  GPU's copies before app_server moves or covers the window, and anything the
  direct path cannot do (another driver, a resize in progress, an error) is read
  back instead. `PRESENT_VERIFY=1` reads the frame buffer back after each direct
  frame and logs how many visible pixels differ from the frame and how many
  covered ones equal it. It is not the default: on the Framework 13 (RADV,
  amdgpu_drm) the Vulkan device is lost a few seconds after the frame buffer is
  imported, even when nothing is copied into it (the copies themselves were
  pixel-exact while it lasted), and it has not been tried on NVK.

Measured on the Framework 13 (Radeon 760M, 175 %, a 1000×700 window = 1750×1225
device pixels; `tools/haiku/present-bench.py`, 40 samples each, against the
0.17.0~airos1-1 build): app_server's processor time 0.589 → 0.208 s,
PhotoCraft's 3.17 → 1.01 s, a hover's request-to-frame latency 21.7 → 15.6 ms
(median), the whole-canvas change about the same (21.2 → 20.7 ms); the median
frame copies nothing back. Per-frame present costs are logged with
`RUST_LOG=warn,photocraft_haiku=debug,present=debug`.

Showing the last frame again (after the window's direct connection changed) submits nothing:
an empty `queue.submit` still waits on wgpu's semaphore for the submission before it, and
the air/OS RADV before mesa-amdgpu `1a02b91f` lost the device on such a wait (it has no sync
files). In direct mode a frame within one device pixel of the window's size is copied (at
175 % app_server's rounding of the window and the frame's can differ by one pixel).

`PHOTOCRAFT_RENDERER=auto|cpu|vulkan` selects the host renderer. Auto is the default
and falls back to software if a hardware adapter cannot initialize. Saved CPU
compatibility preferences select software at the next launch. Vulkan mode
requires an integrated or discrete hardware adapter; it rejects software Vulkan
adapters. At runtime, GPU loss or an uncaptured error switches both the document
canvas and the window renderer to CPU, preserving the open documents.
PhotoCraft's normal per-operation CPU fallbacks remain available.

Small GPUs (since `0.20.1~airos1-6`): the device is created as on the desktop
(`gpu_canvas::device_descriptor`: WebGPU's limits lowered to the adapter's where it has less, the
adapter's own texture and buffer sizes, timestamp queries only when the adapter has them), so a GPU
with 4096 px textures and 4 colour attachments (V3DV on the Raspberry Pi 4) gets one; the canvas
tiles and the compositor's pages are sized by `device.limits()`. On the X399's NVK the device is
unchanged (32768 px textures, timestamp queries). The adapter is the first discrete GPU, else the
first integrated one, that can draw the windows (BGRA render targets, compute for the presenter,
textures of 2048 px or more); every adapter passed over is logged with the reason
(`GPU adapter … not used: …`), and the limits the device got are logged (`GPU device: …`). An egui
texture larger than the device takes (a thumbnail or preview the app sized itself) is uploaded at a
fraction of its size, logged, instead of raising a wgpu error that would lose the device.
`PHOTOCRAFT_GPU_LIMITS=small` creates the device with a small GPU's limits (wgpu's downlevel ones,
4 storage buffers per stage, 16 KiB uniform bindings, 4 colour attachments, with 4096 px textures)
to check this on a big GPU. On the X399 (7 November 2026: open a 24 MP RAW through Camera Raw,
paint, Gaussian Blur, Unsharp Mask, Add Noise, layer opacity on a 6000 × 4000 document) both
normal and `small` kept every canvas refresh on the GPU path (`small`: 4096 px tiles) and Camera
Raw's GPU develop, with no GPU error; paint stroke median 185 / 173 ms, opacity change 50 / 64 ms,
Gaussian Blur 956 / 1119 ms, Camera Raw preview 101 / 71 ms.

A working Vulkan loader and driver are prerequisites for acceleration; the app
package does not install or replace graphics drivers. AMD was tested with RADV.
NVIDIA was tested with the air/OS NVK/NVRM runtime. If necessary, choose a matching
ICD for this process with `VK_ICD_FILENAMES=/path/to/icd.json`.

For 0.10.0, the X399's system manifests pointed to AMD despite its NVIDIA
card (by the 0.17.0 validation its system NVK worked as is). Validation used a private NVK runtime under
`/boot/home/PhotoCraft-validation/runtime` and the `nvk.json` manifest there.
The installed `photocraft-nvidia` command in
`/boot/home/config/non-packaged/bin` launches PhotoCraft with that private ICD;
it forwards file arguments. No system-wide Vulkan configuration was changed.
Its library SHA-256 is
`00aeaee9cb7c9f8aaf481433fce4fefb96f4e6ad7425f010aed9a7a95855b09d`.

### What runs on the GPU, and performance (2026-11-07)

The host hands the editor the device the desktop app would make
(`gpu_canvas::wgpu_setup`: egui's limits with the adapter's own texture and buffer sizes, so a
document of any size stays on the GPU compositor, and timestamp queries where the adapter has
them, so `ui.inspect` reports GPU time). On it run, as in the desktop app: the document canvas and
compositing (`photocraft-gpu`, 16-bit float canvas, layer effects), the window, and Camera Raw's
preview develop when every stage is per pixel (`camera_raw_gpu.rs`; checked on NVK:
`developBackend` "gpu", 11–14 ms for the 858×572 proxy of a 24 MP raw). Everything else is
processor work on every platform upstream: brushes, filters, raw decoding and demosaicing,
Camera Raw's spatial stages (Highlights, Shadows, Texture, Clarity, Dehaze, sharpening, noise
reduction: about 330 ms on that proxy) and its
full-size develop when it is applied.

Changes for air/OS:

- **Memory budgets.** sysinfo has no air/OS backend, so the editor saw 0 bytes of RAM and fell
  back to its fixed allowances: any operation that needs a whole buffer was capped at 1 GiB. A
  24 MP raw could not be developed from the Camera Raw dialog ("not enough working memory for
  this operation"), and opening a large file asked for approval above 2 GiB. The host now
  installs the kernel's figures (`get_system_info` and the team's areas, `pc_host_memory`) through
  `photocraft_raster::memory::system::set_host_provider`; `ui.inspect`'s `memory` shows them.
- **Worker threads.** The worker pool (rayon) has at most 6 threads (`PHOTOCRAFT_THREADS=N`
  overrides it); upstream uses one per processor. More threads cost on air/OS: on the X399 (16
  cores, 32 threads) 16 or 32 workers made everything slower (Gaussian Blur 0.9 → 1.6 / 3.9 s,
  Camera Raw's apply 6.3 → 7.1 / 17 s, a 600 px stroke across the image 0.49 → 0.67 / 4.9 s), and
  6 workers paint a stroke in about two thirds of the time 8 do, with the filters within noise.
- **Frames are paced to the screen.** A window's bitmap has no vertical sync here, so whatever
  asks for the next frame as soon as the last one is out (an animation, a progress spinner, a
  drag) could be drawn several times per refresh. The main window now draws at most once per
  refresh of the main screen (its mode's rate, 60 Hz when the mode doesn't say); input that
  arrives in between waits for that frame. `PHOTOCRAFT_MAX_FPS=N` sets another rate, 0 none.
  (The editor itself asks for few frames: a selection's marching ants cost about 3 % of a
  processor.)
- **Idle.** An open window with a 24 MP document costs nothing while nothing changes: 0.6 ms of
  processor time in 25 s (no repaint loop; an unchanged frame is neither drawn nor read back).

Measured on the X399 (GTX 1070, NVK, 1400×900 window at 200 %) with
`tools/haiku/bench.py` over the control channel (on the target, against a `--control` instance
with a write root holding the raw as `raw.arw`): each number is a command plus
the next frame, median of the runs (24 MP 8-bit document with three layers; the raw is a 24 MP
Sony ARW):

| Path | 0.20.1~airos1-1 | 0.20.1~airos1-2 and later |
|---|---:|---:|
| Open the raw (decode, demosaic, develop, first composite) | 2.0–2.8 s | 2.3–2.6 s |
| Camera Raw preview update (GPU develop) | 123 ms | 131 ms |
| Camera Raw: apply to the 24 MP image | fails (memory) | 6.5 s |
| Paint stroke (120–230 px brush) | 270 ms | 188 ms |
| Paint stroke across the image (600 px brush) | 490 ms | 470 ms |
| Layer opacity change (GPU composite) | 81 ms | 66 ms |
| Gaussian Blur 25 px / Unsharp Mask / Add Noise | 0.9 / 1.85 / 2.8 s | 1.0 / 1.84 / 2.9 s |

For comparison, `PHOTOCRAFT_RENDERER=cpu` (the fallback) takes 577 ms for the opacity change and
262 ms for the small stroke.

On the X399 the NVK channel sometimes stops with an MMU fault (`nvrm: channel … did not finish
within 10000 ms … error notifier 0x1f`) during a run of 24 MP composites: in about one bench run
in three, with both builds, and never with `NVK_NVRM_DEBUG=1` set (seven runs), which suggests a
race in the driver's nvrm path rather than in what PhotoCraft submits. The editor then switches
to the CPU renderer as designed (`GPU device was lost; using the CPU renderer.`) and keeps the
documents.

## air/OS Mobile (touch layout)

Since `0.20.1~airos1-7`, under MobileShell the main window switches to a touch layout after iPhoto for
iPad: a metal top bar (Documents, Undo, Redo, ⋯), the tools as a bottom strip
(phone) or a left rail (tablet), and the Brush, Layers, Adjust, Color and
History panes as sheets. The native menu bar is hidden while it shows. See
[mobile.md](mobile.md).

## Build and package

```sh
JOBS=12 bash tools/haiku/build.sh
bash tools/haiku/package.sh --no-build
```

The scripts build the tier-3 Rust target `x86_64-unknown-haiku`, including its
standard library, and cross-compile the small C++ Be API boundary.

Like upstream's releases, the build embeds the
[craft-fonts](https://github.com/storytold/craft-fonts) collection (Japanese,
Chinese, Korean, Arabic, Hebrew, Thai, Devanagari, Georgian and symbol faces,
for the interface and the text tool; `crates/text/build.rs`): `build.sh` takes
it from `../craft-fonts` beside this checkout, or from `CRAFT_FONTS_DIR`, and
fails without it; `CRAFT_FONTS_DIR=` (empty) builds without. Check out the
commit upstream's workflows pin (`craft-fonts-ref`, `b076417b5880` for 0.17.0 and 0.20.1).
The fonts add about 35 MB to the executable; `package.sh` ships their OFL
licences under `licenses/craft-fonts/`. Panic
unwinding stays enabled. `tools/haiku/env.sh` supplies the workspace defaults for
`RUSTUP_HOME`, `CARGO_HOME`, `HAIKU_SYSROOT`, `HAIKU_CROSS` and `CARGO_TARGET_DIR`;
these can be overridden. The packaging script also accepts `HAIKU_HOST_TOOLS`
for Haiku's Linux-hosted resource compiler and package tools.

Output: `artifacts/haiku/photocraft-0.20.1~airos1-3-x86_64.hpkg`. Install on the
target with `pkgman install /path/to/photocraft-0.20.1~airos1-3-x86_64.hpkg`.
PhotoCraft appears in Deskbar's Applications menu and at
`/boot/system/apps/PhotoCraft`. Its native icon and executable MIME attributes
are embedded in the package. Existing preferred applications are preserved, and
PhotoCraft becomes the preferred application only of its own documents and
Photoshop files: PNG and JPEG stay with ShowImage (PhotoCraft is in their Open
With menu).

The vendor patches enable Haiku's existing Vulkan backend in wgpu 30.0.1 and
adapt cap-primitives 4.0.3 to Haiku's filesystem metadata and flags. See
[`vendor/README.md`](../vendor/README.md). No automation capability checks are
removed. The dependency's regular-file `st_rdev = -1` sentinel has a regression
test because the original unsigned conversion panicked on `.pcraft` opens.

## Native integration and automation

The host supplies native windows, keyboard/mouse input, display-density changes,
asynchronous Open/Save/folder panels, Tracker document refs, text clipboard and
PNG plus Haiku `image/bitmap` clipboard exchange. Saved files receive MIME types.
Native close/quit requests respect the editor's unsaved-changes dialog.

Settings live in `~/config/settings/PhotoCraft`. `PHOTOCRAFT_CONFIG_DIR` selects
an isolated directory, and `PHOTOCRAFT_NO_RECOVERY=1` disables recovery for tests.

### One running copy

As the desktop app keeps one PhotoCraft per user (`single_instance`), one copy
runs (`B_SINGLE_LAUNCH`): documents opened from Tracker while it runs arrive in
it (`B_REFS_RECEIVED`), and a later launch from Terminal hands its arguments to
it (`B_ARGV_RECEIVED`, relative paths resolved against the launch's folder) and
ends before it touches the log, the preferences or the recovery records. Either
way the documents open as tabs through the editor's own open path, as File ›
Open does, and the window comes to the front, un-minimized (also for a launch
without documents: the Deskbar's `B_SILENT_RELAUNCH`, which `BApplication`
alone answers by activating the team, leaving a minimized window down). The
copy's own arguments, which `BApplication` posts to itself before
`B_READY_TO_RUN` without a reply address (so `IsSourceRemote()` calls them
remote), are left to the Rust side, which opened them already. The system
matches a running copy by its executable file, not its signature, so a test
build in another folder runs beside the installed one, each
with its own recovery records. The desktop app gives automation (`--control`) a
process of its own; one executable file can't have that here, so a `--control`
launch while that file's copy runs ends with an error: run the test instance
from a copy of the executable (or with nothing else running from it). A build
without the rdef resources (no `rc`/`xres` step) is multiple-launch.

### Scrolling

A mouse wheel scrolls in whole steps, as before. An air/OS touchpad's scroll
gesture (`B_MOUSE_WHEEL_CHANGED` with `be:device_subtype` 2,
`be:wheel_precise_delta_*` and `be:wheel_phase`, air/OS since 2026-10-27)
reaches the editor as a Mac trackpad's does in the desktop app
(`MouseWheelSource::Trackpad`): its unrounded steps become points (a step is
egui's line, 40 points), with the gesture's start and end. The canvas then pans
(or zooms, with the wheel's zoom modifier) with the fingers and without the
wheel's easing, and egui's lists treat it as a trackpad. The end of a gesture
that arrives with its last movement is held for the next frame (egui drops the
deltas of a gesture that ended). air/OS's touchpad has no pinch gesture, so
Zoom with Trackpad Pinch has nothing to act on: zoom with the wheel's modifier,
the keys or the Zoom tool.

### Updates

PhotoCraft is a package on air/OS, updated by pkgman and SoftwareUpdater, and
`craft-update` has no Haiku platform; the start-up check is off (the host gives
no `check_updates` service). Help › Check for Updates is left out of the menus
and the command search, and the command itself (automation) only opens the
updates window saying that SoftwareUpdater installs newer versions. The
community links (Help › Discord, the Discord button on the start screen and in
About) stay: they open the web browser, and upstream has no switch for the host
to hide them.

### No ArtCraft marks

This fork carries no ArtCraft marks, as `docs/brand/LICENSE-brand.txt` requires of a published
modified version (`docs/brand/README.md`); the start screen and About show PhotoCraft's own
icon. Since `0.20.1~airos1-4` the About box also says, on air/OS, that the port is based on
PhotoCraft by the ArtCraft team and is not an ArtCraft product.

### Windows: one `BWindow` per egui viewport

The desktop app opens floating panels, extra document windows (Window › Arrange
› New Window for Document) and Camera Raw in OS windows of their own: each is an
egui viewport (craft-ui's dock area draws a floating panel group with
`show_viewport_immediate`). The host used to embed them all in the main window;
it now gives every viewport a native window, as eframe does:

- A floating panel group (dragged out of the dock, or `window.panel.float`) is
  an undecorated window (`B_NO_BORDER_WINDOW_LOOK`) with craft-ui's own bar.
  Dragging the bar moves it (craft-ui moves the window with `OuterPosition`
  as the pointer goes, as on Windows and X11); its edges and corners resize it
  (craft-ui's resize bands send `BeginResize`, and the window follows the
  pointer while the button stays down); dragging a tab onto the dock docks it
  again; × closes the panel. Panel windows float above every window
  (`B_FLOATING_ALL_WINDOW_FEEL`) while PhotoCraft is active and drop to
  normal windows (`B_NORMAL_WINDOW_FEEL`, behind the active application's) when
  another application is activated, and while a modal dialog is open, as
  craft-ui asks (`WindowLevel::AlwaysOnTop`/`Normal`). The Studio themes'
  Properties card stays inside the main window, as upstream keeps it.
- Saved workspaces put floating panels back in their windows at the next start.
- A document's extra window and Camera Raw are normal titled windows; closing
  one closes that window only. The main window's close button and Quit ask
  about unsaved documents, then close every window.
- The native menu bar, the file panels and the screen colour picker belong to
  the main window. Full Screen modes fill the monitor with the main window
  without its border; it keeps its normal feel, so the floating panels stay in
  front of it (a Deskbar set to Always on Top stays in front too).
- Pen tablets: the stylus samples go to the editor's stylus feed, which is the
  app's, as AppKit's event monitor and the X11 reader feed it in the desktop
  app; the pointer moves they come with go to the window they happened in.

Design (shared with WordCraft, whose host has the same driver): `src/viewports.rs`
is a platform-neutral multi-viewport driver (immediate and deferred viewports,
per-window input, every viewport's `ViewportInfo` in each pass, builder changes
and `ViewportCommand`s as native window commands, windows closing when egui drops
their viewport, repaints by the pass that draws a viewport), tested on Linux
with a fake platform (`src/viewports/tests.rs`). `src/platform.rs` is its air/OS
side: `host.cpp` keeps its `PcWindow`s in a map by id and tags every event with
its window; Vulkan keeps one device and egui renderer (the textures and the
canvas's paint callback resources are the app's) with a presenter per window,
and a window whose frame is unchanged isn't drawn again; the rasteriser keeps
one texture store with a canvas per window. Each window has its own direct
connection (the main window's canvas starts below its menu bar), cursor, full
screen state and pointer drag. A GPU fault, reported by the editor's canvas or
a window's frame, switches the editor and every window to software at the next
frame. The shell runs the editor's frame in the root viewport's pass; a close
request for another window gets one more pass, in which the window closes once
the app has stopped showing it.

The type tool settles a composition itself and asks for an IME reset
(`IMEOutput::reset_request`), then ignores the input method (`reset_guarded`)
until the reset is reported done. `src/viewports.rs` answers it as DeckCraft's
host does: the window's input method is stopped and the next pass reports
`Event::ImeResetCompleted`, after the input queued before it. The host has no
input method support yet (`host.cpp` takes no `B_INPUT_METHOD_EVENT`, and the
platform's `ime_caret`/`ime_stop` do nothing), so today only typed text reaches
the type tool; the answer keeps it from waiting forever once compositions
arrive.

`tools/haiku/window-probe.cpp` (its comment says how to build it on air/OS)
lists a running copy's windows (frame, look, feel, active) and sends pointer
drags and clicks at screen points the way the input server does, for testing
without someone at the mouse: `window-probe TEAM drag X0 Y0 X1 Y1`.
`window-probe TEAM enter TITLE` presses Enter in another team's window (a
printer driver's setup dialog or alert, whose application is busy running it).
It can't press the real buttons, so a window clicked by it isn't activated, and
another application taking focus during a drag ends the drag (as it should).

Tested on the x399 (Vulkan with changed-tile readback, `PHOTOCRAFT_RENDERER=cpu`,
and `PHOTOCRAFT_PRESENT=direct` with `PRESENT_VERIFY=1`: no wrong pixel in the
main window or the panels' windows): floating Layers and History, moving a panel
by its bar (to the point), resizing it from a corner and from its left edge,
docking it again by dragging its tab onto the Color group, clicks in a panel
(History states), its × button, PhotoCraft losing focus to Tracker and getting
it back (panels normal, then floating again), a modal Save Changes prompt
(panels drop behind, come back after Cancel), a pen stroke from
`tablet-probe` in the main window (it tapers as before), a document's extra
window opened and closed, Full Screen Mode With Menu Bar and back with panels
floating, saved floating panels coming back at the next start, and quitting
with panels open and an unsaved document (Don't Save). Camera Raw's own window
wasn't tried.

### Printing

File › Print (and Print One Copy) prints through the Be print kit. Upstream
renders the print-ready page as a PDF (the paper, with the image placed, scaled
and colour-handled on it, and the marks) and hands it to `craft-print`, which
only knows CUPS and Windows; the host installs a preferred spooler
(`Session::print_spooler`) and a printer list (`Session::printer_source`) in
its place (`src/services.rs`):

- The Printer menu lists the print server's printers (the folders in
  `~/config/settings/printers`, as the Printers preferences show them; the
  default first). "Default printer" is the print server's default printer.
- The PDF's page is rasterised by hayro (`src/print.rs`, as PdfCraft draws its
  pages) at the printer's resolution, at most 300 dpi, and placed on the
  driver's paper at its real size, centred (shrunk only when it is bigger,
  turned when a landscape page meets portrait paper). Only the strips of rows
  with ink are spooled, so the white paper around the image costs nothing.
  Copies go to the driver.
- A printer's settings come from its driver through `print_addon_server`, as
  the print server gets them (`BPrintJob::ConfigPage` only reaches the default
  printer). libprint's drivers (PostScript, PCL, Gutenprint) have no defaults, so
  the first print on such a printer opens its Paper setup. Shift held while
  printing (or `PHOTOCRAFT_PRINT_SETUP=1`) opens the driver's page and job setup;
  the answers are kept per printer in `~/config/settings/PhotoCraft/printers`.
- Colour: libprint's drivers start in monochrome; PhotoCraft's jobs ask for
  colour, unless the printer's job setup has been answered, whose choice then
  stays.
- A small window shows the job being spooled and cancels it.

Tested on the x399 with the "PS-File" printer (the PostScript driver on a
JetDirect transport to a local `nc -l -p 9100`, the output turned into PNGs with
Ghostscript): a 605×179 px image at 50 % on A4 printed in colour, 4.20 × 1.24 in
(1261 × 373 dots at 300 dpi) and centred on the sheet; landscape with 2 copies
printed twice, turned onto the portrait paper and centred; the first job opened
the driver's Paper setup once, later ones didn't; with
`PHOTOCRAFT_PRINT_SETUP=1` the page and job setup opened, and the job setup's
Monochrome was used for that job and the next ones. The printer dialogs were
answered with `tools/haiku/window-probe.cpp`'s `enter`.

`native/print.cpp` and `src/print.rs` are WordCraft's host's (with the `pc_print_`
prefix, and a `color` option the WordCraft copy doesn't have yet).

### System services

The host fills in the editor's platform services (`Services` in
`crates/ui-egui/src/services.rs`) the Haiku way:

- **Menu bar** (`native_menu`, `src/native_menu.rs`): the menus are a native
  `BMenuBar` at the top of the window, and the in-window menus are hidden.
  Upstream lays them out for a Mac (an app menu named PhotoCraft); here About
  goes at the end of Help, Settings (the Preferences pages) at the end of Edit,
  Language and Appearance at the end of Window, and Quit at the end of File.
  Minimize, Zoom and Close Window are the window's own. Keys stay with the
  editor, as upstream's contract asks: the window hands Command keys to the
  canvas before `BWindow` looks for a menu shortcut, so the menus only show
  them (Command shortcuts as Haiku draws them, the others, such as `F1`,
  `Shift+F5` or a tool's letter, as text). Command+Q still reaches `BWindow`
  and runs File › Quit, with the Save Changes prompt.
  `PHOTOCRAFT_NATIVE_MENU=0` keeps the in-window menus. The window grows by
  the bar, so the canvas keeps its size; the interface's viewport, resize
  commands and the direct presentation's frame start below the bar (the direct
  path with the bar is untested, like the direct path on NVK).
- **Pen tablets** (`src/tablet.rs`): Haiku's tablet input add-ons
  (`input_server/devices/tablet` for USB/I²C HID tablets, `wacom`, `easypen`)
  send the pen's state with `B_MOUSE_MOVED`: `be:tablet_pressure` (0..1),
  `be:tablet_eraser` and, when the pen has it, `be:tablet_tilt_x`/`_y`. The
  host passes each sample to the canvas's stylus input (the one the desktop
  app's macOS and X11 readers feed), so pressure, tilt and the eraser end work
  as there (Preferences › Tools › Use Tablet Pressure, the eraser end selecting
  the Eraser). A pen's moves are never merged, and its drags keep the pointer
  history, so a stroke gets every sample. The HID add-on's button messages carry
  no sample (the pen keeps its last one), and its tilt is the HID report's value
  scaled to 0..1 (upright at 0.5), Wacom's -1..1; both become ±64°. Haiku
  reports no barrel rotation. `tools/haiku/tablet-probe.cpp` sends the canvas a
  stroke as the add-ons would, for testing without a tablet.
- **Monitor profiles** (`read_displays`, `src/displays.rs`): neither Haiku nor
  air/OS keeps a colour profile for a screen (app_server and the Screen
  preferences have no colour management). So the profile of a monitor is a file
  in `~/config/settings/ColorProfiles/` (the folder is made at the first launch),
  named after the monitor; the first of these that exists is used, whatever the
  letter case, `.icc` or `.icm`:
  1. `<monitor name> <serial number>.icc`, to tell two identical monitors apart;
  2. `<monitor name>.icc`, the monitor's name in the Screen preferences
     (its EDID name, e.g. `DELL U2720Q.icc`);
  3. `<connector>.icc` (e.g. `DP-2.icc`), for a monitor without EDID;
  4. `default.icc`, for every monitor without one of its own.

  On air/OS each monitor of the display layout is a display of its own, with
  its frame on the desktop; on Haiku the screen, named by
  `BScreen::GetMonitorInfo`. With Edit › Color Settings › Monitor Profile at
  Auto, the canvas is shown in the profile of the monitor most of the window is
  on, and Help › System Info lists each monitor's. A monitor without a profile
  is shown as sRGB, and the editor says so once. The folder is also among the
  installed profiles the colour dialogs list (with
  `~/config/non-packaged/data/color/icc` and `/boot/system/data/color/icc`).
- **Screen colour picker** (`screen_pick`): Pick Screen Color in the colour
  dialogs covers every monitor with a snapshot of the screen
  (`BScreen::GetBitmap`) under a loupe; a click picks the pixel under the
  pointer, Esc or a right click cancels, the wheel zooms. The picked pixel is
  converted to sRGB through the profile of its monitor, as above. (The editor's
  own picker shows its snapshots in viewports of their own, which this host
  embeds in its window, so the picker is native.)
- **Caps Lock** (`caps_lock`) shows the painting tools' precise cursor;
  **Beep When Done** (`beep`) plays the Beep sound of the Sounds preferences;
  Appearance › Auto follows the panel colour of the Appearance preferences
  (`system_theme`, re-read when they change).
- **Drops** (`cursor_pos`): files dropped on the window go to the editor as the
  desktop app's do: on the canvas they are placed as layers, elsewhere opened.
- **Leaving** (`quit`): once the Save Changes prompts are answered, the app
  ends through the window's own close. `flush_autosaves` (finish the queued
  crash-recovery writes and wait for them) is there for upstream's ending
  without asking, when the window's GPU device is lost; this host switches to
  software rendering instead (see Rendering), so nothing calls it yet.

No control listener is opened by default. For an isolated test instance:

```sh
PHOTOCRAFT_CONFIG_DIR=/boot/home/PhotoCraft-validation/settings \
PHOTOCRAFT_RENDERER=vulkan /boot/system/apps/PhotoCraft \
  --control 7878 \
  --control-token-file /boot/home/PhotoCraft-validation/control.token \
  --automation-read-root /boot/home/PhotoCraft-validation \
  --automation-write-root /boot/home/PhotoCraft-validation
```

The server creates its token file with mode 0600. `tools/haiku/control.py` reads
that file locally and sends JSON requests from stdin. Paths in `app.open`,
`app.save` and screenshots are relative to the granted roots; absolute paths,
parent traversal and escaping symlinks are refused. Use the upstream
[control protocol](control-protocol.md) for editing commands.

`tools/haiku/validate.py --token-file FILE --report REPORT.json` runs on the
target against that test instance. It creates a synthetic 6000×4000 document,
benchmarks repeated opacity changes, simulates GPU loss, checks full software
fallback, and saves afterward. It changes the test instance's GPU preference.
The native clipboard/key probes under `tools/haiku/` exercise Be API integration.

## Hardware results

### 0.17.0 on the X399 — 29 October 2026

`tools/haiku/validate.py` against 0.17.0 with the HAIKU5 host and craft-fonts, on
the X399 (GTX 1070, the system's NVK Mesa 25.3.0-devel, 200 %; no private
Vulkan runtime is needed any more), recorded under `revalidation_0_17` in
[`haiku-validation.json`](haiku-validation.json):

| Device / driver | Vulkan median | CPU median | CPU/Vulkan ratio |
|---|---:|---:|---:|
| X399, NVIDIA GTX 1070, NVK Mesa 25.3.0-devel | 47.3 ms | 791.4 ms | 16.7× |

Vulkan is twice as fast as with 0.10.0 (97.3 ms): the changed-tile presentation
and upstream's damage tracking. Simulated GPU loss switched the canvas and the
window to software and editing and saving went on. A native `image/bitmap`
pasted as a layer of its size, and Copy Merged put both PNG and a native bitmap
on the clipboard. The Japanese interface is drawn in full (the build without
craft-fonts shows missing-glyph boxes). The system services above were checked
on the same machine: tablet strokes from `tablet-probe` (no tablet is attached),
a monitor profile in `ColorProfiles`, the screen picker with and without it,
the menu bar, and quitting.

An arm64 build cross-compiles with the airos-ci toolchain (its
`aarch64-unknown-haiku` target and the arm64 SDK); it has not been run on an
arm64 machine yet. The Framework 13 results below are still 0.10.0's.

### 0.10.0 — 18 October 2026

These results are for PhotoCraft 0.10.0 (`0.10.0~airos1-2`).

Both GPUs rendered the full editor at 1.75× density. The layered 640×480 fixture
contains a soft brush stroke, a Multiply layer and a brightness/contrast
adjustment with its mask. Its GPU canvas pixels matched the CPU export exactly
at 8 bits; at 16 and 32 bits, maximum displayed-channel error was 1/255.
`.pcraft` save/reopen exports were pixel-identical at all three depths. PSD
round trips preserved all four layers and depth, with maximum export error 1/255.
The final installed package (`0.10.0~airos1-2`, source `cbe6d62e6`) passed
GPU rendering and layered open/save checks on both devices. Cold native
document-ref launches opened the PSD on both, with the expected window title.

Native bitmap clipboard paste was pixel-exact, and copied images advertised both
PNG and native bitmap formats. Both devices passed authentication, path-escape,
unsaved-quit cancellation, and GPU-loss/edit/save checks. With a missing Vulkan
ICD, auto mode also opened, edited, saved and captured a frame in software on
both devices.

The 24 MP benchmark uses three layers, two warmups and eight measured opacity
changes. Each sample measures a command through the next UI frame on the same
machine, including rendering and presentation. These are end-to-end latencies,
not GPU kernel timings or claims about every filter.

| Device / driver | Vulkan median | CPU median | CPU/Vulkan ratio |
|---|---:|---:|---:|
| Laptop, AMD Radeon 760M, RADV Mesa 25.3.6 | 57.6 ms | 467.1 ms | 8.1× |
| X399, NVIDIA GTX 1070, NVK Mesa 25.3.0-devel (private runtime) | 97.3 ms | 906.7 ms | 9.3× |

The native Open panel opened/cancelled and Save As wrote a correctly typed PSD
on the laptop. The metadata dependency's 16 unit tests also passed on both
Haiku devices. Structured rendering/round-trip/benchmark evidence is in
[`haiku-validation.json`](haiku-validation.json).

Local gates passed: 3,144 editor UI unit/integration tests (13 ignored), 160 text
tests (4 ignored), 10 native-host raster/input tests, Linux clippy on the affected crates, native
host clippy, all L0–L6 WebAssembly checks and the 32-crate layering check.
The native clippy invocation uses `--no-deps`; without it Rust 1.99 reports a
false positive in an unchanged dependency's already-const thread-local initializer.
The full corpus gate passed 3,805 tests (27 ignored). All five quick-performance
programs completed successfully on Linux/llvmpipe. Quick mode does not apply
full-size budgets, and the regression comparison was skipped because upstream
records its baseline on a different machine class (Apple M4 Pro). These host
checks are separate from the real AMD/NVIDIA measurements above. Details are in
the fork's
[release validation record](https://github.com/jmgasper/photocraft/blob/main/docs/haiku-validation.json).

## Upstream 0.20.1 merge (2026-11-04)

Upstream `d93e65d00186` (PhotoCraft 0.20.1, about 1,630 commits after 0.17.0) was merged (not
rebased) into `main`. Upstream still locks wgpu 30.0.1, cap-primitives 4.0.3 and the same egui
fork, so the vendored crates are unchanged, and its workflows still pin craft-fonts
`b076417b5880`. The air/OS side:

- The update window is now craft-update's `CheckResultDialog`; on air/OS Check for Updates
  (automation only: the menus and the command search leave it out) still opens a window that
  says SoftwareUpdater updates the package.
- The shared `control_server.rs` takes a listener bound before the window opens, as the
  desktop app now does: a `--control` port that is in use ends the launch with an error.
- Saves go through upstream's `encode_with`: a PSD/PSB is written straight into the temporary
  file instead of being held in memory whole (#6607).
- **SVG clipboard** (`clipboard_get_svg`): Paste As can import the SVG another application
  copied, from `image/svg+xml` clipboard data or SVG markup copied as text.
- **Edit Contents in another application** (`open_external_svg`): an SVG, AI, PDF or EPS Smart
  Object can be edited in an external program; the host uses the desktop app's
  `external_svg.rs` (by path), which writes a working copy to a temporary folder, starts the
  program on it and brings each save back as an undo step. No VectorCraft or Illustrator exists
  for air/OS, so choose the editor (such as Inkscape) with Other application; VectorCraft is
  looked for only in upstream's Unix places and is reported as not found. AI/PDF/EPS sources need
  VectorCraft's CLI for their previews, so only SVG works here. PhotoCraft's internal editor
  stays available.
- Not hooked up: upstream's start-up failure dialog (`startup_report`; the host already shows an
  alert when the interface can't start), glibc malloc tuning (Linux only), and the new
  `alert` sound (unset, as on every platform, so it falls back to the Beep sound).
- New menu items reach the native `BMenuBar` by themselves: it is built from upstream's menu
  model (`photocraft_ui_egui::native_menu`), which upstream did not change.

Checked on the X399 (NVK, changed-tile readback) with the x86_64 build: it starts on Vulkan,
draws the editor and opens a PNG given on the command line; the native menu bar has upstream's
new Type › OpenType › Numerals submenu, Help ends with About and has no Check for Updates; over
automation a new document with a layer was saved as PSD (the streamed write) and `.pcraft` and
the PSD reopened; a second `--control` launch on the port in use ended with the bind error; both
runs quit through `hey PhotoCraft quit` with nothing in the syslog. External SVG editing and the
SVG clipboard were not tried on the machine.

## Upstream 0.17.0 merge (2026-10-29)

Upstream `69b8fd9c14b2` was merged (not rebased) into this fork's `main`. Upstream moved the canvas
modules under `crates/ui-egui/src/canvas/`, split the application into `src/app/`, and moved to
its own egui 0.37 and winit forks (`[patch.crates-io]`). The air/OS changes follow it:

- `photocraft-ui-egui` uses `wgpu` and `egui-wgpu` directly and depends on `eframe` only off
  air/OS. `eframe::App` delegates to `frame_exit`, `frame_logic`, `frame_input` and `frame_ui`,
  which the native host calls with `integration::Frame`.
- Upstream still locks wgpu 30.0.1 and cap-primitives 4.0.3, so the vendored copies and their
  patches are unchanged. They sit beside upstream's egui and winit patches.
- Upstream now saves recovery and closes the app when the window's GPU device is lost (#3438).
  The air/OS host keeps its software fallback instead: it calls `forget_window_device` after
  `set_wgpu`, so a fault (including `ui.gpu.simulateLoss`) switches the canvas and window to CPU.
- egui 0.37 delivers screenshots via `ScreenshotCallback`, and wheel events carry a
  `MouseWheelSource` (a wheel's or a touchpad's: see Scrolling). Import takes
  `ImportOptions`, and the clipboard image reader returns `Result<Option<_>>`.

## Native application icon (2026-10-26)

The air/OS icon is an original landscape print and paintbrush, licensed under
MIT OR Apache-2.0. Its 64-unit vector drawing follows the
[Haiku icon guidelines](https://www.haiku-os.org/development/icon-guidelines):
vertical edges stay upright in perspective, the main light comes from the top
left, the right faces are darker, a floor shadow extends to the right, and the
silhouette has a two-unit black outline (one pixel at 32px). Broad details are
intended to remain legible at 16px and 32px. No fonts or third-party artwork are used.

Rebuild both the native HVIF and its SVG preview from this checkout:

```sh
python3 tools/haiku/make-icon.py
```

`apps/photocraft-haiku/resources/PhotoCraft.hvif` is the packaged icon;
`apps/photocraft-haiku/resources/PhotoCraft.svg` exports the same geometry for inspection.
The existing `.rdef` imports the HVIF, and `tools/haiku/package.sh` embeds it in
the executable's resources. Tracker and Deskbar therefore use the vector icon.
The upstream icons for other platforms remain separate. Native previews can be
rendered on Haiku with `BIconUtils::GetVectorIcon`; review at 16, 32, 64 and 128px
on light and dark backgrounds before changing the drawing.

Package version `0.10.0~airos1-3` includes this icon update.
