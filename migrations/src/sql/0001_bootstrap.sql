-- =============================================================================
-- Raskol Bootstrap: Schemas, Extensions, Roles, RLS Context Functions & Grants
-- Source of truth: docs/data-model.md (ADR-022, ADR-023, ADR-028)
-- =============================================================================

CREATE EXTENSION IF NOT EXISTS citext;

CREATE SCHEMA IF NOT EXISTS app;
CREATE SCHEMA IF NOT EXISTS auth;
CREATE SCHEMA IF NOT EXISTS media;
CREATE SCHEMA IF NOT EXISTS audit;

-- Cluster roles (idempotent; passwords are managed out-of-band in non-local envs)
DO $$
BEGIN
    IF NOT EXISTS (SELECT 1 FROM pg_roles WHERE rolname = 'raskol_migrator') THEN
        CREATE ROLE raskol_migrator LOGIN BYPASSRLS;
    END IF;
    IF NOT EXISTS (SELECT 1 FROM pg_roles WHERE rolname = 'raskol_definer') THEN
        CREATE ROLE raskol_definer NOLOGIN BYPASSRLS;
    END IF;
    IF NOT EXISTS (SELECT 1 FROM pg_roles WHERE rolname = 'raskol_app') THEN
        CREATE ROLE raskol_app LOGIN NOBYPASSRLS;
    END IF;
    IF NOT EXISTS (SELECT 1 FROM pg_roles WHERE rolname = 'raskol_auth') THEN
        CREATE ROLE raskol_auth LOGIN NOBYPASSRLS;
    END IF;
    IF NOT EXISTS (SELECT 1 FROM pg_roles WHERE rolname = 'raskol_worker') THEN
        CREATE ROLE raskol_worker LOGIN BYPASSRLS;
    END IF;
    IF NOT EXISTS (SELECT 1 FROM pg_roles WHERE rolname = 'raskol_readonly') THEN
        CREATE ROLE raskol_readonly LOGIN NOBYPASSRLS;
    END IF;
END
$$;

GRANT USAGE ON SCHEMA app, auth, media, audit
    TO raskol_app, raskol_auth, raskol_worker, raskol_readonly;

-- Transaction-local RLS context getters (default deny when unset -> NULL)
CREATE OR REPLACE FUNCTION app.current_user_id()
RETURNS uuid
LANGUAGE sql
STABLE
AS $$
    SELECT nullif(current_setting('app.user_id', true), '')::uuid
$$;

CREATE OR REPLACE FUNCTION app.current_request_id()
RETURNS text
LANGUAGE sql
STABLE
AS $$
    SELECT nullif(current_setting('app.request_id', true), '')
$$;

REVOKE ALL ON FUNCTION app.current_user_id() FROM PUBLIC;
REVOKE ALL ON FUNCTION app.current_request_id() FROM PUBLIC;
GRANT EXECUTE ON FUNCTION app.current_user_id() TO raskol_app, raskol_auth, raskol_readonly;
GRANT EXECUTE ON FUNCTION app.current_request_id() TO raskol_app, raskol_auth, raskol_readonly;

-- Defensive runtime timeouts on application pools
ALTER ROLE raskol_app SET statement_timeout = '5s';
ALTER ROLE raskol_app SET idle_in_transaction_session_timeout = '10s';
ALTER ROLE raskol_app SET lock_timeout = '2s';
ALTER ROLE raskol_auth SET statement_timeout = '5s';
