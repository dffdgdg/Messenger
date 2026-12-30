-- Kanban v2: board policies & WIP limits, archival, message link, checklists, and comments.

ALTER TABLE kanban_cards
    ADD COLUMN IF NOT EXISTS is_archived BOOLEAN NOT NULL DEFAULT false,
    ADD COLUMN IF NOT EXISTS archived_at TIMESTAMPTZ,
    ADD COLUMN IF NOT EXISTS source_message_id BIGINT REFERENCES messages(id) ON DELETE SET NULL;

CREATE INDEX IF NOT EXISTS idx_kanban_cards_dept_archived
    ON kanban_cards (department_id, is_archived, column_key, position, id);

CREATE TABLE IF NOT EXISTS kanban_board_settings (
    department_id               BIGINT PRIMARY KEY REFERENCES departments(id) ON DELETE CASCADE,
    wip_todo                    INT CHECK (wip_todo IS NULL OR (wip_todo >= 1 AND wip_todo <= 100)),
    wip_in_progress             INT CHECK (wip_in_progress IS NULL OR (wip_in_progress >= 1 AND wip_in_progress <= 100)),
    wip_review                  INT CHECK (wip_review IS NULL OR (wip_review >= 1 AND wip_review <= 100)),
    wip_done                    INT CHECK (wip_done IS NULL OR (wip_done >= 1 AND wip_done <= 100)),
    allow_members_create        BOOLEAN NOT NULL DEFAULT true,
    allow_members_edit_others   BOOLEAN NOT NULL DEFAULT true,
    allow_members_move_to_done  BOOLEAN NOT NULL DEFAULT true,
    allow_members_delete_own    BOOLEAN NOT NULL DEFAULT true,
    require_due_date            BOOLEAN NOT NULL DEFAULT false,
    updated_at                  TIMESTAMPTZ NOT NULL DEFAULT now()
);

CREATE TABLE IF NOT EXISTS kanban_checklist_items (
    id         BIGINT GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    card_id    BIGINT NOT NULL REFERENCES kanban_cards(id) ON DELETE CASCADE,
    text       VARCHAR(200) NOT NULL CHECK (length(btrim(text)) > 0),
    is_done    BOOLEAN NOT NULL DEFAULT false,
    position   INT NOT NULL DEFAULT 0,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now()
);

CREATE INDEX IF NOT EXISTS idx_kanban_checklist_card
    ON kanban_checklist_items (card_id, position, id);

CREATE TABLE IF NOT EXISTS kanban_comments (
    id         BIGINT GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    card_id    BIGINT NOT NULL REFERENCES kanban_cards(id) ON DELETE CASCADE,
    author_id  BIGINT REFERENCES users(id) ON DELETE SET NULL,
    body       TEXT NOT NULL CHECK (length(btrim(body)) > 0),
    created_at TIMESTAMPTZ NOT NULL DEFAULT now()
);

CREATE INDEX IF NOT EXISTS idx_kanban_comments_card
    ON kanban_comments (card_id, created_at, id);
