use super::*;
use work_records::{Listing, Page, Search};

const PAGE_SIZE: i32 = 10;

#[derive(Clone, PartialEq, Eq)]
struct Request {
    search: Search,
    anchor: Option<String>,
}

impl Default for Request {
    fn default() -> Self {
        Self {
            search: Search {
                limit: Some(PAGE_SIZE),
                ..Default::default()
            },
            anchor: None,
        }
    }
}

#[derive(Default)]
pub(super) struct Directory {
    request: Request,
    page: Read<(Uuid, RecordSet, Request), Page<Listing>>,
}

impl Directory {
    pub fn refresh(&mut self, selected: &str) {
        self.page = Read::default();
        self.request.anchor = (!selected.is_empty()).then(|| selected.to_string());
    }

    pub fn filtered(&self) -> bool {
        let s = &self.request.search;
        !s.query.is_empty() || !s.status.is_empty() || !s.external_link.is_empty()
    }

    fn filters(&mut self, ui: &mut Ui, human: bool) -> bool {
        let before = self.request.search.clone();
        ui.horizontal_wrapped(|ui| {
            let caption = ui.label("搜尋紀錄");
            ui.add(
                TextEdit::singleline(&mut self.request.search.query)
                    .hint_text("標題或工作識別碼")
                    .desired_width(180.),
            )
            .labelled_by(caption.id);
            let status = if human {
                ["pending", "in_progress", "completed", "deferred"]
            } else {
                ["planned", "active", "completed", "blocked"]
            };
            ui.selectable_value(&mut self.request.search.status, String::new(), "所有狀態");
            for value in status {
                ui.selectable_value(&mut self.request.search.status, value.into(), state(value));
            }
            if self.filtered() && ui.button("清除紀錄篩選").clicked() {
                self.request = Request::default()
            }
        });
        ui.collapsing("按外部連結篩選", |ui| {
            field(ui, "完整連結", &mut self.request.search.external_link);
        });
        self.request.search != before
    }

    pub fn show(
        &mut self,
        ui: &mut Ui,
        worker: &Worker,
        product: Uuid,
        set: &RecordSet,
        selected: &mut String,
        form: &mut Option<Form>,
    ) -> Option<&[Listing]> {
        let human = *set == RecordSet::Human;
        if self.filters(ui, human) {
            self.request.search.offset = 0;
            self.request.anchor = None;
            selected.clear();
        }
        let filtered = self.filtered();
        let set = set.clone();
        let request = self.request.clone();
        let rows = self.page.get(
            ui,
            worker,
            (product, set.clone(), request.clone()),
            move |w| w.record_directory(product, &set, &request.search, request.anchor.as_deref()),
        )?;
        // A concurrent edit can move the draft's target outside the filter.
        // Show that target again before offering to review the stale draft.
        if filtered
            && form.as_ref().is_some_and(|draft| !draft.creating())
            && !selected.is_empty()
            && !rows.items.iter().any(|item| item.id == *selected)
        {
            self.request = Request {
                anchor: Some(selected.clone()),
                ..Default::default()
            };
            ui.ctx().request_repaint();
            return None;
        }
        let end = rows.offset + rows.items.len();
        let mut next = None;
        ui.horizontal_wrapped(|ui| {
            if ui
                .add(primary(if human {
                    "建立人工紀錄"
                } else {
                    "建立可攜工作"
                }))
                .clicked()
            {
                *form = Some(Form::new(Kind::New, human, &Value::Null));
            }
            if rows.total > PAGE_SIZE as usize || rows.offset > 0 {
                if ui
                    .add_enabled(rows.offset > 0, Button::new("上一頁紀錄"))
                    .clicked()
                {
                    next = Some(rows.offset.saturating_sub(PAGE_SIZE as usize));
                }
                tag(
                    ui,
                    &format!("第 {} 至 {} 筆，共 {} 筆", rows.offset + 1, end, rows.total),
                );
                if ui
                    .add_enabled(end < rows.total, Button::new("下一頁紀錄"))
                    .clicked()
                {
                    next = Some(end);
                }
            } else {
                tag(ui, &format!("{} 筆", rows.total));
            }
        });
        if let Some(offset) = next {
            self.request.anchor = None;
            self.request.search.offset = i32::try_from(offset).ok()?;
            selected.clear();
            ui.ctx().request_repaint();
            return None;
        }
        if !rows.items.iter().any(|row| row.id == *selected) {
            *selected = rows
                .items
                .first()
                .map(|row| row.id.clone())
                .unwrap_or_default();
        }
        ui.horizontal_wrapped(|ui| {
            for row in &rows.items {
                if ui
                    .add(
                        Button::selectable(
                            *selected == row.id,
                            format!("{} · {}", row.title, row.id),
                        )
                        .wrap(),
                    )
                    .clicked()
                {
                    selected.clone_from(&row.id)
                }
            }
        });
        Some(&rows.items)
    }
}
