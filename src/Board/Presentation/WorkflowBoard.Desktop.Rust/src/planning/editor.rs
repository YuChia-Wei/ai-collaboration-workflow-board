use crate::views::{primary, tag};
use board_composition::product_backlog::{
    Change, Create, Edit, Following, Item, Plan, Reschedule, Schedule, Settings, Sprint,
    parent_kind,
};
use eframe::egui::{ComboBox, Slider, TextEdit, Ui};
use uuid::Uuid;

pub(super) enum Form {
    Card {
        data: Create,
        edit: bool,
    },
    Settings(Settings),
    Dates {
        settings: Settings,
        id: Option<Uuid>,
        name: String,
        start: String,
        apply: bool,
        following: String,
    },
    Step {
        item: Uuid,
        target: String,
        reason: String,
        resolution: Option<String>,
        original: Option<Uuid>,
    },
}

fn text(ui: &mut Ui, label: &str, value: &mut String) {
    let name = ui.label(label);
    ui.add(TextEdit::singleline(value).desired_width(f32::INFINITY))
        .labelled_by(name.id);
}

fn select(
    ui: &mut Ui,
    label: &str,
    selection: &mut Option<Uuid>,
    options: impl Iterator<Item = (Uuid, String)>,
) {
    let items: Vec<_> = options.collect();
    let current = items
        .iter()
        .find(|(id, _)| Some(*id) == *selection)
        .map_or("無", |(_, s)| s);
    ComboBox::from_label(label)
        .selected_text(current)
        .show_ui(ui, |ui| {
            ui.selectable_value(selection, None, "無");
            for (id, title) in items {
                ui.selectable_value(
                    selection,
                    Some(id),
                    format!("{} · {:.8}", title, id.to_string()),
                );
            }
        });
}
fn settings_form(ui: &mut Ui, settings: &mut Settings) {
    ui.add(Slider::new(&mut settings.duration_weeks, 1..=4).text("週數"));
    ui.add(Slider::new(&mut settings.start_weekday, 1..=7).text("起始星期（週一為 1）"));
}

impl Form {
    pub fn schedule(mut settings: Settings, s: Option<&Sprint>) -> Self {
        if let Some(s) = s {
            use chrono::Datelike;
            settings.duration_weeks = ((s.end_date - s.start_date).num_days() + 1) as i32 / 7;
            settings.start_weekday = s.start_date.weekday().number_from_monday() as i32;
        }
        Self::Dates {
            settings,
            id: s.map(|s| s.id),
            start: s.map(|s| s.start_date.to_string()).unwrap_or_default(),
            name: s.map(|s| s.name.clone()).unwrap_or_default(),
            apply: false,
            following: String::new(),
        }
    }

