# AGENTS.md

Instruções e contexto para agentes de código (OpenCode e afins) trabalhando no **Drocsid**.
Leia este arquivo antes de qualquer tarefa. Ele aponta para a documentação canônica — não a duplica.

---

## 1. O que é o projeto

Plataforma de chamada de vídeo com **screen share focado em jogos**: 1080p60 no MVP, latência baixa
e custo de egress baixo. Backend em Rust com **SFU próprio** (`str0m`); cliente **Tauri 2**.

**Contexto de uso:** hobby, sem fins de lucro, ~10 pessoas por sala. Hospedagem inicial é uma
**EC2 única** (perfil single-node). Não otimizar para escala enterprise.

**Estado atual (2026-11-19):** somente documentação. Não existe código ainda. Documentação no
commit `docs: define arquitetura, stack e escopo do MVP`.

---

## 2. Leia primeiro

| Ordem | Arquivo | Para quê |
|---|---|---|
| 1 | `docs/00-README.md` | decisões (D1–D13), glossário, convenções, estrutura |
| 2 | `docs/01-arquitetura.md` | planos, sinalização SDP, SFU, dados, escala, custo |
| 3 | `docs/02-stack.md` | crates/versões, captura, alternativas descartadas, CI |
| 4 | `docs/03-features.md` | escopo, spikes, épicos, fases/plataformas, backlog |

Divergência entre código e docs: **o doc ganha até ser atualizado junto** com a mudança.

---

## 3. Decisões que não se re-discutem sem pedir

| ID | Decisão |
|---|---|
| D1 | Mídia em **WebRTC (UDP/SRTP)**. WebSocket só para sinalização/chat |
| D2 | **SFU próprio em Rust** com `str0m`; sem MCU, sem transcodificação |
| D3 | **1 nó SFU por sala**; cascade só em M8 |
| D4 | Cliente **Tauri 2**; WebRTC no webview no MVP (Windows) |
| D5 | Plataformas nesta ordem: **Windows → mobile → Linux → macOS** |
| D6 | **axum + tokio + Postgres + Redis + coturn** |
| D11 | Sem gravação e sem E2EE no MVP |
| D12 | Egress é o custo nº 1; mídia não passa por cloud/proxy caro |
| D13 | Qualidade: **1080p60 (MVP) → 1440p60 → 4K60 → 120 fps** |

`D7–D10` (frame vs RTP mode, dois PeerConnections, simulcast, codec) estão **Proposta**:
dependem dos spikes S1–S4 em `docs/03-features.md` §3. Não assumir como fechadas.

---

## 4. Convenções

- **Docs e conversa em pt-BR; código, logs, erros e identificadores em inglês.**
- Rust **edition 2024**; `rustfmt` + `clippy -D warnings`.
- Erros de domínio com `thiserror`; `anyhow` só no binário.
- **Sem `unwrap`/`expect`** fora de testes e invariantes documentadas.
- Nada de `unsafe` fora de captura nativa (com justificativa por bloco).
- IDs `Uuid` v7 gerados na aplicação (não no banco).
- Commits no padrão Conventional Commits (`docs:`, `feat:`, `fix:`, `chore:`), imperativo.
- Não commitar segredos, `.env`, chaves ou artefatos de build.
- `str0m` é **0.x**: versão pinada exata + adaptador em `crates/drocsid-rtc`.
- **Nunca** colocar frame/SDP no Redis, nem consultar banco no caminho de mídia.

---

## 5. Estrutura planejada

```
crates/
  drocsid-domain/  drocsid-config/  drocsid-store/  drocsid-cache/
  drocsid-auth/    drocsid-obs/     drocsid-rtc/    drocsid-sfu/
  drocsid-signaling/  drocsid-api/  drocsid-testkit/
apps/drocsid-server/     # backend (este workspace)
apps/drocsid-client/     # Tauri 2: desktop + mobile (workspace próprio)
web/harness/             # página de teste em browser
```

Fluxo de dependência: tudo pode depender de `domain`; `domain` não depende de I/O.
`sfu` não depende de `api`/`signaling` — falam por canais.

---

## 6. Comandos (quando o workspace existir)

```bash
cargo fmt --check
cargo clippy --workspace --all-targets -- -D warnings
cargo nextest run --workspace
cargo deny check
cargo sqlx prepare --check
docker compose up -d          # Postgres, Redis, MinIO, coturn
sqlx migrate run
```

Ainda não há `Cargo.toml`, `docker-compose.yml` nem código. Não inventar comandos que não existem
sem criar a base correspondente.

---

## 7. Próximos passos (M0)

1. Spike **S1**: `getDisplayMedia` no WebView2 (1080p60, simulcast, áudio do sistema).
2. Spike **S2**: `str0m` como SFU (1 pub → 2 subs, camadas, PLI).
3. Spike **S3**: benchmark frame mode vs RTP mode → fecha D7.
4. Spike **S4**: matriz de rede/TURN.
5. Só então: criar workspace Cargo + esqueleto do backend.

---

## 8. Onde guardar cada coisa

| Conteúdo | Lugar |
|---|---|
| Arquitetura, stack, escopo | `docs/01`, `docs/02`, `docs/03` |
| Decisão irreversível | `docs/` (ADR curto) + atualizar D-table em `docs/00` |
| Instruções para agentes | este `AGENTS.md` |
| Notas locais/experimentos | `scratch/` (ignorado pelo git) |
| Config local e segredos | `.env`/`config/local.toml` (ignorados) |

**Não** criar pasta chamada `AGENTS.md`: o nome é reservado para este arquivo.

---

## 9. Não fazer

- Não adicionar mobile/Linux/macOS antes do marco correspondente (M5/M6/M7).
- Não ativar gravação, E2EE, LL-HLS ou cascade no MVP.
- Não trocar WebRTC por WebSocket/RTMP "para simplificar".
- Não introduzir ORM, Kubernetes no SFU ou transcodificação.
- Não commitar `target/`, `node_modules/`, `.env` ou chaves.
- Não reescrever os docs inteiros: editar cirurgicamente e manter os links/âncoras válidos.

---

## 10. Registro de trabalho

| Data | O que foi feito |
|---|---|
| 2026-11-19 | Documentação inicial (arquitetura, stack, features), modelo de dados Postgres/Redis, perfil single-node EC2, ordem de plataformas e escada de qualidade. Sem código. |
