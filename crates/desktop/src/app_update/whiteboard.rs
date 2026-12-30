//! Collaborative whiteboard tools, hotkeys, undo/redo, and snapshot transitions.

use iced::Task;

use crate::MessengerApp;
use crate::actions::Action;
use crate::types::{ActiveModal, CallSidePanel, NavSection, Screen};

impl MessengerApp {
    #[expect(
        clippy::too_many_lines,
        reason = "domain action dispatcher for call whiteboard"
    )]
    pub(super) fn try_update_whiteboard(&mut self, action: Action) -> super::Dispatch {
        let task = match action {
            Action::BoardHotkey(key) => {
                let next_action = match &self.screen {
                    Screen::Workspace(ws) => {
                        let typing_selected_text = matches!(
                            ws.board.selected_element().map(|e| &e.kind),
                            Some(messenger_protocol::call::BoardElementKind::Text { .. })
                        );
                        let call_chat_open = ws
                            .active_call
                            .as_ref()
                            .is_some_and(|c| c.side_panel == CallSidePanel::Chat);
                        if ws.section != NavSection::Call
                            || !ws.board.open
                            || ws.board.pending_text_pos.is_some()
                            || typing_selected_text
                            || call_chat_open
                            || !matches!(ws.modal, ActiveModal::None)
                            || ws.picker.is_some()
                        {
                            return super::Dispatch::Handled(Task::none());
                        }
                        if key == "DEL" {
                            ws.board
                                .selected_id
                                .is_some()
                                .then_some(Action::BoardDeleteSelected)
                        } else {
                            crate::whiteboard::BoardTool::from_key_char(&key)
                                .map(Action::BoardSetTool)
                        }
                    }
                    _ => None,
                };
                next_action.map_or_else(Task::none, |act| self.update(act))
            }
            Action::BoardSelectElement(id) => {
                if let Screen::Workspace(ws) = &mut self.screen {
                    ws.board.selected_id = id;
                }
                Task::none()
            }
            Action::BoardSetColor(color) => {
                let sync = match &mut self.screen {
                    Screen::Workspace(ws) => {
                        ws.board.color.clone_from(&color);
                        let call_id = ws.active_call.as_ref().map(|c| c.call_id);
                        let sel_id = ws.board.selected_id;
                        if let (Some(cid), Some(eid)) = (call_id, sel_id) {
                            ws.board.push_undo_snapshot();
                            if let Some(el) = ws.board.elements.iter_mut().find(|e| e.id == eid) {
                                el.color = color;
                                el.version = el.version.saturating_add(1);
                                Some((
                                    cid,
                                    messenger_protocol::call::BoardOpDto::Upsert {
                                        element: el.clone(),
                                    },
                                ))
                            } else {
                                None
                            }
                        } else {
                            None
                        }
                    }
                    _ => None,
                };
                sync.map_or_else(Task::none, |(cid, op)| {
                    self.send_call_board_op_task(cid, op)
                })
            }
            Action::BoardSetFillColor(fill_color) => {
                let sync = match &mut self.screen {
                    Screen::Workspace(ws) => {
                        ws.board.fill_color.clone_from(&fill_color);
                        let call_id = ws.active_call.as_ref().map(|c| c.call_id);
                        let sel_id = ws.board.selected_id;
                        if let (Some(cid), Some(eid)) = (call_id, sel_id) {
                            ws.board.push_undo_snapshot();
                            if let Some(el) = ws.board.elements.iter_mut().find(|e| e.id == eid) {
                                el.fill_color.clone_from(&fill_color);
                                match &mut el.kind {
                                    messenger_protocol::call::BoardElementKind::Rect {
                                        filled,
                                        ..
                                    }
                                    | messenger_protocol::call::BoardElementKind::Ellipse {
                                        filled,
                                        ..
                                    } => {
                                        *filled = fill_color.is_some();
                                    }
                                    _ => {}
                                }
                                el.version = el.version.saturating_add(1);
                                Some((
                                    cid,
                                    messenger_protocol::call::BoardOpDto::Upsert {
                                        element: el.clone(),
                                    },
                                ))
                            } else {
                                None
                            }
                        } else {
                            None
                        }
                    }
                    _ => None,
                };
                sync.map_or_else(Task::none, |(cid, op)| {
                    self.send_call_board_op_task(cid, op)
                })
            }
            Action::BoardPatchProp(patch) => {
                use crate::whiteboard::BoardPropPatch;
                let sync = match &mut self.screen {
                    Screen::Workspace(ws) => {
                        match patch {
                            BoardPropPatch::StrokeWidth(w) => ws.board.stroke_width = f32::from(w),
                            BoardPropPatch::StrokeStyle(s) => ws.board.stroke_style = s,
                            BoardPropPatch::Roughness(r) => ws.board.roughness = r.min(2),
                            BoardPropPatch::Rounded(rd) => ws.board.rounded = rd,
                            BoardPropPatch::Opacity(op) => {
                                ws.board.opacity = (f32::from(op) / 100.0).clamp(0.1, 1.0);
                            }
                            BoardPropPatch::FontSize(_) => {}
                        }
                        let call_id = ws.active_call.as_ref().map(|c| c.call_id);
                        let sel_id = ws.board.selected_id;
                        if let (Some(cid), Some(eid)) = (call_id, sel_id) {
                            ws.board.push_undo_snapshot();
                            if let Some(el) = ws.board.elements.iter_mut().find(|e| e.id == eid) {
                                match patch {
                                    BoardPropPatch::StrokeWidth(w) => {
                                        el.stroke_width = f32::from(w);
                                    }
                                    BoardPropPatch::StrokeStyle(s) => el.stroke_style = s,
                                    BoardPropPatch::Roughness(r) => el.roughness = r.min(2),
                                    BoardPropPatch::Rounded(rd) => el.rounded = rd,
                                    BoardPropPatch::Opacity(op) => {
                                        el.opacity = (f32::from(op) / 100.0).clamp(0.1, 1.0);
                                    }
                                    BoardPropPatch::FontSize(sz) => {
                                        if let messenger_protocol::call::BoardElementKind::Text {
                                            font_size,
                                            ..
                                        } = &mut el.kind
                                        {
                                            *font_size = f32::from(sz).clamp(8.0, 96.0);
                                        }
                                    }
                                }
                                el.version = el.version.saturating_add(1);
                                Some((
                                    cid,
                                    messenger_protocol::call::BoardOpDto::Upsert {
                                        element: el.clone(),
                                    },
                                ))
                            } else {
                                None
                            }
                        } else {
                            None
                        }
                    }
                    _ => None,
                };
                sync.map_or_else(Task::none, |(cid, op)| {
                    self.send_call_board_op_task(cid, op)
                })
            }
            Action::BoardSelectedTextChanged(val) => {
                let sync = match &mut self.screen {
                    Screen::Workspace(ws) => {
                        let call_id = ws.active_call.as_ref().map(|c| c.call_id);
                        let sel_id = ws.board.selected_id;
                        if let (Some(cid), Some(eid)) = (call_id, sel_id)
                            && let Some(el) = ws.board.elements.iter_mut().find(|e| e.id == eid)
                            && let messenger_protocol::call::BoardElementKind::Text {
                                text: body,
                                ..
                            } = &mut el.kind
                        {
                            body.clone_from(&val);
                            if val.trim().is_empty() {
                                None
                            } else {
                                el.version = el.version.saturating_add(1);
                                Some((
                                    cid,
                                    messenger_protocol::call::BoardOpDto::Upsert {
                                        element: el.clone(),
                                    },
                                ))
                            }
                        } else {
                            None
                        }
                    }
                    _ => None,
                };
                sync.map_or_else(Task::none, |(cid, op)| {
                    self.send_call_board_op_task(cid, op)
                })
            }
            Action::BoardMoveLayer(dir) => {
                use crate::whiteboard::LayerMove;
                let sync = match &mut self.screen {
                    Screen::Workspace(ws) => {
                        let Some(call_id) = ws.active_call.as_ref().map(|c| c.call_id) else {
                            return super::Dispatch::Handled(Task::none());
                        };
                        let Some(eid) = ws.board.selected_id else {
                            return super::Dispatch::Handled(Task::none());
                        };
                        let min_z = ws
                            .board
                            .elements
                            .iter()
                            .map(|e| e.z_index)
                            .min()
                            .unwrap_or(0);
                        let max_z = ws
                            .board
                            .elements
                            .iter()
                            .map(|e| e.z_index)
                            .max()
                            .unwrap_or(0);
                        ws.board.push_undo_snapshot();
                        let updated =
                            if let Some(el) = ws.board.elements.iter_mut().find(|e| e.id == eid) {
                                el.z_index = match dir {
                                    LayerMove::Back => min_z.saturating_sub(1),
                                    LayerMove::Backward => el.z_index.saturating_sub(1),
                                    LayerMove::Forward => el.z_index.saturating_add(1),
                                    LayerMove::Front => max_z.saturating_add(1),
                                };
                                el.version = el.version.saturating_add(1);
                                Some(messenger_protocol::call::BoardOpDto::Upsert {
                                    element: el.clone(),
                                })
                            } else {
                                None
                            };
                        ws.board.elements.sort_by_key(|el| (el.z_index, el.id));
                        updated.map(|op| (call_id, op))
                    }
                    _ => None,
                };
                sync.map_or_else(Task::none, |(cid, op)| {
                    self.send_call_board_op_task(cid, op)
                })
            }
            Action::BoardDuplicateSelected => {
                let sync = match &mut self.screen {
                    Screen::Workspace(ws) => {
                        let Some(call_id) = ws.active_call.as_ref().map(|c| c.call_id) else {
                            return super::Dispatch::Handled(Task::none());
                        };
                        let Some(mut copy) = ws.board.selected_element().cloned() else {
                            return super::Dispatch::Handled(Task::none());
                        };
                        copy.id = uuid::Uuid::new_v4();
                        copy.author_id = ws.user.id;
                        copy.version = 1;
                        copy.z_index = ws.board.next_z_index();
                        crate::whiteboard::translate_element(&mut copy, 22.0, 22.0);
                        let op = messenger_protocol::call::BoardOpDto::Upsert {
                            element: copy.clone(),
                        };
                        ws.board.push_undo_snapshot();
                        ws.board.selected_id = Some(copy.id);
                        ws.board.apply_op_local(&op);
                        Some((call_id, op))
                    }
                    _ => None,
                };
                sync.map_or_else(Task::none, |(cid, op)| {
                    self.send_call_board_op_task(cid, op)
                })
            }
            Action::BoardDeleteSelected => {
                let sync = match &mut self.screen {
                    Screen::Workspace(ws) => {
                        let Some(call_id) = ws.active_call.as_ref().map(|c| c.call_id) else {
                            return super::Dispatch::Handled(Task::none());
                        };
                        let Some(eid) = ws.board.selected_id.take() else {
                            return super::Dispatch::Handled(Task::none());
                        };
                        let op = messenger_protocol::call::BoardOpDto::Delete { element_id: eid };
                        ws.board.push_undo_snapshot();
                        ws.board.apply_op_local(&op);
                        Some((call_id, op))
                    }
                    _ => None,
                };
                sync.map_or_else(Task::none, |(cid, op)| {
                    self.send_call_board_op_task(cid, op)
                })
            }
            Action::BoardViewportChanged { pan_x, pan_y, zoom } => {
                if let Screen::Workspace(ws) = &mut self.screen {
                    ws.board.pan_x = pan_x;
                    ws.board.pan_y = pan_y;
                    ws.board.zoom = zoom.clamp(0.25, 4.0);
                }
                Task::none()
            }
            Action::BoardZoomStep(delta) => {
                if let Screen::Workspace(ws) = &mut self.screen {
                    ws.board.zoom = (ws.board.zoom + delta).clamp(0.25, 4.0);
                }
                Task::none()
            }
            Action::BoardResetView => {
                if let Screen::Workspace(ws) = &mut self.screen {
                    ws.board.pan_x = 0.0;
                    ws.board.pan_y = 0.0;
                    ws.board.zoom = 1.0;
                }
                Task::none()
            }
            Action::BoardTextAnchor(pt) => {
                if let Screen::Workspace(ws) = &mut self.screen {
                    ws.board.pending_text_pos = Some(pt);
                    ws.board.pending_text_input.clear();
                }
                Task::none()
            }
            Action::BoardTextInputChanged(val) => {
                if let Screen::Workspace(ws) = &mut self.screen {
                    ws.board.pending_text_input = val;
                }
                Task::none()
            }
            Action::BoardCancelText => {
                if let Screen::Workspace(ws) = &mut self.screen {
                    ws.board.pending_text_pos = None;
                    ws.board.pending_text_input.clear();
                }
                Task::none()
            }
            Action::BoardCommitText => {
                let commit = match &mut self.screen {
                    Screen::Workspace(ws) => {
                        let Some(call_id) = ws.active_call.as_ref().map(|c| c.call_id) else {
                            return super::Dispatch::Handled(Task::none());
                        };
                        let Some(pos) = ws.board.pending_text_pos.take() else {
                            return super::Dispatch::Handled(Task::none());
                        };
                        let body = ws.board.pending_text_input.trim().to_owned();
                        ws.board.pending_text_input.clear();
                        if body.is_empty() {
                            return super::Dispatch::Handled(Task::none());
                        }
                        let op = messenger_protocol::call::BoardOpDto::Upsert {
                            element: messenger_protocol::call::BoardElementDto {
                                id: uuid::Uuid::new_v4(),
                                author_id: ws.user.id,
                                version: 1,
                                color: ws.board.color.clone(),
                                stroke_width: ws.board.stroke_width,
                                fill_color: None,
                                stroke_style: ws.board.stroke_style,
                                roughness: ws.board.roughness,
                                rounded: ws.board.rounded,
                                opacity: ws.board.opacity,
                                z_index: ws.board.next_z_index(),
                                kind: messenger_protocol::call::BoardElementKind::Text {
                                    x: pos.x,
                                    y: pos.y,
                                    text: body,
                                    font_size: 18.0,
                                },
                            },
                        };
                        ws.board.push_undo_snapshot();
                        ws.board.apply_op_local(&op);
                        Some((call_id, op))
                    }
                    _ => None,
                };
                commit.map_or_else(Task::none, |(cid, op)| {
                    self.send_call_board_op_task(cid, op)
                })
            }
            Action::BoardCursorMoved(pt) => {
                let send = match &mut self.screen {
                    Screen::Workspace(ws) if ws.board.open => {
                        let now = std::time::Instant::now();
                        ws.board.prune_stale_cursors(now);
                        if let Some(call) = &ws.active_call
                            && ws.board.should_send_cursor(now)
                        {
                            Some((call.call_id, pt.x, pt.y))
                        } else {
                            None
                        }
                    }
                    _ => None,
                };
                if let Some((call_id, x, y)) = send
                    && let Some(tx) = &self.ws_outbound
                {
                    let _ = tx.try_send(messenger_protocol::ws::ClientEvent::CallBoardCursor {
                        call_id,
                        x,
                        y,
                    });
                }
                Task::none()
            }
            Action::BoardOpSyncFailed(err) => self.show_toast(err),
            Action::BoardCommitOp(op) => {
                let target = match &mut self.screen {
                    Screen::Workspace(ws) => {
                        let Some(call_id) = ws.active_call.as_ref().map(|c| c.call_id) else {
                            return super::Dispatch::Handled(Task::none());
                        };
                        ws.board.push_undo_snapshot();
                        ws.board.apply_op_local(&op);
                        Some((call_id, op))
                    }
                    _ => None,
                };
                target.map_or_else(Task::none, |(cid, op)| {
                    self.send_call_board_op_task(cid, op)
                })
            }
            Action::BoardUndo => {
                let sync = match &mut self.screen {
                    Screen::Workspace(ws) if ws.board.open => {
                        let Some(call_id) = ws.active_call.as_ref().map(|c| c.call_id) else {
                            return super::Dispatch::Handled(Task::none());
                        };
                        let Some(prev) = ws.board.undo_stack.pop() else {
                            return super::Dispatch::Handled(Task::none());
                        };
                        let ops =
                            crate::whiteboard::WhiteboardState::diff_ops(&ws.board.elements, &prev);
                        ws.board.redo_stack.push(ws.board.elements.clone());
                        ws.board.elements = prev;
                        Some((call_id, ops))
                    }
                    _ => None,
                };
                match sync {
                    Some((cid, ops)) => Task::batch(
                        ops.into_iter()
                            .map(|op| self.send_call_board_op_task(cid, op)),
                    ),
                    None => Task::none(),
                }
            }
            Action::BoardRedo => {
                let sync = match &mut self.screen {
                    Screen::Workspace(ws) if ws.board.open => {
                        let Some(call_id) = ws.active_call.as_ref().map(|c| c.call_id) else {
                            return super::Dispatch::Handled(Task::none());
                        };
                        let Some(next) = ws.board.redo_stack.pop() else {
                            return super::Dispatch::Handled(Task::none());
                        };
                        let ops =
                            crate::whiteboard::WhiteboardState::diff_ops(&ws.board.elements, &next);
                        ws.board.undo_stack.push(ws.board.elements.clone());
                        ws.board.elements = next;
                        Some((call_id, ops))
                    }
                    _ => None,
                };
                match sync {
                    Some((cid, ops)) => Task::batch(
                        ops.into_iter()
                            .map(|op| self.send_call_board_op_task(cid, op)),
                    ),
                    None => Task::none(),
                }
            }
            Action::BoardClear => {
                let target = match &mut self.screen {
                    Screen::Workspace(ws) => {
                        let Some(call_id) = ws.active_call.as_ref().map(|c| c.call_id) else {
                            return super::Dispatch::Handled(Task::none());
                        };
                        if ws.board.elements.is_empty() {
                            return super::Dispatch::Handled(Task::none());
                        }
                        ws.board.push_undo_snapshot();
                        ws.board.elements.clear();
                        ws.board.selected_id = None;
                        Some(call_id)
                    }
                    _ => None,
                };
                target.map_or_else(Task::none, |cid| {
                    self.send_call_board_op_task(cid, messenger_protocol::call::BoardOpDto::Clear)
                })
            }
            Action::BoardExportSvg => {
                let is_light = self.palette().is_light;
                let elements = match &self.screen {
                    Screen::Workspace(ws) => ws.board.elements.clone(),
                    _ => return super::Dispatch::Handled(Task::none()),
                };
                Self::export_whiteboard_svg_task(elements, is_light)
            }
            Action::BoardExportPng => {
                let is_light = self.palette().is_light;
                let elements = match &self.screen {
                    Screen::Workspace(ws) => ws.board.elements.clone(),
                    _ => return super::Dispatch::Handled(Task::none()),
                };
                Self::export_whiteboard_png_task(elements, is_light)
            }
            Action::BoardSendSnapshotToChat => {
                let is_light = self.palette().is_light;
                let (chat_id, elements) = match &self.screen {
                    Screen::Workspace(ws) => {
                        let Some(cid) = ws.active_call.as_ref().map(|c| c.chat_id) else {
                            return super::Dispatch::Handled(Task::none());
                        };
                        if ws.board.elements.is_empty() {
                            return super::Dispatch::Handled(Task::none());
                        }
                        (cid, ws.board.elements.clone())
                    }
                    _ => return super::Dispatch::Handled(Task::none()),
                };
                self.send_whiteboard_snapshot_task(chat_id, elements, is_light)
            }
            Action::BoardSnapshotSent(res) => match res {
                Ok(()) => self.show_toast("Снимок доски отправлен в чат".to_owned()),
                Err(err) => self.show_toast(format!("Не удалось отправить снимок: {err}")),
            },
            Action::BoardExported(res) => match res {
                Ok(Some(path)) => {
                    let name = path
                        .file_name()
                        .and_then(|n| n.to_str())
                        .unwrap_or("whiteboard.svg");
                    self.show_toast(format!("Доска сохранена: {name}"))
                }
                Ok(None) => Task::none(),
                Err(err) => self.show_toast(format!("Ошибка экспорта SVG: {err}")),
            },
            Action::ToggleDebugAdminRole => {
                let note = match &mut self.screen {
                    Screen::Workspace(ws) => {
                        let mut next = ws.debug_roles_override.unwrap_or(ws.real_roles);
                        next.is_admin = !next.is_admin;
                        ws.debug_roles_override = Some(next);
                        ws.user.roles = next;
                        if next.is_admin {
                            "Предпросмотр UI: роль Администратор включена"
                        } else {
                            "Предпросмотр UI: роль Администратор выключена"
                        }
                    }
                    _ => return super::Dispatch::Handled(Task::none()),
                };
                self.show_toast(note.to_owned())
            }
            Action::ToggleDebugHeadRole => {
                let note = match &mut self.screen {
                    Screen::Workspace(ws) => {
                        let mut next = ws.debug_roles_override.unwrap_or(ws.real_roles);
                        next.is_department_head = !next.is_department_head;
                        ws.debug_roles_override = Some(next);
                        ws.user.roles = next;
                        if next.is_department_head {
                            "Предпросмотр UI: роль Рук. отдела включена"
                        } else {
                            "Предпросмотр UI: роль Рук. отдела выключена"
                        }
                    }
                    _ => return super::Dispatch::Handled(Task::none()),
                };
                self.show_toast(note.to_owned())
            }
            Action::ResetDebugRoles => {
                if let Screen::Workspace(ws) = &mut self.screen {
                    ws.debug_roles_override = None;
                    ws.user.roles = ws.real_roles;
                }
                self.show_toast("Восстановлены реальные роли с сервера".to_owned())
            }
            other => return super::Dispatch::Pass(other),
        };
        super::Dispatch::Handled(task)
    }
}
