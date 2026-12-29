use crate::{Attempt, Change, Observe, Selection};
use board_operations::{
    Decision,
    Rejection::{Conflict, Invalid, Missing},
    timestamp,
};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use uuid::Uuid;

#[derive(Clone, Debug)]
pub struct ProductItem {
    pub title: String,
    pub source_version: String,
    pub parent_id: Option<Uuid>,
}
pub type Items = HashMap<Uuid, ProductItem>;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Policy {
    #[serde(deserialize_with = "Deserialize::deserialize")]
    pub primary_environment_id: Option<String>,
    pub recipient: String,
    pub evidence_kind: String,
}
impl Default for Policy {
    fn default() -> Self {
        Self {
            primary_environment_id: None,
            recipient: String::new(),
            evidence_kind: "交付紀錄".into(),
        }
    }
}
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Environment {
    pub environment_id: String,
    pub name: String,
    pub purpose: String,
    pub retired: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Outcome {
    pub item_id: Uuid,
    pub title: String,
    pub source_version: String,
    pub outcome: String,
    pub included: bool,
    pub coverage: String,
}
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Handoff {
    pub handoff_id: String,
    pub status: String,
    pub artifact: String,
    pub recipient: String,
    pub scope: Vec<Outcome>,
    pub created_at: String,
    pub draft_policy: Policy,
    pub draft_artifact: Option<String>,
    pub draft_recipient: Option<String>,
    pub policy: Option<Policy>,
    pub evidence_kind: Option<String>,
    pub evidence: Option<String>,
    pub occurred_at: Option<String>,
    pub recorded_at: Option<String>,
}
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Deployment {
    pub attempt_id: String,
    pub environment_id: String,
    pub environment_name: String,
    pub artifact: String,
    pub mode: String,
    pub effect: String,
    pub previous_id: Option<String>,
    pub result: String,
    pub evidence: String,
    pub occurred_at: String,
    pub recorded_at: String,
    pub scope: Vec<Outcome>,
    pub handoff_id: Option<String>,
}
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Observation {
    #[serde(flatten)]
    pub event: Observe,
    pub environment_name: String,
    pub recorded_at: String,
}
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Delivery {
    pub revision: i32,
    pub policy: Policy,
    pub environments: Vec<Environment>,
    pub handoffs: Vec<Handoff>,
    pub attempts: Vec<Deployment>,
    pub observations: Vec<Observation>,
    pub applicability: HashMap<Uuid, bool>,
}

fn id(s: &str) -> Decision<()> {
    if !(1..=160).contains(&s.len())
        || !s.as_bytes()[0].is_ascii_alphanumeric()
        || !s
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b))
        || matches!(s, "__proto__" | "prototype" | "constructor")
    {
        return Err(Invalid("invalid_delivery_id"));
    }
    Ok(())
}
fn text(s: &str, max: usize, empty: bool) -> Decision<()> {
    if s.encode_utf16().count() > max || !empty && s.trim().is_empty() {
        return Err(Invalid("invalid_delivery_text"));
    }
    Ok(())
}
fn exact(s: &str) -> Decision<()> {
    text(s, 300, false)?;
    let tag = s.rsplit([':', '/', '@', '#']).next().unwrap_or_default();
    if s != s.trim()
        || matches!(
            tag.to_ascii_lowercase().as_str(),
            "latest" | "head" | "main" | "master"
        )
    {
        return Err(Invalid("exact_artifact_required"));
    }
    Ok(())
}
fn proof(evidence: &str, at: &str) -> Decision<()> {
    text(evidence, 2000, false)?;
    if !timestamp(at) {
        return Err(Invalid("invalid_occurrence_time"));
    }
    Ok(())
}
/// Preview the same scope rules as submission, without resolving mutable items.
pub fn validate_scope(rows: &[Option<Selection>]) -> Decision<()> {
    check_scope(rows, |_| Ok(()))
}

fn check_scope(
    rows: &[Option<Selection>],
    mut visit: impl FnMut(&Selection) -> Decision<()>,
) -> Decision<()> {
    if rows.len() > 30
        || rows.iter().any(Option::is_none)
        || !rows.iter().flatten().any(|r| r.included)
    {
        return Err(Invalid("invalid_delivery_scope"));
    }
    let mut ids = HashSet::new();
    for row in rows.iter().flatten() {
        if !ids.insert(row.item_id) || !matches!(row.coverage.as_str(), "partial" | "full") {
            return Err(Invalid("invalid_delivery_scope"));
        }
        text(&row.outcome, 1000, false)?;
        // Resolve each row before inspecting the next one to keep rejection order stable.
        visit(row)?;
    }
    Ok(())
}

