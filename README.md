# Raskol

Plataforma de comunicação em tempo real para jogadores: **comunidades, canais de texto e voz, DMs,
amigos, vídeo e transmissão de jogos**. Diferencial: transmissão em 1080p60 (depois 1440p60/4K60)
com baixo consumo no cliente e **egress baixo** no servidor.

Backend **Rust** com SFU próprio (`str0m`); desktop **Tauri 2 + React**; mobile **React Native**.
Projeto de portfólio, sem fins de lucro, equipe pequena.

**Estado:** M0 concluído; M1 em fechamento — auth, perfil, relações, gateway e MFA (`013`) antes da `002`.

---

## Specs

Uma spec por funcionalidade. `plan.md` e `tasks.md` são criados **ao iniciar** a spec; `000` e `001` já têm (fundação e próxima entrega).

| # | Spec | Entrega | Marco | Status |
|---|---|---|---|---|
| 000 | [foundation](./specs/000-foundation/spec.md) | repo, contrato v0, CI, ambiente, observabilidade | M0 | **done** |
| 001 | [identity](./specs/001-identity/spec.md) | conta, sessão, perfil, amigos, presença | M1/M3 | **in-progress** |
| 002 | [media-core](./specs/002-media-core/spec.md) | salas, sinalização, SFU, simulcast, QoE | M1–M2 | backlog |
| 003 | [voice](./specs/003-voice/spec.md) | voz em canal/DM, PTT, áudio, dispositivos | M2 | backlog |
| 004 | [video-camera](./specs/004-video-camera/spec.md) | câmera, grade, foco, assinatura seletiva | M2 | backlog |
| 005 | [screen-share](./specs/005-screen-share/spec.md) | compartilhar tela/janela, presets, assistir | M1–M2 | backlog |
| 006 | [game-streaming](./specs/006-game-streaming/spec.md) | jogo com 1 clique, áudio por processo, clipes | M5 | backlog |
| 007 | [community](./specs/007-community/spec.md) | servidores, canais, papéis, convites, moderação | M3 | backlog |
| 008 | [messaging](./specs/008-messaging/spec.md) | chat de canal/DM/sala, anexos, leitura | M3 | backlog |
| 009 | [desktop-client](./specs/009-desktop-client/spec.md) | shell Tauri, bandeja, updater, settings, i18n | M0–M4 | backlog |
| 010 | [notifications](./specs/010-notifications/spec.md) | desktop + push mobile, regra de dispositivo ativo | M4/M6 | backlog |
| 011 | [mobile](./specs/011-mobile/spec.md) | app RN, CallKit, segundo plano, assistir | M6 | backlog |
| 012 | [scale-ops](./specs/012-scale-ops/spec.md) | multi-nó, cascade, LL-HLS, gravação | M9 | backlog |
| 013 | [mfa](./specs/013-mfa/spec.md) | TOTP + recovery codes opcional por usuário | M1.5 | **approved** |

### Estado da documentação

| Item | Estado |
|---|---|
| Contrato v1 | **fechado** (ADR-034) |
| Modelo de dados + RLS | **fechado** (ADR-022/023/028–030) |
| ADRs | 001–034 registradas; **010–013** dependem dos spikes S1–S3 |
| Specs | `000` done · `001` in-progress · `013` approved · `002`–`012` backlog (plano/tarefas ao iniciar) |
| Pendências | spikes S1–S3; stack de UI (front); 4K/cascade/E2EE (futuro) |

---

## Primeiros passos

```bash
make up              # Postgres, Redis, SeaweedFS e coturn (healthy)
make migrate         # aplica a migração de bootstrap (schemas, funções, RLS)
make dev-keys        # gera as chaves Ed25519 locais em config/ (ignorado pelo git)
make mfa-key         # imprime uma chave base64 para RASKOL_MFA_ENCRYPTION_KEY
make run             # raskol-server em :8080
make test            # cargo nextest run --workspace
make gen-contracts   # regenera contracts/ e packages/contracts/src
make lint            # fmt + clippy -D warnings
```

