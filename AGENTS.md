# AGENTS.md

Instruções para agentes de código trabalhando no **Raskol**. Leia antes de qualquer tarefa.
Este arquivo rege o **backend**; `CLAUDE.md` rege o **frontend**. Produto e decisões valem para os dois.

---

## 1. O que é o projeto

Plataforma de comunicação em tempo real para jogadores: **comunidades, canais de texto e voz, DMs,
amigos, vídeo e transmissão de jogos**. Diferencial: transmissão em 1080p60 (depois 1440p60/4K60)
com baixo consumo no cliente e **egress baixo** no servidor.

- Backend **Rust**, SFU próprio (`str0m`), sem MCU e sem transcodificação.
- Desktop **Tauri 2 + React**; mobile **React Native** (companheiro).
- Projeto de portfólio, sem fins de lucro, equipe pequena, backend e front em paralelo.
- Hospedagem inicial: **EC2 única** (perfil single-node).

**Estado (2026-11-19):** documentação convertida para **plan spec**. Sem código.
Spec ativa: `specs/000-foundation` (**draft**).

---

## 2. Fonte da verdade

| Conteúdo | Onde |
|---|---|
| Produto, índice e status das specs | `README.md` |
| Uma feature | `specs/NNN-nome/spec.md` + `plan.md` + `tasks.md` |
| Decisão transversal | `docs/decisions.md` (ADR) |
| Vocabulário | `docs/glossary.md` |
| Contrato | `docs/contract.md` — REST, gateway, sala, erros, auth |
| Modelo de dados | `docs/data-model.md` — schemas, RLS, grants |

`spec.md` responde **o quê/por quê**; `plan.md`, **como**; `tasks.md`, **execução**. Em conflito:
`docs/decisions.md` → `spec.md` → `plan.md`.

---

## 3. Como trabalhar (plan spec)

1. Leia `README.md` e a spec ativa. Se não houver spec para a tarefa, **pare e proponha uma**.
2. Não implemente nada com `spec.md` em `backlog`/`draft`: só depois de `approved`.
3. Escreva `plan.md` e `tasks.md` **ao iniciar** a spec, não antes.
4. Implemente uma tarefa por vez, marcando `tasks.md` (`[ ]` → `[~]` → `[x]`).
5. Mudou o contrato? PR em `contracts/` antes do código, aprovado pelos dois devs.
6. Terminou? Atualize `tasks.md`, a spec (se o escopo mudou) e `docs/decisions.md` (se decidiu algo).
7. Não abra uma segunda spec em paralelo sem pedir; uma entrega por vez.

Status: `backlog` → `draft` → `approved` → `in-progress` → `done`.

---

## 4. Decisões fechadas (não reabrir sem pedir)

| ID | Decisão |
|---|---|
| ADR-001 | Desktop **Tauri 2 + React + TS**; mobile **React Native** |
| ADR-002 | Plataformas: **Windows → mobile → Linux → macOS** |
| ADR-003 | Motor de mídia **híbrido** atrás da porta `MediaEngine` |
| ADR-004 | **Comunidade desde o MVP**; transmissão como prioridade |
| ADR-005 | Contrato **code-first**: Rust → `contracts/` |
| ADR-007 | **Vários participantes por usuário** (sessões de mídia independentes) |
| ADR-008 | **WebRTC/UDP** para mídia; WebSocket só controle |
| ADR-009 | **SFU próprio em Rust** (`str0m`), sem transcodificação |
| ADR-014 | No máximo **8 áudios** decodificados por cliente |
| ADR-015 | Áudio do jogo por **loopback do dispositivo de saída** |
| ADR-019 | **Egress** é a métrica de custo nº 1 |
| ADR-020 | Licença **AGPL-3.0-or-later** |
| ADR-021 | **Nada de injeção/hook** em processo de jogo |
| ADR-031 | Login próprio (e-mail + senha + verificação) no MVP; social depois |
| ADR-032/033 | Mídia em **us-east-2** (ADR-040); 50/8; simulcast 1080/720/540; Opus 48k |
| ADR-034 | Contrato v1 fechado; WS no Rust, sem ticket |
| ADR-038 | Sem clipes nem gravação de transmissão |
| ADR-039 | S3 de anexos em us-east-2 (SCP da organização) |
| ADR-040 | Região única us-east-2 (SCP bloqueia sa-east-1) |
| ADR-041 | E-mail transacional por SMTP (Mailpit dev, SES prod) |

Pendentes: **ADR-010** (frame vs RTP), **ADR-011** (dois PCs), **ADR-012** (simulcast),
**ADR-013** (codecs). Detalhe em `docs/decisions.md`.

---

## 5. Escopo e marcos

- **Escopo do produto:** specs `001`–`011`; `012` é escala (M9).
- **Beta Windows (M4):** `001`–`005` e `007`–`010`. **`006`** (jogo nativo) é M5; **`011`** (mobile) é M6.
- **M5** motor nativo Windows; **M6** mobile; **M7** Linux; **M8** macOS; **M9** escala.
- Não adiantar mobile, Linux ou macOS antes do marco correspondente.

---

## 6. Convenções

