//! Pure department hierarchy invariants (cycle prevention without DB queries).

use std::collections::{BTreeMap, BTreeSet};

use crate::error::{DomainError, DomainResult};
use crate::ids::DepartmentId;

pub const MAX_POLL_OPTIONS: usize = 12;
pub const MIN_POLL_OPTIONS: usize = 2;
pub const MAX_POLL_OPTION_LEN: usize = 200;

/// Rejects assigning `new_parent` to `dept_id` if it would create a cycle (including self-parent).
pub fn ensure_no_department_cycle(
    dept_id: DepartmentId,
    new_parent: Option<DepartmentId>,
    parent_map: &BTreeMap<DepartmentId, Option<DepartmentId>>,
) -> DomainResult<()> {
    let Some(mut cursor) = new_parent else {
        return Ok(());
    };

    let mut visited = BTreeSet::new();
    visited.insert(dept_id);

    while !visited.contains(&cursor) {
        visited.insert(cursor);
        let Some(Some(next)) = parent_map.get(&cursor).copied() else {
            return Ok(());
        };
        cursor = next;
    }

    Err(DomainError::validation(
        "department hierarchy cannot contain cycles",
    ))
}

pub fn validate_poll_options(raw_options: &[String]) -> DomainResult<Vec<String>> {
    if raw_options.len() < MIN_POLL_OPTIONS || raw_options.len() > MAX_POLL_OPTIONS {
        return Err(DomainError::validation(format!(
            "poll must have between {MIN_POLL_OPTIONS} and {MAX_POLL_OPTIONS} options"
        )));
    }
    let mut out = Vec::with_capacity(raw_options.len());
    for raw in raw_options {
        let trimmed = raw.trim();
        let len = trimmed.chars().count();
        if len == 0 || len > MAX_POLL_OPTION_LEN {
            return Err(DomainError::validation(format!(
                "poll option length must be between 1 and {MAX_POLL_OPTION_LEN}"
            )));
        }
        out.push(trimmed.to_owned());
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_self_and_indirect_cycles() {
        let mut parents = BTreeMap::new();
        parents.insert(DepartmentId(1), None);
        parents.insert(DepartmentId(2), Some(DepartmentId(1)));
        parents.insert(DepartmentId(3), Some(DepartmentId(2)));

        assert!(
            ensure_no_department_cycle(DepartmentId(1), Some(DepartmentId(1)), &parents).is_err()
        );
        assert!(
            ensure_no_department_cycle(DepartmentId(1), Some(DepartmentId(3)), &parents).is_err()
        );
        assert!(
            ensure_no_department_cycle(DepartmentId(3), Some(DepartmentId(1)), &parents).is_ok()
        );
        assert!(ensure_no_department_cycle(DepartmentId(2), None, &parents).is_ok());
    }

    #[test]
    fn validates_poll_option_bounds() {
        assert!(validate_poll_options(&["only-one".to_owned()]).is_err());
        assert!(validate_poll_options(&["  ".to_owned(), "ok".to_owned()]).is_err());
        assert_eq!(
            validate_poll_options(&[" Yes ".to_owned(), "No".to_owned()]),
            Ok(vec!["Yes".to_owned(), "No".to_owned()])
        );
    }
}
