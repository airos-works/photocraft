//! Frame information supplied by the platform host. The editor does not own a window.
#[cfg(not(target_os = "haiku"))]
pub use eframe::Frame;

#[cfg(target_os = "haiku")]
#[derive(Default)]
pub struct Frame {
    pub cpu_usage: Option<f32>,
}
#[cfg(target_os = "haiku")]
impl Frame {
    pub fn info(&self) -> &Self {
        self
    }
}

#[cfg(target_os = "haiku")]
impl raw_window_handle::HasWindowHandle for Frame {
    fn window_handle(&self) -> Result<raw_window_handle::WindowHandle<'_>, raw_window_handle::HandleError> {
        Err(raw_window_handle::HandleError::Unavailable)
    }
}
#[cfg(target_os = "haiku")]
impl raw_window_handle::HasDisplayHandle for Frame {
    fn display_handle(&self) -> Result<raw_window_handle::DisplayHandle<'_>, raw_window_handle::HandleError> {
        Err(raw_window_handle::HandleError::Unavailable)
    }
}
