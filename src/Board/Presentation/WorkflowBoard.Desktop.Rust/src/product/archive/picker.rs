use super::*;

#[derive(Default, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Group {
    #[default]
    All,
    Native,
    Archive,
    Index,
}

impl Group {
    fn of(entry: &VersionInfo) -> Self {
        match entry.identity.source.as_str() {
            "aicf-native" => Self::Native,
            "aicf-archive" => Self::Archive,
            "aicf-index" => Self::Index,
            _ => Self::All,
        }
    }
    fn title(self) -> &'static str {
        match self {
            Self::All => "全部",
            Self::Native => "原生",
            Self::Archive => "歷史",
            Self::Index => "索引",
        }
    }
}

pub(super) fn sort(entries: &mut [VersionInfo]) {
    entries.sort_by(|a, b| {
        Group::of(a)
            .cmp(&Group::of(b))
            .then_with(|| b.original_id.cmp(&a.original_id))
            .then_with(|| a.title.cmp(&b.title))
    });
}

#[derive(Default)]
pub(super) struct Picker {
    group: Group,
    filter: String,
    visible: Vec<usize>,
    totals: Option<[usize; 4]>,
    index: Option<usize>,
    pub selected: Option<Identity>,
}

impl Picker {
    pub fn invalidate(&mut self) {
        self.totals = None;
        self.index = None;
    }

    pub fn current<'a>(&self, entries: &'a [VersionInfo]) -> Option<&'a VersionInfo> {
        entries
            .get(self.index?)
            .filter(|entry| self.selected.as_ref() == Some(&entry.identity))
    }

    pub fn select(&mut self, id: Identity) {
        *self = Self {
            selected: Some(id),
            ..Self::default()
        };
    }

    // Keep only indices into the current immutable result. Typing, changing
    // scope or refreshing rebuilds the list. Idle repaints visit visible rows.
    fn rebuild(&mut self, entries: &[VersionInfo]) {
        let query = self.filter.trim();
        let term = board_wire::OrdinalQuery::new(query);
        self.visible.clear();
        for (i, entry) in entries.iter().enumerate() {
            if self.group != Group::All && Group::of(entry) != self.group {
                continue;
            }
            let id = &entry.identity;
            if query.is_empty()
                || [
                    &entry.title,
                    &entry.status,
                    &id.source,
                    &id.workflow,
                    &id.version,
                    &entry.hash,
                ]
                .iter()
                .any(|v| term.matches(v))
                || entry
                    .original_id
                    .as_deref()
                    .is_some_and(|s| term.matches(s))
            {
                self.visible.push(i);
            }
        }
        self.index = self
            .visible
            .iter()
            .copied()
            .find(|i| self.selected.as_ref() == Some(&entries[*i].identity))
            .or_else(|| self.visible.first().copied());
        self.selected = self.index.map(|i| entries[i].identity.clone());
    }

    pub fn show(&mut self, ui: &mut Ui, entries: &[VersionInfo], snapshot: bool) {
        let mut changed = self.totals.is_none();
        let counts = *self.totals.get_or_insert_with(|| {
            let mut result = [0; 4];
            for entry in entries {
                result[Group::of(entry) as usize] += 1;
            }
            result[0] = entries.len();
            result
        });
        if snapshot {
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing.x = 4.;
                ui.spacing_mut().button_padding.x = 7.;
                for group in [Group::All, Group::Native, Group::Archive, Group::Index] {
                    let n = counts[group as usize];
                    if n > 0 {
                        changed |= ui
                            .selectable_value(
                                &mut self.group,
                                group,
                                format!("{} {n}", group.title()),
                            )
                            .changed();
                    }
                }
            });
        }
        ui.horizontal(|ui| {
            let width = (ui.available_width() - 102.).max(100.);
            changed |= search(ui, &mut self.filter, "搜尋版本、來源或名稱", width);
            if ui
                .add_enabled(!self.filter.is_empty(), Button::new("清除搜尋"))
                .clicked()
            {
                self.filter.clear();
                changed = true;
            }
        });
        if changed {
            self.rebuild(entries);
        }
        if self.visible.is_empty() {
            ui.label("沒有符合的工作。請變更搜尋或篩選條件。");
            return;
        }
        let mut scroll = ScrollArea::vertical()
            .id_salt("published")
            .auto_shrink([false, false]);
        if !snapshot {
            scroll = scroll.max_height(190.).auto_shrink([false, true]);
        }
        if changed {
            scroll = scroll.vertical_scroll_offset(0.);
        }
        let height = ui.spacing().interact_size.y.max(34.);
        scroll.show_rows(ui, height, self.visible.len(), |ui, range| {
            for i in range {
                let v = &entries[self.visible[i]];
                let id = &v.identity;
                let label = if snapshot {
                    v.title.replace(['\n', '\r'], " ")
                } else {
                    let which = if v.current { "目前" } else { "歷史" };
                    format!(
                        "{} · {} · {} · {which}",
                        v.title,
                        v.original_id.as_ref().unwrap_or(&id.workflow),
                        id.version
                    )
                };
                let button = Button::new(label)
                    .selected(self.selected.as_ref() == Some(id))
                    .truncate();
                let response = ui.add_sized([ui.available_width(), height], button);
                if response
                    .on_hover_text(format!(
                        "{}\n{} · {}",
                        v.title,
                        v.original_id.as_ref().unwrap_or(&id.workflow),
                        v.status
                    ))
                    .clicked()
                {
                    self.selected = Some(id.clone());
                    self.index = Some(self.visible[i]);
                }
            }
        });
    }
}
