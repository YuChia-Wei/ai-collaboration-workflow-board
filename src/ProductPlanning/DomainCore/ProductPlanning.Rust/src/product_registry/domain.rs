use serde::{Deserialize, Serialize};
use uuid::Uuid;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Product {
    pub id: Uuid,
    pub name: String,
    pub revision: i32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Action {
    Create,
    Rename,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Rejection {
    ProductAlreadyExists,
    ProductNotFound,
    RevisionConflict,
    InvalidName,
}

pub fn valid_name(name: &str) -> Option<&str> {
    let name = name.trim();
    (!name.is_empty() && name.chars().nth(160).is_none()).then_some(name)
}

pub(super) fn check_target(
    action: Action,
    current: Option<i32>,
    expected: i64,
) -> Result<i32, Rejection> {
    let revision = current.unwrap_or(0);
    match (action, current) {
        (Action::Create, Some(_)) => Err(Rejection::ProductAlreadyExists),
        (Action::Rename, None) => Err(Rejection::ProductNotFound),
        _ if i64::from(revision) != expected => Err(Rejection::RevisionConflict),
        _ => Ok(revision),
    }
}

pub(super) fn advance(revision: i32) -> Result<i32, Rejection> {
    revision.checked_add(1).ok_or(Rejection::RevisionConflict)
}

pub fn decide(
    id: Uuid,
    current: Option<&Product>,
    action: Action,
    expected: i64,
    name: &str,
) -> Result<Product, Rejection> {
    let revision = check_target(action, current.map(|p| p.revision), expected)?;
    Ok(Product {
        id,
        name: valid_name(name).ok_or(Rejection::InvalidName)?.to_owned(),
        revision: advance(revision)?,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn given_product() -> Product {
        Product {
            id: Uuid::from_u128(1),
            name: "早診".into(),
            revision: 1,
        }
    }

    #[test]
    fn name_limit_counts_unicode_scalars_after_trimming() {
        let name = "🦀".repeat(160);
        assert_eq!(valid_name(&format!(" {name}\n")), Some(name.as_str()));
        assert_eq!(valid_name(&(name + "名")), None);
        assert_eq!(valid_name("　 "), None);
    }

    #[test]
    fn stale_rename_preserves_the_winner() {
        let current = given_product();
        let result = decide(current.id, Some(&current), Action::Rename, 0, "晚診");
        assert_eq!(result, Err(Rejection::RevisionConflict));
        assert_eq!(current, given_product());
    }
}
