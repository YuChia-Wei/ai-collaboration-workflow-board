use super::*;
use lanes::Action;

pub(super) enum Start {
    Card(Uuid, Action),
    Handoff(String),
}

pub(super) fn new_environment() -> Change {
    Change::Environment(Environment {
        environment_id: String::new(),
        name: String::new(),
        purpose: String::new(),
        retired: false,
    })
}
pub(super) fn choose(item: Uuid) -> Selection {
    Selection {
        item_id: item,
        included: true,
        coverage: "partial".into(),
        outcome: String::new(),
    }
}

impl Tracker {
    /// A drop or a keyboard shortcut only selects a form. The editor owns submission.
    pub(super) fn open_form(
        &mut self,
        data: &PlanningSnapshot,
        env: Option<&Environment>,
    ) -> Option<Change> {
        if self.form.is_some() {
            return None;
        }
        let entry = self.request.take()?;
        self.prompt = None;
        let delivery = &data.delivery;
        match &entry {
            Start::Card(item, action) => {
                if !data.plan.backlog.items.iter().any(|i| i.id == *item) {
                    self.prompt = Some("找不到原需求，請重新讀取。");
                    return None;
                }
                match action {
                    Action::Inspect => return None,
                    Action::Draft => {
                        return Some(Change::Draft {
                            handoff_id: Uuid::new_v4().to_string(),
                            artifact: String::new(),
                            recipient: if delivery.policy.recipient.is_empty() {
                                self.recipient.clone()
                            } else {
                                delivery.policy.recipient.clone()
                            },
                            scope: vec![Some(choose(*item))],
                        });
                    }
                    Action::Attempt => {
                        if !delivery.deployable(*item) {
                            self.prompt = Some("這張需求已設定為不需要部署，請先核對部署適用性。");
                            return None;
                        }
                    }
                }
            }
            Start::Handoff(_) => {}
        }
        let Some(env) = env.filter(|env| !env.retired) else {
            if delivery.environments.iter().any(|env| !env.retired) {
                self.prompt = Some("所選環境已停用，請切換到可用的環境。");
                return None;
            }
            self.request = Some(entry);
            return Some(new_environment());
        };
        match entry {
            Start::Card(item, _) => {
                let mut draft = attempt(&env.environment_id, None, None);
                if let Change::Attempt(a) = &mut draft {
                    a.scope.push(Some(choose(item)));
                }
                Some(draft)
            }
            Start::Handoff(key) => {
                let Some(handoff) = delivery.handoffs.iter().find(|h| h.handoff_id == key) else {
                    self.prompt = Some("找不到原交付，請重新讀取。");
                    return None;
                };
                Some(attempt(&env.environment_id, Some(handoff), None))
            }
        }
    }
}
