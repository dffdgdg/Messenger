-- Enrich admin_audit_logs with optional department_id and filter indexes for fast
-- lookups by department, actor, and action.

ALTER TABLE admin_audit_logs
    ADD COLUMN IF NOT EXISTS department_id BIGINT REFERENCES departments(id) ON DELETE SET NULL;

CREATE INDEX IF NOT EXISTS idx_admin_audit_logs_department
    ON admin_audit_logs (department_id, id DESC)
    WHERE department_id IS NOT NULL;

CREATE INDEX IF NOT EXISTS idx_admin_audit_logs_actor
    ON admin_audit_logs (actor_id, id DESC)
    WHERE actor_id IS NOT NULL;

CREATE INDEX IF NOT EXISTS idx_admin_audit_logs_action
    ON admin_audit_logs (action, id DESC);
