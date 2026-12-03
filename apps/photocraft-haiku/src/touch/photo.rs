//! PhotoCraft's touch layout (air/OS Mobile), after iPhoto for iPad: the editor's own canvas in
//! the middle, a metal bar above it (back to the documents, the document's name, Undo, Redo and
//! ⋯ with the File commands in a native action sheet), the tools as a glyph bar (along the
//! bottom of a phone, a rail down the side of a tablet), and the Brush, Layers, Adjust, Color and
//! History panes as sheets (from the bottom on a phone, a column on the right of a tablet), with
//! touch-sized sliders for the brush. Zoom buttons float over the canvas. A finger paints and
//! selects on the canvas with the tool in use (MobileShell's direct touch, see [`direct_rect`]);
//! with the Hand or Zoom tool it pans the canvas.
//!
//! The editor draws as on the desktop with its menu bar, options bar, toolbar, status bar and
//! dock switched off for the touch frames only (see [`Chrome`]), so the desktop layout comes
//! back exactly as it was.

use egui::{Color32, Rect, Ui, pos2, vec2};
use photocraft_ui_egui::PhotocraftApp;
use photocraft_ui_egui::dock::Group;
use photocraft_ui_egui::state::Tool;

use super::kit::{self, Face, Glyph, Metrics, Segment, SheetPlace, Shape2};
use super::{SheetItem, Touch, glyph};

/// The panes the layout opens as sheets.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pane {
    Brush,
    Layers,
    Adjust,
    Color,
    History,
}

const PANES: [(Pane, &str); 5] = [(Pane::Brush, "Brush"), (Pane::Layers, "Layers"), (Pane::Adjust, "Adjust"), (Pane::Color, "Color"), (Pane::History, "History")];

/// The tools of the touch tool bar, in Photoshop's toolbar order; each slot shows its group's
/// tool in use (the Lasso slot shows the Polygonal Lasso when that is chosen).
const TOOLS: &[&[Tool]] = &[
    &[Tool::Move],
    &[Tool::RectMarquee, Tool::EllipseMarquee],
    &[Tool::Lasso, Tool::PolygonLasso, Tool::MagneticLasso],
    &[Tool::QuickSelection, Tool::MagicWand, Tool::ObjectSelection],
    &[Tool::Crop, Tool::PerspectiveCrop],
    &[Tool::Eyedropper],
    &[Tool::SpotHealing, Tool::Healing, Tool::Patch, Tool::Remove, Tool::RedEye],
    &[Tool::Brush, Tool::Pencil, Tool::MixerBrush],
    &[Tool::CloneStamp, Tool::PatternStamp],
    &[Tool::Eraser, Tool::BackgroundEraser, Tool::MagicEraser],
    &[Tool::Gradient, Tool::PaintBucket],
    &[Tool::Blur, Tool::Sharpen, Tool::Smudge],
    &[Tool::Dodge, Tool::Burn, Tool::Sponge],
    &[Tool::Type, Tool::VerticalType],
    &[Tool::Rectangle, Tool::EllipseShape, Tool::Line, Tool::CustomShape],
    &[Tool::Hand],
    &[Tool::Zoom],
];

/// The ⋯ sheet's commands: the File menu's for a touch screen, the menu's label and enabled
/// state are the editor's. Activities first (with their glyphs).
const SHARE: &[(&str, i32)] = &[
    ("file.new", glyph::ADD),
    ("file.open", glyph::FOLDER),
    ("file.export.exportAs", glyph::ACTION),
    ("file.save", 0),
    ("file.saveAs", 0),
    ("file.export.quickExportAsPng", 0),
    ("file.print", 0),
    ("file.revert", 0),
    ("file.close", 0),
    ("edit.preferences.general", 0),
    ("help.about", 0),
];

/// The Adjust pane's Image › Adjustments commands (each opens its dialog).
const ADJUSTMENTS: &[&str] = &[
    "image.adjustments.brightnessContrast",
    "image.adjustments.levels",
    "image.adjustments.curves",
    "image.adjustments.exposure",
    "image.adjustments.vibrance",
    "image.adjustments.hueSaturation",
    "image.adjustments.colorBalance",
    "image.adjustments.blackWhite",
    "image.adjustments.photoFilter",
    "image.adjustments.shadowsHighlights",
    "image.adjustments.invert",
    "image.adjustments.desaturate",
];

const SHEET_SHARE: u32 = 1;