fn snapshot(rows: &[Option<Selection>], items: &Items) -> Decision<Vec<Outcome>> {
    let mut result = Vec::new();
    check_scope(rows, |row| {
        let item = items
            .get(&row.item_id)
            .ok_or(Missing("delivery_item_not_found"))?;
        result.push(Outcome {
            item_id: row.item_id,
            title: item.title.clone(),
            source_version: item.source_version.clone(),
            outcome: row.outcome.clone(),
            included: row.included,
            coverage: row.coverage.clone(),
        });
        Ok(())
    })?;
    Ok(result)
}

impl Delivery {
    fn environment(&self, name: &str) -> Decision<&Environment> {
        id(name)?;
        self.environments
            .iter()
            .find(|e| e.environment_id == name)
            .ok_or(Missing("environment_not_found"))
    }
    pub fn version_locked(&self, handoff_id: &str) -> bool {
        self.attempts
            .iter()
            .any(|a| a.handoff_id.as_deref() == Some(handoff_id))
    }
    pub fn deployable(&self, item: Uuid) -> bool {
        self.applicability.get(&item).copied().unwrap_or(true)
    }
    pub(crate) fn apply(&mut self, change: &Change, items: &Items, now: &str) -> Decision<()> {
        match change {
            Change::Environment(e) => {
                id(&e.environment_id)?;
                text(&e.name, 160, false)?;
                text(&e.purpose, 300, true)?;
                if e.retired
                    && self.policy.primary_environment_id.as_ref() == Some(&e.environment_id)
                {
                    return Err(Conflict("primary_environment_in_use"));
                }
                if let Some(previous) = self
                    .environments
                    .iter_mut()
                    .find(|row| row.environment_id == e.environment_id)
                {
                    *previous = e.clone()
                } else {
                    self.environments.push(e.clone())
                }
            }
            Change::Policy(p) => {
                text(&p.recipient, 160, true)?;
                text(&p.evidence_kind, 160, false)?;
                if let Some(name) = &p.primary_environment_id
                    && self.environment(name)?.retired
                {
                    return Err(Conflict("environment_retired"));
                }
                self.policy = p.clone();
            }
            Change::Applicability {
                item_id,
                deployable,
            } => {
                if !items.contains_key(item_id) {
                    return Err(Missing("delivery_item_not_found"));
                }
                self.applicability.insert(*item_id, *deployable);
            }
            Change::Draft {
                handoff_id,
                artifact,
                recipient,
                scope,
            } => {
                id(handoff_id)?;
                if !artifact.is_empty() {
                    exact(artifact)?
                }
                text(recipient, 160, true)?;
                if self.handoffs.iter().any(|h| h.handoff_id == *handoff_id) {
                    return Err(Conflict("handoff_exists"));
                }
                self.handoffs.push(Handoff {
                    handoff_id: handoff_id.clone(),
                    artifact: artifact.clone(),
                    recipient: recipient.clone(),
                    status: "draft".into(),
                    created_at: now.into(),
                    draft_policy: self.policy.clone(),
                    scope: snapshot(scope, items)?,
                    draft_artifact: None,
                    draft_recipient: None,
                    policy: None,
                    evidence_kind: None,
                    evidence: None,
                    occurred_at: None,
                    recorded_at: None,
                });
            }
            Change::Record {
                handoff_id,
                artifact,
                recipient,
                evidence_kind,
                evidence,
                occurred_at,
            } => {
                id(handoff_id)?;
                exact(artifact)?;
                text(recipient, 160, false)?;
                text(evidence_kind, 160, false)?;
                proof(evidence, occurred_at)?;
                let locked = self.version_locked(handoff_id);
                let h = self
                    .handoffs
                    .iter_mut()
                    .find(|h| h.handoff_id == *handoff_id)
                    .ok_or(Missing("handoff_not_found"))?;
                if h.status != "draft" {
                    return Err(Conflict("handoff_already_recorded"));
                }
                if h.artifact != *artifact && locked {
                    return Err(Conflict("handoff_artifact_mismatch"));
                }
                if (!self.policy.recipient.is_empty() && self.policy.recipient != *recipient)
                    || self.policy.evidence_kind != *evidence_kind
                {
                    return Err(Conflict("delivery_policy_mismatch"));
                }
                h.status = "recorded".into();
                h.draft_artifact = Some(std::mem::replace(&mut h.artifact, artifact.clone()));
                h.draft_recipient = Some(std::mem::replace(&mut h.recipient, recipient.clone()));
                h.policy = Some(self.policy.clone());
                h.evidence_kind = Some(evidence_kind.clone());
                h.evidence = Some(evidence.clone());
                h.occurred_at = Some(occurred_at.clone());
                h.recorded_at = Some(now.into());
            }
            Change::Attempt(a) => self.attempt(a, items, now)?,
            Change::Observe(o) => {
                id(&o.observation_id)?;
                exact(&o.artifact)?;
                proof(&o.evidence, &o.occurred_at)?;
                let env = self.environment(&o.environment_id)?;
                if self
                    .observations
                    .iter()
                    .any(|r| r.event.observation_id == o.observation_id)
                {
                    return Err(Conflict("observation_exists"));
                }
                if self.observations.iter().any(|r| {
                    r.event.environment_id == o.environment_id
                        && r.event.occurred_at == o.occurred_at
                        && r.event.artifact != o.artifact
                }) {
                    return Err(Conflict("conflicting_environment_observation"));
                }
                self.observations.push(Observation {
                    event: o.clone(),
                    environment_name: env.name.clone(),
                    recorded_at: now.into(),
                });
            }
        }
        Ok(())
    }
    fn attempt(&mut self, a: &Attempt, items: &Items, now: &str) -> Decision<()> {
        id(&a.attempt_id)?;
        exact(&a.artifact)?;
        proof(&a.evidence, &a.occurred_at)?;
        let env = self.environment(&a.environment_id)?;
        if env.retired {
            return Err(Conflict("environment_retired"));
        }
        if self
            .attempts
            .iter()
            .any(|row| row.attempt_id == a.attempt_id)
        {
            return Err(Conflict("deployment_attempt_exists"));
        }
        if !matches!(a.result.as_str(), "succeeded" | "failed") {
            return Err(Invalid("invalid_deployment_result"));
        }
        let (effect, handoff_id) = self.origin(a)?;
        let scope = snapshot(&a.scope, items)?;
        if let Some(link) = &handoff_id {
            id(link)?;
            let h = self
                .handoffs
                .iter()
                .find(|h| h.handoff_id == *link)
                .ok_or(Missing("handoff_not_found"))?;
            if h.artifact != a.artifact {
                return Err(Conflict("handoff_artifact_mismatch"));
            }
            for row in scope.iter().filter(|s| s.included) {
                let selected = h
                    .scope
                    .iter()
                    .find(|s| s.included && s.item_id == row.item_id)
                    .ok_or(Invalid("invalid_handoff_scope"))?;
                if selected.coverage == "partial"
                    && (row.coverage != "partial" || row.outcome != selected.outcome)
                {
                    return Err(Invalid("invalid_handoff_scope"));
                }
            }
        }
        if scope
            .iter()
            .any(|s| s.included && !self.deployable(s.item_id))
        {
            return Err(Invalid("deployment_not_applicable"));
        }
        self.attempts.push(Deployment {
            attempt_id: a.attempt_id.clone(),
            environment_id: env.environment_id.clone(),
            environment_name: env.name.clone(),
            artifact: a.artifact.clone(),
            mode: a.mode.clone(),
            previous_id: a.previous_id.clone(),
            effect,
            result: a.result.clone(),
            evidence: a.evidence.clone(),
            occurred_at: a.occurred_at.clone(),
            recorded_at: now.into(),
            scope,
            handoff_id,
        });
        Ok(())
    }
    fn origin(&self, a: &Attempt) -> Decision<(String, Option<String>)> {
        match a.mode.as_str() {
            "deploy" if a.previous_id.is_some() => {
                return Err(Invalid("unexpected_previous_attempt"));
            }
            "deploy" => return Ok(("install".into(), a.handoff_id.clone())),
            "retry" | "rollback" if a.handoff_id.is_some() => {
                return Err(Invalid("unexpected_handoff"));
            }
            "retry" | "rollback" => {}
            _ => return Err(Invalid("invalid_deployment_mode")),
        }
        let previous = self
            .attempts
            .iter()
            .find(|p| {
                Some(&p.attempt_id) == a.previous_id.as_ref()
                    && p.environment_id == a.environment_id
                    && p.occurred_at <= a.occurred_at
            })
            .ok_or(Invalid("invalid_previous_attempt"))?;
        if a.mode == "retry" {
            if previous.result != "failed" || previous.artifact != a.artifact {
                return Err(Invalid("invalid_retry"));
            }
            return Ok((previous.effect.clone(), previous.handoff_id.clone()));
        }
        if previous.result != "succeeded" || previous.artifact == a.artifact {
            return Err(Invalid("invalid_rollback"));
        }
        Ok(("restore".into(), None))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn exact_artifacts_only() {
        for value in [
            "latest",
            "image:Head",
            "org/repo@MAIN",
            "app#master",
            " release:2",
        ] {
            assert_eq!(exact(value), Err(Invalid("exact_artifact_required")))
        }
        assert!(exact("image:main-123").is_ok());
    }
}
