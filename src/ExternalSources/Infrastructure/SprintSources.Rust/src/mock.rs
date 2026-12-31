use crate::{Card, Comment, CommentPage, Fields, Item, Iteration, Parent, Profile, Result, Source};
use std::collections::HashSet;

pub struct Sample(pub Profile);
const SAMPLE: &str = "azure.mock.json";
const CURRENT: &str = r"澄河\Sprint 24";
const NEXT: &str = r"澄河\Sprint 25";
const AREA: &str = r"澄河\預約服務";

fn seed() -> Vec<Item> {
    let alex = "alex@example.test";
    [
        (
            101,
            3,
            "User Story",
            "查詢可預約的時段",
            "Active",
            alex,
            CURRENT,
            "",
            Some(91),
        ),
        (
            102,
            2,
            "Bug",
            "取消預約後仍占用名額",
            "New",
            "sam@example.test",
            CURRENT,
            "",
            None,
        ),
        (
            103,
            5,
            "User Story",
            "寄送預約確認通知",
            "Resolved",
            alex,
            CURRENT,
            "",
            None,
        ),
        (
            104,
            1,
            "User Story",
            "匯出每日預約清單",
            "New",
            "",
            NEXT,
            "",
            None,
        ),
        (
            201,
            2,
            "Task",
            "[BE] 開發",
            "Closed",
            alex,
            CURRENT,
            "BE",
            Some(103),
        ),
        (
            202,
            1,
            "Task",
            "[FE] 時段選擇器",
            "Active",
            "lee@example.test",
            CURRENT,
            "FE",
            Some(101),
        ),
        (
            90,
            1,
            "Epic",
            "線上預約體驗",
            "Active",
            "",
            "澄河",
            "",
            None,
        ),
        (
            91,
            1,
            "Feature",
            "時段管理",
            "Active",
            alex,
            "澄河",
            "",
            Some(90),
        ),
    ]
    .into_iter()
    .map(
        |(id, revision, kind, title, state, person, iteration, tags, parent)| Item {
            id,
            revision,
            kind: kind.into(),
            title: title.into(),
            state: state.into(),
            assigned_to: person.into(),
            assigned_name: if person == alex {
                "陳小明".into()
            } else {
                String::new()
            },
            iteration: iteration.into(),
            area: match id {
                201 => r"澄河\通知服務",
                202 => r"澄河\預約服務\前端",
                _ => AREA,
            }
            .into(),
            tags: tags.into(),
            parent,
        },
    )
    .collect()
}

