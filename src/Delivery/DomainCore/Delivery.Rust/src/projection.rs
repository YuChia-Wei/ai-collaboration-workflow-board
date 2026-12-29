use crate::{Delivery, Deployment, Handoff, Items, Observation, Outcome};
use board_operations::{Decision, Rejection::Missing};
use serde::Serialize;
use std::collections::{HashMap, HashSet};
use uuid::Uuid;

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct ItemDelivery {
    pub delivered: bool,
    pub partial: bool,
    pub deployable: bool,
    pub deployed: bool,
    pub partial_deployment: bool,
    pub awaiting_observation: bool,
    pub last_observation: Option<Observation>,
    pub handoffs: Vec<Handoff>,
    pub attempts: Vec<Deployment>,
    pub observations: Vec<Observation>,
}
#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Milestones {
    pub delivered: Vec<Uuid>,
    pub deployed: Vec<Uuid>,
    pub last_observation: Option<Observation>,
    pub awaiting_observation: bool,
}

struct Installation<'a> {
    attempts: Vec<&'a Deployment>,
    observations: Vec<&'a Observation>,
    pending: bool,
}
impl Installation<'_> {
    fn outcomes(&self) -> impl Iterator<Item = &Outcome> {
        self.attempts
            .iter()
            .filter(|a| {
                !self.pending
                    && a.effect == "install"
                    && a.result == "succeeded"
                    && self.observations.first().is_some_and(|o| {
                        o.event.artifact == a.artifact && a.occurred_at <= o.event.occurred_at
                    })
            })
            .flat_map(|a| &a.scope)
            .filter(|s| s.included)
    }
}
fn family(id: Uuid, items: &Items) -> Decision<HashSet<Uuid>> {
    if !items.contains_key(&id) {
        return Err(Missing("delivery_item_not_found"));
    }
    let mut children = HashMap::<Uuid, Vec<Uuid>>::new();
    for (&child, item) in items {
        if let Some(parent) = item.parent_id {
            children.entry(parent).or_default().push(child);
        }
    }
    let mut remaining = vec![id];
    let mut result = HashSet::new();
    while let Some(parent) = remaining.pop() {
        if result.insert(parent)
            && let Some(descendants) = children.get(&parent)
        {
            remaining.extend(descendants);
        }
    }
    Ok(result)
}
impl Delivery {
    fn installations(&self, environment: Option<&str>) -> Installation<'_> {
        let key = environment.or(self.policy.primary_environment_id.as_deref());
        let attempts: Vec<_> = self
            .attempts
            .iter()
            .filter(|a| Some(a.environment_id.as_str()) == key)
            .collect();
        let mut observations: Vec<_> = self
            .observations
            .iter()
            .filter(|o| Some(o.event.environment_id.as_str()) == key)
            .collect();
        observations.sort_by(|a, b| b.event.occurred_at.cmp(&a.event.occurred_at));
        let pending = attempts.iter().any(|a| {
            observations
                .first()
                .is_none_or(|o| a.occurred_at > o.event.occurred_at)
        });
        Installation {
            attempts,
            observations,
            pending,
        }
    }
    fn for_recipient<'a>(
        &'a self,
        recipient: Option<&'a str>,
    ) -> impl Iterator<Item = &'a Handoff> {
        self.handoffs
            .iter()
            .filter(move |h| recipient.is_none_or(|r| r.is_empty() || r == h.recipient))
    }
    pub fn milestones(&self, recipient: Option<&str>, environment: Option<&str>) -> Milestones {
        let installation = self.installations(environment);
        let mut seen = HashSet::new();
        let delivered = self
            .for_recipient(recipient)
            .filter(|h| h.status == "recorded")
            .flat_map(|h| &h.scope)
            .filter(|s| s.included && s.coverage == "full" && seen.insert(s.item_id))
            .map(|s| s.item_id)
            .collect();
        seen.clear();
        let deployed = installation
            .outcomes()
            .filter(|s| {
                s.coverage == "full" && self.deployable(s.item_id) && seen.insert(s.item_id)
            })
            .map(|s| s.item_id)
            .collect();
        Milestones {
            delivered,
            deployed,
            last_observation: installation.observations.first().copied().cloned(),
            awaiting_observation: installation.pending,
        }
    }
    pub fn item(
        &self,
        id: Uuid,
        items: &Items,
        recipient: Option<&str>,
        environment: Option<&str>,
    ) -> Decision<ItemDelivery> {
        let ids = family(id, items)?;
        let mut handoffs: Vec<_> = self
            .for_recipient(recipient)
            .filter(|h| h.scope.iter().any(|s| ids.contains(&s.item_id)))
            .cloned()
            .collect();
        handoffs.sort_by(|a, b| b.occurred_at.cmp(&a.occurred_at));
        let mut delivered = false;
        let mut partial = false;
        for s in handoffs
            .iter()
            .filter(|h| h.status == "recorded")
            .flat_map(|h| &h.scope)
            .filter(|s| s.included && ids.contains(&s.item_id))
        {
            if s.item_id == id && s.coverage == "full" {
                delivered = true
            } else {
                partial = true
            }
        }
        let deployable = self.deployable(id);
        let installation = self.installations(environment);
        let deployed = deployable
            && installation
                .outcomes()
                .any(|s| s.item_id == id && s.coverage == "full");
        let partial_deployment = deployable
            && installation
                .outcomes()
                .any(|s| s.item_id == id && s.coverage == "partial");
        let mut attempts: Vec<_> = installation
            .attempts
            .into_iter()
            .filter(|a| a.scope.iter().any(|s| ids.contains(&s.item_id)))
            .cloned()
            .collect();
        attempts.sort_by(|a, b| b.occurred_at.cmp(&a.occurred_at));
        let observations: Vec<_> = installation.observations.into_iter().cloned().collect();
        Ok(ItemDelivery {
            delivered,
            partial,
            deployable,
            deployed,
            partial_deployment,
            awaiting_observation: installation.pending,
            last_observation: observations.first().cloned(),
            handoffs,
            attempts,
            observations,
        })
    }
}
