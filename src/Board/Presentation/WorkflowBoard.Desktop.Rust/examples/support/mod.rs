//! Native display checks shared by the three real-window tests.
use eframe::{
    CreationContext,
    egui::{Context, ViewportId},
};
use raw_window_handle::{HasWindowHandle, RawWindowHandle};

#[derive(Clone, Copy)]
pub enum WindowSystem {
    Wayland,
    Positioned,
}

impl WindowSystem {
    pub fn detect(cc: &CreationContext<'_>) -> Self {
        match cc.window_handle().expect("native root window").as_raw() {
            RawWindowHandle::Wayland(_) => Self::Wayland,
            _ => Self::Positioned,
        }
    }

    pub fn is_native_peer(self, ctx: &Context) -> bool {
        let id = ctx.viewport_id();
        if id == ViewportId::ROOT || ctx.embed_viewports() {
            return false;
        }
        ctx.input(|input| {
            let raw = &input.raw;
            let info = input.viewport();
            // Winit reports surface size and scale on Wayland, but cannot
            // provide a top-level window's global position there.
            let has_window = match self {
                Self::Wayland => raw
                    .screen_rect
                    .is_some_and(|r| r.is_finite() && r.is_positive()),
                Self::Positioned => info
                    .inner_rect
                    .is_some_and(|r| r.is_finite() && r.is_positive()),
            };
            has_window
                && raw.viewport_id == id
                && raw.viewports.contains_key(&ViewportId::ROOT)
                && raw.viewports.contains_key(&id)
                && info.focused.is_some()
                && info
                    .native_pixels_per_point
                    .is_some_and(|scale| scale.is_finite() && scale > 0.0)
        })
    }
}