- **Docs e conversa em pt-BR; código em inglês** (identificadores, comentários, arquivos, rotas,
  tabelas, colunas, env vars).
- Rust **edition 2024**; `rustfmt` + `clippy -D warnings`.
- Erros de domínio com `thiserror`; `anyhow` só no binário.
- **Sem `unwrap`/`expect`** fora de testes e invariantes documentadas.
- `unsafe` proibido no workspace; exceção justificada só na captura do cliente.
- IDs **UUIDv7** na aplicação; protocolo em **snake_case**; erros `problem+json` com `code`.
- Commits em **Conventional Commits**, assunto no imperativo, corpo com o *porquê*.
- **Commits e PRs em inglês** (título, corpo e comentários); documentação e UI em pt-BR.
- **Não commitar, criar branch nem push sem pedido explícito.** Deixe no working tree e relate.
- **Nunca** commitar segredos, `.env`, chaves ou build.
- `str0m` é 0.x: **pin exato** + adaptador `raskol-rtc`.
- **Um PR por vez, sempre com base na `main`.** Nunca abrir PR empilhado (base = outra branch de
  feature): o merge cai na branch-base, não na `main`, e o trabalho "desaparece" sem erro. Se um
  PR depender de outro, espere o merge; se a stack já existir, **retargete a base para `main`
  antes de mergear** e confirme com `git cat-file -e origin/main:<arquivo>`.
- Dados: **SeaORM** no código; SQL puro só no arquivo de RLS embutido e no `session::bind`.

---

## 7. Regras de arquitetura que não se quebram

1. Nenhum frame de mídia em WebSocket, Redis, Postgres ou IPC do Tauri.
2. Nenhuma consulta a banco no caminho de mídia.
3. Permissão é verificada no **servidor**; o cliente só esconde a ação.
4. A UI não chama `fetch`/WS/WebRTC/`invoke` direto: passa por `core`/portas.
5. `packages/core` não importa React, Tauri nem DOM.
6. Feature não importa outra feature.
7. Nada de injeção/hook em jogo — só APIs oficiais de captura.
8. Dados via **SeaORM**; SQL só no arquivo de RLS/funções e em `session::bind`.

---

## 8. Estrutura

```
crates/            # backend
apps/raskol-server/
migrations/        # SeaORM Migrator (schema em Rust; RLS em SQL embutido)
contracts/         # gerado e commitado
client/            # workspace próprio: desktop, mobile, crates nativos
packages/          # TS compartilhado
tools/dev-server/  # mock do contrato
web/harness/       # teste do backend sem o app
specs/             # uma pasta por funcionalidade
docs/              # contract.md, decisions.md, glossary.md, data-model.md
```

---

## 9. Comandos (quando o workspace existir)

```bash
cargo fmt --check
cargo clippy --workspace --all-targets -- -D warnings
cargo nextest run --workspace
cargo deny check
docker compose up -d
sea-orm-cli migrate up
sea-orm-cli generate entity -o crates/raskol-store/src/entities
```

Ainda não há `Cargo.toml`, `docker-compose.yml` nem código. Não invente comando: crie a base ou pergunte.

---

## 10. Onde guardar cada coisa

| Conteúdo | Lugar |
|---|---|
| Feature nova | `specs/NNN-nome/spec.md` (+ plan/tasks ao iniciar) |
| Contrato front/back | `docs/contract.md` |
| Decisão transversal | `docs/decisions.md` |
| Termo novo | `docs/glossary.md` |
| Instruções de agente (back) | este arquivo |
| Instruções de agente (front) | `CLAUDE.md` |
| Notas locais | `scratch/` (ignorado) |
| Segredos/config local | `.env`, `config/local.toml` (ignorados) |

Não criar pasta chamada `AGENTS.md` nem `CLAUDE.md`: são arquivos reservados.

---

## 11. Não fazer

- Não implementar sem `spec.md` aprovada.
- Não escolher biblioteca de frontend por conta própria — proponha com prós/contras.
- Não trocar WebRTC por WebSocket/RTMP.
- Não usar SQL puro no código de aplicação (só migração/RLS/view). Não colocar token no JavaScript do WebView. Não introduzir Kubernetes no SFU, MCU ou transcodificação.
- Não ativar gravação, E2EE, LL-HLS ou cascade antes do marco.
- Não reintroduzir documentos guarda-chuva: uma feature = uma spec.

---

## 12. Registro de trabalho

| Data | O que foi feito |
|---|---|
| 2026-11-19 | Documentação inicial do backend (arquitetura, stack, features, dados, EC2). |
| 2026-11-19 | Consolidação em `FEATURES`/`BACKEND`/`STACK` (depois arquivados). |
| 2026-11-19 | Conversão para **plan spec**: 13 specs, `docs/decisions.md`, `docs/glossary.md`, `docs/data-model.md`. Spec ativa: 000-foundation. Sem código. |
| 2026-11-26 | M0 implementado: workspace Rust (edition 2024), `raskol-protocol` + `contracts/` gerados, servidor com health/ready/metrics/version/OpenAPI, config tipada, obs, migração SeaORM com schemas/funções/RLS, compose, `tools/dev-server` e `web/harness`, CI completo. |
