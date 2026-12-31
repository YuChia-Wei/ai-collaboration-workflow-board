pub use crate::product::ReplicaDesktop;
pub use crate::product::participant::ParticipantDesktop;
use crate::{
    views,
    windows::{Window, Worker},
    workspace::Workspace,
};
use eframe::egui::{
    self, Color32, FontData, FontDefinitions, FontFamily, ViewportBuilder, ViewportId,
};
use std::{env, path::PathBuf};

pub struct Launch {
    pub directory: PathBuf,
    pub participant: bool,
    pub local_sprint: bool,
}

pub fn launch() -> Result<Launch, &'static str> {
    parse(&env::args_os().skip(1).collect::<Vec<_>>())
}

pub(crate) fn default_dir() -> Option<PathBuf> {
    directories::BaseDirs::new().map(|base| {
        base.data_local_dir()
            .join("WorkflowBoard")
            .join("RustDesktop")
    })
}

fn parse(args: &[std::ffi::OsString]) -> Result<Launch, &'static str> {
    let participant = args.first().is_some_and(|s| s == "--participant");
    let local_sprint = args.first().is_some_and(|s| s == "--local-sprint");
    let directory = match &args[usize::from(participant || local_sprint)..] {
        [] => default_dir().ok_or("找不到本機資料目錄")?,
        [option, path] if option == "--data-dir" && !path.is_empty() => path.into(),
        _ => return Err("請使用 [--participant | --local-sprint] [--data-dir <工作區目錄>]"),
    };
    Ok(Launch {
        directory,
        participant,
        local_sprint,
    })
}

pub fn viewport() -> ViewportBuilder {
    ViewportBuilder::default()
        .with_title("Workflow Board · 本機工作區")
        .with_inner_size([1120., 750.])
        .with_min_inner_size([760., 510.])
}

// The application owns the theme and the root dialog parent. Widget
// memory, including text undo, belongs to one window only.
#[derive(Default)]
struct SharedUi {
    high_contrast: bool,
    dialog: Option<rfd::FileDialog>,
}

impl egui::Plugin for SharedUi {
    fn debug_name(&self) -> &'static str {
        "Workflow Board platform"
    }
}

// Contrast is shared by all native viewports of this running application.
// Changing it never reloads the fonts or resets text input and zoom.
pub(crate) fn high_contrast(ctx: &egui::Context) -> bool {
    ctx.with_plugin::<SharedUi, _>(|shared| shared.high_contrast)
        .unwrap_or(false)
}

pub(crate) fn set_contrast(ctx: &egui::Context, high: bool) {
    ctx.plugin_or_default::<SharedUi>().lock().high_contrast = high;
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
        v.hyperlink_color = Color32::from_rgb(0, 83, 152);
        v.panel_fill = Color32::from_rgb(244, 247, 249);
        v.widgets.inactive.weak_bg_fill = Color32::from_rgb(231, 237, 242);
        v.selection.bg_fill = Color32::from_rgb(175, 226, 218);
        v.widgets.inactive.bg_stroke = egui::Stroke::new(1_f32, Color32::from_rgb(117, 137, 153));
        v.selection.stroke = egui::Stroke::new(2_f32, views::TEAL);
        v.text_edit_bg_color = Some(Color32::from_rgb(247, 250, 252));
        v.override_text_color = Some(views::INK);
    }
    ctx.set_visuals(v);
    for id in ctx.input(|i| i.raw.viewports.keys().copied().collect::<Vec<_>>()) {
        ctx.request_repaint_of(id);
    }
}

fn system_fonts() -> Vec<(PathBuf, u32)> {
    #[cfg(windows)]
    {
        let windows = PathBuf::from(env::var_os("WINDIR").unwrap_or_else(|| "C:\\Windows".into()))
            .join("Fonts");
        vec![
            (windows.join("msjh.ttc"), 0),
            (windows.join("msyh.ttc"), 0),
            (windows.join("mingliu.ttc"), 0),
        ]
    }
    #[cfg(target_os = "macos")]
    {
        vec![
            (PathBuf::from("/System/Library/Fonts/PingFang.ttc"), 3),
            (PathBuf::from("/System/Library/Fonts/STHeiti Light.ttc"), 0),
        ]
    }
    #[cfg(not(any(windows, target_os = "macos")))]
    {
        vec![
            (
                PathBuf::from("/usr/share/fonts/opentype/noto/NotoSansCJK-Regular.ttc"),
                3,
            ),
            (
                PathBuf::from("/usr/share/fonts/truetype/wqy/wqy-zenhei.ttc"),
                0,
            ),
        ]
    }
}

