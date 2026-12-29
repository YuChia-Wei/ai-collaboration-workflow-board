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
