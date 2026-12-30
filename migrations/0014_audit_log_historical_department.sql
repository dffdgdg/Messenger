-- Preserve historical department_id on admin_audit_logs across department deletions
-- (including `department.delete` rows themselves).
DO $$
DECLARE
    fk_name text;
BEGIN
    SELECT c.conname INTO fk_name
    FROM pg_constraint c
    JOIN pg_class t ON t.oid = c.conrelid
    JOIN pg_attribute a ON a.attrelid = t.oid AND a.attnum = ANY (c.conkey)
    WHERE t.relname = 'admin_audit_logs'
      AND c.contype = 'f'
      AND a.attname = 'department_id'
    LIMIT 1;
    IF fk_name IS NOT NULL THEN
        EXECUTE format('ALTER TABLE admin_audit_logs DROP CONSTRAINT %I', fk_name);
    END IF;
END $$;
