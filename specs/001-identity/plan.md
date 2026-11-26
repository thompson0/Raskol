# 001 — Plano técnico

> Spec: [spec.md](./spec.md) · **Status:** approved · **Última atualização:** 2026-11-26

## 1. Abordagem

Auth próprio no MVP: e-mail + senha com verificação, reset, guest e refresh rotativo. O gateway
entrega presença e relações; a API entrega o resto. Nada de OAuth agora, mas o schema já aceita
provedor externo.

Tudo passa por RLS: `drocsid_app` para a API, `drocsid_auth` para credenciais. O `set_config`
(`app.user_id`) é aplicado por transação em `drocsid-store::session`.

## 2. Fronteiras

| Crate | Responsabilidade |
|---|---|
| `drocsid-auth` | Argon2id, JWT Ed25519, refresh opaco, tokens de e-mail, revogação |
| `drocsid-api` | REST de auth, perfil e relações |
| `drocsid-gateway` | presença, relações e `session.ready` |
| `drocsid-store` | entidades SeaORM e repositórios |
| `drocsid-cache` | presença, `revoked:{jti}`, rate limit |
| `drocsid-protocol` | DTOs REST/WS |

## 3. Dados

Tabelas: `app.users`, `auth.identities`, `auth.auth_tokens`, `app.relationships`.
Redis: `presence:user:{id}`, `gw:session:{id}`, `revoked:{jti}`, `rl:{scope}:{key}`.
Schema, RLS e grants: [data-model.md](../../docs/data-model.md) §4.1–§4.4.

Decisões de escrita:

- `users.id` é UUIDv7 gerado na aplicação.
- `handle` é `citext` único; normalizado para minúsculo.
- `identities` com `provider='password'` guarda o Argon2id em `secret_hash`.
- `auth_tokens.token_hash` é SHA-256 do token opaco; nunca o token em claro.
- `relationships` usa duas linhas para amizade; bloqueio é assimétrico.

## 4. Contrato

### 4.1 REST

| Rota | Corpo | Resposta |
|---|---|---|
| `POST /v1/auth/register` | `{email, handle, password, display_name}` | `{user}` + e-mail de verificação |
| `POST /v1/auth/login` | `{email, password}` | `{access_token, refresh_token, user}` |
| `POST /v1/auth/guest` | `{device_id}` | `{access_token, refresh_token, user}` |
| `POST /v1/auth/refresh` | `{refresh_token}` | `{access_token, refresh_token}` (rotaciona) |
| `POST /v1/auth/logout` | `{refresh_token}` | `204` |
| `POST /v1/auth/verify-email` | `{token}` | `204` |
| `POST /v1/auth/password-reset/request` | `{email}` | `202` (sempre) |
| `POST /v1/auth/password-reset/confirm` | `{token, password}` | `204` |
| `GET/PATCH /v1/users/@me` | perfil | `{user}` |
| `GET /v1/users/{id}` | — | perfil público |
| `GET /v1/relationships` | — | amigos, pedidos e bloqueios |
| `PUT/DELETE /v1/relationships/{user_id}` | `{kind}` | `204` |

Erros: `problem+json` com `code`; login inválido sempre `invalid_credentials` (sem enumerar e-mail).

### 4.2 Gateway

`session.ready` com a parte de usuário; eventos `presence.updated` e `relationship.*`.
Sem `session.auth`: o WS conecta com `Authorization: Bearer <access>` e o servidor envia
`session.ready` direto.

Assinatura preguiçosa: `subscribe {guild_ids?, conversation_ids?}` limita presença/typing ao visível.

## 5. Fluxos

**Registro:** cria `users` + `identities(password)` + token de verificação → e-mail SES → usuário
pode logar, mas fica limitado até verificar.

**Login:** busca identidade por e-mail, verifica Argon2id, emite access (10 min) + refresh (opaco,
família). Falha genérica e rate limit por IP/conta.

**Refresh:** `token_hash` + `family_id`; rotaciona. Token já usado que reaparece revoga a família.

**Verificação/reset:** token opaco de 32 bytes, hash no banco, uso único; verificação 24 h, reset 1 h.

**Presença:** gateway conecta, grava `presence:user:{id}` com TTL 60 s; inatividade vem do SO via
evento do cliente; `invisible` aparece offline para os outros.

**Amizade/bloqueio:** pedido cria `request_out`/`request_in`; aceite vira `friend` nos dois lados;
bloqueio remove a linha do alvo e impede DM/pedido.

## 6. Segurança

- Argon2id com parâmetros OWASP (`m=19456`, `t=2`, `p=1`), salt por usuário.
- JWT Ed25519 com `kid`; chave em env/systemd, nunca no repositório.
- Refresh opaco com hash; rotação e revogação de família.
- E-mail: tokens com hash, uso único, TTL curto; respostas genéricas (sem enumeração).
- Rate limit: login `5/min/IP` e `10/h/conta`; registro `5/h/IP`; reset `3/h/e-mail`;
  reenvio de verificação `3/h`.
- Guest: `is_guest=true`, só sala por link e chat dela; sem guild/DM.
- Não verificado: pode logar e assistir; não cria guild/DM; chat de sala por link é permitido
  (equivalente a guest) até verificar.
- Nenhum token/senha em log, trace ou resposta de erro.

## 7. E-mail

Provedor: **SES** (já estamos na AWS) como padrão; Resend/Postmark como alternativa se a entrega
atrasar. Templates em pt-BR no MVP; chaves de tradução para o futuro.

- verificação: link `drocsid://verify-email?token=...` (desktop) e URL web de fallback;
- reset: link `drocsid://reset-password?token=...`;
- bounce/complaint: registrar e não reenviar para endereço inválido.

## 8. Testes

| Nível | O que |
|---|---|
| Unitário | Argon2id, claims, rotação, hash de token, rate limit |
| Integração | register → verify → login → refresh → revoke; amizade/bloqueio; presença/TTL |
| RLS | anônimo, outro usuário, dono; `auth` vs `app` |
| Contrato | fixtures de `session.ready`, `presence.updated`, `relationship.*` |
| Segurança | enumeração, replay de refresh, token adulterado, expirado, revogado |
| Carga | 50 logins/s no staging (meta a definir) |

## 9. Observabilidade

Métricas: `auth_attempts_total{result}`, `token_refresh_total{result}`, `email_sent_total{provider,result}`,
`presence_updates_total`, `rate_limited_total{scope}`.
Spans: `register`, `login`, `refresh`, `verify_email` com `user_id` (nunca e-mail/senha).
Alertas: pico de `invalid_credentials`, falha de SES, presença presa em online.

## 10. Riscos e rollback

| Risco | Mitigação |
|---|---|
| SES em sandbox / entrega ruim | produção liberada cedo; fallback Resend |
| Token divergir do contrato | fixtures e PR de contrato antes do código |
| Presença “presa” online | TTL 60 s + reconciliação no `session.ready` |
| RLS recursiva em relações | funções `SECURITY DEFINER` em `app` |
| Abuso de registro/reset | rate limit por IP e e-mail; CAPTCHA só se necessário |
| Migração de senha | Argon2id desde o início; sem legado |

Rollback: auth é core; migrações reversíveis em dev; feature flag não se aplica. Deploy com janela.

## 11. Definition of Done

- [ ] Critérios da `spec.md` verificados.
- [ ] Contrato em `contracts/` + fixtures; CI verde.
- [ ] Matriz de RLS passando.
- [ ] Métricas e spans no lugar; nenhum PII em log.
- [ ] `docs/decisions.md` e `docs/contract.md` atualizados.
