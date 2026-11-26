# 000 — Plano técnico

> Spec: [spec.md](./spec.md) · **Status:** approved · **Última atualização:** 2026-11-19

## 1. Abordagem

Criar o workspace na ordem de dependência, com o contrato nascendo antes das features. Nada de
"estrutura para o futuro": só os crates e módulos que o M0 usa, com os demais vazios e compilando.

## 2. Workspace

```text
Cargo.toml
rust-toolchain.toml
crates/
  drocsid-protocol/   # DTOs REST + WS; sem I/O
  drocsid-domain/     # IDs, erros, entidades, traits
  drocsid-config/     # figment + validação
  drocsid-store/      # SeaORM + entidades
  drocsid-cache/      # redis
  drocsid-auth/       # Ed25519, tokens, Argon2id
  drocsid-obs/        # tracing, métricas, QoE
  drocsid-rtc/        # adaptador str0m (stub no M0)
  drocsid-sfu/        # stub
  drocsid-signaling/  # stub
  drocsid-gateway/    # stub
  drocsid-api/        # health, openapi
  drocsid-testkit/    # fixtures, fakes
apps/drocsid-server/  # main + composição
migrations/        # crate drocsid-migration: schema em Rust + sql/ para RLS
contracts/
client/               # workspace próprio (front)
packages/             # TS (front)
tools/dev-server/
```

Dependência: `protocol` → `domain` → (`store`, `cache`, `auth`, `obs`) → `sfu`/`signaling`/`gateway` →
`api` → `server`. `domain` não depende de I/O. `sfu` não depende de `api`.

## 3. Contrato

1. DTOs em `drocsid-protocol` com `serde` (`snake_case`), `utoipa::ToSchema`, `schemars::JsonSchema`
   e `ts_rs::TS`.
2. Binário `xtask` (ou build script) gera:
   - `contracts/openapi.json` (utoipa);
   - `contracts/ws-gateway.schema.json` e `ws-signaling.schema.json` (schemars);
   - `packages/contracts/` (ts-rs).
3. CI roda a geração e compara; divergência falha.
4. `contracts/fixtures/` começa com: `session.ready`, `error`, `chat.send` e um evento de exemplo.
5. Envelope `{v,id,type,ts,data}` e `problem+json` definidos aqui, sem endpoint de produto.

## 4. Infra local

```yaml
# docker-compose.yml (resumo)
services:
  postgres:  # 17, healthcheck pg_isready, volume
  redis:     # 7, noeviction, healthcheck redis-cli ping
  minio:     # S3, bucket attachments
  coturn:    # host network, external-ip
```

`just`/`Makefile` com: `up`, `down`, `migrate`, `test`, `gen-contracts`, `fmt`, `lint`.

## 5. Observabilidade

- `tracing-subscriber` JSON + `tracing-opentelemetry` (OTLP opcional por env).
- `metrics-exporter-prometheus` em `/metrics`.
- `tower-http` TraceLayer com `trace_id` propagado.
- Nenhum SDP, token ou conteúdo de mensagem em log.

## 6. Testes

| Nível | O que |
|---|---|
| Unitário | config inválida, envelope, serialização dos DTOs |
| Integração | sobe o servidor em porta efêmera, testa health/ready/openapi |
| Contrato | schemas gerados == commitados; fixtures válidas |
| RLS | matriz por papel: anônimo, membro, moderador, owner |
| Smoke | `docker compose up` em CI (job separado) |

## 7. Sequência

1. `rust-toolchain.toml` + workspace + lints.
2. `drocsid-protocol` + envelope + xtask de geração + `contracts/`.
3. `drocsid-config` + `drocsid-obs` + servidor com health.
4. `docker-compose` + migrações SeaORM (RLS no SQL embutido) + CI.
5. `tools/dev-server` + fixtures + `web/harness` mínimo.

## 8. Riscos e rollback

- Geração de schema travar o M0 → fallback: OpenAPI manual por uma semana, com issue aberta.
- `str0m` não compilar no alvo → resolver antes de qualquer feature de mídia.
- Rollback: cada passo é um PR; nada fica meio-criado no `main`.

## 9. Definition of Done

- [ ] Todos os critérios da `spec.md` verificados.
- [ ] CI verde nos dois workspaces.
- [ ] `README` + `docs/decisions.md` atualizados.
- [ ] Nenhum TODO sem issue e nenhum segredo no diff.
