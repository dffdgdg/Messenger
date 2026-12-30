//! Secondary pages and modals matching **`ВнутрьСеть`**: Settings, Profile, My Dept, Admin, Call.

mod admin;
mod call;
mod call_history;
mod departments;
pub mod kanban;
mod modals;
mod picker;
mod profile;
mod settings;

pub use admin::render_admin_page;
pub use call::render_call_page;
pub use call_history::render_call_history_page;
pub use departments::render_departments_page;
pub use modals::render_modal;
pub use picker::render_picker_overlay;
pub use profile::render_profile_page;
pub use settings::render_settings_page;
