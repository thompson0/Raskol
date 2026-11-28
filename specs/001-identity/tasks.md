# 001 — Tarefas

> Spec: [spec.md](./spec.md) · Plano: [plan.md](./plan.md)
> Legenda: `[ ]` pendente · `[~]` em andamento · `[x]` feito

## Contrato

- [x] DTOs de auth, perfil e relações em `raskol-protocol`
- [x] OpenAPI + schemas WS + tipos TS gerados
- [x] Fixtures: `session.ready`, `presence.updated`, `relationship.*`
- [x] Códigos de erro: `invalid_credentials`, `email_not_verified`, `rate_limited`

## Auth

- [x] Argon2id (parâmetros OWASP) + salt
- [x] Registro com `handle` único e normalizado
- [x] Login e `invalid_credentials` genérico
- [x] Guest (`device_id`) com escopo de sala
- [x] Access JWT Ed25519 (10 min) + `kid`
- [x] Refresh opaco rotativo + família + revogação
- [~] Logout e denylist `revoked:{jti}` (logout/revogação de família prontos; denylist no Redis pendente)
- [ ] Verificação de e-mail (token 24 h, uso único)
- [ ] Reset de senha (token 1 h, uso único)
- [~] Rate limit: login e registro (reset e reenvio entram com os endpoints de e-mail)

## Perfil e social

- [~] `GET/PATCH /v1/users/@me` e perfil público (`GET` do próprio perfil e perfil público prontos)
- [x] Avatar/banner por URL pré-assinada
- [x] Pedido de amizade, aceite, remoção
- [~] Bloqueio assimétrico com efeito em DM/pedido (pedido e bloqueio cobertos; DM entra na 008)
- [x] `relationship.*` no gateway (`relationship.updated`/`relationship.removed`)

## Presença

- [x] `/v1/gateway` autenticado + `session.ready`
- [x] `presence.set` + `presence.updated`
- [~] TTL 60 s e reconciliação (TTL no Redis pronto; reconciliação/snapshot pendente)
- [ ] Inatividade pelo SO
- [x] `invisible` / `dnd` / `idle`
- [x] `subscribe` (guild/conversa) + filtro de presença por amizade/self
- [x] Friend set atualiza em tempo real via `relationship.*`
- [~] Escopos de guild/conversa no filtro (dependem de 007/008)

## Store

- [x] Entidades SeaORM de `users`, `identities`, `auth_tokens` e `relationships`
- [x] Repositórios com projeção pública (sem e-mail) e update restrito às colunas do app
- [x] Testes de integração com `raskol_migrator` e `raskol_app` (rodam com `--ignored`)

## RLS e dados

- [x] Policies de `users`, `identities`, `auth_tokens`, `relationships`
- [x] `raskol_auth` vs `raskol_app`
- [x] `app.is_blocked_by` (SECURITY DEFINER) para negar pedido do lado bloqueado
- [~] Matriz de teste: anônimo, outro usuário, dono (dono/outro cobertos nos testes de integração; falta anônimo automatizado)
- [x] Migração SeaORM + SQL de RLS embutido

## E-mail

- [ ] SES configurado (sandbox → produção)
- [ ] Template de verificação (pt-BR)
- [ ] Template de reset (pt-BR)
- [ ] Bounce/complaint registrados

## Operação

- [ ] Métricas de auth, refresh, e-mail e presença
- [ ] Spans sem PII
- [ ] Alertas de falha de login/SES
- [ ] `docs/decisions.md` e `docs/contract.md` atualizados
