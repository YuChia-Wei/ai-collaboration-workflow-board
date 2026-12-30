pub mod sprints;

use board_operations::{Decision, Operation, Receipt, Rejection::Invalid, text, timestamp};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct ObservedPbi<Text = String> {
    pub repository_id: Text,
    pub issue_id: Text,
    pub number: i64,
    pub title: Text,
    pub source_version: Text,
    pub observed_at: Text,
    pub issue_state: Text,
    #[serde(deserialize_with = "Deserialize::deserialize")]
    pub project_status: Option<Text>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Observation<Row = ObservedPbi> {
    pub coverage: String,
    #[serde(deserialize_with = "Deserialize::deserialize")]
    pub observed_at: Option<String>,
    pub pbis: Vec<Row>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(from = "CatalogFields")]
pub struct Catalog {
    pub revision: i32,
    #[serde(flatten)]
    pub observation: Observation,
}
// Decode the flattened snapshot directly. Collecting a generic map for
// serde(flatten) would first copy every field of up to 2,000 observations.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct CatalogFields<Text = String> {
    revision: i32,
    coverage: String,
    #[serde(deserialize_with = "Deserialize::deserialize")]
    observed_at: Option<String>,
    pbis: Vec<ObservedPbi<Text>>,
}

impl From<CatalogFields> for Catalog {
    fn from(fields: CatalogFields) -> Self {
        Self {
            revision: fields.revision,
            observation: Observation {
                coverage: fields.coverage,
                observed_at: fields.observed_at,
                pbis: fields.pbis,
            },
        }
    }
}

// The home page needs the observation status but not the contents of
// every card. Deserializing the same row type keeps required fields,
// optional strings, duplicate-field checks and number types identical.
#[derive(Serialize, Deserialize)]
#[serde(from = "CatalogFields<CheckedText>")]
pub struct CatalogStatus {
    revision: i32,
    coverage: String,
    observed_at: Option<String>,
}

struct CheckedText;
impl<'de> Deserialize<'de> for CheckedText {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        struct Check;
        impl serde::de::Visitor<'_> for Check {
            type Value = CheckedText;
            fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                f.write_str("a string")
            }

            fn visit_str<E: serde::de::Error>(self, _: &str) -> Result<Self::Value, E> {
                Ok(CheckedText)
            }
        }
        d.deserialize_str(Check)
    }
}

impl From<CatalogFields<CheckedText>> for CatalogStatus {
    fn from(fields: CatalogFields<CheckedText>) -> Self {
        Self {
            revision: fields.revision,
            coverage: fields.coverage,
            observed_at: fields.observed_at,
        }
    }
}

impl<Text> Default for CatalogFields<Text> {
    fn default() -> Self {
        Self {
            revision: 0,
            coverage: "unknown".into(),
            observed_at: None,
            pbis: vec![],
        }
    }
}

impl Default for Catalog {
    fn default() -> Self {
        CatalogFields::default().into()
    }
}

impl Default for CatalogStatus {
    fn default() -> Self {
        CatalogFields::default().into()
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

/// Preserve absent rows for receipt matching, but never publish them.
pub type ObservationInput = Observation<Option<ObservedPbi>>;

impl From<Observation> for ObservationInput {
    fn from(observation: Observation) -> Self {
        Self {
            coverage: observation.coverage,
            observed_at: observation.observed_at,
            pbis: observation.pbis.into_iter().map(Some).collect(),
        }
    }
}

impl Catalog {
    pub fn replace(self, op: &Operation<ObservationInput>) -> (Receipt, Option<Self>) {
        op.decide(self.revision, || {
            let observation = Observation {
                coverage: op.change.coverage.clone(),
                observed_at: op.change.observed_at.clone(),
                pbis: op
                    .change
                    .pbis
                    .iter()
                    .cloned()
                    .collect::<Option<_>>()
                    .ok_or(Invalid("invalid_catalog"))?,
            };
            observation.validate()?;
            Ok(Self {
                revision: self.revision + 1,
                observation,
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