const FALLBACK: &[u8] = include_bytes!("../assets/BoardTC-Regular.otf");

fn system_face(path: PathBuf, preferred: u32) -> Option<(Vec<u8>, u32)> {
    use ab_glyph::{Font, FontRef};
    let bytes = std::fs::read(path).ok()?;
    // egui assumes a valid font and collection index. Skip an unsupported
    // system face instead of panicking on a missing or malformed font.
    let index = [preferred, 0].into_iter().find(|&i| {
        FontRef::try_from_slice_and_index(&bytes, i).is_ok_and(|font| {
            "繁體臺灣".chars().all(|c| {
                let glyph = font.glyph_id(c);
                glyph.0 != 0 && font.outline(glyph).is_some()
            })
        })
    })?;
    Some((bytes, index))
}

fn read_face(candidates: impl IntoIterator<Item = (PathBuf, u32)>) -> Option<(Vec<u8>, u32)> {
    candidates
        .into_iter()
        .find_map(|(file, index)| system_face(file, index))
}

fn installed_face() -> Option<FontData> {
    // epaint clones owned font bytes when it constructs a face. Keep a single
    // validated system collection for all windows, borrowed by each rasterizer.
    static FACE: std::sync::OnceLock<Option<(Vec<u8>, u32)>> = std::sync::OnceLock::new();
    let (bytes, index) = FACE.get_or_init(|| read_face(system_fonts())).as_ref()?;
    let mut data = FontData::from_static(bytes);
    data.index = *index;
    Some(data)
}

fn desktop_fonts(face: Option<FontData>) -> FontDefinitions {
    let mut fonts = FontDefinitions::default();
    let mut register = |name: &str, data: FontData| {
        fonts.font_data.insert(name.into(), data.into());
        for family in [FontFamily::Proportional, FontFamily::Monospace] {
            fonts.families.entry(family).or_default().push(name.into());
        }
    };
    if let Some(data) = face {
        register("CJK", data);
    }
    register("Board TC", FontData::from_static(FALLBACK));
    fonts
}