/// The layout's own state, kept across frames and presentations.
#[derive(Default)]
pub struct Layout {
    pane: Option<Pane>,
    /// The Adjust pane shows the Properties tab (the adjustment layer's settings) rather than the
    /// list of adjustments.
    adjust_properties: bool,
    /// The ⋯ sheet's commands by item index, while it is up.
    share: Vec<String>,
    /// The Brush pane lists the brush presets.
    presets: bool,
    /// Where a finger draws instead of panning, after the last frame (egui points).
    pub direct: Option<Rect>,
}

/// The desktop chrome the touch frames switch off, and the user's own settings for it.
struct Chrome {
    menu_bar: bool,
    options_bar: bool,
    status_bar: bool,
    toolbar: bool,
    dock: bool,
    properties: bool,
}

impl Chrome {
    fn take(app: &mut PhotocraftApp) -> Self {
        let p = &mut app.ui.panels;
        let saved = Self { menu_bar: p.menu_bar, options_bar: p.options_bar, status_bar: p.status_bar, toolbar: p.toolbar, dock: p.dock, properties: p.properties };
        p.menu_bar = false;
        p.options_bar = false;
        p.status_bar = false;
        p.toolbar = false;
        p.dock = false;
        p.properties = false;
        saved
    }

    /// Puts the user's settings back; one a command changed during the frame (Window ›
    /// Layers…) is taken as the new setting.
    fn restore(self, app: &mut PhotocraftApp) {
        let p = &mut app.ui.panels;
        let keep = |now: bool, saved: bool| if now { true } else { saved };
        p.menu_bar = keep(p.menu_bar, self.menu_bar);
        p.options_bar = keep(p.options_bar, self.options_bar);
        p.status_bar = keep(p.status_bar, self.status_bar);
        p.toolbar = keep(p.toolbar, self.toolbar);
        p.dock = keep(p.dock, self.dock);
        p.properties = keep(p.properties, self.properties);
    }
}

fn run(app: &mut PhotocraftApp, ctx: &egui::Context, id: &str) {
    if let Err(e) = photocraft_ui_egui::menus::invoke(app, ctx, id, serde_json::json!({})) {
        app.ui.status = e;
        app.ui.status_error = true;
    }
}

fn enabled(app: &PhotocraftApp, id: &str) -> bool {
    photocraft_ui_egui::menus::is_enabled(app, id)
}

/// The editor's frame in the touch layout.
pub fn frame(app: &mut PhotocraftApp, ui: &mut Ui, touch: &mut Touch, layout: &mut Layout, info: &mut photocraft_ui_egui::integration::Frame) {
    let ctx = ui.ctx().clone();
    let m = touch.m;
    answers(app, &ctx, touch, layout);
    m.apply_spacing(ui.style_mut());
    let phone = m.is_phone(ui.max_rect().width());
    let documents = app.session.documents().len();
    let home = app.ui.chrome.shows_home(documents, app.session.prefs().general.auto_show_home_screen) || documents == 0;
    top_bar(app, ui, touch, layout, &m, phone, home);
    if !home {
        if phone {
            phone_bar(app, ui, touch, layout, &m);
        } else {
            tool_rail(app, ui, touch, &m);
        }
        if let Some(pane) = layout.pane {
            let place = if phone { SheetPlace::Bottom } else { SheetPlace::Side };
            let title = PANES.iter().find(|(p, _)| *p == pane).map_or("", |(_, t)| photocraft_ui_egui::i18n::t(t));
            if !kit::sheet(ui, &m, "pc-touch-pane", place, title, |ui| pane_body(app, ui, layout, &m, pane)) {
                layout.pane = None;
            }
        }
    }
    let canvas = ui.available_rect_before_wrap();
    let chrome = Chrome::take(app);
    app.frame_ui(ui, info);
    chrome.restore(app);
    let editing = !home && app.session.active().is_some();
    if editing {
        zoom_buttons(app, &ctx, &m, canvas);
    }
    layout.direct = if editing { direct_rect(&ctx, app.ui.tool, app.last_canvas_rect, m.target * 3.0) } else { None };
}

/// The id of the zoom buttons' area over the canvas.
fn zoom_area() -> egui::Id {
    egui::Id::unique("pc-touch-zoom")
}

