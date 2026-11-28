-- =============================================================================
-- Relationship helpers
-- The blocked user must not see the block row (privacy), but the server still
-- needs to reject friend requests/DMs from the blocked side.
-- =============================================================================

CREATE OR REPLACE FUNCTION app.is_blocked_by(blocker uuid)
RETURNS boolean
LANGUAGE sql
STABLE
SECURITY DEFINER
SET search_path = pg_catalog, app
SET row_security = off
AS $$
    SELECT EXISTS (
        SELECT 1
        FROM app.relationships r
        WHERE r.user_id = blocker
          AND r.target_id = app.current_user_id()
          AND r.kind = 'blocked'
    )
$$;

REVOKE ALL ON FUNCTION app.is_blocked_by(uuid) FROM PUBLIC;
GRANT EXECUTE ON FUNCTION app.is_blocked_by(uuid) TO drocsid_app;
