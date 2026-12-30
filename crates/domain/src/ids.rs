use std::fmt;

macro_rules! define_domain_id {
    ($name:ident) => {
        #[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
        pub struct $name(pub i64);

        impl $name {
            pub const fn get(self) -> i64 {
                self.0
            }
        }

        impl fmt::Display for $name {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                self.0.fmt(f)
            }
        }
    };
}

define_domain_id!(UserId);
define_domain_id!(ChatId);
define_domain_id!(MessageId);
define_domain_id!(DepartmentId);
define_domain_id!(PollId);
define_domain_id!(PollOptionId);
define_domain_id!(FileId);
define_domain_id!(KanbanCardId);

/// Canonical ordered user pair for 1:1 direct chats (`user_low < user_high`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct DirectPair {
    user_low: UserId,
    user_high: UserId,
}

impl DirectPair {
    pub fn try_new(a: UserId, b: UserId) -> Option<Self> {
        match a.cmp(&b) {
            std::cmp::Ordering::Less => Some(Self {
                user_low: a,
                user_high: b,
            }),
            std::cmp::Ordering::Greater => Some(Self {
                user_low: b,
                user_high: a,
            }),
            std::cmp::Ordering::Equal => None,
        }
    }

    pub const fn low(self) -> UserId {
        self.user_low
    }

    pub const fn high(self) -> UserId {
        self.user_high
    }
}
