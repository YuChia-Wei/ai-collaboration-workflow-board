#![cfg(feature = "gui")]
use board_desktop::{
    views,
    windows::{Task, Window, Worker},
    workspace::Workspace,
};
use eframe::egui::{Context, Event, Key, Modifiers, RawInput};
use std::time::{Duration, Instant};

fn key(key: Key) -> Event {
    Event::Key {
        key,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: Modifiers::COMMAND,
    }
}

fn render(ctx: &Context, window: &mut Window, worker: &Worker, events: Vec<Event>) {
    let output = ctx.run(
        RawInput {
            events,
            ..Default::default()
        },
        |ctx| {
            views::show(ctx, window, worker);
        },
    );
    assert!(!output.shapes.is_empty());
}

fn wait_for_reply(ctx: &Context, window: &mut Window, worker: &Worker) {
    let start = Instant::now();
    while window.busy() {
        assert!(start.elapsed() < Duration::from_secs(5));
        render(ctx, window, worker, vec![]);
    }
}

#[test]
fn keyboard_opens_edits_and_submits_a_real_form() {
    let dir = tempfile::tempdir().unwrap();
    let worker = Worker::start(Workspace::open(dir.path()).unwrap());
    let ctx = Context::default();
    let mut window = Window::default();
    window.send(&worker, Task::Refresh);
    wait_for_reply(&ctx, &mut window, &worker);
    render(&ctx, &mut window, &worker, vec![key(Key::N)]);
    render(
        &ctx,
        &mut window,
        &worker,
        vec![Event::Text("預約服務".into())],
    );
    assert_eq!(window.editor.as_ref().unwrap().name, "預約服務");
    render(&ctx, &mut window, &worker, vec![key(Key::Enter)]);
    wait_for_reply(&ctx, &mut window, &worker);
    assert!(window.editor.is_none());
    assert_eq!(window.current().unwrap().name, "預約服務");
    drop(worker);
    let work = Workspace::open(dir.path()).unwrap();
    assert!(work.pending().unwrap().is_empty());
    assert_eq!(work.products().unwrap(), window.data.products);
}

#[test]
fn input_method_preedit_blocks_the_submit_key_across_frames() {
    use eframe::egui::ImeEvent;
    let dir = tempfile::tempdir().unwrap();
    let worker = Worker::start(Workspace::open(dir.path()).unwrap());
    let ctx = Context::default();
    let mut window = Window::default();
    window.send(&worker, Task::Refresh);
    wait_for_reply(&ctx, &mut window, &worker);
    render(&ctx, &mut window, &worker, vec![key(Key::N)]);
    render(&ctx, &mut window, &worker, vec![Event::Text("門".into())]);
    render(
        &ctx,
        &mut window,
        &worker,
        vec![Event::Ime(ImeEvent::Preedit("ㄓㄣ".into()))],
    );
    render(&ctx, &mut window, &worker, vec![]);
    render(&ctx, &mut window, &worker, vec![key(Key::Enter)]);
    assert!(!window.busy(), "組字中不應送出");
    assert!(
        worker
            .schedule(|w| w.products().unwrap())
            .recv()
            .unwrap()
            .is_empty()
    );
    render(
        &ctx,
        &mut window,
        &worker,
        vec![Event::Ime(ImeEvent::Commit("診".into()))],
    );
    render(&ctx, &mut window, &worker, vec![key(Key::Enter)]);
    wait_for_reply(&ctx, &mut window, &worker);
    assert_eq!(window.current().unwrap().name, "門診");
}

