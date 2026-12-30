-- Per-department Kanban board cards with ordered columns and optional due date / labels.

CREATE TABLE IF NOT EXISTS kanban_cards (
    id            BIGINT GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    department_id BIGINT NOT NULL REFERENCES departments(id) ON DELETE CASCADE,
    title         VARCHAR(120) NOT NULL CHECK (length(btrim(title)) > 0),
    description   TEXT NOT NULL DEFAULT '',
    column_key    TEXT NOT NULL CHECK (column_key IN ('todo', 'in_progress', 'review', 'done')),
    priority      TEXT NOT NULL DEFAULT 'medium' CHECK (priority IN ('low', 'medium', 'high', 'urgent')),
    position      INT NOT NULL DEFAULT 0,
    assignee_id   BIGINT REFERENCES users(id) ON DELETE SET NULL,
    created_by_id BIGINT REFERENCES users(id) ON DELETE SET NULL,
    due_date      DATE,
    labels        TEXT[] NOT NULL DEFAULT '{}',
    created_at    TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at    TIMESTAMPTZ NOT NULL DEFAULT now()
);

CREATE INDEX IF NOT EXISTS idx_kanban_cards_dept_col_pos
    ON kanban_cards (department_id, column_key, position, id);

CREATE INDEX IF NOT EXISTS idx_kanban_cards_assignee
    ON kanban_cards (assignee_id)
    WHERE assignee_id IS NOT NULL;