/// Where a finger is a mouse rather than a slide that pans (MobileShell's direct touch, Mobile
/// Kit 4): the canvas, while a tool that paints, selects, moves or places is chosen. The Hand and
/// Zoom tools leave it to pan the canvas (and Zoom's tap to zoom), and so does anything floating
/// over the canvas (a dialog, a menu, a pop-up) whose lists the finger scrolls: a window or area
/// covering at least `big` points of the canvas both ways. Strips over it (the zoom buttons, a
/// tool's on-canvas bar) take taps and drags as a mouse's either way.
fn direct_rect(ctx: &egui::Context, tool: Tool, canvas: Rect, big: f32) -> Option<Rect> {
    if matches!(tool, Tool::Hand | Tool::Zoom) || !canvas.is_positive() {
        return None;
    }
    let covered = ctx.memory(|mem| {
        mem.areas().visible_layer_ids().into_iter().any(|layer| {
            matches!(layer.order, egui::Order::Middle | egui::Order::Foreground)
                && layer.id != zoom_area()
                && mem.area_rect(layer.id).is_some_and(|r| {
                    let over = r.intersect(canvas);
                    over.width() >= big && over.height() >= big
                })
        })
    });
    (!covered).then_some(canvas)
}

/// The ⋯ sheet's choice.
fn answers(app: &mut PhotocraftApp, ctx: &egui::Context, touch: &mut Touch, layout: &mut Layout) {
    if let Some(index) = touch.take(SHEET_SHARE) {
        let chosen = usize::try_from(index).ok().and_then(|i| layout.share.get(i).cloned());
        layout.share.clear();
        if let Some(id) = chosen {
            run(app, ctx, &id);
        }
    }
}

fn document_title(app: &PhotocraftApp) -> String {
    app.session.active().map_or_else(|| "PhotoCraft".to_owned(), |d| d.doc.name.clone())
}

fn top_bar(app: &mut PhotocraftApp, ui: &mut Ui, touch: &mut Touch, layout: &mut Layout, m: &Metrics, phone: bool, home: bool) {
    let ctx = ui.ctx().clone();
    let documents = app.session.documents().len();
    let title = if home { "PhotoCraft".to_owned() } else { document_title(app) };
    let mut share = false;
    let mut back = false;
    // The left side only says what was tapped: the right one has the app.
    let back_label = if home { (documents > 0).then(|| short(&document_title(app), 14)) } else { Some("Documents".to_owned()) };
    kit::top_bar(
        ui,
        m,
        "pc-touch-top",
        &title,
        |ui| {
            if let Some(label) = &back_label
                && kit::button(ui, m, Shape2::Back, Face::Text(label), true).clicked()
            {
                back = true;
            }
        },
        |ui| {
            if kit::plain_button(ui, m, Face::Glyph(Glyph::More), true, false).clicked() {
                share = true;
            }
            if home {
                if kit::plain_button(ui, m, Face::Glyph(Glyph::Folder), true, false).clicked() {
                    run(app, &ctx, "file.open");
                }
                if kit::plain_button(ui, m, Face::Glyph(Glyph::Add), true, false).clicked() {
                    run(app, &ctx, "file.new");
                }
                return;
            }
            if kit::plain_button(ui, m, Face::Glyph(Glyph::Redo), enabled(app, "edit.redo"), false).clicked() {
                run(app, &ctx, "edit.redo");
            }
            if kit::plain_button(ui, m, Face::Glyph(Glyph::Undo), enabled(app, "edit.undo"), false).clicked() {
                run(app, &ctx, "edit.undo");
            }
            if !phone {
                ui.add_space(m.font);
                let selected = layout.pane.and_then(|p| PANES.iter().position(|(q, _)| *q == p));
                let segments: Vec<Segment<'_>> = PANES.iter().map(|(_, t)| Segment::text(photocraft_ui_egui::i18n::t(t))).collect();
                // Right to left: the segments come out in their order all the same.
                if let Some(i) = kit::segmented(ui, m, egui::Id::unique("pc-touch-panes"), 0.0, selected, &segments) {
                    layout.pane = if selected == Some(i) { None } else { Some(PANES[i].0) };
                }
            }
        },
    );
    if back {
        if home {
            // Back from the Home covers to the open document.
            app.ui.chrome.home = None;
        } else {
            app.ui.chrome.home = Some(documents);
            layout.pane = None;
        }
    }
    if share {
        open_share(app, touch, layout);
    }
}

fn short(s: &str, max: usize) -> String {
    if s.chars().count() <= max { s.to_owned() } else { format!("{}…", s.chars().take(max - 1).collect::<String>()) }
}

