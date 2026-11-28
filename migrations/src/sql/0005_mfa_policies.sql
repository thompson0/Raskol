-- =============================================================================
-- MFA RLS policies and grants (tables come from the Rust migration)
-- =============================================================================

ALTER TABLE auth.mfa_factors ENABLE ROW LEVEL SECURITY;
ALTER TABLE auth.mfa_factors FORCE ROW LEVEL SECURITY;
CREATE POLICY mfa_factors_auth_all ON auth.mfa_factors FOR ALL TO raskol_auth
  USING (true) WITH CHECK (true);
REVOKE ALL ON auth.mfa_factors FROM raskol_app;
GRANT SELECT, INSERT, UPDATE, DELETE ON auth.mfa_factors TO raskol_auth;

ALTER TABLE auth.recovery_codes ENABLE ROW LEVEL SECURITY;
ALTER TABLE auth.recovery_codes FORCE ROW LEVEL SECURITY;
CREATE POLICY recovery_codes_auth_all ON auth.recovery_codes FOR ALL TO raskol_auth
  USING (true) WITH CHECK (true);
REVOKE ALL ON auth.recovery_codes FROM raskol_app;
GRANT SELECT, INSERT, UPDATE, DELETE ON auth.recovery_codes TO raskol_auth;
