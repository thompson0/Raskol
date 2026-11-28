# 013 — Plano técnico

> Spec: [spec.md](./spec.md) · **Status:** approved · **Última atualização:** 2026-11-28

## 1. Abordagem

MFA opt-in por usuário com TOTP e recovery codes. O segredo TOTP é criptografado com
AES-256-GCM; a chave vem de `RASKOL_MFA_ENCRYPTION_KEY` (base64, 32 bytes) e nunca entra no
repositório. Desafios ficam no Redis com TTL curto e contador de tentativas.

O login passa a devolver um enum tagueado:

```json
{ "status": "ok", "session": { "access_token": "...", "refresh_token": "...", "user": {} } }
{ "status": "mfa_required", "challenge_token": "...", "expires_in": 300 }
```

## 2. Fronteiras

| Crate | Responsabilidade |
|---|---|
| `raskol-protocol` | `LoginResponse`, DTOs de MFA, error codes |
| `raskol-auth` | TOTP, AES-GCM, desafio, fluxo de login |
| `raskol-store` | `mfa_factors` e `recovery_codes` |
| `raskol-api` | endpoints `/v1/auth/mfa/*` e login |
| `raskol-cache` | desafio `mfa:challenge:{hash}` |
| `raskol-config` | chave, TTL, tentativas, issuer |

## 3. Dados

```sql
auth.mfa_factors (
  id uuid pk,
  user_id uuid references app.users on delete cascade,
  kind text check (kind in ('totp')),
  secret_ciphertext bytea not null,
  secret_nonce bytea not null,
  key_id text not null,
  confirmed_at timestamptz,
  last_used_at timestamptz,
  created_at timestamptz default now(),
  unique (user_id, kind)
)

auth.recovery_codes (
  user_id uuid references app.users on delete cascade,
  code_hash bytea not null,
  used_at timestamptz,
  created_at timestamptz default now(),
  primary key (user_id, code_hash)
)
```

RLS: apenas `raskol_auth`; nenhum grant para `raskol_app`.

## 4. Fluxos

**Ativar**
1. `enroll` gera 20 bytes aleatórios, criptografa e grava fator `confirmed_at = null`.
2. Devolve segredo base32 e `otpauth://totp/...`.
3. `confirm` descriptografa, valida o código (±1 passo) e marca confirmado.
4. Gera 10 recovery codes, guarda SHA-256 e devolve os valores uma única vez.

**Login**
1. Senha OK → procura fator confirmado.
2. Sem fator → emite sessão como hoje.
3. Com fator → gera token opaco, grava `{user_id, attempts}` no Redis com TTL; devolve
   `mfa_required`.
4. `verify` valida TOTP ou recovery code, remove o desafio e emite a sessão.
5. Código inválido incrementa tentativas; na 5ª o desafio é apagado.

**Desativar/regenerar**
- Exigem senha + código válido (TOTP ou recovery).
- Desativar apaga fator e recovery codes; regenerar troca os 10 códigos.

## 5. Segurança

- AES-256-GCM com nonce aleatório de 12 bytes por segredo; `key_id` preparado para rotação.
- TOTP SHA-1/6 dígitos/30 s, tolerância ±1.
- Recovery code: 10 caracteres hex com separador, hash SHA-256, uso único.
- Desafio: token 32 bytes, só hash no Redis, TTL 300 s, máximo 5 tentativas.
- Nenhum segredo/código em log, span ou resposta após a ativação.
- Desativar/regenerar exigem re-auth.

## 6. Configuração

| Env | Default | Uso |
|---|---|---|
| `RASKOL_MFA_ENCRYPTION_KEY` | — | chave base64 de 32 bytes; sem ela MFA fica indisponível |
| `RASKOL_MFA_KEY_ID` | `v1` | identifica a chave no banco |
| `RASKOL_MFA_CHALLENGE_TTL_SECS` | `300` | validade do desafio |
| `RASKOL_MFA_MAX_ATTEMPTS` | `5` | tentativas por desafio |
| `RASKOL_MFA_ISSUER` | `Raskol` | nome no app autenticador |

Em produção, se houver fator confirmado e a chave não estiver configurada, o login **falha** em vez
de bypassar o MFA.

## 7. Testes

| Nível | O que |
|---|---|
| Unitário | AES-GCM round-trip, TOTP válido/inválido, hash de recovery code |
| Integração | enroll → confirm → login `mfa_required` → verify → refresh; recovery code; disable; regenerar |
| Segurança | 5 falhas invalidam desafio; segredo não retorna após ativar; desafio expirado |
| RLS | `raskol_app` não vê `mfa_factors`/`recovery_codes` |

## 8. Observabilidade

Métricas: `auth_mfa_enroll_total`, `auth_mfa_verify_total{result}`, `auth_mfa_recovery_used_total`.
Spans sem código/segredo; só `user_id` e resultado.

## 9. Definition of Done

- Critérios da spec verificados.
- Contrato gerado e commitado; CI verde.
- Testes de integração contra Postgres + Redis.
- `docs/contract.md` e `docs/decisions.md` atualizados.
