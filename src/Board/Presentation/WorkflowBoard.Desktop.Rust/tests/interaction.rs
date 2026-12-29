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
