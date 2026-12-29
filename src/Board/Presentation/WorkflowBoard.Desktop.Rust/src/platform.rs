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
    let mut visuals = egui::Visuals::light();
    visuals.panel_fill = Color32::from_rgb(245, 247, 249);
    visuals.window_fill = Color32::WHITE;
    visuals.widgets.inactive.weak_bg_fill = Color32::from_rgb(231, 237, 242);
    visuals.selection.bg_fill = Color32::from_rgb(175, 226, 218);
    visuals.selection.stroke.color = views::INK;
    visuals.override_text_color = Some(views::INK);
    ctx.set_visuals(visuals);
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
