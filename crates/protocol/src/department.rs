use serde::{Deserialize, Deserializer, Serialize};

use crate::ids::{DepartmentId, UserId};

#[expect(
    clippy::option_option,
    reason = "tri-state PATCH distinguishes omitted field from explicit JSON null"
)]
fn deserialize_double_option<'de, T, D>(deserializer: D) -> Result<Option<Option<T>>, D::Error>
where
    T: Deserialize<'de>,
    D: Deserializer<'de>,
{
    Option::<T>::deserialize(deserializer).map(Some)
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DepartmentDto {
    pub id: DepartmentId,
    pub name: String,
    pub parent_department_id: Option<DepartmentId>,
    pub chat_id: Option<crate::ids::ChatId>,
    pub head_id: Option<UserId>,
    #[serde(default)]
    pub is_admin_department: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CreateDepartmentRequest {
    pub name: String,
    pub parent_department_id: Option<DepartmentId>,
    pub head_id: Option<UserId>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UpdateDepartmentRequest {
    pub name: Option<String>,
    #[serde(default, deserialize_with = "deserialize_double_option")]
    pub parent_department_id: Option<Option<DepartmentId>>,
    #[serde(default, deserialize_with = "deserialize_double_option")]
    pub head_id: Option<Option<UserId>>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AssignDepartmentMemberRequest {
    pub user_id: UserId,
}