fn open_share(app: &PhotocraftApp, touch: &mut Touch, layout: &mut Layout) {
    let items = photocraft_ui_egui::menus::menu_items(app);
    let mut sheet = Vec::new();
    layout.share.clear();
    for (id, g) in SHARE {
        let Some(item) = items.iter().find(|it| it.id == *id) else { continue };
        if !item.enabled {
            continue;
        }
        let label = item.label.trim_end_matches('…').trim_end_matches("...").to_owned();
        sheet.push(if *g != 0 { SheetItem::activity(label, *g) } else { SheetItem::action(item.label.clone()) });
        layout.share.push((*id).to_owned());
    }
    touch.open_sheet(SHEET_SHARE, &document_title(app), &sheet);
}

/// A tool slot's icon in the editor's own icon set.
fn tool_face(tool: Tool) -> impl Fn(&Ui, Rect, Color32) {
    move |ui: &Ui, rect: Rect, color: Color32| {
        photocraft_ui_egui::icons::paint(ui, rect, photocraft_ui_egui::icons::tool_icon(tool), rect.height(), color);
    }
}

/// Which tool a slot stands for: the one in use when it is in the slot's group, else its first.
fn slot_tool(app: &PhotocraftApp, slot: &[Tool]) -> (Tool, bool) {
    if slot.contains(&app.ui.tool) { (app.ui.tool, true) } else { (slot[0], false) }
}

fn tool_button(app: &mut PhotocraftApp, ui: &mut Ui, m: &Metrics, touch: &Touch, slot: &[Tool]) {
    let (tool, on) = slot_tool(app, slot);
    let face = tool_face(tool);
    let resp = kit::plain_button(ui, m, Face::Icon(&face), true, on);
    if resp.clicked() {
        // A second tap on the tool in use takes the next of its group, as a long press on the
        // desktop toolbar's flyout does.
        let next = if on && slot.len() > 1 { slot[(slot.iter().position(|t| *t == tool).unwrap_or(0) + 1) % slot.len()] } else { tool };
        photocraft_ui_egui::touch_api::select_tool(app, next);
        // No tooltips under a finger: the tool's name, briefly.
        if next != tool || !on {
            touch.toast(photocraft_ui_egui::i18n::t(next.label()), glyph::NONE);
        }
    }
    resp.on_hover_text(photocraft_ui_egui::i18n::t(tool.label()));
}

/// A phone's bottom bar: the tools in a strip that scrolls under a finger, and the panes.
fn phone_bar(app: &mut PhotocraftApp, ui: &mut Ui, touch: &Touch, layout: &mut Layout, m: &Metrics) {
    kit::bottom_bar(ui, m, "pc-touch-bottom", 2.0, |ui| {
        let rect = ui.max_rect();
        let tools = Rect::from_min_max(pos2(rect.left(), rect.top() + 2.0), pos2(rect.right(), rect.top() + 2.0 + m.target));
        let mut strip = ui.new_child(egui::UiBuilder::new().max_rect(tools.shrink2(vec2(m.font * 0.3, 0.0))).layout(egui::Layout::left_to_right(egui::Align::Center)));
        kit::scroll_strip(&mut strip, "pc-touch-tools", |ui| {
            ui.spacing_mut().item_spacing.x = 0.0;
            for slot in TOOLS {
                tool_button(app, ui, m, touch, slot);
            }
        });
        let panes = Rect::from_min_max(pos2(rect.left(), tools.bottom()), rect.max);
        let mut row = ui.new_child(egui::UiBuilder::new().max_rect(panes.shrink2(vec2(m.font * 0.5, 0.0))).layout(egui::Layout::left_to_right(egui::Align::Center)));
        let selected = layout.pane.and_then(|p| PANES.iter().position(|(q, _)| *q == p));
        let segments: Vec<Segment<'_>> = PANES.iter().map(|(_, t)| Segment::text(photocraft_ui_egui::i18n::t(t))).collect();
        let width = row.available_width();
        if let Some(i) = kit::segmented(&mut row, m, egui::Id::unique("pc-touch-panes"), width, selected, &segments) {
            layout.pane = if selected == Some(i) { None } else { Some(PANES[i].0) };
        }
    });
}

