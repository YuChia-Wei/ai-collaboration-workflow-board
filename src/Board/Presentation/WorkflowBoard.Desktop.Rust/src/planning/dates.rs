//! A date editor builds a single calendar command. Preview and commit both
//! run the product calendar rules, even for batches that span a year boundary.
use super::editor::text;
use crate::views::{announce, tag};
use board_composition::product_backlog::{
    Calendar, Change, Fault, Following, MAX_SPRINTS_PER_BATCH, Reschedule, Schedule, Settings,
    Sprint,
};
use chrono::{Datelike, Local, NaiveDate};
use eframe::egui::{ScrollArea, Ui};
use uuid::Uuid;

const DAYS: [&str; 7] = ["週一", "週二", "週三", "週四", "週五", "週六", "週日"];

fn cadence(settings: Settings) -> String {
    format!(
        "{} 週，{}開始",
        settings.duration_weeks,
        DAYS.get(settings.start_weekday.saturating_sub(1) as usize)
            .unwrap_or(&"未設定")
    )
}

pub(super) fn settings_form(ui: &mut Ui, settings: &mut Settings) {
    ui.horizontal_wrapped(|ui| {
        ui.label("週數");
        for n in 1..=4 {
            ui.selectable_value(&mut settings.duration_weeks, n, format!("{n} 週"));
        }
    });
    ui.horizontal_wrapped(|ui| {
        ui.label("起始星期");
        for (i, day) in DAYS.iter().enumerate() {
            ui.selectable_value(&mut settings.start_weekday, i as i32 + 1, *day);
        }
    });
}

// A suffix may be longer than a machine integer. Increment decimal digits
// directly so identifiers in the middle of the name and padding survive.
fn series_name(first: &str, offset: usize) -> String {
    if offset == 0 {
        return first.to_owned();
    }
    let prefix = first.trim_end_matches(|c: char| c.is_ascii_digit());
    let suffix = &first[prefix.len()..];
    if suffix.is_empty() {
        return format!("{first} {}", offset + 1);
    }
    let mut carry = offset;
    let mut digits = vec![];
    for d in suffix.bytes().rev() {
        carry += usize::from(d - b'0');
        digits.push(char::from(b'0' + (carry % 10) as u8));
        carry /= 10;
    }
    let mut name = prefix.to_owned();
    if carry > 0 {
        name.push_str(&carry.to_string());
    }
    name.extend(digits.into_iter().rev());
    name
}

pub(super) struct Dates {
    edit: Option<Uuid>,
    settings: Settings,
    start: String,
    name: String,
    count: String,
    custom: bool,
    following: String,
    apply: bool,
    basis: i32,
    // Preserve candidate identifiers while the user reviews or adjusts dates.
    ids: Vec<Uuid>,
}

impl Dates {
    pub fn new(calendar: &Calendar, sprint: Option<&Sprint>) -> Self {
        let suggested = sprint
            .map(|s| s.start_date)
            .or_else(|| calendar.suggested_start(Local::now().date_naive()));
        Self {
            edit: sprint.map(|s| s.id),
            settings: sprint.map_or(calendar.sprint_settings, Sprint::settings),
            start: suggested.map(|d| d.to_string()).unwrap_or_default(),
            name: sprint.map(|s| s.name.clone()).unwrap_or_default(),
            count: "1".into(),
            custom: false,
            following: String::new(),
            apply: false,
            basis: calendar.calendar_revision,
            ids: vec![],
        }
    }

