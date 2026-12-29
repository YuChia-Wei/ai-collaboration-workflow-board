//! Presentation-only names. Build this index once per snapshot on the worker.
//! The editor and all commands continue to use the original card title.
use board_composition::product_backlog::Item;
use chrono::{DateTime, Local};
use std::collections::HashMap;
use uuid::Uuid;

#[derive(Default)]
pub(super) struct Names(HashMap<Uuid, String>);

impl Names {
    pub(super) fn for_items(items: &[Item]) -> Self {
        fn key(item: &Item) -> (&str, &str) {
            (&item.kind, &item.title)
        }
        let mut counts = HashMap::<_, usize>::with_capacity(items.len());
        for card in items {
            *counts.entry(key(card)).or_default() += 1;
        }
        let mut names = Self::default();
        let mut batches = HashMap::<_, Vec<_>>::new();
        for card in items.iter().filter(|item| counts[&key(item)] > 1) {
            let Some(origin) = card.history.first() else {
                names
                    .0
                    .insert(card.id, format!("{} · {}", card.title, card.id));
                continue;
            };
            let stamp = DateTime::parse_from_rfc3339(&origin.at)
                .map(|time| {
                    time.with_timezone(&Local)
                        .format("%Y/%m/%d %H:%M:%S")
                        .to_string()
                })
                .unwrap_or_else(|_| origin.at.clone());
            batches
                .entry((key(card), stamp))
                .or_default()
                .push((origin.revision, card.id))
        }
        for (((_, title), stamp), mut group) in batches {
            group.sort_unstable();
            let same_second = group.len() > 1;
            for (ordinal, (_, id)) in group.into_iter().enumerate() {
                let mut hint = format!("{title} · {stamp} 建立");
                if same_second {
                    hint.push_str(&format!("（同秒第 {} 筆）", ordinal + 1))
                }
                names.0.insert(id, hint);
            }
        }
        names
    }

    pub(super) fn label<'a>(&'a self, item: &'a Item) -> &'a str {
        self.0
            .get(&item.id)
            .map_or(item.title.as_str(), String::as_str)
    }
}
