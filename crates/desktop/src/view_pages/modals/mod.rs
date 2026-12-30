//! Workspace modal router and shared modal field helpers, split by domain.

mod admin_forms;
mod calls_sessions;
mod chat_info;
mod polls;
mod search_date;

use admin_forms::{
    render_add_employee_modal, render_change_password_modal, render_create_dept_modal,
    render_create_group_modal, render_danger_confirm_modal, render_edit_dept_modal,
};
use calls_sessions::{
    render_active_sessions_modal, render_audio_device_picker_modal,
    render_call_audio_settings_modal, render_screen_source_picker_modal,
};
use chat_info::{
    render_manage_folders_modal, render_message_reactions_modal, render_message_readers_modal,
    render_scheduled_messages_modal, render_send_options_modal, render_text_preview_modal,
    render_user_profile_modal,
};
use polls::{render_create_poll_modal, render_poll_results_modal};
use search_date::{render_jump_to_date_modal, render_search_filters_modal};

use super::picker::{
    render_color_picker_modal, render_edit_employee_modal, render_forward_modal,
    render_reset_password_modal,
};
use iced::widget::{button, column, container, row, space, stack, text, text_input};
use iced::{Alignment, Border, Element, Length, border};

use crate::icons::{self, IconKind};
use crate::style::{self, Palette};
use crate::{Action, ActiveModal, PasswordField, Workspace};

pub fn render_modal<'a>(ws: &'a Workspace, pal: &Palette) -> Element<'a, Action> {
    match &ws.modal {
        ActiveModal::None => space::horizontal().into(),
        ActiveModal::UserProfile(uid) => render_user_profile_modal(ws, *uid, pal),
        ActiveModal::ConfirmDanger {
            title,
            description,
            expected,
            confirm_label,
            confirm_input,
            ..
        } => render_danger_confirm_modal(
            title,
            description,
            expected,
            confirm_label,
            confirm_input,
            pal,
        ),
        ActiveModal::CreateGroup {
            name,
            selected_member_ids,
        } => render_create_group_modal(ws, name, selected_member_ids, pal),
        ActiveModal::AddEmployee(draft) => render_add_employee_modal(ws, draft, pal),
        ActiveModal::EditEmployee(draft) => render_edit_employee_modal(ws, draft, pal),
        ActiveModal::ColorPicker(draft) => render_color_picker_modal(draft, pal),
        ActiveModal::CreateDepartment(draft) => render_create_dept_modal(ws, draft, pal),
        ActiveModal::EditDepartment {
            dept_id,
            name,
            parent_department_id,
            head_id,
        } => render_edit_dept_modal(ws, *dept_id, name, *parent_department_id, *head_id, pal),
        ActiveModal::ResetPassword {
            user_id,
            label,
            new_password,
            show_password,
        } => render_reset_password_modal(*user_id, label, new_password, *show_password, pal),
        ActiveModal::ChangePassword(draft) => render_change_password_modal(draft, pal),
        ActiveModal::ForwardMessage {
            preview,
            comment,
            search,
            ..
        } => render_forward_modal(ws, preview, comment, search, pal),
        ActiveModal::PollResults { poll_id, question } => {
            render_poll_results_modal(ws, *poll_id, question, pal)
        }
        ActiveModal::MessageReactions(message_id) => {
            render_message_reactions_modal(ws, *message_id, pal)
        }
        ActiveModal::MessageReaders(message_id) => {
            render_message_readers_modal(ws, *message_id, pal)
        }
        ActiveModal::ActiveSessions => render_active_sessions_modal(ws, pal),
        ActiveModal::TextPreview {
            file_name,
            download_url,
            content,
            loading,
            error,
            truncated,
        } => render_text_preview_modal(
            ws,
            file_name,
            download_url,
            content,
            *loading,
            error.as_deref(),
            *truncated,
            pal,
        ),
        ActiveModal::CreatePoll => render_create_poll_modal(ws, pal),
        ActiveModal::AudioDevicePicker { is_input } => {
            render_audio_device_picker_modal(ws, *is_input, pal)
        }
        ActiveModal::CallAudioSettings => render_call_audio_settings_modal(ws, pal),
        ActiveModal::ScreenSourcePicker => render_screen_source_picker_modal(ws, pal),
        ActiveModal::SearchFilters => render_search_filters_modal(ws, pal),
        ActiveModal::JumpToDate { year, month } => {
            render_jump_to_date_modal(ws, *year, *month, pal)
        }
        ActiveModal::ManageFolders => render_manage_folders_modal(ws, pal),
        ActiveModal::SendOptions {
            date_time_input,
            is_silent,
            error,
        } => render_send_options_modal(ws, date_time_input, *is_silent, error.as_deref(), pal),
        ActiveModal::ScheduledMessages => render_scheduled_messages_modal(ws, pal),
        ActiveModal::KanbanCard(draft) => super::kanban::render_kanban_card_modal(ws, draft, pal),
        ActiveModal::KanbanSettings(draft) => {
            super::kanban::render_kanban_settings_modal(ws, draft, pal)
        }
    }
}

