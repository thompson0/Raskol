# 013 — Tarefas

> Spec: [spec.md](./spec.md) · Plano: [plan.md](./plan.md)
> Legenda: `[ ]` pendente · `[~]` em andamento · `[x]` feito

## Contrato

- [x] `LoginResponse` tagueado (`ok`/`mfa_required`)
- [x] DTOs de enroll/confirm/verify/disable/recovery
- [x] `SelfUser.mfa_enabled`
- [x] Error codes `mfa_invalid`, `mfa_not_enabled`, `challenge_expired`
- [x] OpenAPI + TS + fixture `login.mfa_required`

## Dados

- [x] Migração `auth.mfa_factors` + `auth.recovery_codes`
- [x] RLS/grants só para `raskol_auth`
- [x] Entidades e repositório `mfa`
- [x] Teste RLS: `raskol_app` não acessa as tabelas

## Auth

- [x] AES-256-GCM (segredo + nonce + key_id)
- [x] TOTP SHA-1/6/30 com ±1
- [x] Enroll + confirm + recovery codes
- [x] Desafio no Redis (TTL, tentativas)
- [x] Login devolvendo `mfa_required`
- [x] Verify (TOTP e recovery)
- [x] Disable e regenerar com re-auth
- [x] `mfa_enabled` no perfil

## API

- [x] `POST /v1/auth/mfa/totp/enroll`
- [x] `POST /v1/auth/mfa/totp/confirm`
- [x] `POST /v1/auth/mfa/verify`
- [x] `POST /v1/auth/mfa/disable`
- [x] `POST /v1/auth/mfa/recovery-codes`
- [x] Login adaptado ao `LoginResponse`
- [x] Problem+json e OpenAPI

## Config/Infra

- [x] `MfaConfig` + envs + validação
- [x] Chave local documentada (`RASKOL_MFA_ENCRYPTION_KEY`, `make mfa-key`)
- [x] `.env.example`
- [x] Server montando o MFA só quando chave + Redis existem; login falha se fator existe e MFA não configurado

## Verificação

- [x] Unitários de criptografia/TOTP/recovery
- [x] Integração completa contra Postgres + Redis
- [x] `fmt`, `clippy -D warnings`, testes, contrato, deny
- [x] API manual: enroll → confirm → login `mfa_required` → verify → disable
- [ ] CI verde (após push)
- [x] README/specs/decisions atualizados
