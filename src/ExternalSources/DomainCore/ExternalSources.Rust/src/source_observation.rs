use board_operations::{Decision, Operation, Receipt, Rejection::Invalid, text, timestamp};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct ObservedPbi {
    pub repository_id: String,
    pub issue_id: String,
    pub number: i64,
    pub title: String,
    pub source_version: String,
    pub observed_at: String,
    pub issue_state: String,
    #[serde(deserialize_with = "Deserialize::deserialize")]
    pub project_status: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Observation {
    pub coverage: String,
    #[serde(deserialize_with = "Deserialize::deserialize")]
    pub observed_at: Option<String>,
    pub pbis: Vec<ObservedPbi>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Catalog {
    pub revision: i32,
    #[serde(flatten)]
    pub observation: Observation,
}
impl Default for Catalog {
    fn default() -> Self {
        Self {
            revision: 0,
            observation: Observation {
                coverage: "unknown".into(),
                observed_at: None,
                pbis: vec![],
            },
        }
    }
}

impl Observation {
    pub fn validate(&self) -> Decision<()> {
        if !matches!(
            self.coverage.as_str(),
            "unknown" | "partial" | "complete" | "stale"
        ) || !self
            .observed_at
            .as_deref()
            .map_or(self.coverage == "unknown", timestamp)
            || self.pbis.len() > 2000
        {
            return Err(Invalid("invalid_catalog"));
        }
        let mut seen = HashSet::new();
        for p in &self.pbis {
            if !text(&p.repository_id, 160)
                || !text(&p.issue_id, 160)
                || !text(&p.source_version, 160)
                || !text(&p.title, 300)
                || !(1..=9_007_199_254_740_991).contains(&p.number)
                || !timestamp(&p.observed_at)
                || !matches!(p.issue_state.as_str(), "open" | "closed")
                || p.project_status.as_deref().is_some_and(|s| !text(s, 160))
                || !seen.insert((&p.repository_id, &p.issue_id))
            {
                return Err(Invalid("invalid_catalog"));
            }
        }
        Ok(())
    }
}

impl Catalog {
    pub fn replace(self, op: &Operation<Observation>) -> (Receipt, Option<Self>) {
        op.decide(self.revision, || {
            op.change.validate()?;
            Ok(Self {
                revision: self.revision + 1,
                observation: op.change.clone(),
            })
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn empty_partial_catalog_cannot_claim_completeness() {
        let mut observation = Catalog::default().observation;
        assert_eq!(observation.coverage, "unknown");
        observation.coverage = "complete".into();
        assert!(observation.validate().is_err());
        observation.observed_at = Some("2026-12-01T00:00:00Z".into());
        assert!(observation.validate().is_err());
        observation.observed_at = Some("2026-12-01T00:00:00.000Z".into());
        assert!(observation.validate().is_ok());
    }
}
