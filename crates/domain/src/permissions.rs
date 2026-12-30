//! Authorization and state-transition invariants.
//!
//! Every rule here closes a concrete gap identified in the legacy .NET audit:
//! - Direct chats never accept additional members.
//! - Regular members cannot add or remove other members.
//! - Forwarding requires membership in the source chat.
//! - Polls enforce `closes_at`, deduplication, and `allows_multiple_answers`.
//! - Users may head multiple departments simultaneously.

use std::collections::BTreeSet;

use crate::enums::{ChatRole, ChatType};
use crate::error::{DomainError, DomainResult};
use crate::ids::{DepartmentId, PollOptionId, UserId};

/// Effective actor context attached to every use-case call.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Actor {
    pub user_id: UserId,
    pub is_admin: bool,
    pub headed_department_ids: Vec<DepartmentId>,
}

impl Actor {
    pub fn is_department_head(&self) -> bool {
        !self.headed_department_ids.is_empty()
    }

    pub fn can_manage_department(&self, department_id: DepartmentId) -> bool {
        self.is_admin || self.headed_department_ids.contains(&department_id)
    }
}

pub fn ensure_can_add_member(
    actor: &Actor,
    chat_type: ChatType,
    actor_role: Option<ChatRole>,
) -> DomainResult<()> {
    if chat_type == ChatType::Direct {
        return Err(DomainError::validation(
            "cannot add members to a direct chat",
        ));
    }

    if actor.is_admin {
        return Ok(());
    }

    match actor_role {
        Some(ChatRole::Admin | ChatRole::Owner) => Ok(()),
        Some(ChatRole::Member) => Err(DomainError::forbidden(
            "only chat admins or owners may add members",
        )),
        None => Err(DomainError::forbidden("actor is not a member of this chat")),
    }
}

pub fn ensure_can_remove_member(
    actor: &Actor,
    chat_type: ChatType,
    actor_role: Option<ChatRole>,
    target_id: UserId,
    target_role: ChatRole,
) -> DomainResult<()> {
    if chat_type == ChatType::Direct {
        return Err(DomainError::validation(
            "cannot remove members from a direct chat",
        ));
    }

    // Self-leave is permitted for any member of a non-direct chat.
    if actor.user_id == target_id && actor_role.is_some() {
        return Ok(());
    }

    if actor.is_admin {
        return Ok(());
    }

    let Some(role) = actor_role else {
        return Err(DomainError::forbidden("actor is not a member of this chat"));
    };

    match (role, target_role) {
        (ChatRole::Owner, ChatRole::Admin | ChatRole::Member)
        | (ChatRole::Admin, ChatRole::Member) => Ok(()),
        _ => Err(DomainError::forbidden(
            "insufficient chat role to remove target member",
        )),
    }
}

pub fn ensure_can_forward_from_source(is_member_of_source: bool) -> DomainResult<()> {
    if is_member_of_source {
        Ok(())
    } else {
        Err(DomainError::forbidden(
            "cannot forward a message from a chat you are not a member of",
        ))
    }
}

pub fn ensure_can_edit_message(actor_id: UserId, sender_id: Option<UserId>) -> DomainResult<()> {
    if sender_id == Some(actor_id) {
        Ok(())
    } else {
        Err(DomainError::forbidden(
            "only the message author may edit a message",
        ))
    }
}

pub fn ensure_can_delete_message(
    actor: &Actor,
    actor_role: ChatRole,
    sender_id: Option<UserId>,
) -> DomainResult<()> {
    if sender_id == Some(actor.user_id)
        || actor.is_admin
        || matches!(actor_role, ChatRole::Admin | ChatRole::Owner)
    {
        Ok(())
    } else {
        Err(DomainError::forbidden(
            "insufficient permissions to delete this message",
        ))
    }
}

pub fn ensure_can_pin_message(actor: &Actor, actor_role: ChatRole) -> DomainResult<()> {
    if actor.is_admin || matches!(actor_role, ChatRole::Admin | ChatRole::Owner) {
        Ok(())
    } else {
        Err(DomainError::forbidden(
            "only chat admins or owners may pin or unpin messages",
        ))
    }
}

/// Validates and deduplicates poll votes while preserving deterministic ordering.
pub fn validate_poll_vote(
    is_closed: bool,
    allows_multiple_answers: bool,
    valid_option_ids: &BTreeSet<PollOptionId>,
    selected_option_ids: &[PollOptionId],
) -> DomainResult<Vec<PollOptionId>> {
    if is_closed {
        return Err(DomainError::conflict("poll is already closed"));
    }

    if selected_option_ids.is_empty() {
        return Err(DomainError::validation(
            "at least one poll option must be selected",
        ));
    }

    let mut unique = BTreeSet::new();
    for &option_id in selected_option_ids {
        if !valid_option_ids.contains(&option_id) {
            return Err(DomainError::validation(format!(
                "option {option_id} does not belong to this poll"
            )));
        }
        unique.insert(option_id);
    }

    if !allows_multiple_answers && unique.len() > 1 {
        return Err(DomainError::validation(
            "poll does not allow multiple answers",
        ));
    }

    Ok(unique.into_iter().collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn actor(id: i64, is_admin: bool, headed: &[i64]) -> Actor {
        Actor {
            user_id: UserId(id),
            is_admin,
            headed_department_ids: headed.iter().copied().map(DepartmentId).collect(),
        }
    }

    #[test]
    fn direct_chat_rejects_adding_members_even_for_admin() {
        let admin = actor(1, true, &[]);
        assert!(matches!(
            ensure_can_add_member(&admin, ChatType::Direct, Some(ChatRole::Owner)),
            Err(DomainError::Validation(_))
        ));
    }

    #[test]
    fn regular_member_cannot_add_others_to_group() {
        let member = actor(2, false, &[]);
        assert!(matches!(
            ensure_can_add_member(&member, ChatType::Group, Some(ChatRole::Member)),
            Err(DomainError::Forbidden(_))
        ));
        assert!(ensure_can_add_member(&member, ChatType::Group, Some(ChatRole::Admin)).is_ok());
    }

    #[test]
    fn poll_vote_enforces_single_answer_and_deduplicates() {
        let valid: BTreeSet<_> = [PollOptionId(10), PollOptionId(20)].into_iter().collect();

        let deduped =
            validate_poll_vote(false, false, &valid, &[PollOptionId(10), PollOptionId(10)]);
        assert_eq!(deduped, Ok(vec![PollOptionId(10)]));

        let multi = validate_poll_vote(false, false, &valid, &[PollOptionId(10), PollOptionId(20)]);
        assert!(matches!(multi, Err(DomainError::Validation(_))));

        let closed = validate_poll_vote(true, true, &valid, &[PollOptionId(10)]);
        assert!(matches!(closed, Err(DomainError::Conflict(_))));
    }

    #[test]
    fn head_can_manage_multiple_departments() {
        let head = actor(5, false, &[10, 20]);
        assert!(head.can_manage_department(DepartmentId(10)));
        assert!(head.can_manage_department(DepartmentId(20)));
        assert!(!head.can_manage_department(DepartmentId(30)));
    }
}
