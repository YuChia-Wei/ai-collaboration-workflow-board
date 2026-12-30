use crate::{Fields, Item, Iteration, Parent, Profile, Result, Source};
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
    fn parent(&mut self, id: u32) -> Result<Parent> {
        let all = self.all()?;
        let item = all
            .iter()
            .find(|i| i.id == id)
            .ok_or("查無此工作項目。模擬可試 #90、#91、#101 或 #102。")?
            .clone();
        Ok(Parent {
            item,
            children: all.into_iter().filter(|i| i.parent == Some(id)).collect(),
        })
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
