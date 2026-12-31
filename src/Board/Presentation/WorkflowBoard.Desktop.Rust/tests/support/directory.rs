use super::*;
use egui::{Key, Modifiers};

fn many() -> (tempfile::TempDir, Worker) {
    let dir = tempfile::tempdir().unwrap();
    let work = Workspace::open(dir.path()).unwrap();
    for n in 1..=125 {
        let receipt = work
            .change(&Change {
                product_id: Uuid::from_u128(n << 96 | 1),
                action: ProductAction::Create,
                request: Request {
                    operation_id: Uuid::new_v4(),
                    expected_revision: 0,
                    name: if n == 125 {
                        "最後一間門診".into()
                    } else if n == 60 {
                        format!("內科\n{}", "診".repeat(157))
                    } else {
                        format!("門診 {n:03}")
                    },
                },
            })
            .unwrap();
        assert!(receipt.accepted);
    }
    (dir, Worker::start(work))
}
fn directory_buttons(ui: &Screen<'_>) -> usize {
    ui.nodes
        .iter()
        .filter(|(_, n)| {
            n.role() == Role::Button && n.description().is_some_and(|d| d.contains("登錄修訂"))
        })
        .count()
}
fn focused<'a>(ui: &'a Screen<'_>) -> &'a str {
    Screen::name(
        &ui.nodes
            .iter()
            .find(|(id, _)| Some(*id) == ui.focus())
            .unwrap()
            .1,
    )
}

#[test]
fn a_large_product_picker_reaches_the_last_product_and_resets_its_scroll_position_for_search() {
    let (dir, worker) = many();
    let mut ui = Screen::new(&worker);
    ui.size = egui::vec2(760., 510.);
    ui.sees("待辦 0");
    ui.keypress(Key::F, Modifiers::COMMAND);
    ui.sees("125 個");
    let count = directory_buttons(&ui);
    assert!((3..=25).contains(&count), "materialised {count} rows");
    ui.keypress(Key::ArrowDown, Modifiers::NONE);
    assert!(focused(&ui).starts_with("門診 001"));
    ui.keypress(Key::End, Modifiers::NONE);
    assert!(focused(&ui).starts_with("最後一間門診"));
    let last = focused(&ui).to_owned();
    assert!(ui.point(&last).y < ui.size.y);
    ui.keypress(Key::ArrowUp, Modifiers::NONE);
    assert!(focused(&ui).starts_with("門診 124"));
    ui.keypress(Key::PageUp, Modifiers::NONE);
    assert!(!focused(&ui).starts_with("門診 124"));
    ui.keypress(Key::PageDown, Modifiers::NONE);
    assert!(focused(&ui).starts_with("門診 124"));
    ui.keypress(Key::ArrowDown, Modifiers::NONE);
    ui.keypress(Key::Enter, Modifiers::NONE);
    assert_eq!(ui.window.selected, Some(Uuid::from_u128(125 << 96 | 1)));
    ui.sees("待辦 0");
    ui.keypress(Key::F, Modifiers::COMMAND);
    ui.frame(vec![Event::Text("內科".into())]);
    ui.keypress(Key::ArrowDown, Modifiers::NONE);
    assert_eq!(directory_buttons(&ui), 1);
    assert!(focused(&ui).starts_with("內科"));
    ui.keypress(Key::Enter, Modifiers::NONE);
    assert_eq!(ui.window.selected, Some(Uuid::from_u128(60 << 96 | 1)));
    ui.sees("待辦 0");
    ui.keypress(Key::F, Modifiers::COMMAND);
    ui.keypress(Key::A, Modifiers::COMMAND);
    ui.keypress(Key::Backspace, Modifiers::NONE);
    ui.keypress(Key::ArrowDown, Modifiers::NONE);
    for _ in 0..27 {
        ui.keypress(Key::ArrowDown, Modifiers::NONE)
    }
    assert!(focused(&ui).starts_with("門診 028"));
    ui.keypress(Key::Home, Modifiers::NONE);
    assert!(focused(&ui).starts_with("門診 001"));
    ui.keypress(Key::ArrowUp, Modifiers::NONE);
    assert_eq!(focused(&ui), "搜尋產品名稱或識別碼");
    drop(ui);
    drop(worker);
    let work = Workspace::open(dir.path()).unwrap();
    assert_eq!(work.products().unwrap().len(), 125);
    assert!(work.unfinished().unwrap().is_empty());
}
