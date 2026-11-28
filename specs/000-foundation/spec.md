# 000 — Foundation

> **Status:** approved · **Marco:** M0 · **Dono:** ambos · **Depende de:** — · **Habilita:** todas as specs

## Problema

Não existe código. Sem workspace, contrato e ambiente reproduzível, cada feature inventa sua própria
estrutura, e as duas frentes (backend e frontend) divergem no protocolo antes da primeira entrega.

## Resultado esperado

Um desenvolvedor clona o repositório, sobe o ambiente com um comando, roda os testes e vê o contrato
v0 publicado. O frontend consegue trabalhar contra o mock sem esperar o backend.

## Escopo

**Dentro**

- Workspace Cargo do backend e workspace próprio do cliente.
- Crate `raskol-protocol` e geração de `contracts/` (OpenAPI + schemas WS + fixtures).
- Migrações iniciais e `docker-compose` (Postgres, Redis, SeaweedFS, coturn).
- Config tipada, `/healthz`, `/readyz`, `/metrics`, `/version`.
- Observabilidade base: logs JSON, traces OTLP, métricas Prometheus.
- CI com os portões de qualidade.
- `tools/dev-server` (mock do contrato) e `web/harness` (teste do backend).

**Fora**

- Qualquer feature de produto (auth, salas, chat, mídia).
- Deploy em produção; apenas o perfil single-node documentado.

## Requisitos

| ID | Requisito | Meta |
|---|---|---|
| RF-01 | `cargo build --workspace` e `nextest` passam do zero | em qualquer máquina limpa |
| RF-02 | Contrato gerado a partir do Rust e commitado em `contracts/` | CI falha se divergir |
| RF-03 | Servidor sobe e responde health/ready/metrics | ≤ 2 s no boot |
| RF-04 | `docker compose up` sobe Postgres, Redis, SeaweedFS e coturn | healthy em ≤ 60 s |
| RF-05 | Config validada no boot | aborta com mensagem clara |
| RF-06 | Mock do contrato serve REST + gateway WS | frontend não depende do backend |
| RNF-01 | Build local (incremental) | ≤ 5 min |
| RNF-02 | CI completo | ≤ 10 min |
| RNF-03 | Nenhum segredo no repositório | `cargo-deny`/gitleaks no CI |
| RNF-04 | `str0m` com versão exata | lockfile commitado |

## Critérios de aceite

- [ ] `cargo fmt --check` e `cargo clippy -D warnings` verdes.
- [ ] `cargo nextest run --workspace` verde, com teste de fumaça do servidor.
- [ ] `contracts/` gerado == commitado (job de CI).
- [ ] Tipos TS gerados compilam em `packages/contracts`.
- [ ] `docker compose up` deixa os quatro serviços `healthy`.
- [ ] `/healthz`, `/readyz`, `/metrics`, `/version` e `/openapi.json` respondem.
- [ ] Config inválida (ex.: `public_ip` loopback em produção) aborta o boot.
- [x] `tools/dev-server` responde às rotas do contrato e ao `session.ready`.
- [ ] Log JSON com `trace_id`; span de request no REST e no WS.
- [ ] README + specs + decisions atualizados.

## Contrato (resumo)

| Item | Conteúdo |
|---|---|
| REST | `/healthz`, `/readyz`, `/metrics`, `/version`, `/openapi.json` |
| WS | envelope `{v,id,type,ts,data}` + `session.ready` (mock) |
| Artefatos | `contracts/openapi.json`, `ws-gateway.schema.json`, `ws-signaling.schema.json`, `fixtures/` |
| Dados | migrações vazias (schema real começa em `001-identity`) |

## Riscos

| Risco | Mitigação |
|---|---|
| Toolchain divergir entre máquinas | `rust-toolchain.toml` + CI na mesma imagem |
| `str0m` 0.x mudar | pin exato + `raskol-rtc` desde o início |
| Geração de tipos virar fonte de divergência | contrato commitado + job de comparação |
| Escopo de fundação crescer | nada de feature aqui; se precisar, nova spec |

## Decisões fechadas

| Tema | Decisão |
|---|---|
| Contrato | `utoipa` + `schemars` + `ts-rs` (ADR-026) |
| Repositório | monorepo (ADR-027) |
| Postgres local | container no compose; staging gerenciado |
| Bootstrap/RLS | SQL embutido na migração (ADR-023/028) |
| Migrações | SeaORM Migrator em Rust (ADR-023) |