    pub fn create(kind: &str, parent_id: Option<Uuid>) -> Self {
        Self::Card {
            data: Create {
                item_id: Uuid::new_v4(),
                kind: kind.into(),
                parent_id,
                ..Default::default()
            },
            edit: false,
        }
    }
    pub fn edit(item: &Item) -> Self {
        Self::Card {
            edit: true,
            data: Create {
                item_id: item.id,
                kind: item.kind.clone(),
                title: item.title.clone(),
                description: item.description.clone(),
                parent_id: item.parent_id,
                related_story_id: item.related_story_id,
                expected_behavior: item.expected_behavior.clone(),
                actual_behavior: item.actual_behavior.clone(),
                sprint_id: item.sprint_id,
            },
        }
    }
    pub fn step(item: Uuid, target: String, resolve: bool) -> Self {
        Self::Step {
            item,
            target,
            reason: String::new(),
            resolution: resolve.then(|| "wont_fix".into()),
            original: None,
        }
    }
    pub fn show(&mut self, ui: &mut Ui, plan: &Plan) -> Option<Change> {
        let cards = |kind: &str| {
            plan.backlog
                .items
                .iter()
                .filter(|i| i.kind == kind)
                .map(|i| (i.id, i.title.clone()))
                .collect::<Vec<_>>()
                .into_iter()
        };
        match self {
            Self::Card { data: c, edit } => {
                ui.heading(format!(
                    "{} {}",
                    if *edit { "編輯" } else { "新增" },
                    c.kind
                ));
                if !*edit && let Some(parent) = parent_kind(&c.kind) {
                    select(ui, parent, &mut c.parent_id, cards(parent));
                }
                text(ui, "標題", &mut c.title);
                let label = ui.label("說明");
                ui.add(
                    TextEdit::multiline(&mut c.description)
                        .desired_rows(3)
                        .desired_width(f32::INFINITY),
                )
                .labelled_by(label.id);
                if c.kind == "Bug" {
                    text(ui, "預期行為", &mut c.expected_behavior);
                    text(ui, "實際行為", &mut c.actual_behavior);
                    select(
                        ui,
                        "關聯 Story",
                        &mut c.related_story_id,
                        cards("User Story"),
                    );
                }
                select(
                    ui,
                    "Sprint",
                    &mut c.sprint_id,
                    plan.calendar.sprints.iter().map(|s| (s.id, s.name.clone())),
                );
                ui.add(primary("儲存卡片")).clicked().then(|| {
                    if *edit {
                        Change::Edit(Edit {
                            item_id: c.item_id,
                            title: c.title.clone(),
                            description: c.description.clone(),
                            related_story_id: c.related_story_id,
                            expected_behavior: c.expected_behavior.clone(),
                            actual_behavior: c.actual_behavior.clone(),
                            sprint_id: Some(c.sprint_id),
                            status: None,
                        })
                    } else {
                        Change::Create(c.clone())
                    }
                })
            }
            Self::Settings(settings) => {
                ui.heading("預設週期");
                settings_form(ui, settings);
                ui.add(primary("更新週期"))
                    .clicked()
                    .then_some(Change::ConfigureSprints(*settings))
            }
            Self::Dates {
                settings,
                id,
                name,
                start,
                apply,
                following,
            } => {
                ui.heading("Sprint 排期");
                if id.is_none() {
                    text(ui, "名稱", name)
                } else {
                    ui.label(name.as_str());
                }
                text(ui, "開始日期（YYYY-MM-DD）", start);
                settings_form(ui, settings);
                ui.checkbox(
                    apply,
                    if id.is_none() {
                        "設為產品預設週期"
                    } else {
                        "一併調整後續各期並更新預設"
                    },
                );
                if id.is_none() {
                    text(ui, "後續各期名稱（逗號分隔，可留空）", following)
                }
                let Ok(start_date) = start.parse() else {
                    tag(ui, "請輸入有效日期。");
                    return None;
                };
                ui.add(primary("儲存排期")).clicked().then(|| match id {
                    Some(id) => Change::RescheduleSprint(Reschedule {
                        sprint_id: *id,
                        start_date,
                        duration_weeks: settings.duration_weeks,
                        start_weekday: settings.start_weekday,
                        include_following: *apply,
                    }),
                    None => Change::CreateSprint(Schedule {
                        sprint_id: Uuid::new_v4(),
                        name: name.clone(),
                        start_date,
                        duration_weeks: Some(settings.duration_weeks),
                        start_weekday: Some(settings.start_weekday),
                        save_as_default: *apply,
                        following: following
                            .split([',', '，'])
                            .filter(|s| !s.trim().is_empty())
                            .map(|name| Following {
                                sprint_id: Uuid::new_v4(),
                                name: name.trim().into(),
                            })
                            .collect(),
                    }),
                })
            }
            Self::Step {
                item,
                target,
                reason,
                resolution,
                original,
            } => {
                let card = plan.backlog.items.iter().find(|i| i.id == *item)?;
                let label = &plan.backlog.flows[&card.kind].state(target).ok()?.label;
                ui.heading(format!("{} → {}", card.title, label));
                text(ui, "轉換原因", reason);
                if let Some(value) = resolution {
                    ui.radio_value(value, "wont_fix".into(), "不修");
                    ui.radio_value(value, "duplicate".into(), "重複");
                    if value == "duplicate" {
                        select(
                            ui,
                            "原單",
                            original,
                            cards("Bug").filter(|(id, _)| id != item),
                        )
                    } else {
                        *original = None
                    }
                }
                ui.add(primary("確認轉換"))
                    .clicked()
                    .then(|| Change::Transition {
                        item_id: *item,
                        to_state: target.clone(),
                        reason: reason.clone(),
                        resolution: resolution.clone(),
                        original_id: *original,
                    })
            }
        }
    }
}