    fn change(&mut self, calendar: &Calendar) -> Result<Change, &'static str> {
        let start_date = self
            .start
            .parse()
            .map_err(|_| "請輸入有效日期，例如 2027-01-13。")?;
        let duration_weeks = self.settings.duration_weeks;
        let start_weekday = self.settings.start_weekday;
        if let Some(sprint_id) = self.edit {
            return Ok(Change::RescheduleSprint(Reschedule {
                sprint_id,
                start_date,
                duration_weeks,
                start_weekday,
                include_following: self.apply,
            }));
        }
        let count_error = "一次可建立 1 至 52 期。";
        let count = self
            .count
            .trim()
            .parse::<usize>()
            .ok()
            .filter(|n| (1..=MAX_SPRINTS_PER_BATCH).contains(n))
            .ok_or(count_error)?;
        let name = if self.name.trim().is_empty() {
            calendar
                .sprints
                .last()
                .map_or_else(|| "Sprint 01".to_owned(), |s| series_name(&s.name, 1))
        } else {
            self.name.trim().to_owned()
        };
        let custom = self
            .following
            .split([',', '，'])
            .map(str::trim)
            .collect::<Vec<_>>();
        if self.custom
            && count > 1
            && (custom.len() != count - 1 || custom.iter().any(|s| s.is_empty()))
        {
            return Err("請為第一期以外的每一期填寫名稱，以逗號隔開。");
        }
        while self.ids.len() < count {
            self.ids.push(Uuid::new_v4());
        }
        let following = (1..count)
            .map(|i| {
                let name = if self.custom {
                    custom[i - 1].to_owned()
                } else {
                    series_name(&name, i)
                };
                Some(Following {
                    sprint_id: self.ids[i],
                    name,
                })
            })
            .collect();
        Ok(Change::CreateSprint(Schedule {
            sprint_id: self.ids[0],
            name,
            start_date,
            duration_weeks: Some(duration_weeks),
            start_weekday: Some(start_weekday),
            save_as_default: self.apply,
            following,
        }))
    }

    fn names(&mut self, ui: &mut Ui, calendar: &Calendar) {
        ui.horizontal_wrapped(|ui| {
            ui.heading("新增 Sprint");
            if let Some(last) = calendar.sprints.last()
                && let Ok(day) = last.next()
                && ui.button("接續上一期").clicked()
            {
                self.start = day.to_string();
                self.settings = last.settings();
                if self.name.trim().is_empty() {
                    self.name = series_name(&last.name, 1);
                }
                self.apply = false;
            }
        });
        ui.columns(2, |cols| {
            text(&mut cols[0], "名稱", &mut self.name);
            text(&mut cols[1], "建立期數（含第一期）", &mut self.count);
        });
        if self.count.trim() != "1" {
            ui.horizontal_wrapped(|ui| {
                ui.checkbox(&mut self.custom, "自行命名後續各期");
                if !self.custom {
                    tag(ui, "自動編號範例「年度 08」、「年度 09」");
                }
            });
            if self.custom {
                text(ui, "後續各期名稱（逗號分隔）", &mut self.following);
            }
        }
    }
    pub fn proposal(&mut self, ui: &mut Ui, calendar: &Calendar) -> Option<Change> {
        if ui.ctx().content_rect().height() < 610. {
            ui.spacing_mut().item_spacing.y = 5.;
        }
        if self.basis != calendar.calendar_revision {
            self.apply = false;
            self.basis = calendar.calendar_revision;
        }
        if self.edit.is_some() {
            ui.heading(format!("調整日期 · {}", self.name));
        } else {
            self.names(ui, calendar);
        }
        let label = ui.label("開始日期（YYYY-MM-DD）");
        if ui
            .text_edit_singleline(&mut self.start)
            .labelled_by(label.id)
            .changed()
            && let Ok(date) = self.start.parse::<NaiveDate>()
        {
            self.settings.start_weekday = date.weekday().number_from_monday() as i32;
        }
        let day = self.settings.start_weekday;
        settings_form(ui, &mut self.settings);
        if self.settings.start_weekday != day {
            let from = self
                .start
                .parse()
                .unwrap_or_else(|_| Local::now().date_naive());
            self.start = self
                .settings
                .aligned_start(from)
                .map(|d| d.to_string())
                .unwrap_or_default();
        }
        if self.edit.is_some() {
            ui.checkbox(&mut self.apply, "一併調整後續各期並更新預設");
        } else if self.settings != calendar.sprint_settings {
            ui.checkbox(&mut self.apply, "設為產品預設週期");
        } else {
            self.apply = false;
        }
        let proposal = match self.change(calendar) {
            Ok(change) => change,
            Err(message) => {
                tag(ui, message);
                return None;
            }
        };
        let preview = match calendar.preview(&proposal) {
            Ok(next) => next,
            Err(fault) => {
                let message = match fault {
                    Fault::SprintConflict(id, _) => {
                        calendar.sprints.iter().find(|s| s.id == id).map(|s| {
                            let conflict = if self.edit.is_none() {
                                format!("與「{}」重疊，請調整日期。", s.name)
                            } else {
                                format!("{} · {}", s.name, fault.message())
                            };
                            format!("{conflict}（{} – {}）", s.start_date, s.end_date)
                        })
                    }
                    _ => None,
                };
                announce(
                    ui,
                    message.as_deref().unwrap_or_else(|| fault.message()),
                    true,
                );
                return None;
            }
        };
        ui.separator();
        let needs_name = self.name.trim().is_empty()
            && matches!(&proposal, Change::CreateSprint(s) if s.following.is_empty());
        if needs_name {
            tag(ui, "下方僅為建議名稱，請填寫名稱後再儲存。");
        }
        self.preview(ui, calendar, &preview);
        if needs_name {
            return None;
        }
        if preview.sprint_settings == calendar.sprint_settings
            && preview.sprints == calendar.sprints
        {
            tag(ui, "排期與預設都未改動。");
            return None;
        }
        Some(proposal)
    }

    fn preview(&self, ui: &mut Ui, current: &Calendar, next: &Calendar) {
        let first = self.edit.unwrap_or_else(|| self.ids[0]);
        let Some(start) = next.sprints.iter().position(|s| s.id == first) else {
            return;
        };
        let count = if self.edit.is_none() {
            next.sprints.len() - current.sprints.len()
        } else if self.apply {
            next.sprints.len() - start
        } else {
            1
        };
        ui.strong(format!("日期預覽 · 共 {count} 期"));
        ScrollArea::vertical()
            .max_height(158.)
            .id_salt("date-preview")
            .show(ui, |ui| {
                for (i, sprint) in next.sprints[start..start + count].iter().enumerate() {
                    if self.edit.is_some() {
                        let old = &current.sprints[start + i];
                        tag(ui, &format!("原排期 {} – {}", old.start_date, old.end_date));
                    }
                    ui.label(format!(
                        "{} · {} – {}",
                        sprint.name, sprint.start_date, sprint.end_date
                    ));
                }
            });
        if current.sprint_settings != next.sprint_settings {
            tag(
                ui,
                &format!(
                    "產品預設由 {}改為 {}",
                    cadence(current.sprint_settings),
                    cadence(next.sprint_settings)
                ),
            );
        } else {
            tag(
                ui,
                &format!("產品預設維持 {}", cadence(current.sprint_settings)),
            );
        }
        if self.edit.is_none()
            && let Some(last) = next.sprints.last()
        {
            if let Some(day) = next.suggested_start(last.end_date) {
                ui.label(format!("下一期建議開始日 {day}"));
            } else {
                ui.label("後續排程已超出有效日期範圍。");
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn auto_numbering_retains_the_stem_and_arbitrarily_long_suffixes() {
        for (base, off, expected) in [
            ("年度 08", 1, "年度 09"),
            ("年度 08", 2, "年度 10"),
            ("預約", 2, "預約 3"),
            ("2027 第 009", 1, "2027 第 010"),
            (
                "預約 #999999999999999999999999",
                51,
                "預約 #1000000000000000000000050",
            ),
        ] {
            assert_eq!(series_name(base, off), expected);
        }
    }

    #[test]
    fn custom_names_apply_to_the_reviewed_batch_only() {
        let calendar = Calendar::default();
        let mut draft = Dates::new(&calendar, None);
        draft.count = "3".into();
        draft.name = "初次預約".into();
        draft.custom = true;
        draft.following = "改期".into();
        assert!(draft.change(&calendar).is_err());
        draft.following = "改期，取消".into();
        let proposal = draft.change(&calendar).unwrap();
        assert_eq!(proposal, draft.change(&calendar).unwrap());
        let preview = calendar.preview(&proposal).unwrap();
        assert_eq!(
            preview
                .sprints
                .iter()
                .map(|s| s.name.as_str())
                .collect::<Vec<_>>(),
            ["初次預約", "改期", "取消"]
        );
        draft.count = "1".into();
        assert_eq!(
            calendar
                .preview(&draft.change(&calendar).unwrap())
                .unwrap()
                .sprints
                .len(),
            1
        );
        draft.count = "53".into();
        assert!(draft.change(&calendar).is_err());
    }
}