/// A tablet's tool rail down the left side.
fn tool_rail(app: &mut PhotocraftApp, ui: &mut Ui, touch: &Touch, m: &Metrics) {
    egui::Panel::left("pc-touch-rail").exact_size(m.target + m.font * 0.8).resizable(false).show_separator_line(false).frame(egui::Frame::NONE).show(ui, |ui| {
        let rect = ui.max_rect();
        kit::gradient_rect(ui.painter(), rect, 0.0, m.skin.bar_top, m.skin.bar_bottom);
        ui.painter().line_segment([rect.right_top() - vec2(0.5, 0.0), rect.right_bottom() - vec2(0.5, 0.0)], egui::Stroke::new(1.0, m.skin.bar_edge));
        let mut inner = ui.new_child(egui::UiBuilder::new().max_rect(rect.shrink2(vec2(m.font * 0.4, m.font * 0.3))).layout(egui::Layout::top_down(egui::Align::Center)));
        egui::ScrollArea::vertical().id_salt("pc-touch-rail-scroll").scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden).auto_shrink([true, false]).show(&mut inner, |ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            for slot in TOOLS {
                tool_button(app, ui, m, touch, slot);
            }
        });
    });
}

fn pane_body(app: &mut PhotocraftApp, ui: &mut Ui, layout: &mut Layout, m: &Metrics, pane: Pane) {
    let pro = photocraft_ui_egui::theme::Tokens::get(ui.ctx()).pro;
    match pane {
        Pane::Brush => brush_pane(app, ui, layout, m),
        Pane::Layers => desktop_panel(app, ui, Group::Layers, 0),
        Pane::Adjust => {
            let segments = [Segment::text("Adjustments"), Segment::text("Properties")];
            let width = ui.available_width();
            if let Some(i) = kit::segmented(ui, m, egui::Id::unique("pc-touch-adjust"), width, Some(usize::from(layout.adjust_properties)), &segments) {
                layout.adjust_properties = i == 1;
            }
            ui.add_space(m.font * 0.5);
            if layout.adjust_properties {
                desktop_panel(app, ui, Group::Properties, 0);
            } else {
                kit::section(ui, m, "Adjustment layer");
                desktop_panel(app, ui, Group::Properties, 1);
                kit::section(ui, m, "Apply to the layer");
                let ctx = ui.ctx().clone();
                let items = photocraft_ui_egui::menus::menu_items(app);
                for id in ADJUSTMENTS {
                    let Some(item) = items.iter().find(|it| it.id == *id) else { continue };
                    let label = item.label.clone();
                    if item.enabled && kit::row(ui, m, &label, "", Some(Glyph::Chevron), false).clicked() {
                        run(app, &ctx, id);
                    }
                }
            }
        }
        Pane::Color => {
            let tab = Group::Color.tabs(pro).iter().position(|t| *t == "Color").unwrap_or(0);
            desktop_panel(app, ui, Group::Color, tab);
        }
        Pane::History => desktop_panel(app, ui, Group::History, 0),
    }
}

/// A desktop dock panel in a pane, on the dock's own colour (its widgets are drawn for it).
fn desktop_panel(app: &mut PhotocraftApp, ui: &mut Ui, group: Group, tab: usize) {
    let t = photocraft_ui_egui::theme::Tokens::get(ui.ctx());
    kit::app_style(ui, |ui| {
        egui::Frame::NONE.fill(t.dock).corner_radius(6).inner_margin(6).show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            photocraft_ui_egui::touch_api::dock_panel(app, ui, group, tab);
        });
    });
}