pub fn style(ctx: &egui::Context) {
    ctx.set_fonts(desktop_fonts(installed_face()));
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

/// egui retains focus data by viewport ID after the native window closes.
/// Reuse a slot only when neither a live Window nor the backend still owns
/// it. Each occupant gets fresh widget data, drafts and response channels.
fn next_viewport(ctx: &egui::Context, active: impl IntoIterator<Item = ViewportId>) -> ViewportId {
    let mut in_use: egui::ViewportIdSet = active.into_iter().collect();
    ctx.input(|input| in_use.extend(input.raw.viewports.keys().copied()));
    (1u64..)
        .map(|slot| ViewportId::from_hash_of(("board", slot)))
        .find(|id| *id != ViewportId::ROOT && !in_use.contains(id))
        .expect("an unused viewport slot")
}

#[cfg(target_os = "linux")]
mod atspi;
#[cfg(any(windows, target_os = "macos"))]
mod peer;
#[cfg(any(windows, target_os = "linux", target_os = "macos"))]
mod reader;

/// Install the system reader after any in-process observers have been
/// registered, so they see the same output as the platform.
pub fn native(ctx: &egui::Context, app: impl eframe::App + 'static) -> Box<dyn eframe::App> {
    #[cfg(target_os = "linux")]
    return atspi::host(ctx, app);
    #[cfg(not(target_os = "linux"))]
    {
        let _ = ctx;
        Box::new(app)
    }
}

/// The lifetime of a native child, distinct from the reusable viewport ID.
pub struct Secondary {
    id: ViewportId,
    #[cfg(target_os = "linux")]
    _reader: atspi::Registration,
    #[cfg(any(windows, target_os = "macos"))]
    reader: peer::Reader,
}

impl Secondary {
    pub fn open(ctx: &egui::Context, active: impl IntoIterator<Item = ViewportId>) -> Self {
        let id = next_viewport(ctx, active);
        Self {
            id,
            #[cfg(target_os = "linux")]
            _reader: atspi::Registration::new(ctx, id),
            #[cfg(any(windows, target_os = "macos"))]
            reader: peer::Reader::new(ctx, id),
        }
    }

    #[cfg(any(windows, target_os = "macos"))]
    pub fn reader_attached(&self) -> bool {
        self.reader.attached()
    }

    pub fn show<T>(
        &mut self,
        ctx: &egui::Context,
        render: impl FnMut(&egui::Context, egui::ViewportClass) -> T,
    ) -> T {
        #[cfg(any(windows, target_os = "macos"))]
        return self.reader.show(ctx, render);
        #[cfg(not(any(windows, target_os = "macos")))]
        ctx.show_viewport_immediate(self.id, viewport(), render)
    }

    pub fn id(&self) -> ViewportId {
        self.id
    }
}

pub struct Desktop {
    worker: Worker,
    root: Window,
    local_sprint: bool,
    others: Vec<(Secondary, Window)>,
}
impl Desktop {
    pub fn new(work: Workspace) -> Self {
        Self::with_sprint_source(work, false)
    }
    pub fn with_sprint_source(work: Workspace, local_sprint: bool) -> Self {
        let worker = Worker::start(work);
        let root = Window::loading(&worker, local_sprint);
        Self {
            worker,
            root,
            local_sprint,
            others: Vec::new(),
        }
    }
}

// eframe exposes the main native window only while rendering its frame.
// Keep the parent within that call. An immediate secondary viewport must
// not borrow the root handle as if it were the user's active window.
pub(crate) fn render_root<T>(
    ctx: &egui::Context,
    frame: &eframe::Frame,
    render: impl FnOnce() -> T,
) -> T {
    let shared = ctx.plugin_or_default::<SharedUi>();
    shared.lock().dialog = Some(rfd::FileDialog::new().set_parent(frame));
    let result = render();
    shared.lock().dialog = None;
    result
}

pub(crate) fn file_dialog(ctx: &egui::Context) -> rfd::FileDialog {
    ctx.with_plugin::<SharedUi, _>(|shared| shared.dialog.clone())
        .flatten()
        .unwrap_or_default()
}

impl eframe::App for Desktop {
    fn update(&mut self, ctx: &egui::Context, frame: &mut eframe::Frame) {
        let mut open = render_root(ctx, frame, || {
            views::show_window(ctx, &mut self.root, &self.worker, self.others.len())
        });
        self.others.retain_mut(|(peer, window)| {
            peer.show(ctx, |ctx, _| {
                open |= views::show(ctx, window, &self.worker);
                !window.close_approved
                    && (window.confirming_close || !ctx.input(|i| i.viewport().close_requested()))
            })
        });
        if open {
            let peer = Secondary::open(ctx, self.others.iter().map(|(peer, _)| peer.id()));
            let window = Window::loading(&self.worker, self.local_sprint);
            #[cfg(target_os = "macos")]
            let window = {
                // retain_mut keeps creation order. Closing a sibling must not
                // renumber a window while someone is navigating by its name.
                let mut window = window;
                window.secondary_number = self
                    .others
                    .last()
                    .map_or(1, |(_, w)| w.secondary_number + 1);
                window
            };
            self.others.push((peer, window));
            ctx.request_repaint();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn viewport_slots_wait_for_the_app_and_the_window_system_to_let_go() {
        let ctx = egui::Context::default();
        let first = next_viewport(&ctx, []);
        let second = next_viewport(&ctx, [first]);
        assert_ne!(first, second);
        let mut input = egui::RawInput::default();
        input.viewports.insert(first, Default::default());
        let _ = ctx.run(input, |ctx| {
            let third = next_viewport(ctx, [second]);
            assert!(![ViewportId::ROOT, first, second].contains(&third));
            assert_eq!(next_viewport(ctx, []), second);
        });
        let _ = ctx.run(Default::default(), |ctx| {
            assert_eq!(next_viewport(ctx, [second]), first);
        });
    }

    fn luminance(color: Color32) -> f32 {
        let rgb = egui::Rgba::from(color);
        rgb.r() * 0.2126 + rgb.g() * 0.7152 + rgb.b() * 0.0722
    }

    #[test]
    fn card_links_are_readable_on_both_the_canvas_and_white_panels() {
        let ctx = egui::Context::default();
        for high in [false, true] {
            set_contrast(&ctx, high);
            let visuals = &ctx.style().visuals;
            for background in [Color32::WHITE, visuals.panel_fill] {
                let contrast =
                    (luminance(background) + 0.05) / (luminance(visuals.hyperlink_color) + 0.05);
                assert!(contrast >= 4.5, "contrast {contrast}, high={high}");
            }
        }
    }

    #[test]
    fn blank_fields_have_visible_edges_and_a_stronger_keyboard_focus_indicator() {
        for high in [false, true] {
            let ctx = egui::Context::default();
            ctx.set_theme(egui::Theme::Light);
            set_contrast(&ctx, high);
            let mut content = String::new();
            let mut draw = || {
                let mut bounds = egui::Rect::NOTHING;
                let frame = ctx.run(egui::RawInput::default(), |ctx| {
                    egui::CentralPanel::default().show(ctx, |ui| {
                        let response = ui.text_edit_singleline(&mut content);
                        bounds = response.rect;
                        response.request_focus();
                    });
                });
                let field = frame
                    .shapes
                    .iter()
                    .find_map(|s| match &s.shape {
                        egui::Shape::Rect(r)
                            if r.rect.center().distance(bounds.center()) < 0.5
                                && r.rect.contains_rect(bounds) =>
                        {
                            Some(r)
                        }
                        _ => None,
                    })
                    .expect("text field frame");
                for background in [field.fill, Color32::WHITE, ctx.style().visuals.panel_fill] {
                    let contrast =
                        (luminance(background) + 0.05) / (luminance(field.stroke.color) + 0.05);
                    assert!(contrast >= 3., "contrast {contrast}, high={high}");
                }
                field.stroke
            };
            let normal = draw();
            let focused = draw();
            assert!(normal.width >= 1.);
            assert!(focused.width >= 2. && focused.width > normal.width);
            assert_ne!(normal.color, focused.color);
        }
    }

    #[test]
    fn delegated_launch_accepts_a_workspace_but_no_subject_role_or_secret() {
        let args = |s: &str| parse(&s.split_whitespace().map(Into::into).collect::<Vec<_>>());
        let normal = args("--data-dir my-dir").unwrap();
        assert!(!normal.participant);
        assert!(!normal.local_sprint);
        let local = args("--local-sprint --data-dir my-dir").unwrap();
        assert!(local.local_sprint && !local.participant);
        assert_eq!(local.directory, normal.directory);
        assert!(args("--local-sprint --participant").is_err());
        assert!(args("--participant --local-sprint").is_err());
        let guest = args("--participant --data-dir my-dir").unwrap();
        assert!(guest.participant);
        assert_eq!(guest.directory, normal.directory);
        for option in [
            "--subject A",
            "--role approve",
            "--token example",
            "--participant",
        ] {
            assert!(args(&format!("--participant {option}")).is_err());
        }
    }
    #[test]
    fn a_broken_system_face_is_skipped_and_the_fallback_keeps_lower_priority() {
        let dir = tempfile::tempdir().unwrap();
        let broken = dir.path().join("broken.ttc");
        let single = dir.path().join("single.otf");
        std::fs::write(&broken, b"not a collection").unwrap();
        std::fs::write(&single, FALLBACK).unwrap();
        assert!(system_face(broken.clone(), 0).is_none());
        let (bytes, index) = read_face([(broken, 0), (single, 3)]).unwrap();
        assert_eq!(index, 0);
        let fonts = desktop_fonts(Some(FontData::from_owned(bytes)));
        assert_eq!(fonts.font_data["CJK"].index, 0);
        for names in fonts.families.values() {
            assert_eq!(&names[names.len() - 2..], &["CJK", "Board TC"]);
        }
    }

    #[test]
    fn windows_borrow_the_same_validated_font_bytes() {
        if let Some(first) = installed_face() {
            let other = installed_face().unwrap();
            assert!(matches!(first.font, std::borrow::Cow::Borrowed(_)));
            assert_eq!(first.font.as_ptr(), other.font.as_ptr());
            assert_eq!(first.index, other.index);
        }
    }

    #[test]
    fn the_chinese_interface_has_outlines_without_a_system_font() {
        let ctx = egui::Context::default();
        ctx.set_fonts(desktop_fonts(None));
        let _ = ctx.run(egui::RawInput::default(), |ctx| {
            ctx.fonts_mut(|fonts| {
                let text = "建立範例產品另開視窗重新整理排班早診晚診你好臺灣ㄓㄨㄥˊˇˋ˙";
                use ab_glyph::{Font, FontRef};
                let face = FontRef::try_from_slice(FALLBACK).unwrap();
                for c in text.chars() {
                    let id = face.glyph_id(c);
                    assert_ne!(id.0, 0, "{c}");
                    assert!(face.outline_glyph(id.with_scale(18.)).is_some(), "{c}");
                }
                for family in [FontFamily::Proportional, FontFamily::Monospace] {
                    let id = egui::FontId::new(18., family);
                    assert!(fonts.has_glyphs(&id, text), "missing Chinese characters");
                }
            });
        });
    }
}