Ou tudo de uma vez para desenvolvimento (cria `.env`/chaves se faltarem, sobe a infra, migra e roda o
servidor em foreground; `Ctrl+C` para o servidor, `make down` para os containers):

```bash
make dev
```

Frontend sem backend:

```bash
cargo run -p raskol-dev-server   # mock REST + gateway WS em :8787
# abra http://127.0.0.1:8787/ para o harness
```

---

## Como funciona (plan spec)

| Arquivo | Responde | Quando é escrito |
|---|---|---|
| `spec.md` | **o quê e por quê**: problema, resultado, escopo, requisitos, critérios de aceite | antes de aprovar |
| `plan.md` | **como**: fronteiras, dados, contrato, sequência, testes, riscos | ao iniciar a spec |
| `tasks.md` | **execução**: checklist pequeno e verificável | ao iniciar a spec |

Ciclo: `backlog` → `draft` → `approved` → `in-progress` → `done`.

Regras:

1. Nada de código antes de a `spec.md` estar **approved**.
2. `spec.md` não escolhe biblioteca; isso é `plan.md` + `docs/decisions.md`.
3. Contrato (`contracts/`) muda antes da implementação e é aprovado pelos dois devs.
4. Uma spec por PR/entrega; `tasks.md` é atualizado durante o trabalho.
5. Decisão transversal nova → `docs/decisions.md` (ADR), não espalhada em specs.
6. Documento substituído: remova; o histórico fica no git.

Template mínimo de `spec.md`:

```md
# NNN — Nome
> Status · Marco · Dono · Depende de

## Problema
## Resultado esperado
## Escopo (dentro / fora)
## Requisitos (RF / RNF)
## Critérios de aceite
## Contrato (resumo)
## Riscos
## Aberto
```

---

## Marcos

| Marco | Entrega |
|---|---|
| **M0** | fundação: contrato v0, workspace, CI, ambiente |
| **M1** | transmissão 1:1 (1 publica, 1 assiste) |
| **M1.5** | MFA opcional (TOTP + recovery codes) antes da mídia |
| **M2** | 1:N + voz + simulcast + QoE |
| **M3** | comunidade: canais, mensagens, DMs, presença |
| **M4** | beta fechado Windows: identidade, comunidade, chat, voz, vídeo, tela e desktop |
| **M5** | motor nativo Windows: jogo com 1 clique, 1440p60 |
| **M6** | mobile (Android → iOS), push (E5) |
| **M7** | Linux |
| **M8** | macOS |
| **M9** | escala: multi-nó, cascade, LL-HLS, gravação |

Plataformas: **Windows → mobile → Linux → macOS**.

---

## Estrutura do repositório

```text
crates/            # backend: domain, protocol, store, cache, auth, sfu, gateway, ...
apps/raskol-server/
migrations/        # SeaORM Migrator (schema em Rust)
contracts/         # gerado e commitado (OpenAPI + schemas WS + fixtures)
client/            # workspace próprio: desktop (Tauri), mobile (RN), crates nativos
packages/          # TS compartilhado: core, contracts, client, media-web, ...
tools/dev-server/  # mock do contrato
web/harness/       # teste do backend sem o app
specs/             # uma pasta por funcionalidade
docs/              # contract.md, decisions.md, glossary.md, data-model.md
```

---

## Referência

- [Decisões (ADR)](./docs/decisions.md) — o que não se reabre sem pedido.
- [Glossário](./docs/glossary.md) — SFU, ICE, simulcast, QoE, gateway…
- [Contrato](./docs/contract.md) — REST, gateway, sala, erros e auth.
- [Modelo de dados](./docs/data-model.md) — schemas, tabelas, RLS e grants.
- [Deploy](./docs/deploy.md) — host, systemd, script de deploy e action manual.
