use super::{
    Decision,
    Fault::{Conflict, Invalid, Missing},
};
use chrono::{Datelike, Days, NaiveDate};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Settings {
    pub duration_weeks: i32,
    pub start_weekday: i32,
}
impl Default for Settings {
    fn default() -> Self {
        Self {
            duration_weeks: 2,
            start_weekday: 1,
        }
    }
}
impl Settings {
    fn validate(self) -> Decision<Self> {
        if !(1..=4).contains(&self.duration_weeks) || !(1..=7).contains(&self.start_weekday) {
            return Err(Invalid("Sprint 週數須為 1–4，起始星期須為 1–7。"));
        }
        Ok(self)
    }
    fn end(self, start: NaiveDate) -> Decision<NaiveDate> {
        self.validate()?;
        if start.weekday().number_from_monday() != self.start_weekday as u32 {
            return Err(Invalid("Sprint 開始日期與起始星期不一致。"));
        }
        start
            .checked_add_days(Days::new((7 * self.duration_weeks - 1) as u64))
            .filter(|date| start.year() > 0 && date.year() <= 9999)
            .ok_or(Invalid("Sprint 結束日期超出有效範圍。"))
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Sprint {
    pub id: Uuid,
    pub name: String,
    pub start_date: NaiveDate,
    pub end_date: NaiveDate,
}
impl Sprint {
    fn next(&self) -> Decision<NaiveDate> {
        self.end_date
            .succ_opt()
            .filter(|d| d.year() <= 9999)
            .ok_or(Invalid("後續 Sprint 超出有效日期範圍。"))
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Following {
    pub sprint_id: Uuid,
    pub name: String,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Calendar {
    pub calendar_revision: i32,
    pub sprint_settings: Settings,
    pub sprints: Vec<Sprint>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Schedule {
    pub sprint_id: Uuid,
    pub name: String,
    pub start_date: NaiveDate,
    pub duration_weeks: Option<i32>,
    pub start_weekday: Option<i32>,
    #[serde(default)]
    pub save_as_default: bool,
    #[serde(default)]
    pub following: Vec<Option<Following>>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Reschedule {
    pub sprint_id: Uuid,
    pub start_date: NaiveDate,
    pub duration_weeks: i32,
    pub start_weekday: i32,
    pub include_following: bool,
}

impl Calendar {
    pub(super) fn assign(&self, id: Option<Uuid>) -> Decision<Option<Uuid>> {
        match id {
            Some(id) if !self.sprints.iter().any(|s| s.id == id) => {
                Err(Missing("找不到此產品的 Sprint。"))
            }
            _ => Ok(id),
        }
    }
    pub(super) fn configure(&mut self, settings: Settings) -> Decision<()> {
        self.sprint_settings = settings.validate()?;
        Ok(())
    }
    pub(super) fn schedule(&mut self, c: &Schedule) -> Decision<()> {
        let settings = match (c.duration_weeks, c.start_weekday) {
            (Some(duration_weeks), Some(start_weekday)) => Settings {
                duration_weeks,
                start_weekday,
            }
            .validate()?,
            (None, None) if !c.save_as_default => self.sprint_settings,
            _ => {
                return Err(Invalid(
                    "指定 Sprint 週期或更新產品預設時，請一併提供週數與起始星期。",
                ));
            }
        };
        if c.following.len() > 51 {
            return Err(Invalid("一次最多建立 52 期 Sprint。"));
        }
        let entries = std::iter::once(Some((c.sprint_id, &c.name))).chain(
            c.following
                .iter()
                .map(|row| row.as_ref().map(|s| (s.sprint_id, &s.name))),
        );
        let mut start_date = c.start_date;
        for (index, entry) in entries.enumerate() {
            let (id, name) = entry.ok_or(Invalid("後續 Sprint 需要識別碼與名稱。"))?;
            if index > 0 {
                start_date = self.sprints.last().unwrap().next()?
            }
            let end_date = settings.end(start_date)?;
            if name.trim().is_empty() || name.encode_utf16().count() > 160 {
                return Err(Invalid("Sprint 需要不超過 160 字的名稱。"));
            }
            if id.is_nil() {
                return Err(Invalid("Sprint 需要識別碼。"));
            }
            if self.sprints.iter().any(|s| s.id == id) {
                return Err(Conflict("Sprint 識別碼已使用。"));
            }
            if self
                .sprints
                .iter()
                .any(|s| s.start_date <= end_date && start_date <= s.end_date)
            {
                return Err(Conflict("Sprint 日期重疊。"));
            }
            self.sprints.push(Sprint {
                id,
                name: name.trim().into(),
                start_date,
                end_date,
            });
        }
        self.sprints.sort_by_key(|s| s.start_date);
        if c.save_as_default {
            self.sprint_settings = settings;
        }
        Ok(())
    }
    pub(super) fn reschedule(&mut self, c: &Reschedule) -> Decision<()> {
        if c.sprint_id.is_nil() {
            return Err(Invalid("Sprint 需要識別碼。"));
        }
        let first = self
            .sprints
            .iter()
            .position(|s| s.id == c.sprint_id)
            .ok_or(Missing("找不到此產品的 Sprint。"))?;
        let settings = Settings {
            duration_weeks: c.duration_weeks,
            start_weekday: c.start_weekday,
        }
        .validate()?;
        if first > 0 && c.start_date <= self.sprints[first - 1].end_date {
            return Err(Conflict("開始日期必須晚於前一期的結束日。"));
        }
        let last = if c.include_following {
            self.sprints.len() - 1
        } else {
            first
        };
        let mut start = c.start_date;
        for index in first..=last {
            if index > first {
                start = self.sprints[index - 1].next()?
            }
            let sprint = &mut self.sprints[index];
            sprint.start_date = start;
            sprint.end_date = settings.end(start)?;
        }
        if self
            .sprints
            .get(last + 1)
            .is_some_and(|s| s.start_date <= self.sprints[last].end_date)
        {
            return Err(Conflict(
                "結束日期必須早於下一期的開始日，或選擇一併調整後續各期。",
            ));
        }
        if c.include_following {
            self.sprint_settings = settings
        }
        Ok(())
    }
}
