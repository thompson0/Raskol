-- =============================================================================
-- Drocsid Bootstrap: Schemas, Extensions, Roles, RLS Context Functions & Grants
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
    IF NOT EXISTS (SELECT 1 FROM pg_roles WHERE rolname = 'drocsid_migrator') THEN
        CREATE ROLE drocsid_migrator LOGIN BYPASSRLS;
    END IF;
    IF NOT EXISTS (SELECT 1 FROM pg_roles WHERE rolname = 'drocsid_definer') THEN
        CREATE ROLE drocsid_definer NOLOGIN BYPASSRLS;
    END IF;
    IF NOT EXISTS (SELECT 1 FROM pg_roles WHERE rolname = 'drocsid_app') THEN
        CREATE ROLE drocsid_app LOGIN NOBYPASSRLS;
    END IF;
    IF NOT EXISTS (SELECT 1 FROM pg_roles WHERE rolname = 'drocsid_auth') THEN
        CREATE ROLE drocsid_auth LOGIN NOBYPASSRLS;
    END IF;
    IF NOT EXISTS (SELECT 1 FROM pg_roles WHERE rolname = 'drocsid_worker') THEN
        CREATE ROLE drocsid_worker LOGIN BYPASSRLS;
    END IF;
    IF NOT EXISTS (SELECT 1 FROM pg_roles WHERE rolname = 'drocsid_readonly') THEN
        CREATE ROLE drocsid_readonly LOGIN NOBYPASSRLS;
    END IF;
END
$$;

GRANT USAGE ON SCHEMA app, auth, media, audit
    TO drocsid_app, drocsid_auth, drocsid_worker, drocsid_readonly;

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
GRANT EXECUTE ON FUNCTION app.current_user_id() TO drocsid_app, drocsid_auth, drocsid_readonly;
GRANT EXECUTE ON FUNCTION app.current_request_id() TO drocsid_app, drocsid_auth, drocsid_readonly;

-- Defensive runtime timeouts on application pools
ALTER ROLE drocsid_app SET statement_timeout = '5s';
ALTER ROLE drocsid_app SET idle_in_transaction_session_timeout = '10s';
ALTER ROLE drocsid_app SET lock_timeout = '2s';
ALTER ROLE drocsid_auth SET statement_timeout = '5s';
