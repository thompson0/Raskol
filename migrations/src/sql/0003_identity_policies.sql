-- =============================================================================
-- Identity RLS policies and grants (tables are created by the Rust migration)
-- Source of truth: docs/data-model.md §4.1–4.4
-- =============================================================================

-- app.users -------------------------------------------------------------------

ALTER TABLE app.users ENABLE ROW LEVEL SECURITY;
ALTER TABLE app.users FORCE ROW LEVEL SECURITY;

CREATE POLICY users_select ON app.users FOR SELECT TO raskol_app
  USING (app.current_user_id() IS NOT NULL
         AND (anonymized_at IS NULL OR id = app.current_user_id()));

CREATE POLICY users_update_self ON app.users FOR UPDATE TO raskol_app
  USING (id = app.current_user_id())
  WITH CHECK (id = app.current_user_id());

CREATE POLICY users_auth_select ON app.users FOR SELECT TO raskol_auth USING (true);
CREATE POLICY users_auth_insert ON app.users FOR INSERT TO raskol_auth WITH CHECK (true);
CREATE POLICY users_auth_update ON app.users FOR UPDATE TO raskol_auth USING (true) WITH CHECK (true);

REVOKE ALL ON app.users FROM raskol_app;
GRANT SELECT (id, handle, display_name, bio, avatar_url, banner_url, is_guest, created_at, anonymized_at)
  ON app.users TO raskol_app;
GRANT UPDATE (display_name, bio, avatar_url, banner_url) ON app.users TO raskol_app;
GRANT SELECT, INSERT, UPDATE ON app.users TO raskol_auth;

-- auth.identities -------------------------------------------------------------

ALTER TABLE auth.identities ENABLE ROW LEVEL SECURITY;
ALTER TABLE auth.identities FORCE ROW LEVEL SECURITY;

CREATE POLICY identities_select_self ON auth.identities FOR SELECT TO raskol_app
  USING (user_id = app.current_user_id());

CREATE POLICY identities_auth_all ON auth.identities FOR ALL TO raskol_auth
  USING (true) WITH CHECK (true);

REVOKE ALL ON auth.identities FROM raskol_app, raskol_auth;
GRANT SELECT (id, user_id, provider, email_verified_at, created_at)
  ON auth.identities TO raskol_app;
GRANT SELECT, INSERT, UPDATE, DELETE ON auth.identities TO raskol_auth;

-- auth.auth_tokens ------------------------------------------------------------

ALTER TABLE auth.auth_tokens ENABLE ROW LEVEL SECURITY;
ALTER TABLE auth.auth_tokens FORCE ROW LEVEL SECURITY;

CREATE POLICY auth_tokens_auth_all ON auth.auth_tokens FOR ALL TO raskol_auth
  USING (true) WITH CHECK (true);

GRANT SELECT, INSERT, UPDATE, DELETE ON auth.auth_tokens TO raskol_auth;

-- app.relationships -----------------------------------------------------------

ALTER TABLE app.relationships ENABLE ROW LEVEL SECURITY;
ALTER TABLE app.relationships FORCE ROW LEVEL SECURITY;

CREATE POLICY relationships_select ON app.relationships FOR SELECT TO raskol_app
  USING (user_id = app.current_user_id()
         OR (target_id = app.current_user_id() AND kind <> 'blocked'));

CREATE POLICY relationships_insert ON app.relationships FOR INSERT TO raskol_app
  WITH CHECK (user_id = app.current_user_id());

CREATE POLICY relationships_update ON app.relationships FOR UPDATE TO raskol_app
  USING (user_id = app.current_user_id() OR target_id = app.current_user_id())
  WITH CHECK (user_id = app.current_user_id() OR target_id = app.current_user_id());

CREATE POLICY relationships_delete ON app.relationships FOR DELETE TO raskol_app
  USING (user_id = app.current_user_id() OR target_id = app.current_user_id());

GRANT SELECT, INSERT, UPDATE, DELETE ON app.relationships TO raskol_app;
GRANT SELECT ON app.users, app.relationships TO raskol_worker, raskol_readonly;