/// The brush's size, opacity, flow and hardness as touch sliders, for the painting tools.
fn brush_pane(app: &mut PhotocraftApp, ui: &mut Ui, layout: &mut Layout, m: &Metrics) {
    let ctx = ui.ctx().clone();
    let tool = app.ui.tool;
    if !tool.is_brushlike() {
        ui.add_space(m.font * 0.5);
        ui.label(format!("{} has no brush. Choose the Brush, Pencil, Eraser, Clone Stamp or a retouching tool to set its size here.", photocraft_ui_egui::i18n::t(tool.label())));
        ui.add_space(m.font);
        brush_tool_row(app, ui, m);
        return;
    }
    let before = app.session.tools.brush.clone();
    let mut b = before.clone();
    kit::section(ui, m, photocraft_ui_egui::i18n::t(tool.label()));
    // Size on a square-root scale: fine steps for small brushes.
    let max = photocraft_engine::paint::MAX_BRUSH_SIZE.min(1000.0);
    let mut root = b.size.max(1.0).sqrt();
    if kit::slider(ui, m, "Size", &mut root, 1.0..=max.sqrt(), &format!("{:.0} px", b.size), true).changed() {
        b.size = (root * root).round().clamp(1.0, max);
    }
    let mut opacity = b.opacity * 100.0;
    if kit::slider(ui, m, "Opacity", &mut opacity, 1.0..=100.0, &format!("{:.0} %", b.opacity * 100.0), true).changed() {
        b.opacity = (opacity.round() / 100.0).clamp(0.01, 1.0);
    }
    if !matches!(tool, Tool::Pencil) {
        let mut flow = b.flow * 100.0;
        if kit::slider(ui, m, "Flow", &mut flow, 1.0..=100.0, &format!("{:.0} %", b.flow * 100.0), true).changed() {
            b.flow = (flow.round() / 100.0).clamp(0.01, 1.0);
        }
        let mut hardness = b.hardness * 100.0;
        if kit::slider(ui, m, "Hardness", &mut hardness, 0.0..=100.0, &format!("{:.0} %", b.hardness * 100.0), true).changed() {
            b.hardness = (hardness.round() / 100.0).clamp(0.0, 1.0);
        }
    }
    photocraft_ui_egui::brush_panel::commit_gesture(app, &ctx, &before, &b);
    kit::section(ui, m, "Color");
    let fg = color32(app.session.tools.brush.color);
    let bg = color32(app.session.tools.brush.background);
    ui.horizontal(|ui| {
        for c in [fg, bg] {
            let (r, _) = ui.allocate_exact_size(vec2(m.target, m.target * 0.7), egui::Sense::hover());
            ui.painter().rect_filled(r, egui::CornerRadius::same(4), c);
            ui.painter().rect_stroke(r, egui::CornerRadius::same(4), egui::Stroke::new(1.0, m.skin.control_border), egui::StrokeKind::Inside);
        }
        let text = egui::RichText::new(photocraft_ui_egui::i18n::t("Change them in the Color pane.")).color(m.skin.page_secondary);
        ui.add(egui::Label::new(text).wrap());
    });
    ui.add_space(m.font * 0.5);
    if kit::row(ui, m, "Brush presets", "", Some(if layout.presets { Glyph::Check } else { Glyph::Chevron }), false).clicked() {
        layout.presets = !layout.presets;
    }
    if layout.presets {
        desktop_panel(app, ui, Group::Brushes, 0);
    }
}

/// Quick picks for the painting tools from a pane without a brush.
fn brush_tool_row(app: &mut PhotocraftApp, ui: &mut Ui, m: &Metrics) {
    ui.horizontal_wrapped(|ui| {
        for tool in [Tool::Brush, Tool::Pencil, Tool::Eraser, Tool::CloneStamp, Tool::SpotHealing] {
            let face = tool_face(tool);
            if kit::button(ui, m, Shape2::Rounded, Face::Icon(&face), true).clicked() {
                photocraft_ui_egui::touch_api::select_tool(app, tool);
            }
        }
    });
}

fn color32(c: [f32; 4]) -> Color32 {
    let k = |v: f32| (v.clamp(0.0, 1.0) * 255.0).round() as u8;
    Color32::from_rgb(k(c[0]), k(c[1]), k(c[2]))
}

/// Zoom out, fit and zoom in over the canvas's bottom right corner (a finger pans the image;
/// the shell has no pinch).
fn zoom_buttons(app: &mut PhotocraftApp, ctx: &egui::Context, m: &Metrics, canvas: Rect) {
    let at = canvas.right_bottom() - vec2(m.font, m.font);
    if !canvas.is_positive() || canvas.width() < m.target * 4.0 {
        return;
    }
    let area = egui::Area::new(zoom_area()).order(egui::Order::Foreground).fixed_pos(at - vec2(m.target * 3.0, m.target)).interactable(true);
    let hit = area
        .show(ctx, |ui| {
            let origin = ui.max_rect().min;
            kit::floating_buttons(ui, m, origin + vec2(m.target * 3.0, m.target), &[Glyph::ZoomOut, Glyph::Fit, Glyph::ZoomIn])
        })
        .inner;
    match hit {
        Some(0) => run(app, ctx, "view.zoomOut"),
        Some(1) => run(app, ctx, "view.fitOnScreen"),
        Some(2) => run(app, ctx, "view.zoomIn"),
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_tool_slot_has_a_tool_and_no_tool_is_in_two() {
        let mut seen = std::collections::HashSet::new();
        for slot in TOOLS {
            assert!(!slot.is_empty());
            for t in *slot {
                assert!(seen.insert(*t), "{t:?} twice");
            }
        }
    }

    #[test]
    fn titles_are_shortened_with_an_ellipsis() {
        assert_eq!(short("Holiday.jpg", 14), "Holiday.jpg");
        assert_eq!(short("A very long document name.psd", 10), "A very lo…");
    }
}
