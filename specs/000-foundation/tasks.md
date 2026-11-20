# 000 — Tarefas

> Spec: [spec.md](./spec.md) · Plano: [plan.md](./plan.md)
> Legenda: `[ ]` pendente · `[~]` em andamento · `[x]` feito

## Workspace

- [ ] `rust-toolchain.toml` (stable + rustfmt/clippy)
- [ ] `Cargo.toml` do workspace, edition 2024, lints (`unsafe_code`, `unwrap_used`)
- [ ] Criar os crates vazios compilando
- [ ] `cargo fmt` + `clippy -D warnings` verdes

## Contrato

- [ ] `drocsid-protocol`: envelope, `problem+json`, `session.ready`, `error`
- [ ] Derivações `serde` + `utoipa` + `schemars` + `ts-rs`
- [ ] `xtask gen-contracts` gerando `contracts/`
- [ ] `packages/contracts` compilando
- [ ] Fixtures iniciais em `contracts/fixtures/`
- [ ] Job de CI comparando gerado vs commitado
- [x] `docs/contract.md` v1 e `docs/data-model.md` revisados

## Servidor

- [ ] `drocsid-config` com validação no boot
- [ ] `drocsid-obs`: tracing JSON + métricas
- [ ] `apps/drocsid-server` com `/healthz`, `/readyz`, `/metrics`, `/version`
- [ ] `/openapi.json` servido
- [ ] SeaORM: entidades geradas + `session::bind` (RLS)
- [ ] Teste de fumaça do servidor

## Infra

- [ ] `docker-compose.yml`: Postgres, Redis, MinIO, coturn
- [ ] Healthchecks e volumes
- [ ] SeaORM Migrator: schema em Rust + `sea-orm-cli migrate up` funcionando
- [ ] RLS/funções no SQL embutido da migração
- [ ] `justfile`/`Makefile` com `up`, `down`, `migrate`, `test`
- [ ] `.env.example` sem segredos

## Frontend (mock)

- [ ] `tools/dev-server` com REST + gateway WS mínimos
- [ ] `packages/contracts` consumindo os tipos gerados
- [ ] `web/harness` conectando no mock

## Verificação

- [ ] CI: fmt, clippy, nextest, deny, migrações + RLS, contrato
- [ ] `docker compose up` healthy em ≤ 60 s (medido)
- [ ] README e decisions atualizados
- [ ] Nenhum segredo no histórico do PR
