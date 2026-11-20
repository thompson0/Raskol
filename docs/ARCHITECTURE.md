# Drocsid — Arquitetura

> **Status:** v2.0, rascunho unificado, aguardando validação dos dois devs (frontend e backend)
> **Última atualização:** 19/11/2026
> **Origem:** fusão de `ARCHITECTURE-frontend.md` (v1.0), `00-README.md` e `01-arquitetura.md`, com as decisões tomadas em 19/11/2026 (ver [§3](#3-registro-de-decisões))
> **Documentos relacionados:** `FEATURES.md` (próximo, unificado), `STACK.md` (depois; hoje a parte de backend está em `02-stack.md`)
> **Convenção:** decisões importantes vêm no formato ADR: contexto → alternativas → decisão → consequências. Itens marcados **[a validar]** dependem de aprovação dos dois devs (§7.10).

---

## Sumário

1. [Produto e escopo](#1-produto-e-escopo)
2. [Requisitos não funcionais](#2-requisitos-não-funcionais)
3. [Registro de decisões](#3-registro-de-decisões)
4. [ADRs principais](#4-adrs-principais)
5. [Visão geral do sistema](#5-visão-geral-do-sistema)
6. [Organização do repositório](#6-organização-do-repositório)
7. [Contrato cliente ↔ backend](#7-contrato-cliente--backend)
8. [Fluxos principais](#8-fluxos-principais)
9. [Arquitetura do cliente](#9-arquitetura-do-cliente)
10. [Arquitetura do backend](#10-arquitetura-do-backend)
11. [Segurança](#11-segurança)
12. [Observabilidade](#12-observabilidade)
13. [Estratégia de testes](#13-estratégia-de-testes)
14. [Roteiro integrado](#14-roteiro-integrado)
15. [Riscos e mitigações](#15-riscos-e-mitigações)
16. [Questões em aberto](#16-questões-em-aberto)
17. [Glossário](#17-glossário)

---

## 1. Produto e escopo

### 1.1 O que é

Plataforma de comunicação em tempo real para jogadores: comunidades com canais de texto e de voz, mensagens diretas, amigos, voz, vídeo, compartilhamento de tela e **transmissão de jogos**. Funcionalidades parecidas já existem no mercado; o diferencial do Drocsid é a **execução**:

- **Transmissão de jogo em 1080p60** (depois 1440p60 e 4K60) com latência baixa.
- **Consumo baixo de CPU, memória e rede** enquanto o jogo está rodando.
- **Custo por espectador baixo** no servidor (egress é a métrica de custo nº 1).

### 1.2 Modelo de produto (ADR-004)

| Camada | O que é | Persistência |
|---|---|---|
| **Comunidade** | Comunidades (na UI, "servidores"), canais de texto e de voz, DMs, amigos, papéis | Postgres |
| **Conversa** | Qualquer lugar com chat: canal de texto, DM, grupo de DM ou chat de uma sala | Postgres (mensagens persistentes por conversa) |
| **Sala** | Unidade de mídia no SFU. Todo canal de voz, chamada em DM ou sala por link é uma sala | Registro no Postgres; estado de mídia em memória no SFU |

A **sala** (desenho original do backend) é a peça de mídia por baixo da comunidade. A sala por link, aberta a convidados, continua existindo como funcionalidade ("assistir sem conta").

### 1.3 Prioridade

**A transmissão vem primeiro.** As primeiras entregas integradas são salas com compartilhamento de tela e voz (M1–M2). A comunidade com chat persistente entra no MVP logo em seguida (M3), antes do beta fechado (M4). Ver §14.

### 1.4 Consequências diretas para a arquitetura

| Observação | Consequência |
|---|---|
| O app passa a maior parte do tempo em segundo plano, ao lado de um jogo | Custo em repouso (RAM ociosa, wakeups, re-renderizações) importa tanto quanto o custo em uso |
| Transmitir jogo é o diferencial | Captura e codificação não podem depender só das APIs do navegador a longo prazo: APIs do SO e encoders de hardware (NVENC, AMF, Quick Sync, VideoToolbox) |
| O jogo usa a GPU intensamente | Encoder de hardware dedicado; frame na GPU do início ao fim, sem cópia para a CPU |
| Egress domina o custo de qualquer plataforma de vídeo | SFU sem transcodificação, simulcast, pausa de tracks invisíveis, mídia em servidor dedicado (não em cloud com egress caro) |
| Backend e frontend desenvolvidos em paralelo por pessoas diferentes | O contrato é o ponto de coordenação, com dono compartilhado e testes automáticos (§7.10) |
| Equipe pequena (projeto de portfólio entre amigos) | Evitar bases de UI paralelas sem necessidade; entregas incrementais demonstráveis |

### 1.5 Premissas

Validadas:

1. **P1 — Ordem de plataformas: Windows → Mobile (Android, depois iOS) → Linux → macOS.**
2. **P2 — Backend em paralelo**, desenvolvido por outro integrante; contrato como interface (§7).
3. **P3 — Sem E2EE e sem gravação no MVP**, com ganchos previstos (SFrame).
4. **P4 — Mobile como companheiro:** chat, voz, vídeo, notificações e **assistir** transmissões. Transmitir a tela do celular é futuro.

Adotadas como padrão até decisão contrária:

5. **P5 — Sem cliente web no navegador** como produto no início. Existe um harness web só para testes (§6).
6. **P6 — Limites de sala no MVP:** 50 participantes, 8 publicando; cada cliente decodifica no máximo 8 áudios simultâneos (ADR-014).

### 1.6 Não objetivos do MVP

- Transcodificação no servidor (o SFU nunca reencoda).
- Gravação de chamadas, transmissão para CDN (LL-HLS), cascade entre nós SFU.
- E2EE.
- 4K120, HDR, VRR.
- Overlay dentro do jogo e qualquer captura por injeção ou hook em processos de jogos.
- Monetização, feed social, descoberta pública, SSO corporativo.

---

## 2. Requisitos não funcionais

Os números são **metas iniciais**; os marcados como hipótese viram benchmark antes de virar capacidade.

### 2.1 Cliente

| Categoria | Meta inicial | Como medir |
|---|---|---|
| Latência de voz (boca → ouvido), mesma região | ≤ 150 ms | Estatísticas do `MediaEngine`: RTT + jitter buffer + captura/reprodução |
| CPU em chamada de voz (sem vídeo), desktop | ≤ 2–3% de um núcleo médio | Contadores do SO em cenário padronizado |
| CPU durante transmissão 1080p60 | Encoder de hardware; software só como fallback | Telemetria do encoder ativo |
| RAM ociosa (desktop, app na bandeja) | ≤ 150 MB somando os processos | Working set somado |
| Inicialização a frio | ≤ 2 s até a lista de comunidades renderizada a partir do cache | Marcação de desempenho |
| Rede em repouso | Só heartbeat e eventos; sem polling | Captura de tráfego |

### 2.2 Sistema (backend + cliente)

| ID | Requisito | Meta | Como medir |
|---|---|---|---|
| RNF-01 | Latência glass-to-glass da transmissão | **p95 ≤ 150 ms** na mesma região; ≤ 250 ms entre regiões | `abs-capture-time` + timestamp de renderização no cliente |
| RNF-02 | Tempo de entrada na sala | p95 ≤ 2 s do clique ao primeiro frame | Span de join no backend + marca no cliente |
| RNF-03 | Resiliência a perda | 3% de perda sem congelamento > 300 ms | Gerador de carga com simulação de rede |
| RNF-04 | Custo de egress | ≤ US$ 0,02/GB efetivo | Bytes de saída / fatura |
| RNF-05 | Capacidade por nó | **Hipótese:** 600 Mbps de egress a 60% de 1 Gbps | Benchmark S3 |
| RNF-06 | CPU do SFU | **Hipótese:** 500 Mbps por núcleo em frame mode | Benchmark S3 |
| RNF-07 | Reconexão | ≤ 5 s p95 | Testes de caos |
| RNF-08 | Disponibilidade | 99,5% no MVP (uma região) | Uptime + join sintético |

**Atributos de qualidade priorizados:** desempenho ao lado de jogos → confiabilidade das chamadas → custo de operação → manutenibilidade com equipe pequena → portabilidade.

### 2.3 Escada de qualidade da transmissão

A resolução sobe por tier sem mudar a arquitetura: mudam bitrate, encoder e capacidade.

| Tier | Resolução | fps | H.264 | Quando | Impacto |
|---|---|---|---|---|---|
| **Q1** | 1920×1080 | 60 | 4–6 Mbps | MVP | base |
| **Q2** | 2560×1440 | 60 | 8–12 Mbps | Com a captura nativa (M5) | ~2× egress |
| **Q3** | 3840×2160 | 60 | 15–25 Mbps (AV1 ajuda) | Depois do Linux (M7) | ~4× egress |
| **Q4** | 1080p/1440p | 120 | 8–14 Mbps | Oportunista | Pacing + tela de 120 Hz |

4K60 é opcional (opt-in). O padrão continua 1080p60/1440p60.

---

## 3. Registro de decisões

Status: **Aceita** (fechada), **Proposta** (falta spike, benchmark ou aprovação dos dois devs).

| ID | Decisão | Status | Origem |
|---|---|---|---|
| ADR-001 | Desktop em **Tauri 2** (UI React + TypeScript em DOM, processo nativo em Rust); mobile em **React Native**; núcleo TypeScript compartilhado | Aceita | Front |
| ADR-002 | Plataformas: **Windows → Mobile → Linux → macOS** | Aceita | Back (D5) |
| ADR-003 | Motor de mídia **híbrido** atrás da porta `MediaEngine`: WebView primeiro, nativo depois | Aceita | Front + Back |
| ADR-004 | Produto = **comunidade desde o MVP**; sala como unidade de mídia; **transmissão como prioridade** | Aceita | Decisão conjunta |
| ADR-005 | Contrato **code-first**: OpenAPI e schema do WS gerados a partir do Rust, commitados e revisados pelos dois | Aceita | Back |
| ADR-006 | Tempo real por **WebSocket**: gateway da conta + WS de sinalização por sala, mesmo envelope; **chat enviado pelo WS e persistido por conversa** | Proposta [a validar] | Back + decisão conjunta |
| ADR-007 | **Vários participantes por usuário** numa sala (ex.: voz pela WebView e tela pelo processo nativo) | Aceita | Front |
| ADR-008 | Mídia em **WebRTC (UDP/SRTP)**; WebSocket só para controle | Aceita | Back (D1) |
| ADR-009 | **SFU próprio em Rust** com `str0m`; sem MCU, sem transcodificação; 1 nó por sala no MVP | Aceita | Back (D2, D3) |
| ADR-010 | **Frame mode** do `str0m` no MVP; RTP mode como otimização medida | Proposta (S3) | Back (D7) |
| ADR-011 | Cliente **sempre ofertante**; PeerConnections separados para publicar e assinar | Proposta (S2) | Back (D8) |
| ADR-012 | **Simulcast de 3 camadas** (`h`/`m`/`l`) desde o MVP | Proposta (S2) | Back (D9) |
| ADR-013 | Codec de vídeo **H.264** (packetization-mode=1), VP8 de fallback, AV1 depois; áudio Opus 48 kHz | Proposta (S1/S2) | Back (D10) |
| ADR-014 | Cada cliente **decodifica no máximo 8 áudios** simultâneos | Aceita | Back |
| ADR-015 | Áudio do jogo por **loopback do dispositivo de saída** (WASAPI) | Aceita, com risco (§15) | Back |
| ADR-016 | Motor nativo do cliente: **`str0m` como cliente + GStreamer + `scap`** (versões no `STACK.md`) | Aceita | Back |
| ADR-017 | Erros em **`problem+json`** com extensões `code` e `retry_after_ms`; o mesmo `code` no WS | Aceita | Front |
| ADR-018 | Nomes de campo em **snake_case** no protocolo | Aceita | Back |
| ADR-019 | **Egress é a métrica de custo nº 1**; mídia em servidor dedicado, nunca atravessando cloud com egress caro | Aceita | Back (D12) |
| ADR-020 | Licença **AGPL-3.0-or-later** | Aceita | Back |
| ADR-021 | Sem injeção ou hooks em processos de jogos; captura só por APIs oficiais do SO | Aceita | Front + Back |

---

## 4. ADRs principais

### ADR-001 — Tauri no desktop, React Native no mobile

**Contexto.** React Native renderiza componentes nativos; Tauri é um processo Rust que abre a WebView do sistema e renderiza DOM. Eles não se combinam em tempo de execução. O suporte a WebRTC nas WebViews é desigual: completo no WebView2 (Windows), com bugs de permissão no WKWebView (macOS) e **desativado no WebKitGTK** (Linux).

**Alternativas avaliadas** (detalhe em `ARCHITECTURE-frontend.md` §3): RN em tudo (sem Linux, RN desktop atrasado); Tauri em tudo, inclusive mobile (UX e ecossistema de chamadas fracos no mobile); Electron + RN (RAM alta, contra o objetivo central); **Tauri + RN com núcleo TS compartilhado** ⭐; UI única com `react-native-web` (primitivas pobres para desktop).

**Decisão.**
- **Desktop:** Tauri 2, UI em React + TypeScript (DOM), processo nativo em Rust.
- **Mobile:** React Native + TypeScript.
- **Compartilhado:** núcleo TypeScript sem React e sem plataforma (domínio, casos de uso, estado, transporte, tipos gerados do contrato), hooks React e design tokens. Componentes visuais **não** são compartilhados.

**Consequências.** O Tauri só se justifica com um motor de mídia nativo em Rust a médio prazo (ADR-003). Para o backend a escolha é indiferente: o contrato é o mesmo em todas as plataformas. Gatilho de reavaliação: runtime CEF oficial e estável no Tauri.

### ADR-002 — Ordem de plataformas

**Decisão.** Windows (MVP) → Android → iOS → Linux → macOS.

**Consequências.**
- Mobile vem logo depois do Windows porque é onde está o público. No escopo de companheiro (P4) ele usa WebRTC nativo do RN e não precisa de captura.
- **Linux antes do macOS** significa enfrentar primeiro a plataforma mais cara: sem WebRTC na WebView, o Linux precisa do motor nativo **inteiro**, inclusive recepção e exibição de vídeo (§9.4, risco em §15).
- O macOS chega por último, mas é o mais barato: voz e recepção pela WKWebView, captura nativa (ScreenCaptureKit).

### ADR-003 — Motor de mídia híbrido

**Contexto.** O motor de mídia (captura, processamento, codificação, transporte, decodificação, reprodução) concentra o diferencial e quase todo o custo de CPU e GPU. O problema difícil do caminho nativo é **exibir** vídeo remoto dentro de uma UI em WebView: mandar frames pela IPC custa ~190 MB/s em 1080p60 (inviável); superfície nativa sobreposta dá problemas de camadas, DPI e acessibilidade; deixar a WebView decodificar é simples e eficiente onde há WebRTC.

**Decisão.** Implementação incremental atrás de uma porta única `MediaEngine` (§9.2):

```
FM1  WebView faz tudo: voz, câmera, tela via getDisplayMedia            → Windows (MVP)
FM2  Publicação de tela/jogo nativa: scap/WGC + encoder de hardware
     (GStreamer) + str0m como cliente, como participante separado
     (ADR-007). Recepção e exibição continuam na WebView                 → Windows (M5)
 ──  Mobile: MobileMediaEngine (WebRTC nativo do React Native)           → M6
FM3  Linux: motor nativo completo (voz, captura, publicação, recepção
     e exibição), porque o WebKitGTK não tem WebRTC                      → M7
FM4  macOS: voz e recepção pela WKWebView + captura nativa
     (ScreenCaptureKit) desde o lançamento                               → M8
```

A UI **nunca** sabe qual implementação está ativa: `WebMediaEngine`, `NativeMediaEngine` (Rust) ou `MobileMediaEngine` (RN).

**Consequências.**
- Frames de áudio e vídeo **nunca** atravessam a IPC do Tauri; pela IPC passam só controle, metadados e estatísticas.
- A variante "frames da captura nativa injetados na WebView via Insertable Streams" (marco Q2 do `02-stack.md`) **fica excluída**, porque exige mover frames pela IPC.
- O processo nativo abre **a própria conexão de sinalização** e o próprio PeerConnection; SDP e ICE não passam pela UI.

### ADR-004 — Comunidade desde o MVP, transmissão como prioridade

**Contexto.** Os documentos de origem descreviam produtos diferentes: o frontend, uma plataforma de comunidade (comunidades, canais, DMs, amigos, chat persistente); o backend, salas de transmissão por link com convidados e chat efêmero.

**Alternativas.** (1) Só salas por link, comunidade no futuro; (2) salas no MVP e comunidade depois; (3) **comunidade desde o MVP**.

**Decisão.** Alternativa 3, com a **transmissão como prioridade de entrega**: M1–M2 entregam salas com tela e voz; M3 entrega a comunidade com chat persistente; o MVP fecha no beta (M4).

**Consequências.**
- O escopo do backend cresce bastante em relação ao `03-features.md`: contas, comunidades, canais, papéis, mensagens persistentes, DMs, amizades, estado de leitura, uploads, gateway da conta e (no M6) push. **O cronograma do backend precisa ser refeito** com isso.
- O frontend desenvolve a comunidade contra o mock (`tools/dev-server`) em paralelo às entregas de mídia do backend.
- A sala por link com convidados continua como funcionalidade.

### ADR-005 — Contrato code-first

**Contexto.** Duas frentes em paralelo precisam de uma fonte única de verdade para os tipos de mensagens.

**Alternativas.** Schema-first (schema neutro gera Rust e TS) ou **code-first** (tipos Rust geram os schemas).

**Decisão.** Code-first:
- Os tipos do protocolo vivem numa crate Rust sem I/O (`drocsid-protocol`, §6) [a validar], usada pelo servidor **e** pelo motor nativo do cliente.
- O REST é descrito em **OpenAPI 3.1** gerado a partir do código; o WS é descrito em **JSON Schema** gerado a partir dos mesmos tipos. As ferramentas ficam no `STACK.md`.
- Os schemas gerados são **commitados** em `contracts/`. O CI falha se o arquivo commitado divergir do gerado.
- O cliente TS gera seus tipos e validadores a partir de `contracts/`.

**Consequências.** O artefato revisado em todo PR de contrato é o **diff dos schemas**, não o Rust. A governança da §7.10 continua valendo: mudança de contrato exige aprovação dos dois devs. Quando o frontend precisar de um endpoint antes de o backend implementá-lo, ele propõe o PR com o tipo Rust (sem implementação) para fechar o contrato primeiro.

### ADR-006 — Topologia de WebSocket e chat persistente [a validar]

**Contexto.** O backend definiu um WebSocket por sala (`/v1/ws`), com ticket de uso único e envelope `{v,id,type,ts,data}`, e chat efêmero (`chat.send`). Com a comunidade no MVP (ADR-004), DMs, canais de texto, presença e notificações precisam chegar ao cliente **fora de qualquer sala**.

**Decisão.** Duas conexões WebSocket com **o mesmo protocolo** (envelope, autenticação por ticket, códigos de erro):

| Conexão | Rota | Escopo | Carrega |
|---|---|---|---|
| **Gateway da conta** | `/v1/gateway` | Uma por sessão do app, aberta enquanto o usuário está logado | Chat (enviar, editar, apagar, reagir), "digitando", leitura, presença, eventos da comunidade, estado de voz dos canais, chamadas em DM |
| **Sinalização da sala** | `/v1/ws` | Uma por participante em sala (ADR-007), aberta só durante a chamada | SDP, ICE, tracks, camadas, pausa, estado de mudo/ensurdecer, QoE |

- **Chat:** enviado pelo gateway (`chat.send` com `nonce`), **persistido no Postgres por conversa** e distribuído como evento. O histórico é lido por REST, com paginação por cursor.
- O chat de uma sala é uma conversa como outra qualquer e também passa pelo gateway. Convidados recebem um gateway com escopo limitado.
- REST fica para leitura (histórico, perfis), administração (comunidades, canais, papéis, convites), autenticação e upload.

**Consequências.** A sinalização desenhada pelo backend (`01-arquitetura.md` §12.2) continua igual, só sem `chat.send`. O gateway é trabalho novo do backend (crate `drocsid-gateway`, §10.1).

### ADR-007 — Vários participantes por usuário

**Contexto.** No motor híbrido (ADR-003), a voz pode estar na WebView e a transmissão no processo nativo, com PeerConnections independentes. O mesmo usuário também pode estar em dois dispositivos.

**Decisão.** Na sala, a identidade de mídia é o **participante** (`participant_id`), não o usuário. Um usuário pode ter vários participantes na mesma sala, cada um com sua conexão de sinalização, seus PCs e um campo `kind` (`main`, `native_publisher`). A UI agrupa os participantes por `user_id`.

**Consequências.**
- SFU, presença da sala e tokens de sala usam `participant_id`. A tabela de associação persistente (`room_members`) continua por usuário; sessões de mídia não vão para o Postgres.
- Os limites (8 publicadores, 50 participantes) contam **usuários**; o participante `native_publisher` não consome vaga extra.
- O participante nativo assina zero tracks (só publica). Um usuário não recebe a própria transmissão de volta.

---

## 5. Visão geral do sistema

### 5.1 Contexto

```mermaid
flowchart LR
    J["Jogador<br/>desktop / mobile"] -->|"comunidade, chat, voz, transmissão"| D["Drocsid"]
    G["Convidado<br/>(link de sala)"] -->|"assiste + chat da sala"| D
    D -->|"e-mail / OIDC"| IDP["Provedor de identidade / e-mail"]
    D -->|"anexos, avatares"| OBJ["Object storage"]
    D -->|"push (M6)"| PUSH["APNs / FCM"]
    D -->|"métricas / traces"| OBS["Observabilidade"]
```

### 5.2 Containers

```mermaid
flowchart TB
    subgraph CLIENTE["Clientes"]
        subgraph DESK["Desktop — Tauri 2"]
            UI_D["UI React (DOM)<br/>+ WebMediaEngine"]
            RUST["Processo Rust<br/>shell + drocsid-media (FM2+)"]
        end
        MOB["Mobile — React Native<br/>+ MobileMediaEngine"]
        HARNESS["Harness web (dev)"]
    end

    subgraph CONTROLE["Plano de controle (cloud)"]
        API["API REST (axum)"]
        GW["Gateway da conta (WS)"]
        SIG["Sinalização da sala (WS)"]
        COORD["Coordenador<br/>afinidade de sala"]
    end

    subgraph MIDIA["Plano de mídia (dedicado)"]
        SFU["SFU str0m<br/>7881/udp"]
        TURN["coturn"]
    end

    subgraph DADOS["Dados"]
        PG[("Postgres")]
        RD[("Redis")]
        S3[("S3 / MinIO")]
    end

    UI_D -->|"HTTPS / WSS"| API & GW & SIG
    RUST -->|"WSS (participante nativo)"| SIG
    MOB -->|"HTTPS / WSS"| API & GW & SIG
    HARNESS --> API & SIG
    API --> PG & RD & S3
    GW --> PG & RD
    SIG --> COORD --> RD
    SIG -->|"comandos"| SFU
    SFU -->|"eventos / stats"| SIG
    UI_D -.->|"SRTP/UDP"| SFU
    RUST -.->|"SRTP/UDP"| SFU
    MOB -.->|"SRTP/UDP"| SFU
    UI_D -.->|"fallback"| TURN -.-> SFU
    UI_D -->|"upload pré-assinado"| S3
```

No MVP, API, gateway, sinalização e SFU rodam no mesmo binário (`drocsid-server`); as crates já têm fronteiras para separar processos depois (controle em cloud, SFU em dedicado).

### 5.3 Planos de comunicação

| Plano | Transporte | Conteúdo | Quem fala |
|---|---|---|---|
| **Controle** | HTTPS + WSS | Autenticação, comunidade, chat, presença, SDP, ICE | Cliente ↔ API / gateway / sinalização |
| **Mídia** | SRTP sobre UDP (TURN/TLS 443 como fallback) | Áudio e vídeo | Cliente ↔ SFU, **nunca** via WebSocket |
| **Dados de mídia** | DataChannel (futuro) | Reações de baixa latência | Cliente ↔ SFU |
| **Operação** | OTLP / scrape | Métricas, traces, logs | Serviços → coletores |

**Regra dura:** nenhum frame de mídia cruza um WebSocket nem a IPC do Tauri.

---

## 6. Organização do repositório

**Monorepo único**: uma mudança de contrato quebra o build dos dois lados no mesmo PR. O cliente Rust tem **workspace Cargo próprio** para não acoplar as toolchains de Windows/Android/iOS ao CI do backend.

```
drocsid/
├── Cargo.toml                       # workspace Rust do backend
├── rust-toolchain.toml
├── crates/                          # backend
│   ├── drocsid-protocol/            # tipos do contrato (REST + WS), sem I/O — fonte do code-first [a validar]
│   ├── drocsid-domain/              # entidades, IDs, erros, traits de repositório
│   ├── drocsid-config/
│   ├── drocsid-store/               # Postgres
│   ├── drocsid-cache/               # Redis
│   ├── drocsid-auth/
│   ├── drocsid-obs/
│   ├── drocsid-rtc/                 # adaptador fino sobre str0m
│   ├── drocsid-sfu/
│   ├── drocsid-signaling/           # WS da sala
│   ├── drocsid-gateway/             # WS da conta [novo, ADR-006]
│   ├── drocsid-api/                 # REST + geração do OpenAPI
│   └── drocsid-testkit/             # fakes, fixtures de SDP, gerador de carga
├── apps/
│   └── drocsid-server/              # binário único (api + gateway + sinalização + sfu)
├── migrations/                      # migrações SQL versionadas
│
├── client/                          # tudo que roda na máquina do usuário
│   ├── Cargo.toml                   # workspace Rust do cliente
│   ├── desktop/                     # app Tauri
│   │   ├── src/                     # UI React: app/, features/, components/, platform/
│   │   └── src-tauri/               # crate Rust do app: setup, comandos, permissões
│   ├── mobile/                      # app React Native (M6)
│   └── crates/
│       ├── drocsid-media/           # motor nativo (FM2+): str0m cliente, encoder, pipeline
│       ├── drocsid-capture/         # captura por SO: WGC/DXGI, PipeWire, ScreenCaptureKit
│       └── tauri-plugin-drocsid-media/
│
├── packages/                        # TypeScript compartilhado
│   ├── contracts/                   # tipos e validadores TS gerados de contracts/ (não editar à mão)
│   ├── core/                        # domínio, casos de uso, stores, portas — TS puro, sem React
│   ├── client/                      # adaptadores: HTTP, gateway WS, reconexão
│   ├── media-web/                   # WebMediaEngine (WebRTC da WebView)
│   ├── react-bindings/              # hooks React sobre o core (servem a DOM e RN)
│   ├── design-tokens/
│   └── test-kit/                    # fakes das portas, fábricas de dados, gateway em memória
│
├── contracts/                       # GERADO e commitado: openapi.json, ws-gateway.schema.json,
│                                    # ws-signaling.schema.json, fixtures/ de exemplo
├── tools/
│   └── dev-server/                  # mock do contrato para o frontend (gateway + REST)
├── web/
│   └── harness/                     # página de teste em navegador (publica e assina sem o app)
└── docs/
```

- O motor nativo depende de `drocsid-protocol` por caminho relativo, sem entrar no workspace do backend.
- Dentro de `client/desktop/src/features/`, cada feature é uma fatia vertical e **não importa outra feature**.
- **Mock vs harness:** o `dev-server` deixa o frontend independente do ritmo do backend nas funcionalidades de comunidade; o harness testa o backend real sem o app. Para mídia, o frontend usa o SFU real desde o M1.

---

## 7. Contrato cliente ↔ backend

### 7.1 Princípios

- **Code-first** (ADR-005); schemas gerados e commitados em `contracts/`.
- **Versionamento:** `/v1` nas rotas REST; subprotocolo `drocsid.v1` e campo `v` no envelope WS. Campo novo opcional não muda a versão; mudança incompatível exige nova versão e período de convivência.
- **Tolerância no cliente:** campos desconhecidos são ignorados; valor de enum desconhecido vira `unknown`, nunca erro.
- **snake_case** em todos os nomes de campo (ADR-018); o cliente usa os tipos gerados sem conversão.
- **IDs:** UUIDv7 gerado pela aplicação, serializado como string.
- **Datas:** RFC 3339 em UTC nos payloads; `ts` do envelope em epoch ms.
- **Paginação por cursor** (por ID), nunca por offset.
- **Idempotência:** comandos de criação levam `nonce` gerado pelo cliente; reenvio não duplica e o `nonce` casa o evento com o item otimista local.

### 7.2 Canais

| Canal | Uso |
|---|---|
| **REST** (`/v1/...`) | Autenticação, leitura de histórico e perfis, administração da comunidade, convites, upload (URL pré-assinada), salas por link, configuração de ICE, catálogo de jogos |
| **Gateway da conta** (`/v1/gateway`) | Chat, presença, "digitando", leitura, eventos da comunidade, estado de voz, chamadas em DM |
| **Sinalização da sala** (`/v1/ws`) | SDP, ICE, tracks, camadas, pausa, mudo/ensurdecer, QoE |
| **Mídia** (WebRTC) | Áudio e vídeo |

### 7.3 REST (esboço; a lista final é o OpenAPI)

| Grupo | Rotas principais |
|---|---|
| Autenticação | `POST /v1/auth/register`, `/login`, `/refresh`, `/logout`, `/guest`, `/verify-email`, `/password-reset` |
| Usuário | `GET/PATCH /v1/users/@me`, `GET /v1/users/{id}` |
| Relações | `GET /v1/relationships`, `PUT/DELETE /v1/relationships/{user_id}` (amizade, pedido, bloqueio) |
| Comunidades | `POST /v1/guilds`, `GET/PATCH/DELETE /v1/guilds/{id}`, membros, papéis, banimentos |
| Canais | `POST /v1/guilds/{id}/channels`, `PATCH/DELETE /v1/channels/{id}` |
| Convites | `POST /v1/channels/{id}/invites`, `GET/POST /v1/invites/{code}` |
| Conversas | `POST /v1/dms` (abre DM ou grupo), `GET /v1/conversations/{id}/messages?before=&after=&limit=` |
| Anexos | `POST /v1/attachments` → URL pré-assinada de upload |
| Voz e salas | `POST /v1/channels/{id}/voice/join`, `POST /v1/dms/{id}/call`, `POST /v1/rooms` (sala por link), `GET/PATCH/DELETE /v1/rooms/{id}`, `POST /v1/rooms/{id}/join` |
| Tempo real | `POST /v1/gateway/ticket` |
| Infra | `GET /v1/ice`, `GET /v1/games/catalog` (M5), `/healthz`, `/readyz`, `/metrics`, `/version`, `/openapi.json` |

Todo join de mídia (`voice/join`, `call`, `rooms/{id}/join`) devolve o mesmo formato: `{ticket, ws_url, ice_servers, region, room_id}`.

**Previsto (não MVP):** `POST /v1/whip/{room}` para publicar via WHIP (OBS e encoders compatíveis), no mesmo SFU e com o mesmo contrato de tracks.

### 7.4 Envelope WebSocket (comum às duas conexões)

```jsonc
{ "v": 1, "id": "<uuid>", "type": "chat.send", "ts": 1763500000000, "data": { /* payload */ } }
```

- Primeira mensagem obrigatória: `session.auth {ticket}` (ticket de uso único, TTL 30 s). Sem ela, a conexão fecha em 5 s com `4401`. **Nunca** token na query string.
- `id` correlaciona requisição e resposta; a resposta de sucesso tem `type` próprio (ex.: `chat.sent`), o erro tem `type: "error"`.
- Mensagem fora do schema → `error` com `code`; a conexão continua.
- Heartbeat `ping`/`pong` a cada 15 s; 3 sem resposta encerram a sessão.
- Limite de 30 mensagens/s por conexão (throttle com erro `rate_limited`, sem derrubar).
- JSON texto no MVP. Formato binário só se a medição justificar.

### 7.5 Gateway da conta (`/v1/gateway`) [a validar]

**Cliente → servidor**

| Tipo | Dados |
|---|---|
| `session.auth` | `{ticket}` |
| `chat.send` | `{conversation_id, nonce, content, reply_to_id?, attachment_ids?}` |
| `message.edit` | `{message_id, content}` |
| `message.delete` | `{message_id}` |
| `reaction.add` / `reaction.remove` | `{message_id, emoji}` |
| `typing.start` | `{conversation_id}` (no máximo a cada ~8 s) |
| `read.ack` | `{conversation_id, message_id}` |
| `presence.set` | `{status: online \| idle \| dnd \| invisible, activity?}` |
| `subscribe` | `{guild_ids?, conversation_ids?}` (assinatura preguiçosa de presença e "digitando" do que está visível) |
| `ping` | `{}` |

**Servidor → cliente**

| Tipo | Dados |
|---|---|
| `session.ready` | Estado inicial enxuto: usuário, comunidades e canais, DMs, estados de leitura, estados de voz |
| `chat.sent` | `{message}` (resposta ao `chat.send`, com o mesmo `id`) |
| `message.created` / `message.updated` / `message.deleted` | `{message}` / `{message}` / `{conversation_id, message_id}` |
| `reaction.updated` | `{message_id, emoji, count, me}` |
| `typing.started` | `{conversation_id, user_id}` |
| `read_state.updated` | `{conversation_id, last_read_message_id, mention_count}` (sincroniza dispositivos) |
| `presence.updated` | `{user_id, status, activity?}` |
| `voice_state.updated` | `{room_id, channel_id?, user_id, self_mute, self_deaf, streaming}` |
| `guild.*`, `channel.*`, `member.*`, `relationship.*` | Mudanças na comunidade e nas relações |
| `call.ringing` / `call.ended` | Chamada em DM |
| `error` | `{code, message, retryable, retry_after_ms?}` |
| `pong` | `{}` |

**Reconexão:** novo ticket → novo `session.ready`. O cliente busca as mensagens que faltaram nas conversas abertas por REST (`?after=<último id>`). Sem buffer de replay no servidor no MVP. [a validar]

### 7.6 Sinalização da sala (`/v1/ws`)

Igual ao desenho do backend (`01-arquitetura.md` §12.2), sem `chat.send` e com estado de voz:

**Cliente → servidor:** `session.auth {ticket}`, `publish.offer {sdp, tracks:[{track_id, kind, source, mid, rids}]}`, `subscribe.offer {sdp, subs:[{track_id, mid}]}`, `unsubscribe {track_ids}`, `ice.candidate {pc: "pub" | "sub", candidate}`, `track.layer {track_id, rid | "auto"}`, `track.pause {track_ids, paused}`, `voice.state {self_mute, self_deaf}`, `ping`, `leave`.

**Servidor → cliente:** `session.ready {participant_id, room, participants[], tracks[]}`, `publish.answer {sdp, track_ids}`, `subscribe.answer {sdp}`, `sdp.invalid {pc, reason}`, `ice.candidate`, `track.added {track_id, participant_id, user_id, kind, source, codecs, rids}`, `track.removed`, `peer.joined` / `peer.left`, `track.layer.changed {track_id, rid, reason}`, `qoe {track_id, rtt_ms, loss_pct, freeze_count}` (a cada 5 s), `room.closed {reason}`, `pong`, `error`.

**Metadados de track:** `kind` (`audio` | `video`) e `source` (`microphone`, `camera`, `screen`, `screen_audio`). No máximo 2 m-lines de vídeo e 2 de áudio por participante (ex.: câmera + tela, mic + áudio do jogo).

### 7.7 Negociação SDP

| PC | Direção | Conteúdo |
|---|---|---|
| `pc-pub` | cliente → SFU | tela (simulcast `h`/`m`/`l`), câmera, áudio do jogo, mic |
| `pc-sub` | SFU → cliente | uma m-line recvonly por track assinada |

- **O cliente sempre oferta** (elimina glare); o servidor só anuncia `track.added` e o cliente decide quando renegociar, agrupando eventos por 150–300 ms.
- PCs separados: um `subscribe` com falha não derruba o `publish`, e o ICE restart fica isolado.
- No máximo **1 oferta pendente por PC** (`409 offer_in_flight`). `unsubscribe` reusa a m-line com `inactive`.
- Validação do servidor: `mid` existe e a direção bate, `kind` bate, `track_id` único, codec na allowlist, SDP ≤ 64 KB, ≤ 32 m-lines, ≤ 64 candidatos.

| Item | MVP |
|---|---|
| Vídeo | H.264 `packetization-mode=1`; VP8 de fallback |
| Áudio | Opus 48 kHz, `ptime=20`, FEC in-band; mic mono com DTX; jogo estéreo sem DTX |
| Simulcast | `a=simulcast:send h;m;l` |
| RTCP-FB | `nack`, `nack pli`, `ccm fir`, `transport-cc`, `goog-remb` |
| Extensões | mid, rid, repaired-rid, abs-send-time, transport-wide-cc, **abs-capture-time** (mede RNF-01), audio-level |
| Bundle | `max-bundle` |

### 7.8 Tokens

| Token | Formato | TTL | Uso |
|---|---|---|---|
| **Access token** | JWT EdDSA (Ed25519), `aud: "api"`, `sub: user_id` | 10 min | REST e emissão de tickets |
| **Refresh token** | Opaco, rotativo (o anterior é invalidado) | Longo | Fica no armazenamento seguro do SO |
| **Ticket de WS** | Opaco, uso único (`GETDEL` no Redis) | 30 s | Primeira mensagem de cada WS |
| **Token de sala** | JWT EdDSA, `aud: "sfu"`, `room`, `participant_id`, `role` (`host` \| `participant` \| `viewer`), `grants` (`publish_audio`, `publish_video`, `publish_screen`, `subscribe`) | 10 min | Validado **offline** pelo SFU |

Revogação: `jti` numa denylist no Redis com TTL igual ao tempo restante. Convidados recebem identidade efêmera (`/v1/auth/guest`, device id) com escopo limitado: salas por link e chat dessas salas.

### 7.9 Erros

- **REST:** `application/problem+json` com `type`, `title`, `status`, `detail`, `trace_id` e as extensões **`code`** (estável, tratável por programa, ex.: `rate_limited`, `missing_permission`, `room_mismatch`) e **`retry_after_ms`** quando aplicável.
- **WS:** `{code, message, retryable, retry_after_ms?}`, com os mesmos valores de `code`.
- Rate limits também em cabeçalhos HTTP; o cliente respeita `retry_after_ms`.

### 7.10 Governança do contrato

1. **Fonte única:** os tipos do protocolo em Rust; os schemas gerados em `contracts/`. Nenhum lado define tipos de mensagem fora disso.
2. **Dono compartilhado:** todo PR que altera `contracts/` precisa da aprovação dos **dois** devs.
3. **Contrato antes do código:** funcionalidade que precisa de endpoint ou evento novo começa com o PR do contrato.
4. **CI dos dois lados:** o schema commitado precisa bater com o gerado; os tipos TS gerados precisam compilar.
5. **Fixtures de exemplo** versionadas em `contracts/fixtures/`, usadas pelos testes do backend, do mock e do cliente.
6. **Mock como implementação de referência temporária:** o cliente aponta para mock, backend local ou staging por configuração, funcionalidade por funcionalidade.

---

## 8. Fluxos principais

### 8.1 Entrar num canal de voz

```mermaid
sequenceDiagram
    autonumber
    participant C as Cliente
    participant A as API
    participant R as Redis
    participant S as Sinalização
    participant F as SFU
    participant G as Gateway

    C->>A: POST /v1/channels/{id}/voice/join
    A->>A: autoriza (permissão "conectar")
    A->>R: SET ticket:{id} (TTL 30 s)
    A-->>C: {ticket, ws_url, ice_servers, room_id}
    C->>S: WSS /v1/ws + session.auth {ticket}
    S->>R: GETDEL ticket:{id}
    S->>F: AttachParticipant{room, participant, grants}
    S-->>C: session.ready {participant_id, participants, tracks}
    S->>G: voice_state (via Redis pub/sub)
    G-->>C: voice_state.updated (para os membros da comunidade)
```

### 8.2 Publicar e assinar

Publicar: o cliente captura, cria `pc-pub`, envia `publish.offer` com o mapa `mid → track_id` e os `rids`; o SFU responde `publish.answer`; ICE por trickle; com o ICE conectado, o SFU passa a receber e rotear.

Assinar: o servidor anuncia `track.added`; o cliente agrupa por ~200 ms e envia `subscribe.offer`; o SFU pede keyframe da camada escolhida e **só encaminha a partir do keyframe**.

**Transmissão nativa (FM2):** o processo Rust pede um ticket próprio (comando Tauri → REST com o access token do keychain), entra como participante `native_publisher` (ADR-007) e publica pelo próprio `pc-pub`. A UI só recebe estado e estatísticas pela IPC.

### 8.3 Enviar mensagem

```
Usuário envia ─► core: mensagem otimista (pending, nonce)
              └► gateway: chat.send {conversation_id, nonce, content}
                    ─► backend: valida permissão, persiste no Postgres, publica no Redis
                    ─► chat.sent {message} (resposta, mesmo id) ─► core: confirma pelo nonce
                    ─► message.created para os outros membros e sessões
Erro ou timeout ─► mensagem marcada como "falhou", com reenviar (mesmo nonce, sem duplicar)
```

### 8.4 Falhas e reconexão

| Falha | Comportamento |
|---|---|
| Queda de rede do cliente | ICE restart no PC afetado em 1, 3 e 8 s; assinaturas retomam; o publish mantém o track |
| Sem retorno em 20 s | Sessão de mídia encerrada; presença da sala expira (TTL 30 s) |
| Gateway cai | Reconecta com backoff; novo `session.ready`; mensagens faltantes por REST |
| UDP bloqueado | TURN/TLS 443; se indisponível, erro claro `network_udp_blocked` |
| Congestão no assinante | Desce a camada; o áudio é preservado; se persistir, corta o vídeo e mantém o áudio |
| Publicador sai | `track.removed`; assinantes renegociam para `inactive` |
| Host sai (sala por link) | Sala sobrevive 5 min, ou fecha se `visibility=closed`. Salas de canal de voz são permanentes |

---

## 9. Arquitetura do cliente

### 9.1 Camadas e regras de dependência

Estilo **portas e adaptadores**, de forma pragmática: o núcleo define interfaces só para o que varia por plataforma ou por backend.

| Camada | Pacote(s) | Responsabilidade | Pode depender de |
|---|---|---|---|
| Contratos | `packages/contracts` | Tipos e validadores gerados | nada |
| Domínio | `core/domain` | Entidades e regras puras (permissões, ordenação, menções) | contratos |
| Aplicação | `core/app` | Casos de uso, stores, aplicação de eventos | domínio, interfaces das portas |
| Portas | `core/ports` | `ApiTransport`, `GatewayTransport`, `MediaEngine`, `KeyValueStorage`, `SecureStorage`, `PlatformShell`, `Notifier`, `Clock` | domínio |
| Adaptadores | `client`, `media-web`, `client/desktop/src/platform`, crates Rust | Implementações das portas | portas, contratos, libs |
| Bindings | `react-bindings` | Hooks React | aplicação |
| UI | `client/desktop/src`, `client/mobile/src` | Renderização, interação, acessibilidade | bindings, design tokens |
| Composição | `*/src/app` | Instancia adaptadores e injeta no core | todos |

**Regras (lint de fronteiras no CI):**
1. `core` não importa React, React Native, Tauri, DOM nem Node.
2. A UI **não chama** `fetch`, WebSocket, `invoke` nem WebRTC diretamente.
3. Código gerado nunca é editado à mão.
4. Features de UI não importam umas às outras.
5. Dependência nova no `core` exige justificativa no PR.
6. Textos da UI sempre por chaves de tradução (pt-BR e inglês).

### 9.2 Porta `MediaEngine` (esboço)

```ts
interface MediaEngine {
  readonly capabilities: MediaCapabilities;   // { nativeCapture, hwEncoders, … }
  connect(params: MediaSessionParams): Promise<MediaSession>;   // ticket + ws_url + ice_servers
  listDevices(kind: DeviceKind): Promise<MediaDevice[]>;
  onDevicesChanged(cb: () => void): Unsubscribe;
  listCaptureSources(filter?: CaptureSourceFilter): Promise<CaptureSource[]>;
}

interface MediaSession {
  publishMicrophone(opts: MicOptions): Promise<LocalTrack>;
  publishCamera(opts: CameraOptions): Promise<LocalTrack>;
  publishScreen(source: CaptureSource, opts: ScreenShareOptions): Promise<LocalTrack>;
  subscribe(trackId: TrackId, prefs: SubscriptionPrefs): Promise<RemoteTrack>;
  setSubscriptionPrefs(trackId: TrackId, prefs: SubscriptionPrefs): void;   // camada, pausa
  setVoiceState(state: { selfMute: boolean; selfDeaf: boolean }): void;
  stats(): AsyncIterable<SessionStats>;   // getStats local + evento qoe do servidor
  close(): Promise<void>;
}
```

- A sinalização da sala é **interna** a cada implementação: `WebMediaEngine` fala com `/v1/ws` em TS; o motor nativo fala em Rust, usando `drocsid-protocol`.
- Um `RemoteTrack` é exibido por um componente de vídeo de cada plataforma, que recebe um handle opaco. A UI não manipula `MediaStream`.
- Tiles fora da tela, janela minimizada ou modo jogo → `track.pause` ou camada baixa (economia direta de egress e de decode).
- Só 8 áudios decodificados por vez (ADR-014): o cliente prioriza quem está falando, pelo audio-level.

### 9.3 Estado e fluxo de dados

```
Evento do gateway ─┐
                   ├─► core: reducers puros ─► stores normalizadas ─► seletores ─► UI
Resposta REST ─────┘                                  ▲
Ação do usuário ─► caso de uso ─► atualização otimista ┘
                             └──► comando (gateway/REST) ─► confirmação ou rollback
```

- Stores normalizadas por entidade, atualizadas por funções puras.
- Seletores granulares: mensagem nova num canal não re-renderiza a lista de comunidades.
- Validação dos payloads WS na fronteira com os validadores gerados (tolerante, §7.1).
- Cache persistente local (mensagens recentes, metadados) para inicialização instantânea.
- Estado de mídia separado do chat; indicador de fala amostrado a ~10–15 Hz, sem re-render global.
- Canais fora de foco descartam mensagens antigas da memória (ficam só no cache em disco).

### 9.4 Fronteira nativa (Tauri / Rust)

| Mecanismo | Uso |
|---|---|
| Comandos | Listar fontes de captura, iniciar/parar publicação nativa, keychain |
| Eventos | Baixa frequência: dispositivo conectado, atualização disponível, jogo detectado |
| Canais | Estatísticas de mídia, níveis de áudio, progresso de upload |
| Plugin próprio | `tauri-plugin-drocsid-media` encapsula `drocsid-media` |
| Capabilities | Cada janela recebe só os comandos de que precisa |

- Só os adaptadores em `client/desktop/src/platform` chamam `invoke`.
- Toda chamada nativa é assíncrona; trabalho pesado em threads dedicadas do motor.
- Responsabilidades do processo Rust: janelas e bandeja; atalhos globais e **push-to-talk por hook de entrada de baixo nível** (sem consumir a tecla do jogo); inicialização com o sistema; atualização assinada; tokens no armazenamento seguro; detecção de jogos por lista de processos (sem injeção); motor nativo (FM2+).

**Captura e codificação nativas (FM2+):**

| Etapa | Windows | Linux | macOS |
|---|---|---|---|
| Captura | WGC; DXGI Desktop Duplication para tela cheia exclusiva | PipeWire + xdg-desktop-portal | ScreenCaptureKit |
| Abstração | `scap` atrás de uma trait própria (pré-1.0) | idem | idem |
| Encoder de hardware | NVENC / QSV / AMF via GStreamer | VA-API / NVENC | VideoToolbox |
| Encoder de software (fallback) | OpenH264, preset reduzido (720p30) | idem | idem |
| Áudio do jogo | Loopback WASAPI do dispositivo de saída (ADR-015) | Monitor do PipeWire | ScreenCaptureKit |
| Mic | API de áudio do SO | idem | idem |
| Transporte | `str0m` como cliente | idem | idem (só publicação; voz pela WebView) |

- **Frame na GPU do início ao fim:** textura D3D11 → conversão de cor → encoder, sem cópia para a CPU (1080p60 em BGRA ≈ 500 MB/s).
- **Parâmetros de encode para jogo:** H.264 High, CBR, 0 B-frames, sem lookahead, GOP 60–120 com keyframe sob PLI, tune de tela/conteúdo, preset de baixa latência. No FM1 esses parâmetros são os do Chromium; no MVP controlamos resolução, número de camadas, bitrate máximo e pausa.
- **Linux (FM3)** precisa também de **recepção, decodificação e exibição nativas**, porque a WebView não tem WebRTC. A exibição exige superfície nativa sobreposta à WebView (spike S5, risco em §15).
- Problemas conhecidos a testar: tela preta em tela cheia exclusiva, stutter por pacing errado, texto borrado por bitrate baixo, dessincronia de áudio (compensar com `abs-capture-time`), perda de dispositivo (recriar a captura sem renegociar), borda amarela do WGC no Windows 10.

**Mobile (M6):** módulos nativos pela Nova Arquitetura do RN; sessão de áudio em segundo plano, CallKit (iOS), ConnectionService/foreground service (Android), push (APNs/FCM); WebRTC nativo para voz, vídeo e assistir transmissões.

### 9.5 Desempenho do cliente

- Listas virtualizadas (mensagens, membros, comunidades); code splitting para telas raras.
- Parsing de markdown com cache por mensagem; parsing pesado em Worker quando o custo for mensurável.
- Animações só com `transform`/`opacity`; nada animando em repouso.
- **Modo em segundo plano / modo jogo:** suspende renderizações não essenciais e animações, reduz assinaturas de presença, baixa tiles de vídeo para a camada baixa e prioriza o áudio.
- Encoder de hardware por padrão; DTX na voz.
- Orçamentos no CI: tamanho do bundle, tempo de inicialização e RAM ociosa medidos a cada PR.

---

## 10. Arquitetura do backend

### 10.1 Crates e fronteiras

| Crate | Responsabilidade | Depende de |
|---|---|---|
| `drocsid-protocol` | DTOs do contrato (REST + WS) e geração dos schemas [a validar] | nada de I/O |
| `drocsid-domain` | Entidades, IDs, erros, traits de repositório | protocol |
| `drocsid-config` | Configuração tipada e validada no boot | — |
| `drocsid-store` | Postgres, migrações | domain |
| `drocsid-cache` | Redis: presença, afinidade, tickets, rate limit, pub/sub | domain |
| `drocsid-auth` | JWT Ed25519, claims, revogação, senhas (Argon2id) | domain |
| `drocsid-obs` | Tracing, métricas, QoE | domain |
| `drocsid-rtc` | Adaptador fino sobre o `str0m` + harness de teste | str0m |
| `drocsid-sfu` | Salas, forwarding, camadas, keyframes | domain, rtc, obs |
| `drocsid-signaling` | WS da sala | domain, sfu (via canal), auth |
| `drocsid-gateway` | WS da conta: chat, presença, eventos [novo] | domain, store, cache, auth |
| `drocsid-api` | REST + OpenAPI | domain, store, cache, auth |
| `drocsid-testkit` | Fakes, fixtures de SDP, gerador de carga | todos (dev) |
| `apps/drocsid-server` | Composição e `main` | todos |

Princípios: Rust no backend inteiro; **nada de async no caminho de mídia** (`str0m` é sans-IO e síncrono); **sem locks no hot path**; dependências mínimas e pinadas; `unsafe_code = "forbid"` no workspace (o crate de captura do cliente terá exceções justificadas).

### 10.2 SFU

**Estado por nó (em memória):** `Room` → `participants` (com `rtc_pub`, `rtc_sub`, assinaturas, orçamento de banda) e `tracks` (publicador, kind, codec, camadas `h`/`m`/`l` com bitrate e último keyframe, assinantes).

**Forwarding (frame mode):** o `str0m` entrega o frame completo como `Arc<[u8]>`; o payload **não é copiado** por assinante, só o `Arc` é clonado. Vídeo com lacuna é descartado até o próximo keyframe. Invariante: toda mutação num `Rtc` é seguida de drenagem de `poll_output()` até `Timeout` antes da próxima.

**Keyframe:** pedido ao criar assinatura ou trocar de camada; **deduplicação global por (track, rid): no máximo 1 PLI a cada 500 ms**; FIR após 2 s sem resposta; assinatura marcada como degradada em 5 s.

**Seleção de camada:**
```
budget = bwe_assinante * 0.90 - audio_bps - overhead
alvo   = maior rid cujo bitrate medido <= budget
sobe se alvo > atual por 3 s; desce imediatamente se budget < 0.7 * bitrate_atual
sem BWE confiável nos primeiros 2 s → começa em "m"
```
Override manual (`track.layer`) é respeitado por 60 s.

**Áudio:** Opus passthrough, sem mix no MVP; nunca pausado por BWE (o vídeo cede). Mix no SFU para salas grandes é futuro.

**Backpressure:** socket UDP não bloqueante; `WouldBlock` descarta o pacote **daquele** assinante e incrementa `sfu_tx_drop_total`. Nunca se bloqueia o worker por um peer lento.

### 10.3 Concorrência

1. **Sala pertence a um worker** (`hash(room_id) % workers`): todo o estado é `&mut`, zero locks no caminho de mídia.
2. Um socket UDP por worker com `SO_REUSEPORT`; demux por par de endereços (STUN novo resolvido pelo `ufrag`).
3. API, gateway e sinalização falam com os workers por canais limitados.
4. `catch_unwind` por lote de mutação: um bug derruba **uma** sessão, não o processo.
5. Estado que precisa sobreviver ao processo (presença, afinidade) vive no Redis.

### 10.4 Dados

| Onde | Papel | Se cair |
|---|---|---|
| **Postgres** | Fonte da verdade: usuários, comunidades, canais, mensagens, relações, salas, banimentos, auditoria | Novos joins, envios e leituras falham; mídia ativa segue |
| **Redis** | Efêmero: tickets, presença, afinidade sala→nó, denylist, rate limit, pub/sub de eventos | Mídia ativa segue; joins falham (fail-closed) |
| **S3 / MinIO** | Anexos, avatares (antes previsto só para gravações) | Uploads falham |
| **Memória do SFU** | Hot path | Derivável; o cliente reconecta |

**Entidades novas da comunidade [a validar com o backend]:** `guilds`, `guild_members`, `roles`, `member_roles`, `channels` (`text` | `voice`, categoria, posição), `conversations` (canal de texto, DM, grupo de DM ou sala), `messages` (UUIDv7, `conversation_id`, autor, conteúdo, resposta, editada/apagada, `nonce`), `reactions`, `attachments`, `read_states`, `relationships` (amizade, pedido, bloqueio), `invites`, `game_catalog` (M5). `identities` ganha o provedor `password`. `rooms` ganha `kind` (`voice_channel` | `dm_call` | `link`) e `channel_id`. Índice principal de mensagens: `(conversation_id, id desc)`.

O schema detalhado de salas, membros, banimentos e auditoria e as chaves Redis atuais estão em `01-arquitetura.md` §20 e continuam válidos. Chaves Redis novas: `presence:user:{id}`, `gw:session:{id}` e canais pub/sub `events:conversation:{id}`, `events:guild:{id}`, `events:user:{id}`.

Regras: nada de SDP, frame ou histórico de presença no Redis; o caminho de mídia nunca consulta banco; `maxmemory-policy noeviction` com TTLs explícitos; migrações versionadas, nunca `ALTER` manual em produção.

### 10.5 Escala e custo

| Fase | Topologia |
|---|---|
| MVP | 1 região, 1 nó SFU, 1 worker por núcleo, sala em 1 worker |
| Multi-nó | Coordenador escolhe o nó por região/carga; afinidade no Redis |
| Cascade | Nó A encaminha para o nó B quando a sala não cabe num nó |
| Multi-região | Sala na região do host; espectadores entram na região mais próxima |

**A conta que decide a arquitetura:** 1.000 espectadores × 2 Mbps × 1 h ≈ 900 GB ≈ US$ 81/h em cloud típica, contra ≈ US$ 0,60/h num dedicado de 10 Gbps sem cobrança por tráfego, **cerca de 100× de diferença**. Por isso o controle pode ficar em cloud, e a **mídia vai para servidor dedicado**.

Alavancas, em ordem de impacto: simulcast + seleção por BWE (40–60% de egress); pausa de tracks não assistidas (10–40%); SFU puro sem transcodificação; dedicado sem cobrança por tráfego; LL-HLS/CDN para audiências grandes (futuro); AV1 quando houver hardware.

**Regra de ouro:** nenhum byte de mídia atravessa serviço com egress caro, proxy reverso ou CDN paga sem necessidade. Cliente → SFU é direto em UDP.

O perfil de hospedagem pequena (EC2, até 10 pessoas) e seus ajustes (Elastic IP como candidato host, `network_mode: host`, buffers UDP, alarme de orçamento) estão em `01-arquitetura.md` §19.

### 10.6 Deploy

| Componente | Onde |
|---|---|
| API + gateway + sinalização | Cloud (container), escala horizontal |
| SFU | Bare metal / dedicado (egress e UDP) |
| coturn | Junto do SFU, só como fallback |
| Postgres, Redis | Gerenciados |

Portas: `443/tcp`, `7881/udp`, `3478/udp+tcp`, `5349/tcp`, `49152–65535/udp` (relay TURN). Kubernetes **não** para o SFU no MVP.

---

## 11. Segurança

| Tema | Decisão |
|---|---|
| Mídia | DTLS-SRTP por salto; chaves nunca saem dos endpoints |
| Transporte | TLS 1.3 na borda, HSTS, WSS obrigatório |
| Tokens no cliente | Armazenamento seguro do SO (Credential Manager, Keychain, Secret Service; Keychain/Keystore no mobile). **Nunca** em `localStorage`, logs ou arquivos em texto puro |
| AuthZ | Claims do token; `grants` verificados no SFU **e** na sinalização; permissões da comunidade verificadas no servidor (o cliente calcula as mesmas só para esconder ações na UI, com fixtures compartilhadas) |
| Entrada | Limites de SDP (64 KB, 32 m-lines, 64 candidatos), ICE (50/s), mensagens WS (30/s), tamanho de mensagem e anexos |
| Abuso | Rate limit por IP, usuário e sala; senha de sala com Argon2id (5 erros → 429 por 10 min); expulsar e banir |
| WebView | Só assets empacotados; CSP restritiva; nenhum conteúdo remoto executável; links externos no navegador do sistema; capabilities do Tauri com privilégio mínimo |
| Conteúdo de usuários | Markdown restrito e sanitizado (sem HTML); prévias de links pelo backend (proxy), sem expor o IP do usuário |
| Privacidade na captura | Indicador sempre visível; a janela do Drocsid é excluída da captura de tela inteira; confirmação antes de capturar o monitor inteiro |
| Gravação | Nenhuma no MVP; no futuro, só com consentimento explícito e aviso na sala |
| Atualizações | Updater do Tauri com assinatura; binários com assinatura de código |
| Segredos | Variáveis de ambiente / credenciais do systemd; nunca em imagem Docker |
| Logs | Nunca logar SDP completo (contém credenciais ICE) nem tokens (teste com regex no CI) |
| E2EE (futuro) | SFrame entre o encoder e o empacotamento, nos motores web e nativo; o SFU deixa de ver frames |

Ameaças modeladas: token roubado (TTL curto + vínculo com a sala), SSRF via SDP/ICE (allowlist de transportes e IPs), amplificação (nada de UDP aberto sem ICE), sala invadida (senha + ticket de uso único).

---

## 12. Observabilidade

**Backend:** métricas de sessão (`ws_connections`, `joins_total{result}`, `join_duration_ms`), sala, mídia (bytes RTP, perda, jitter, RTT), camadas (`layer_changes_total`, `keyframe_requests_total`, `pli_dedup_total`), qualidade (`freezes_total`, `qoe_score`, `time_to_first_frame_ms`), sistema (CPU por worker, Mbps da NIC, descartes) e gateway (mensagens/s, latência de entrega). Traces OTLP com spans `join`, `publish`, `subscribe`, `renegotiate`, `chat.send`.

| SLO | Alvo | Alerta |
|---|---|---|
| Join com sucesso | ≥ 99% | < 97% por 5 min |
| Time-to-first-frame p95 | ≤ 2 s | > 3 s por 10 min |
| Perda média por sessão | ≤ 1% | > 3% por 5 min |
| Egress do nó | ≤ 60% da NIC | > 80% por 5 min |
| CPU do worker | ≤ 70% | > 85% por 5 min |

**Cliente:**
- **Painel de diagnóstico da chamada** visível ao usuário: RTT, perda, jitter, bitrate, codec, encoder em uso (hardware ou software), resolução e FPS reais, gráfico dos últimos 60 s. Junta o `getStats()` local com o evento `qoe` do servidor.
- Logs estruturados com rotação local e exportação manual para relatórios de bug; relatório de falhas do processo Rust e da UI.
- Telemetria agregada só com opt-in, sem conteúdo.

---

## 13. Estratégia de testes

| Nível | Alvo | Observações |
|---|---|---|
| Unitário (TS) | `core`: reducers, casos de uso, permissões | Sem DOM; a maior parte da cobertura do cliente |
| Unitário (Rust) | Crates do backend e do motor nativo | Caso feliz e erros de borda; property-based em SDP, tokens e IDs |
| Contrato | Schema commitado ↔ gerado; fixtures validadas no backend, no mock e no cliente | Falha se um campo obrigatório sumir |
| Integração | `core` + `client` contra o gateway em memória; backend com Postgres/Redis em containers | Reconexão, ordenação, otimismo e rollback |
| Componentes | UI desktop | Comportamento e acessibilidade, sem snapshots visuais frágeis |
| E2E | App Tauri contra mock e contra staging | Login, mensagem, entrar em voz, transmitir |
| Mídia | Harness web + gerador de carga sintético (`str0m`) + bancada com fontes sintéticas | Latência, CPU por cenário, troca de camada, tempestade de PLI |
| Benchmarks | B1–B7 do `02-stack.md` | Viram números de capacidade |
| Caos | Perda, jitter, queda de nó, UDP bloqueado | RNF-03 e RNF-07 |
| Por SO | Runners Windows (MVP), depois Linux e macOS reais | Captura e encoders |

**Definition of Done:** testes (feliz e borda), métrica e span nas fronteiras, erro tipado e documentado no contrato, limites aplicados, sem regressão de benchmark no hot path, documentação atualizada se o contrato ou uma decisão mudou, feature flag se o comportamento for arriscado.

---

## 14. Roteiro integrado

Cada marco termina com algo demonstrável. O frontend desenvolve a comunidade contra o mock **em paralelo** desde o M1, e integra com o backend real no M3. Durações são faixas, não promessas; o backend precisa refazer as suas com o escopo do ADR-004.

| Marco | Entrega | Backend | Frontend | Critério de saída |
|---|---|---|---|---|
| **M0 — Fundação** | Docs, spikes, contrato v0 | Spikes S2–S4; workspace; `drocsid-protocol` | Monorepo TS, esqueleto Tauri, lint de fronteiras, CI; spike S1 (em conjunto) | Decisões ADR-010 a 013 fechadas com dados |
| **M1 — Transmissão 1:1** | Esqueleto completo | Auth (conta e convidado), salas, sinalização, 1 pub → 1 sub | Login, entrar em sala, transmitir e assistir (FM1) | Dois apps trocam tela por 10 min sem cair |
| **M2 — Transmissão 1:N + voz** | O diferencial funcionando | Simulcast, keyframe, camadas, áudio, QoE | Voz (mic, mudo, ensurdecer, PTT global, indicador de fala), câmera, grade e foco, escolha de qualidade, painel de diagnóstico | 1 pub + 20 subs com TTF p95 ≤ 2 s; voz estável com 8 pessoas |
| **M3 — Comunidade** | Uso diário do squad | Gateway da conta, comunidades, canais (voz = sala), chat persistente, DMs, amigos, presença, convites, uploads | Telas da comunidade, chat virtualizado, cache local, otimismo, não lidas | O grupo usa o app no dia a dia |
| **M4 — Beta fechado Windows (MVP)** | Endurecimento | Reconexão, TURN, limites, observabilidade, SLOs | Reconexão, bandeja, iniciar com o sistema, atualização automática, notificações nativas, i18n | SLOs verdes em staging por 72 h; custo medido por espectador-hora |
| **M5 — Diferencial nativo Windows** | Transmitir jogo com um clique | Participante nativo (ADR-007), catálogo de jogos, atividade na presença | FM2 (`scap`/WGC + GStreamer + `str0m`), detecção de jogos, modo jogo, 1440p60 (Q2) | 1080p60 com queda de FPS no jogo ≤ 5% |
| **M6 — Mobile** | Android, depois iOS (companheiro) | Push (APNs/FCM), regra de "dispositivo ativo", payload de chamada (VoIP push) | App RN: chat, voz, vídeo, assistir transmissões, CallKit/ConnectionService | Call estável em 4G/Wi-Fi com a tela desligada |
| **M7 — Linux** | Desktop Linux | — | FM3: motor nativo completo, PipeWire, exibição nativa | Voz e transmissão 1440p60 no Linux |
| **M8 — macOS** | Desktop macOS | — | FM4: voz pela WebView + ScreenCaptureKit | Transmissão 1440p60 no macOS |
| **M9 — Escala** | Audiências grandes | Multi-nó, cascade, LL-HLS, gravação | — | 1.000 espectadores numa sala via CDN |

**Spikes bloqueantes (M0):**

| ID | Spike | Critério de saída |
|---|---|---|
| S1 | `getDisplayMedia` no WebView2 dentro do Tauri: permissão do host, 1080p60, simulcast de 3 rids | Captura funciona; SDP com `a=simulcast:send h;m;l`; 60 fps estável; CPU < 25% |
| S2 | `str0m` como SFU: 1 pub → 2 subs em camadas diferentes | Keyframe inicial < 1 s; troca de camada < 300 ms; PLI deduplicado |
| S3 | Frame mode vs RTP mode | Mbps/núcleo e CPU/assinante medidos; ADR-010 fechado |
| S4 | Matriz de rede: NAT simétrico, UDP bloqueado, TURN/TLS 443 | Conexão em ≤ 5 s em todos os cenários |
| S5 | Linux: WebRTC no WebKitGTK e exibição nativa sobreposta à WebView (informativo) | Relatório do caminho do FM3 |

Spike que falha não vira dívida escondida: vira mudança de decisão neste documento.

**Pontos de não retorno:** M1 (se o 1:1 com `str0m` não ficar estável, reavaliar o ADR-009 antes do M2) e M5 (o pipeline nativo precisa estar maduro antes de Linux e macOS).

---

## 15. Riscos e mitigações

| Risco | Impacto | Prob. | Mitigação |
|---|---|---|---|
| **Escopo do backend cresce muito** (comunidade no MVP + SFU próprio, um dev) | Alto | Alta | Roteiro com a transmissão primeiro; comunidade enxuta no M3; refazer estimativas; cortar para V1 o que não for essencial (`FEATURES.md`) |
| Contrato divergir entre as frentes | Alto | Média | Governança da §7.10; schema commitado e checado no CI; fixtures compartilhadas |
| **Áudio do jogo com eco da call** (loopback do dispositivo de saída captura também as vozes da chamada, ADR-015) | Alto | Alta | Na captura nativa, usar o loopback do dispositivo **excluindo a árvore de processos do Drocsid** (modo de exclusão do process loopback do Windows 10 2004+), ou loopback só do processo do jogo; no FM1, avisar ou transmitir sem áudio |
| `str0m` é 0.x e a API muda | Médio | Média | Versão pinada + crate adaptadora `drocsid-rtc` |
| Frame mode não escala em CPU | Médio | Média | Benchmark S3; migrar para RTP mode atrás da mesma trait |
| WebView2 limita `getDisplayMedia` | Alto | Baixa | Spike S1; captura nativa antecipada se necessário |
| **Linux exige exibição de vídeo nativa** (sem WebRTC na WebView) | Alto | Certa | Spike S5 cedo; superfície nativa sobreposta; reavaliar se surgir runtime CEF oficial no Tauri |
| Bugs de WebRTC no WKWebView (macOS) | Médio | Alta | Captura nativa desde o lançamento no macOS; runners macOS no CI |
| Limite de 8 áudios por cliente em vozes cheias | Médio | Média | Priorizar quem está falando (audio-level); limitar publicadores de áudio por sala no MVP |
| Dois caminhos de mídia convivendo | Médio | Alta | Porta `MediaEngine` única e suíte de testes comum |
| Duplicação de UI entre desktop e mobile | Médio | Média | Maximizar `core` e `react-bindings` |
| Sala = 1 nó (ponto único de falha) | Médio | Baixa | Reconexão rápida; cascade no M9 |
| Tempestade de PLI | Médio | Média | Deduplicação de 500 ms + keyframe sob demanda |
| Egress estimado errado | Alto | Média | Medir bytes reais por sessão desde o M1; alarme de orçamento |
| Push-to-talk bloqueado por jogo rodando como administrador (UIPI) | Baixo | Média | Detectar e avisar, sem pedir elevação por padrão |
| Anti-cheat e captura de jogos | Alto | Baixa | Proibição de injeção e hooks (ADR-021) |

---

## 16. Questões em aberto

1. **ADR-006 [a validar]:** gateway da conta + WS de sinalização, com chat pelo gateway. O backend aceita a segunda conexão e a crate `drocsid-gateway`?
2. **Reconexão do gateway:** snapshot + busca por REST (proposta) ou replay por número de sequência?
3. **`drocsid-protocol`:** os tipos do contrato numa crate própria, compartilhada com o motor nativo do cliente?
4. **Entidades da comunidade (§10.4):** o backend valida o modelo de conversa unificada (canal, DM, grupo, sala)?
5. **ADR-010 a 013:** fechar com os spikes S1–S3.
6. coturn próprio ou TURN gerenciado no início.
7. Limites por sala no MVP (proposta: 50 participantes, 8 publicando) e por comunidade (proposta: até ~500 membros).
8. Região da sala: fixa na região do host ou escolhida pela maioria.
9. Ferramentas de geração dos schemas e dos tipos TS (vai para o `STACK.md`).

---

## 17. Glossário

| Termo | Significado |
|---|---|
| **Comunidade** | Grupo com canais e membros. Na UI aparece como "servidor"; nos documentos usamos "comunidade" para não confundir com máquina |
| **Conversa** | Qualquer lugar com mensagens: canal de texto, DM, grupo de DM, chat de sala |
| **Sala** | Unidade de mídia no SFU; todo canal de voz, chamada ou sala por link é uma sala |
| **Participante** | Uma conexão de mídia numa sala; um usuário pode ter vários (ADR-007) |
| **SFU** | Servidor que recebe o stream de cada publicador e encaminha pacotes aos assinantes, sem decodificar |
| **MCU** | Servidor que decodifica, mistura e recodifica (não usado) |
| **SDP / m-line** | Descrição da sessão WebRTC / uma linha de mídia dentro dela, identificada por `mid` |
| **ICE / STUN / TURN** | Descoberta de caminho e relay para atravessar NAT |
| **Simulcast / RID** | O publicador envia a mesma fonte em 3 resoluções (`h`/`m`/`l`); o SFU escolhe qual mandar para cada assinante |
| **TWCC / BWE** | Feedback por pacote / estimativa de banda do assinante |
| **PLI / FIR** | Pedidos de keyframe |
| **Egress** | Bytes que saem do servidor; o custo dominante |
| **Glass-to-glass** | Latência da captura na origem até o pixel na tela do espectador |
| **QoE** | Qualidade percebida: congelamentos, trocas de camada, perda, RTT, jitter |
| **FM1–FM4** | Fases do motor de mídia do cliente (ADR-003) |
| **M0–M9** | Marcos do roteiro integrado (§14) |

---

## Histórico de revisões

| Versão | Data | Mudanças |
|---|---|---|
| v1.0 (front) | 19/11/2026 | `ARCHITECTURE-frontend.md`: ADR-001 a 003, camadas, contratos, plano E0–E7 |
| — (back) | 19/11/2026 | `00-README.md` e `01-arquitetura.md`: D1–D13, SFU, sinalização, dados, custo, deploy |
| v2.0 | 19/11/2026 | Unificação: comunidade desde o MVP com transmissão como prioridade; ordem Windows → Mobile → Linux → macOS; contrato code-first; gateway da conta + sinalização por sala; chat persistente por conversa via WS; vários participantes por usuário; roteiro M0–M9 |
