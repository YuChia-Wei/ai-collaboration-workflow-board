use crate::{
    views,
    windows::{Task, Window, Worker},
    workspace::Workspace,
};
use eframe::egui::{
    self, Color32, FontData, FontDefinitions, FontFamily, ViewportBuilder, ViewportId,
};
use std::{env, path::PathBuf};

pub fn data_dir() -> Result<PathBuf, &'static str> {
    let args: Vec<_> = env::args_os().skip(1).collect();
    match args.as_slice() {
        [] => directories::BaseDirs::new()
            .map(|base| {
                base.data_local_dir()
                    .join("WorkflowBoard")
                    .join("RustDesktop")
            })
            .ok_or("找不到本機資料目錄"),
        [option, path] if option == "--data-dir" && !path.is_empty() => Ok(path.into()),
        _ => Err("請使用 --data-dir <工作區目錄>"),
    }
}

pub fn viewport() -> ViewportBuilder {
    ViewportBuilder::default()
        .with_title("Workflow Board · 本機工作區")
        .with_inner_size([1120., 750.])
        .with_min_inner_size([760., 510.])
}

// Contrast is shared by all native viewports of this running application.
// Changing it never reloads the fonts or resets text input and zoom.
pub(crate) fn high_contrast(ctx: &egui::Context) -> bool {
    ctx.data(|d| d.get_temp(egui::Id::new("high-contrast")))
        .unwrap_or(false)
}

pub(crate) fn set_contrast(ctx: &egui::Context, high: bool) {
    ctx.data_mut(|d| d.insert_temp(egui::Id::new("high-contrast"), high));
    let mut v = egui::Visuals::light();
    v.window_fill = Color32::WHITE;
    if high {
        let outline = egui::Stroke::new(1.5_f32, Color32::BLACK);
        let focus = egui::Stroke::new(3_f32, Color32::from_rgb(0, 43, 160));
        v.override_text_color = Some(Color32::BLACK);
        v.weak_text_color = Some(Color32::from_gray(40));
        v.panel_fill = Color32::WHITE;
        v.window_stroke = outline;
        v.selection.bg_fill = Color32::from_rgb(255, 222, 68);
        v.selection.stroke = focus;
        v.text_cursor.stroke = focus;
        v.hyperlink_color = focus.color;
        let w = &mut v.widgets;
        w.noninteractive.fg_stroke.color = Color32::BLACK;
        w.noninteractive.bg_stroke = outline;
        for control in [&mut w.active, &mut w.hovered, &mut w.open, &mut w.inactive] {
            control.fg_stroke = outline;
            control.bg_stroke = focus;
            control.bg_fill = Color32::WHITE;
            control.weak_bg_fill = Color32::from_rgb(218, 236, 254);
        }
        w.inactive.bg_stroke = outline;
        w.inactive.weak_bg_fill = Color32::WHITE;
    } else {
        v.panel_fill = Color32::from_rgb(244, 247, 249);
        v.widgets.inactive.weak_bg_fill = Color32::from_rgb(231, 237, 242);
        v.selection.bg_fill = Color32::from_rgb(175, 226, 218);
        v.selection.stroke.color = views::INK;
        v.override_text_color = Some(views::INK);
    }
    ctx.set_visuals(v);
    for id in ctx.input(|i| i.raw.viewports.keys().copied().collect::<Vec<_>>()) {
        ctx.request_repaint_of(id);
    }
}

pub fn style(ctx: &egui::Context) {
    let mut fonts = FontDefinitions::default();
    let windows =
        PathBuf::from(env::var_os("WINDIR").unwrap_or_else(|| "C:\\Windows".into())).join("Fonts");
    let candidates = [
        (windows.join("msjh.ttc"), 0),
        (windows.join("msyh.ttc"), 0),
        (PathBuf::from("/System/Library/Fonts/PingFang.ttc"), 3),
        (PathBuf::from("/System/Library/Fonts/STHeiti Light.ttc"), 0),
        (
            PathBuf::from("/usr/share/fonts/opentype/noto/NotoSansCJK-Regular.ttc"),
            3,
        ),
        (
            PathBuf::from("/usr/share/fonts/truetype/wqy/wqy-zenhei.ttc"),
            0,
        ),
    ];
    if let Some((bytes, index)) = candidates
        .into_iter()
        .find_map(|(file, i)| std::fs::read(file).ok().map(|b| (b, i)))
    {
        let mut data = FontData::from_owned(bytes);
        data.index = index;
        fonts.font_data.insert("CJK".into(), data.into());
        for family in [FontFamily::Proportional, FontFamily::Monospace] {
            fonts.families.entry(family).or_default().push("CJK".into());
        }
    }
    ctx.set_fonts(fonts);
    ctx.set_theme(egui::Theme::Light);
    set_contrast(ctx, false);
    ctx.style_mut(|s| {
        s.spacing.item_spacing = egui::vec2(10., 10.);
        s.spacing.button_padding = egui::vec2(12., 7.);
        s.spacing.interact_size.y = 32.;
        for font in s.text_styles.values_mut() {
            font.size += 2.
        }
    });
}

pub struct Desktop {
    worker: Worker,
    root: Window,
    others: Vec<(ViewportId, Window)>,
    serial: u64,
}
impl Desktop {
    pub fn new(work: Workspace) -> Self {
        let worker = Worker::start(work);
        let mut root = Window::default();
        root.send(&worker, Task::Refresh);
        Self {
            worker,
            root,
            others: Vec::new(),
            serial: 0,
        }
    }
}

impl eframe::App for Desktop {
    fn update(&mut self, ctx: &egui::Context, _: &mut eframe::Frame) {
        let mut open = views::show_window(ctx, &mut self.root, &self.worker, self.others.len());
        self.others.retain_mut(|(id, window)| {
            ctx.show_viewport_immediate(*id, viewport(), |ctx, _| {
                open |= views::show(ctx, window, &self.worker);
                !window.close_approved
                    && (window.confirming_close || !ctx.input(|i| i.viewport().close_requested()))
            })
        });
        if open {
            self.serial += 1;
            let mut window = Window::default();
            window.send(&self.worker, Task::Refresh);
            self.others
                .push((ViewportId::from_hash_of(("board", self.serial)), window));
            ctx.request_repaint();
        }
    }
}
