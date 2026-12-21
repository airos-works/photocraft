//! What an embedding host's touch layout (air/OS Mobile, `apps/photocraft-haiku/src/touch`) needs
//! from the editor beyond the public modules: a dock panel's contents on their own (in a sheet or
//! a side column instead of the dock) and choosing a tool as the toolbar does. Kept in this one
//! file so merges from upstream stay easy.

use crate::PhotocraftApp;
#[derive(Clone, Copy)]
pub enum Group { Layers, Properties, Color, History, Brushes }
use crate::state::Tool;

/// One tab of a dock panel group (Layers | Channels | Paths, Properties | Adjustments, …),
/// drawn into `ui` as the dock draws it.
pub fn dock_panel(app: &mut PhotocraftApp, ui: &mut egui::Ui, group: Group, tab: usize) {
    let id = match group {
        Group::Layers => "layers",
        Group::Properties if tab == 1 => "adjustments",
        Group::Properties => "properties",
        Group::Color => "color",
        Group::History => "history",
        Group::Brushes => "brushes",
    };
    if let Some(panel) = crate::panels::registry::entry(id) { (panel.body)(app, ui); }
}

/// Chooses `tool` as a click on its toolbar button does (with its remembered options).
pub fn select_tool(app: &mut PhotocraftApp, tool: Tool) {
    crate::tool_memory::select(app, tool);
}
