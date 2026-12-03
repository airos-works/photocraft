//! What an embedding host's touch layout (air/OS Mobile, `apps/photocraft-haiku/src/touch`) needs
//! from the editor beyond the public modules: a dock panel's contents on their own (in a sheet or
//! a side column instead of the dock) and choosing a tool as the toolbar does. Kept in this one
//! file so merges from upstream stay easy.

use crate::PhotocraftApp;
use crate::dock::Group;
use crate::state::Tool;

/// One tab of a dock panel group (Layers | Channels | Paths, Properties | Adjustments, …),
/// drawn into `ui` as the dock draws it.
pub fn dock_panel(app: &mut PhotocraftApp, ui: &mut egui::Ui, group: Group, tab: usize) {
    crate::panels::dock_body(app, ui, group, tab);
}

/// Chooses `tool` as a click on its toolbar button does (with its remembered options).
pub fn select_tool(app: &mut PhotocraftApp, tool: Tool) {
    crate::tool_memory::select(app, tool);
}
