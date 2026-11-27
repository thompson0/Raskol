-- =============================================================================
-- Identity schema: users, credentials, tokens, and relationships
-- Source of truth: docs/data-model.md §3 and §4.1–4.4 (ADR-022/023/028)
-- =============================================================================

-- 0002 app.users ---------------------------------------------------------------

CREATE TABLE app.users (
  id            uuid PRIMARY KEY,
  handle        citext NOT NULL UNIQUE,
  display_name  text NOT NULL CHECK (length(display_name) BETWEEN 1 AND 64),
  email         citext,
  bio           text CHECK (length(bio) <= 500),
  avatar_url    text,
  banner_url    text,
  is_guest      boolean NOT NULL DEFAULT false,
  created_at    timestamptz NOT NULL DEFAULT now(),
  anonymized_at timestamptz
);
CREATE UNIQUE INDEX users_email_unique ON app.users (email) WHERE email IS NOT NULL;

ALTER TABLE app.users ENABLE ROW LEVEL SECURITY;
ALTER TABLE app.users FORCE ROW LEVEL SECURITY;

CREATE POLICY users_select ON app.users FOR SELECT TO drocsid_app
  USING (app.current_user_id() IS NOT NULL
         AND (anonymized_at IS NULL OR id = app.current_user_id()));

CREATE POLICY users_update_self ON app.users FOR UPDATE TO drocsid_app
  USING (id = app.current_user_id())
  WITH CHECK (id = app.current_user_id());

CREATE POLICY users_auth_select ON app.users FOR SELECT TO drocsid_auth USING (true);
CREATE POLICY users_auth_insert ON app.users FOR INSERT TO drocsid_auth WITH CHECK (true);
CREATE POLICY users_auth_update ON app.users FOR UPDATE TO drocsid_auth USING (true) WITH CHECK (true);

-- 0003 auth.identities + auth.auth_tokens --------------------------------------

CREATE TABLE auth.identities (
  id                uuid PRIMARY KEY,
  user_id           uuid NOT NULL REFERENCES app.users(id) ON DELETE CASCADE,
  provider          text NOT NULL CHECK (provider IN ('password','google','steam','discord')),
  subject           text NOT NULL,
  secret_hash       text,
  email_verified_at timestamptz,
  created_at        timestamptz NOT NULL DEFAULT now(),
  UNIQUE (provider, subject),
  CHECK (provider <> 'password' OR secret_hash IS NOT NULL)
);
CREATE INDEX identities_user_idx ON auth.identities (user_id);

ALTER TABLE auth.identities ENABLE ROW LEVEL SECURITY;
ALTER TABLE auth.identities FORCE ROW LEVEL SECURITY;

CREATE POLICY identities_select_self ON auth.identities FOR SELECT TO drocsid_app
  USING (user_id = app.current_user_id());

CREATE POLICY identities_auth_all ON auth.identities FOR ALL TO drocsid_auth
  USING (true) WITH CHECK (true);

CREATE TABLE auth.auth_tokens (
  id         uuid PRIMARY KEY,
  user_id    uuid NOT NULL REFERENCES app.users(id) ON DELETE CASCADE,
  kind       text NOT NULL CHECK (kind IN ('email_verify','password_reset','refresh')),
  token_hash bytea NOT NULL UNIQUE,
  family_id  uuid NOT NULL,
  expires_at timestamptz NOT NULL,
  used_at    timestamptz,
  created_at timestamptz NOT NULL DEFAULT now()
);
CREATE INDEX auth_tokens_user_idx ON auth.auth_tokens (user_id, kind);
CREATE INDEX auth_tokens_family_idx ON auth.auth_tokens (family_id);

ALTER TABLE auth.auth_tokens ENABLE ROW LEVEL SECURITY;
ALTER TABLE auth.auth_tokens FORCE ROW LEVEL SECURITY;

CREATE POLICY auth_tokens_auth_all ON auth.auth_tokens FOR ALL TO drocsid_auth
  USING (true) WITH CHECK (true);

-- 0004 app.relationships -------------------------------------------------------

CREATE TABLE app.relationships (
  user_id    uuid NOT NULL REFERENCES app.users(id) ON DELETE CASCADE,
  target_id  uuid NOT NULL REFERENCES app.users(id) ON DELETE CASCADE,
  kind       text NOT NULL CHECK (kind IN ('friend','request_out','request_in','blocked')),
  created_at timestamptz NOT NULL DEFAULT now(),
  PRIMARY KEY (user_id, target_id),
  CHECK (user_id <> target_id)
);
CREATE INDEX relationships_target_idx ON app.relationships (target_id, kind);

ALTER TABLE app.relationships ENABLE ROW LEVEL SECURITY;
ALTER TABLE app.relationships FORCE ROW LEVEL SECURITY;

CREATE POLICY relationships_select ON app.relationships FOR SELECT TO drocsid_app
  USING (user_id = app.current_user_id()
         OR (target_id = app.current_user_id() AND kind <> 'blocked'));

CREATE POLICY relationships_insert ON app.relationships FOR INSERT TO drocsid_app
  WITH CHECK (user_id = app.current_user_id());

CREATE POLICY relationships_update ON app.relationships FOR UPDATE TO drocsid_app
  USING (user_id = app.current_user_id() OR target_id = app.current_user_id())
  WITH CHECK (user_id = app.current_user_id() OR target_id = app.current_user_id());

CREATE POLICY relationships_delete ON app.relationships FOR DELETE TO drocsid_app
  USING (user_id = app.current_user_id() OR target_id = app.current_user_id());

-- Grants ----------------------------------------------------------------------
-- Column-level grants keep e-mail and credential hashes away from drocsid_app.

REVOKE ALL ON app.users FROM drocsid_app;
GRANT SELECT (id, handle, display_name, bio, avatar_url, banner_url, is_guest, created_at, anonymized_at)
  ON app.users TO drocsid_app;
GRANT UPDATE (display_name, bio, avatar_url, banner_url) ON app.users TO drocsid_app;
GRANT SELECT, INSERT, UPDATE ON app.users TO drocsid_auth;

REVOKE ALL ON auth.identities FROM drocsid_app, drocsid_auth;
GRANT SELECT (id, user_id, provider, email_verified_at, created_at)
  ON auth.identities TO drocsid_app;
GRANT SELECT, INSERT, UPDATE, DELETE ON auth.identities TO drocsid_auth;

GRANT SELECT, INSERT, UPDATE, DELETE ON auth.auth_tokens TO drocsid_auth;

GRANT SELECT, INSERT, UPDATE, DELETE ON app.relationships TO drocsid_app;

GRANT SELECT ON app.users, app.relationships TO drocsid_worker, drocsid_readonly;