pub(super) fn profile_quick_tile<'a>(
    pal: &Palette,
    kind: IconKind,
    label: &'static str,
    action: Option<Action>,
) -> Element<'a, Action> {
    let enabled = action.is_some();
    let fg = if enabled {
        pal.text_primary
    } else {
        pal.text_muted
    };
    let bg = pal.surface_alt;
    let hover = pal.surface_hover;
    let bcol = pal.border;
    button(
        column![
            icons::icon(
                kind,
                17.0,
                if enabled {
                    pal.brand_text
                } else {
                    pal.text_muted
                }
            ),
            text(label).size(11).font(style::font_medium()).color(fg),
        ]
        .spacing(4)
        .width(Length::Fill)
        .align_x(Alignment::Center),
    )
    .width(Length::Fill)
    .padding([9, 4])
    .style(move |_, status| button::Style {
        background: Some(
            if enabled && matches!(status, button::Status::Hovered) {
                hover
            } else {
                bg
            }
            .into(),
        ),
        border: Border {
            radius: border::Radius::from(10.0),
            width: 1.0,
            color: bcol,
        },
        ..Default::default()
    })
    .on_press_maybe(action)
    .into()
}

pub(super) fn selector_field<'a>(
    pal: &Palette,
    value_label: String,
    is_placeholder: bool,
    on_press: Action,
) -> Element<'a, Action> {
    let p_sel = *pal;
    let fg = if is_placeholder {
        pal.text_muted
    } else {
        pal.text_primary
    };
    button(
        row![
            container(
                text(value_label)
                    .size(12)
                    .font(if is_placeholder {
                        style::APP_FONT
                    } else {
                        style::font_medium()
                    })
                    .wrapping(text::Wrapping::None)
                    .color(fg),
            )
            .width(Length::Fill)
            .clip(true),
            icons::icon(IconKind::ChevronRight, 14.0, pal.text_muted),
        ]
        .spacing(8)
        .width(Length::Fill)
        .align_y(Alignment::Center),
    )
    .width(Length::Fill)
    .padding([9, 12])
    .style(move |_, status| style::selector_field_style(&p_sel, status))
    .on_press(on_press)
    .into()
}

pub(super) fn password_field_with_eye<'a>(
    pal: &Palette,
    placeholder: &'a str,
    value: &'a str,
    visible: bool,
    field: PasswordField,
    on_submit: Action,
) -> Element<'a, Action> {
    let p_in = *pal;
    let p_eye = *pal;
    stack![
        text_input(placeholder, value)
            .secure(!visible)
            .on_input(move |v| Action::ChangePasswordField { field, value: v })
            .on_submit(on_submit)
            .padding(iced::Padding {
                top: 9.0,
                right: 38.0,
                bottom: 9.0,
                left: 12.0,
            })
            .size(13)
            .style(move |_, status| style::search_input_style(&p_in, status)),
        container(
            button(icons::icon(
                if visible {
                    IconKind::EyeOff
                } else {
                    IconKind::Eye
                },
                15.0,
                pal.text_muted,
            ))
            .padding(5)
            .style(move |_, status| style::ghost_button_style(&p_eye, status))
            .on_press(Action::ToggleChangePasswordVisible(field)),
        )
        .width(Length::Fill)
        .height(Length::Fill)
        .padding(iced::Padding {
            top: 0.0,
            right: 4.0,
            bottom: 0.0,
            left: 0.0,
        })
        .align_x(Alignment::End)
        .align_y(Alignment::Center),
    ]
    .into()
}