#[test]
fn window_close_requires_a_decision_before_losing_an_unsent_draft() {
    use eframe::egui::{ViewportCommand, ViewportEvent, ViewportId};
    let dir = tempfile::tempdir().unwrap();
    let worker = Worker::start(Workspace::open(dir.path()).unwrap());
    let ctx = Context::default();
    let mut window = Window::default();
    window.send(&worker, Task::Refresh);
    wait_for_reply(&ctx, &mut window, &worker);
    render(&ctx, &mut window, &worker, vec![key(Key::N)]);
    render(&ctx, &mut window, &worker, vec![Event::Text("草稿".into())]);
    let mut input = RawInput::default();
    input
        .viewports
        .get_mut(&ViewportId::ROOT)
        .unwrap()
        .events
        .push(ViewportEvent::Close);
    let out = ctx.run(input, |ctx| {
        views::show(ctx, &mut window, &worker);
    });
    assert!(
        out.viewport_output[&ViewportId::ROOT]
            .commands
            .contains(&ViewportCommand::CancelClose)
    );
    let mut escape = key(Key::Escape);
    if let Event::Key { modifiers, .. } = &mut escape {
        *modifiers = Modifiers::NONE;
    }
    render(&ctx, &mut window, &worker, vec![escape]);
    assert_eq!(window.editor.as_ref().unwrap().name, "草稿");
    drop(window);
    drop(worker);
    let work = Workspace::open(dir.path()).unwrap();
    assert!(work.products().unwrap().is_empty() && work.pending().unwrap().is_empty());
}

#[test]
fn committed_composition_and_idle_input_context_use_different_enter_keys() {
    use eframe::egui::ImeEvent;
    let dir = tempfile::tempdir().unwrap();
    let worker = Worker::start(Workspace::open(dir.path()).unwrap());
    let ctx = Context::default();
    let mut window = Window::default();
    window.send(&worker, Task::Refresh);
    wait_for_reply(&ctx, &mut window, &worker);
    render(&ctx, &mut window, &worker, vec![key(Key::N)]);
    render(&ctx, &mut window, &worker, vec![Event::Text("門".into())]);
    render(
        &ctx,
        &mut window,
        &worker,
        vec![Event::Ime(ImeEvent::Preedit("ㄓㄣ".into()))],
    );
    render(
        &ctx,
        &mut window,
        &worker,
        vec![
            Event::Ime(ImeEvent::Commit("診".into())),
            Event::Ime(ImeEvent::Disabled),
            key(Key::Enter),
        ],
    );
    assert!(!window.busy() && window.editor.is_some());
    assert_eq!(window.editor.as_ref().unwrap().name, "門診");
    render(&ctx, &mut window, &worker, vec![]);
    render(
        &ctx,
        &mut window,
        &worker,
        vec![Event::Ime(ImeEvent::Disabled), key(Key::Enter)],
    );
    wait_for_reply(&ctx, &mut window, &worker);
    assert!(
        window.editor.is_none(),
        "an idle IME swallowed the save shortcut"
    );
    assert_eq!(window.current().unwrap().name, "門診");
}

#[test]
fn cancelling_a_rename_never_pastes_its_undo_history_into_another_product() {
    use board_composition::product_registry::Product;
    use uuid::Uuid;

    let dir = tempfile::tempdir().unwrap();
    let worker = Worker::start(Workspace::open(dir.path()).unwrap());
    let ctx = Context::default();
    let mut window = Window::default();
    window.send(&worker, Task::Refresh);
    wait_for_reply(&ctx, &mut window, &worker);
    let target = |name: &str| Product {
        id: Uuid::new_v4(),
        name: name.into(),
        revision: 1,
    };
    let mut escape = key(Key::Escape);
    if let Event::Key { modifiers, .. } = &mut escape {
        *modifiers = Modifiers::NONE;
    }
    window.edit(Some(target("來源甲")));
    render(&ctx, &mut window, &worker, vec![]);
    render(&ctx, &mut window, &worker, vec![Event::Text("草稿".into())]);
    assert_eq!(window.editor.as_ref().unwrap().name, "來源甲草稿");
    render(&ctx, &mut window, &worker, vec![escape]);
    assert!(window.editor.is_none());
    render(&ctx, &mut window, &worker, vec![]);
    window.edit(Some(target("目標乙")));
    render(&ctx, &mut window, &worker, vec![]);
    render(&ctx, &mut window, &worker, vec![key(Key::Z)]);
    assert_eq!(window.editor.as_ref().unwrap().name, "目標乙");
    render(&ctx, &mut window, &worker, vec![Event::Text("新".into())]);
    assert_eq!(window.editor.as_ref().unwrap().name, "目標乙新");
    render(&ctx, &mut window, &worker, vec![key(Key::Z)]);
    assert_eq!(window.editor.as_ref().unwrap().name, "目標乙");
}

