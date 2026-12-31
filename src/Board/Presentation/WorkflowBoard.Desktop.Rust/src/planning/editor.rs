use crate::views::{primary, tag};
use board_composition::product_backlog::{Change, Create, Edit, Item, Plan, Settings, parent_kind};
use eframe::egui::{self, ComboBox, ScrollArea, TextEdit, Ui};
use uuid::Uuid;

pub(super) enum Form {
    Flow(super::flow::Editor),
    Hierarchy {
        epic: Option<Uuid>,
        epic_title: String,
        feature_title: String,
        story: String,
        description: String,
        sprint: Option<Uuid>,
    },
    Card {
        data: Create,
        edit: bool,
    },
    Settings(Settings),
    Dates(Box<super::dates::Dates>),
    Step {
        item: Uuid,
        target: String,
        reason: String,
        resolution: Option<String>,
        original: Option<Uuid>,
    },
}

pub(super) fn text(ui: &mut Ui, label: &str, value: &mut String) {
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
            super::choice(ui, selection, None, "無");
            for (id, title) in items {
                super::choice(
                    ui,
                    selection,
                    Some(id),
                    &format!("{} · {:.8}", title, id.to_string()),
                );
            }
        });
}
impl Form {
    pub fn hierarchy() -> Self {
        Self::Hierarchy {
            epic: None,
            epic_title: String::new(),
            feature_title: String::new(),
            story: String::new(),
            description: String::new(),
            sprint: None,
        }
    }
    pub fn create(kind: &str, parent: Option<&Item>) -> Self {
        Self::Card {
            data: Create {
                item_id: Uuid::new_v4(),
                kind: kind.into(),
                parent_id: parent.map(|item| item.id),
                sprint_id: parent
                    .filter(|_| kind == "Task")
                    .and_then(|item| item.sprint_id),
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
    pub fn dialog(
        &mut self,
        ui: &Ui,
        plan: &Plan,
        names: &super::names::Names,
        error: Option<&str>,
        conflict: &mut bool,
    ) -> (Option<Change>, bool) {
        let schedule = matches!(self, Self::Dates(_));
        let mut submit = None;
        let mut cancel = false;
        egui::Modal::new("edit-planning".into())
            .frame(egui::Frame::popup(ui.style()).inner_margin(16))
            .show(ui.ctx(), |ui| {
                let space = ui.ctx().content_rect().size();
                let width = if schedule { 564f32 } else { 450f32 };
                ui.set_width(width.min(space.x - 56.).max(120.));
                ui.set_max_height(space.y - 52.);
                // Keep both actions reachable when a preview gets taller, the
                // keyboard focus scrolls a field, or the user zooms in.
                let draft = ScrollArea::vertical()
                    .max_height((space.y - 112.).clamp(78., 568.))
                    .auto_shrink([true, !schedule])
                    .show(ui, |ui| {
                        if let Some(e) = error {
                            crate::views::announce(ui, e, true);
                        }
                        if *conflict {
                            if ui.button("已核對最新修訂，保留輸入").clicked() {
                                *conflict = false;
                            }
                            None
                        } else {
                            self.contents(ui, plan, names)
                        }
                    })
                    .inner;
                ui.separator();
                ui.horizontal(|ui| {
                    if !schedule
                        || ui
                            .add_enabled(draft.is_some(), primary("儲存排期"))
                            .clicked()
                    {
                        submit = draft
                    }
                    cancel = ui.button("取消").clicked();
                });
            });
        (submit, cancel)
    }

    fn contents(
        &mut self,
        ui: &mut Ui,
        plan: &Plan,
        names: &super::names::Names,
    ) -> Option<Change> {
        let cards = |kind: &str| {
            plan.backlog
                .items
                .iter()
                .filter(|i| i.kind == kind)
                .map(|i| (i.id, names.label(i).to_owned()))
                .collect::<Vec<_>>()
                .into_iter()
        };
        match self {
            Self::Flow(form) => form.show(ui, plan),
            Self::Hierarchy {
                epic,
                epic_title,
                feature_title,
                story,
                description,
                sprint,
            } => {
                ui.heading("連同上層新增 User Story");
                tag(
                    ui,
                    "選擇既有 Epic，或保持「無」並填寫新 Epic。整個階層在一次操作中儲存。",
                );
                select(ui, "既有 Epic", epic, cards("Epic"));
                if epic.is_none() {
                    text(ui, "新 Epic 名稱", epic_title)
                }
                text(ui, "新 Feature 名稱", feature_title);
                text(ui, "Story 標題", story);
                text(ui, "Story 說明", description);
                select(
                    ui,
                    "Sprint",
                    sprint,
                    plan.calendar.sprints.iter().map(|s| (s.id, s.name.clone())),
                );
                ui.add(primary("一次建立階層"))
                    .clicked()
                    .then(|| Change::CreateStoryWithParents {
                        item_id: Uuid::new_v4(),
                        title: story.clone(),
                        feature_id: Uuid::new_v4(),
                        feature_title: feature_title.clone(),
                        epic_id: epic.unwrap_or_else(Uuid::new_v4),
                        epic_title: if epic.is_none() {
                            Some(epic_title.clone())
                        } else {
                            None
                        },
                        description: description.clone(),
                        sprint_id: *sprint,
                    })
            }
            Self::Card { data: c, edit } => {
                ui.heading(format!(
                    "{} {}",
                    if *edit { "編輯" } else { "新增" },
                    c.kind
                ));
                let mut ready = true;
                if !*edit && let Some(parent) = parent_kind(&c.kind) {
                    select(ui, parent, &mut c.parent_id, cards(parent));
                    if c.parent_id.is_none() {
                        ready = false;
                        tag(ui, &format!("先選擇此卡片所屬的 {parent}。"));
                    }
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
                ui.add_enabled(ready, primary("儲存卡片"))
                    .clicked()
                    .then(|| {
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
                super::dates::settings_form(ui, settings);
                ui.add(primary("更新週期"))
                    .clicked()
                    .then_some(Change::ConfigureSprints(*settings))
            }
            Self::Dates(form) => form.proposal(ui, &plan.calendar),
            Self::Step {
                item,
                target,
                reason,
                resolution,
                original,
            } => {
                let card = plan.backlog.items.iter().find(|i| i.id == *item)?;
                let label = &plan.backlog.flows[&card.kind].state(target).ok()?.label;
                ui.heading(format!("{} → {}", names.label(card), label));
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
