use std::collections::{BTreeMap, HashMap};
use std::time::{Duration, Instant};

use messenger_protocol::call::{BoardElementDto, BoardOpDto, BoardPoint, BoardStrokeStyle};
use messenger_protocol::ids::UserId;
use uuid::Uuid;

const MAX_UNDO_STEPS: usize = 40;
pub(super) const MAX_STROKE_POINTS: usize = 900;
pub(super) const CURSOR_TTL: Duration = Duration::from_secs(5);
pub(super) const CURSOR_SEND_INTERVAL: Duration = Duration::from_millis(45);
pub(super) const MIN_ZOOM: f32 = 0.25;
pub(super) const MAX_ZOOM: f32 = 4.0;
pub(super) const HANDLE_RADIUS: f32 = 5.5;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum BoardTool {
    Hand,
    Select,
    Rect,
    Diamond,
    Ellipse,
    Arrow,
    Line,
    Pencil,
    Text,
    Eraser,
}

impl BoardTool {
    pub const ALL: &[Self] = &[
        Self::Hand,
        Self::Select,
        Self::Rect,
        Self::Diamond,
        Self::Ellipse,
        Self::Arrow,
        Self::Line,
        Self::Pencil,
        Self::Text,
        Self::Eraser,
    ];

    pub const fn hotkey(self) -> &'static str {
        match self {
            Self::Hand => "H",
            Self::Select => "V",
            Self::Rect => "R",
            Self::Diamond => "D",
            Self::Ellipse => "O",
            Self::Arrow => "A",
            Self::Line => "L",
            Self::Pencil => "P",
            Self::Text => "T",
            Self::Eraser => "E",
        }
    }

    pub fn from_key_char(ch: &str) -> Option<Self> {
        match ch {
            "h" | "H" | "р" | "Р" => Some(Self::Hand),
            "v" | "V" | "м" | "М" => Some(Self::Select),
            "r" | "R" | "к" | "К" => Some(Self::Rect),
            "d" | "D" | "в" | "В" => Some(Self::Diamond),
            "o" | "O" | "щ" | "Щ" => Some(Self::Ellipse),
            "a" | "A" | "ф" | "Ф" => Some(Self::Arrow),
            "l" | "L" | "д" | "Д" => Some(Self::Line),
            "p" | "P" | "з" | "З" => Some(Self::Pencil),
            "t" | "T" | "е" | "Е" => Some(Self::Text),
            "e" | "E" | "у" | "У" => Some(Self::Eraser),
            _ => None,
        }
    }

    pub const fn has_properties(self) -> bool {
        !matches!(self, Self::Hand | Self::Select | Self::Eraser)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum LayerMove {
    Back,
    Backward,
    Forward,
    Front,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum BoardPropPatch {
    StrokeWidth(u8),
    StrokeStyle(BoardStrokeStyle),
    Roughness(u8),
    Rounded(bool),
    Opacity(u8),
    FontSize(u8),
}

#[derive(Debug, Clone)]
pub(crate) struct WhiteboardState {
    pub open: bool,
    pub loaded_for_call: Option<Uuid>,
    pub elements: Vec<BoardElementDto>,
    pub undo_stack: Vec<Vec<BoardElementDto>>,
    pub redo_stack: Vec<Vec<BoardElementDto>>,
    pub tool: BoardTool,
    pub selected_id: Option<Uuid>,
    pub color: String,
    pub fill_color: Option<String>,
    pub stroke_width: f32,
    pub stroke_style: BoardStrokeStyle,
    pub roughness: u8,
    pub rounded: bool,
    pub opacity: f32,
    pub pan_x: f32,
    pub pan_y: f32,
    pub zoom: f32,
    pub pending_text_pos: Option<BoardPoint>,
    pub pending_text_input: String,
    pub remote_cursors: BTreeMap<UserId, (BoardPoint, Instant)>,
    pub last_cursor_sent: Option<Instant>,
}

impl Default for WhiteboardState {
    fn default() -> Self {
        Self {
            open: false,
            loaded_for_call: None,
            elements: Vec::new(),
            undo_stack: Vec::new(),
            redo_stack: Vec::new(),
            tool: BoardTool::Pencil,
            selected_id: None,
            color: "#2563EB".to_owned(),
            fill_color: None,
            stroke_width: 3.0,
            stroke_style: BoardStrokeStyle::Solid,
            roughness: 1,
            rounded: true,
            opacity: 1.0,
            pan_x: 0.0,
            pan_y: 0.0,
            zoom: 1.0,
            pending_text_pos: None,
            pending_text_input: String::new(),
            remote_cursors: BTreeMap::new(),
            last_cursor_sent: None,
        }
    }
}

impl WhiteboardState {
    pub fn reset_for_no_call(&mut self) {
        self.open = false;
        self.loaded_for_call = None;
        self.elements.clear();
        self.undo_stack.clear();
        self.redo_stack.clear();
        self.selected_id = None;
        self.pending_text_pos = None;
        self.pending_text_input.clear();
        self.remote_cursors.clear();
        self.last_cursor_sent = None;
        self.pan_x = 0.0;
        self.pan_y = 0.0;
        self.zoom = 1.0;
    }

    pub fn selected_element(&self) -> Option<&BoardElementDto> {
        let id = self.selected_id?;
        self.elements.iter().find(|e| e.id == id)
    }

    pub fn show_props_panel(&self) -> bool {
        self.selected_element().is_some() || self.tool.has_properties()
    }

    pub fn next_z_index(&self) -> i32 {
        self.elements
            .iter()
            .map(|e| e.z_index)
            .max()
            .map_or(0, |m| m.saturating_add(1))
    }

    pub fn push_undo_snapshot(&mut self) {
        if self.undo_stack.len() >= MAX_UNDO_STEPS {
            self.undo_stack.remove(0);
        }
        self.undo_stack.push(self.elements.clone());
        self.redo_stack.clear();
    }

    pub fn apply_op_local(&mut self, op: &BoardOpDto) {
        match op {
            BoardOpDto::Clear => {
                self.elements.clear();
                self.selected_id = None;
            }
            BoardOpDto::Delete { element_id } => {
                self.elements.retain(|el| el.id != *element_id);
                if self.selected_id == Some(*element_id) {
                    self.selected_id = None;
                }
            }
            BoardOpDto::Upsert { element } => {
                if let Some(existing) = self.elements.iter_mut().find(|el| el.id == element.id) {
                    if element.version >= existing.version {
                        *existing = element.clone();
                    }
                } else {
                    self.elements.push(element.clone());
                }
                self.elements.sort_by_key(|el| (el.z_index, el.id));
            }
        }
    }

    pub fn should_send_cursor(&mut self, now: Instant) -> bool {
        if self
            .last_cursor_sent
            .is_some_and(|prev| now.duration_since(prev) < CURSOR_SEND_INTERVAL)
        {
            return false;
        }
        self.last_cursor_sent = Some(now);
        true
    }

    pub fn prune_stale_cursors(&mut self, now: Instant) {
        self.remote_cursors
            .retain(|_, (_, ts)| now.duration_since(*ts) <= CURSOR_TTL);
    }

    /// Computes minimal LWW-safe operations converting `from` into `to` for synced undo/redo.
    pub fn diff_ops(from: &[BoardElementDto], to: &[BoardElementDto]) -> Vec<BoardOpDto> {
        let from_map: HashMap<Uuid, &BoardElementDto> = from.iter().map(|e| (e.id, e)).collect();
        let to_map: HashMap<Uuid, &BoardElementDto> = to.iter().map(|e| (e.id, e)).collect();
        let mut ops = Vec::new();
        for old in from {
            if !to_map.contains_key(&old.id) {
                ops.push(BoardOpDto::Delete { element_id: old.id });
            }
        }
        for next in to {
            let changed = match from_map.get(&next.id) {
                Some(old) => !elements_equal_props(old, next),
                None => true,
            };
            if changed {
                let mut bumped = next.clone();
                let prev_ver = from_map.get(&next.id).map_or(0, |o| o.version);
                bumped.version = prev_ver.max(next.version).saturating_add(1);
                ops.push(BoardOpDto::Upsert { element: bumped });
            }
        }
        ops
    }
}

fn elements_equal_props(a: &BoardElementDto, b: &BoardElementDto) -> bool {
    a.kind == b.kind
        && a.color == b.color
        && a.fill_color == b.fill_color
        && a.stroke_style == b.stroke_style
        && a.roughness == b.roughness
        && a.rounded == b.rounded
        && a.z_index == b.z_index
        && (a.stroke_width - b.stroke_width).abs() < f32::EPSILON
        && (a.opacity - b.opacity).abs() < f32::EPSILON
}
