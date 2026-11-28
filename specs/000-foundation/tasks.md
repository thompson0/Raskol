# 000 — Tarefas

> Spec: [spec.md](./spec.md) · Plano: [plan.md](./plan.md)
> Legenda: `[ ]` pendente · `[~]` em andamento · `[x]` feito

## Workspace

- [x] `rust-toolchain.toml` (stable + rustfmt/clippy)
- [x] `Cargo.toml` do workspace, edition 2024, lints (`unsafe_code`, `unwrap_used`)
- [x] Criar os crates vazios compilando
- [x] `cargo fmt` + `clippy -D warnings` verdes

## Contrato

- [x] `raskol-protocol`: envelope, `problem+json`, `session.ready`, `error`
- [x] Derivações `serde` + `utoipa` + `schemars` + `ts-rs`
- [x] `xtask gen-contracts` gerando `contracts/`
- [x] `packages/contracts` compilando (`npm run typecheck`)
- [x] Fixtures iniciais em `contracts/fixtures/`
- [x] Job de CI comparando gerado vs commitado
- [x] `docs/contract.md` v1 e `docs/data-model.md` revisados

## Servidor

- [x] `raskol-config` com validação no boot
- [x] `raskol-obs`: tracing JSON + métricas
- [x] `apps/raskol-server` com `/healthz`, `/readyz`, `/metrics`, `/version`
- [x] `/openapi.json` servido
- [x] SeaORM: `session::bind` (RLS) + helpers de teste
- [x] Teste de fumaça do servidor

## Infra

- [x] `docker-compose.yml`: Postgres, Redis, SeaweedFS, coturn
- [x] Healthchecks e volumes
- [x] SeaORM Migrator: schema em Rust + `sea-orm-cli migrate up` funcionando
- [x] RLS/funções no SQL embutido da migração
- [x] `justfile`/`Makefile` com `up`, `down`, `migrate`, `test`
- [x] `.env.example` sem segredos

## Frontend (mock)

- [x] `tools/dev-server` com REST + gateway WS mínimos
- [x] `packages/contracts` consumindo os tipos gerados
- [x] `web/harness` conectando no mock

## Verificação

- [x] CI: fmt, clippy, nextest, deny, drift de contrato e gitleaks; typecheck TS fica no front e migrations/compose na action de deploy
- [x] `docker compose up` healthy em ≤ 60 s (medido: 19,7 s com Postgres, Redis, SeaweedFS e coturn)
- [x] README e decisions atualizados
- [x] Nenhum segredo no histórico do PR

## Movido para 001-identity

- [ ] Entidades SeaORM geradas (`src/entities/`) — dependem do schema real de identidade