#[test]
fn two_open_rename_forms_keep_independent_undo_stacks() {
    use board_composition::product_registry::Product;
    use eframe::egui::ViewportId;
    use uuid::Uuid;

    let dir = tempfile::tempdir().unwrap();
    let worker = Worker::start(Workspace::open(dir.path()).unwrap());
    let ctx = Context::default();
    let peer = ViewportId::from_hash_of("second");
    let frame = |viewport_id, window: &mut Window, events| {
        let mut raw = RawInput {
            viewport_id,
            events,
            ..Default::default()
        };
        raw.viewports.insert(peer, Default::default());
        let _ = ctx.run(raw, |ctx| {
            views::show(ctx, window, &worker);
        });
    };
    let edit = |name: &str| {
        let mut state = Window::default();
        state.edit(Some(Product {
            id: Uuid::new_v4(),
            name: name.into(),
            revision: 1,
        }));
        state
    };
    let mut left = edit("主窗");
    let mut right = edit("副窗");
    frame(ViewportId::ROOT, &mut left, vec![]);
    frame(
        ViewportId::ROOT,
        &mut left,
        vec![Event::Text("未提交".into())],
    );
    frame(peer, &mut right, vec![]);
    frame(peer, &mut right, vec![key(Key::Z)]);
    assert_eq!(right.editor.as_ref().unwrap().name, "副窗");
    assert_eq!(left.editor.as_ref().unwrap().name, "主窗未提交");
    frame(ViewportId::ROOT, &mut left, vec![key(Key::Z)]);
    assert_eq!(left.editor.as_ref().unwrap().name, "主窗");
    frame(peer, &mut right, vec![key(Key::Y)]);
    assert_eq!(right.editor.as_ref().unwrap().name, "副窗");
}

#[cfg(target_os = "macos")]
#[test]
fn clearing_the_last_zhuyin_mark_preserves_existing_text_and_the_next_commit() {
    use eframe::egui::ImeEvent::{Commit, Disabled, Enabled, Preedit};
    let dir = tempfile::tempdir().unwrap();
    let worker = Worker::start(Workspace::open(dir.path()).unwrap());
    let ctx = Context::default();
    let mut window = Window::default();
    window.send(&worker, Task::Refresh);
    wait_for_reply(&ctx, &mut window, &worker);
    render(&ctx, &mut window, &worker, vec![key(Key::N)]);
    render(&ctx, &mut window, &worker, vec![Event::Text("門".into())]);
    let mark = || vec![Event::Ime(Enabled), Event::Ime(Preedit("ㄋ".into()))];
    render(&ctx, &mut window, &worker, mark());
    assert_eq!(window.editor.as_ref().unwrap().name, "門ㄋ");
    // AppKit backspace on the last mark arrives as Disabled without Commit.
    render(&ctx, &mut window, &worker, vec![Event::Ime(Disabled)]);
    assert_eq!(window.editor.as_ref().unwrap().name, "門");
    render(&ctx, &mut window, &worker, mark());
    render(
        &ctx,
        &mut window,
        &worker,
        vec![
            Event::Ime(Disabled),
            Event::Ime(Commit("你好".into())),
            Event::Ime(Disabled),
            key(Key::Enter),
        ],
    );
    assert_eq!(window.editor.as_ref().unwrap().name, "門你好");
    assert!(!window.busy());
    drop(worker);
    assert!(
        Workspace::open(dir.path())
            .unwrap()
            .products()
            .unwrap()
            .is_empty()
    );
}
