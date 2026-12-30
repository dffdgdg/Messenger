-- Derive global admin privileges from membership in a designated admin department.
-- When at least one department has is_admin_department = true, membership in it
-- is the single source of truth for users' effective admin role.

ALTER TABLE departments
    ADD COLUMN IF NOT EXISTS is_admin_department BOOLEAN NOT NULL DEFAULT false;

UPDATE departments
SET is_admin_department = true
WHERE name = 'Дирекция';

UPDATE users u
SET is_admin = COALESCE(
    (SELECT d.is_admin_department FROM departments d WHERE d.id = u.department_id),
    false
)
WHERE EXISTS (SELECT 1 FROM departments ad WHERE ad.is_admin_department = true);