impl Sample {
    fn all(&self) -> Result<Vec<Item>> {
        match self.0.read(SAMPLE)? {
            None => Ok(seed()),
            Some(text) => Ok(serde_json::from_str(&text)?),
        }
    }
}
impl Source for Sample {
    fn iterations(&mut self) -> Result<Vec<Iteration>> {
        Ok([(24, CURRENT), (25, NEXT)]
            .into_iter()
            .map(|(number, path)| Iteration {
                id: format!("22222222-2222-2222-2222-2222222222{number}"),
                name: format!("Sprint {number}"),
                path: path.into(),
                current: number == 24,
                start: None,
                finish: None,
            })
            .collect())
    }
    fn sprint(&mut self, iteration: &Iteration) -> Result<Vec<Item>> {
        let all = self.all()?;
        let mut selected: HashSet<_> = all
            .iter()
            .filter(|i| i.iteration == iteration.path)
            .map(|i| i.id)
            .collect();
        for _ in 0..3 {
            let next: Vec<_> = all
                .iter()
                .filter(|i| selected.contains(&i.id))
                .filter_map(|i| i.parent)
                .collect();
            selected.extend(next);
        }
        Ok(all
            .into_iter()
            .filter(|i| selected.contains(&i.id))
            .collect())
    }
    fn portfolio(&mut self) -> Result<Vec<Item>> {
        Ok(self
            .all()?
            .into_iter()
            .filter(|i| matches!(i.kind.as_str(), "Epic" | "Feature"))
            .collect())
    }
    fn card(&mut self, id: u32) -> Result<Card> {
        let all = self.all()?;
        let item = all
            .iter()
            .find(|i| i.id == id)
            .ok_or("查無此工作項目。模擬可試 #90、#91、#101 或 #102。")?
            .clone();
        let description = match id {
            90 => "從查詢空位、完成預約到取消，讓顧客隨時掌握名額。",
            91 => "依日期顯示營業時段，並在預約異動時更新剩餘名額。",
            101 => "顧客選擇日期後，可以查看當天可預約的時段與剩餘名額。",
            102 => "取消已成立的預約後，時段清單仍顯示額滿。",
            103 => "預約成立時寄出日期、時段與取消連結。",
            104 => "提供櫃台人員下載指定日期的預約明細。",
            201 => "在預約成立的交易完成後，排入寄送通知的工作。",
            202 => "依本地時間排列時段，額滿時停用選取並加上文字提示。",
            _ => "",
        };
        Ok(Card {
            parent: Parent {
                item,
                children: all.into_iter().filter(|i| i.parent == Some(id)).collect(),
            },
            description: description.into(),
            repro_steps: if id == 102 {
                "預約最後一席，再取消預約。重新開啟同一天的時段清單。"
            } else {
                ""
            }
            .into(),
            acceptance: if id == 101 {
                "時段依時間排序。額滿的時段不可選取，並顯示「已額滿」。"
            } else {
                ""
            }
            .into(),
        })
    }
    fn comments(&mut self, id: u32, _: Option<&str>) -> Result<CommentPage> {
        self.card(id)?;
        let entry = |author: &str, created: &str, text: &str| Comment {
            author: author.into(),
            created: created.into(),
            text: text.into(),
        };
        let comments = match id {
            101 | 202 => vec![
                entry(
                    "李小華",
                    "2026-09-18T06:30:00Z",
                    "已補上額滿提示。請再確認無可用時段的畫面。",
                ),
                entry(
                    "陳小明",
                    "2026-09-18T01:05:00Z",
                    "查詢已回傳剩餘名額，前端可以直接使用。",
                ),
            ],
            102 => vec![entry(
                "王小安",
                "2026-09-17T08:10:00Z",
                "重新整理後仍可重現，請一併檢查取消時的快取更新。",
            )],
            _ => Vec::new(),
        };
        Ok(CommentPage {
            comments,
            next: None,
        })
    }
    fn states(&mut self, _: &str) -> Result<Vec<String>> {
        Ok(["New", "Active", "Resolved", "Closed"]
            .map(String::from)
            .to_vec())
    }

    fn move_card(&mut self, before: &Item, change: &crate::Move) -> Result<()> {
        use crate::{
            Move,
            movement::{CONFLICT, check, position},
        };
        let mut items = self.all()?;
        let original = items
            .iter()
            .position(|i| i.id == before.id)
            .ok_or(CONFLICT)?;
        check(before, items.get(original))?;
        let mut card = items[original].clone();
        card.revision = card.revision.checked_add(1).ok_or(CONFLICT)?;
        let mut destination = original;
        match change {
            Move::State(state) if self.states(&before.kind)?.contains(state) => {
                card.state = state.clone()
            }
            Move::Iteration(target) if self.iterations()?.contains(target) => {
                card.iteration = target.path.clone()
            }
            Move::Parent(target) => {
                if let Some(next) = target {
                    check(next, items.iter().find(|i| i.id == next.id))?;
                }
                card.parent = target.as_ref().map(|p| p.id);
            }
            Move::Order {
                iteration,
                neighbor,
                after,
            } if self.iterations()?.contains(iteration) => {
                position(before, neighbor, *after, &items)?;
                destination = items
                    .iter()
                    .position(|i| i.id == neighbor.id)
                    .ok_or(CONFLICT)?
                    + usize::from(*after);
                if destination > original {
                    destination -= 1;
                }
            }
            _ => return Err("找不到移動目標，請重新整理。".into()),
        }
        items.remove(original);
        items.insert(destination, card);
        self.0.write(SAMPLE, &items)
    }

    fn validate(&mut self, _: u32, task: &Fields) -> Result<()> {
        if !matches!(task.iteration.as_str(), CURRENT | NEXT) {
            return Err("模擬資料沒有這個迭代。".into());
        }
        Ok(())
    }
    fn create(&mut self, parent: u32, task: &Fields) -> Result<u32> {
        let mut all = self.all()?;
        let id = all
            .iter()
            .map(|i| i.id)
            .max()
            .and_then(|n| n.checked_add(1))
            .ok_or("無法取得新單號。")?;
        all.push(Item {
            id,
            revision: 1,
            kind: "Task".into(),
            title: task.title.clone(),
            state: "New".into(),
            assigned_to: task.assigned_to.clone(),
            assigned_name: String::new(),
            iteration: task.iteration.clone(),
            area: task.area.clone(),
            tags: task.tags.clone(),
            parent: Some(parent),
        });
        self.0.write(SAMPLE, &all)?;
        Ok(id)
    }
}
