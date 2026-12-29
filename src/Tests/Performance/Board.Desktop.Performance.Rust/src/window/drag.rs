//! Board-only workload. Inject one pointer sample per native frame.
//! Read the visual column and revision before measuring the next transition.
use super::{READY, Screen, action, label};
use board_desktop::workspace::Workspace;
use desktop_performance::{
    TIMEOUT, TOTAL, WARMUP,
    fixture::{self, LARGE, id, title},
    footprint, latency, ms,
};
use eframe::egui::{
    self, Event, FullOutput, Plugin, Pos2, RawInput,
    accesskit::{Action, Role},
};
use serde_json::{Value, json};
use std::{
    io::Write,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::Instant,
};

pub(super) fn check_reopened(work: &Workspace) {
    fixture::check_directory(&work.products().unwrap(), LARGE.products);
    let plan = work.plan(id(1)).unwrap();
    assert_eq!(plan.calendar.calendar_revision, 0);
    assert_eq!(plan.backlog.revision, LARGE.cards + TOTAL);
    assert_eq!(plan.backlog.items.len(), LARGE.cards as usize);
    let moved = &plan.backlog.items[0];
    assert_eq!(moved.id, id(1001));
    assert_eq!(moved.title, title(1, 1));
    assert_eq!(moved.state_id, "active");
    assert_eq!(moved.history.len(), TOTAL as usize + 1);
    for (i, event) in moved.history.iter().skip(1).enumerate() {
        assert_eq!(event.revision, LARGE.cards + i as i32 + 1);
        assert_eq!(event.to.id, if i % 2 == 0 { "active" } else { "done" });
    }
    assert!(
        plan.backlog.items[1..]
            .iter()
            .all(|card| card.state_id == "new" && card.history.len() == 1)
    );
    fixture::check_snapshot(2, fixture::read(work, 2), LARGE.cards);
    assert!(work.pending().unwrap().is_empty() && work.unfinished().unwrap().is_empty());
}

#[derive(Clone, Copy, Debug)]
enum Step {
    Open,
    Board,
    Hover,
    Move(i32),
    Dialog,
    Commit,
}

pub(super) struct Driver {
    step: Step,
    next: Option<Event>,
    done: Arc<AtomicBool>,
    completed: i32,
    start: Instant,
    released: Instant,
    from: Pos2,
    to: Pos2,
    initial: Value,
    gestures: Vec<f64>,
    drops: Vec<f64>,
    writes: Vec<f64>,
}
fn pointer(pos: Pos2, pressed: bool) -> Event {
    Event::PointerButton {
        pos,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: egui::Modifiers::NONE,
    }
}

impl Screen<'_> {
    fn center(&self, caption: &str) -> Option<Pos2> {
        let (_, node) = self
            .0
            .iter()
            .find(|(_, n)| n.role() == Role::Label && label(n) == caption)?;
        let bounds = node.bounds()?;
        Some(egui::pos2(
            ((bounds.x0 + bounds.x1) * 0.5) as f32,
            ((bounds.y0 + bounds.y1) * 0.5) as f32,
        ))
    }
}

impl Driver {
    pub(super) fn new(done: Arc<AtomicBool>) -> Self {
        Self {
            step: Step::Open,
            next: None,
            done,
            completed: 0,
            start: Instant::now(),
            released: Instant::now(),
            from: Pos2::ZERO,
            to: Pos2::ZERO,
            initial: Value::Null,
            gestures: vec![],
            drops: vec![],
            writes: vec![],
        }
    }
    fn target(&self) -> &'static str {
        if self.completed % 2 == 0 {
            "Active"
        } else {
            "Done"
        }
    }
    fn prepare(&mut self, screen: &Screen) {
        let waiting = matches!(self.step, Step::Commit);
        let completed = self.completed + i32::from(waiting);
        let revision = LARGE.cards + completed;
        let Some(card) = screen.center(&title(1, 1)) else {
            return;
        };
        if screen
            .center(&format!("待辦 {revision}    行事曆 0"))
            .is_none()
        {
            return;
        }
        let Some(active) = screen.center("Active") else {
            return;
        };
        let Some(done) = screen.center("Done") else {
            return;
        };
        if waiting {
            let x = if self.target() == "Active" {
                active.x
            } else {
                done.x
            };
            assert!(
                card.x >= x && card.x < x + (done.x - active.x),
                "wrong column: {card:?} {active:?} {done:?}"
            );
            assert!(screen.center("999 張卡").is_some() && screen.center("1 張卡").is_some());
            if self.completed >= WARMUP {
                self.writes.push(ms(self.start))
            }
            self.completed = completed;
        } else {
            assert!(screen.center("1000 張卡").is_some());
        }
        if self.completed == TOTAL {
            println!(
                "{}",
                json!({"initial":self.initial,"after":footprint(),"moves":TOTAL,
            "pressToDialog":latency(&self.gestures),"dropToDialog":latency(&self.drops),
            "confirmToVisible":latency(&self.writes)})
            );
            self.done.store(true, Ordering::Release);
            return;
        }
        self.from = card;
        self.to = if self.target() == "Active" {
            active
        } else {
            done
        };
        self.next = Some(Event::PointerMoved(self.from));
        self.step = Step::Hover;
    }
}

impl Plugin for Driver {
    fn debug_name(&self) -> &'static str {
        "board performance"
    }
    fn input_hook(&mut self, input: &mut RawInput) {
        input.events.extend(self.next.take());
    }
    fn output_hook(&mut self, output: &mut FullOutput) {
        if self.next.is_some() || self.done.load(Ordering::Acquire) {
            return;
        }
        let tree = output
            .platform_output
            .accesskit_update
            .as_ref()
            .expect("native frame");
        let screen = Screen(&tree.nodes);
        assert!(
            self.start.elapsed() < TIMEOUT,
            "timeout at {:?} after {} moves: {:?}",
            self.step,
            self.completed,
            tree.nodes
                .iter()
                .filter(|(_, n)| n.role() == Role::Label)
                .map(|(_, n)| label(n))
                .take(45)
                .collect::<Vec<_>>()
        );
        match self.step {
            Step::Open => {
                if !screen.loaded(1, false, true) {
                    return;
                }
                println!("{READY}");
                std::io::stdout().flush().unwrap();
                self.initial = footprint();
                self.start = Instant::now();
                self.next = Some(action(screen.button("狀態看板").unwrap(), Action::Click));
                self.step = Step::Board;
            }
            Step::Board | Step::Commit => self.prepare(&screen),
            Step::Hover => {
                self.start = Instant::now();
                self.next = Some(pointer(self.from, true));
                self.step = Step::Move(1);
            }
            Step::Move(i) if i <= 6 => {
                self.next = Some(Event::PointerMoved(self.from.lerp(self.to, i as f32 / 6.)));
                self.step = Step::Move(i + 1);
            }
            Step::Move(_) => {
                self.released = Instant::now();
                self.next = Some(pointer(self.to, false));
                self.step = Step::Dialog;
            }
            Step::Dialog => {
                let Some(confirm) = screen.button("確認轉換") else {
                    return;
                };
                assert!(
                    screen
                        .center(&format!("{} → {}", title(1, 1), self.target()))
                        .is_some()
                );
                if self.completed >= WARMUP {
                    self.gestures.push(ms(self.start));
                    self.drops.push(ms(self.released));
                }
                self.start = Instant::now();
                self.next = Some(action(confirm, Action::Click));
                self.step = Step::Commit;
            }
        }
    }
}
