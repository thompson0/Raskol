# Drocsid — documentação de engenharia

> **Nome de trabalho:** Drocsid · **Status:** pré-implementação · **Última atualização:** 2026-11-19
>
> **Escopo desta fase:** backend. O cliente é definido aqui apenas como **contrato** (o que ele envia/recebe).
> Nada de captura, encode ou UI é implementado nesta sessão.

Plataforma de chamadas de vídeo com foco em **screen share de jogos**: 1080p60 (e depois 1440p/4K),
latência baixa, custo por espectador agressivamente baixo.

---

## Como ler

| Ordem | Documento | Responde |
|---|---|---|
| 1 | [01-arquitetura.md](./01-arquitetura.md) | Como o sistema é dividido, como a mídia flui, o que escala e quanto custa |
| 2 | [02-stack.md](./02-stack.md) | Com o que construímos (crates, versões, alternativas descartadas) |
| 3 | [03-features.md](./03-features.md) | O que entra no MVP, em que ordem e com que critério de aceite |

Leia nesta ordem. `01` toma decisões, `02` justifica as ferramentas, `03` recorta o escopo.

---

## Decisões

Status: **Aceita** (fechada), **Proposta** (falta validar com spike/benchmark), **Aberta**.

| ID | Decisão | Status |
|---|---|---|
| D1 | Mídia trafega em **WebRTC (UDP/SRTP)**; WebSocket só para sinalização, presença e chat | Aceita |
| D2 | **SFU próprio em Rust** com `str0m`; sem MCU e sem transcodificação | Aceita |
| D3 | **1 nó SFU por sala** no MVP; cascade entre nós só na fase de escala | Aceita |
| D4 | Cliente **Tauri v2 + WebView2**, com WebRTC rodando no webview no MVP | Aceita |
| D5 | Plataformas nesta ordem: **Windows → mobile → Linux → macOS** | Aceita |
| D6 | Backend: **axum + tokio + Postgres + Redis + coturn** | Aceita |
| D7 | **Frame mode** do `str0m` no MVP; **RTP mode** como otimização medida | Proposta |
| D8 | Cliente é **sempre o ofertante**; PCs separados de *publish* e *subscribe* | Proposta |
| D9 | **Simulcast de 3 camadas** desde o MVP | Proposta |
| D10 | Codec: **H.264** (packetization-mode=1) com VP8 de fallback; AV1 depois | Proposta |
| D11 | Sem gravação e sem E2EE no MVP (ganchos previstos) | Aceita |
| D12 | **Egress é a métrica de custo nº 1**; nada de tráfego de mídia por cloud caro | Aceita |
| D13 | Qualidade: **1080p60 no MVP**; 1440p60, 4K60 e 120 fps depois (`03-features.md` §5.2) | Aceita |

Toda decisão `Proposta` tem um experimento associado em [03-features.md](./03-features.md#3-spikes-bloqueantes).

---

## Glossário

| Termo | Significado |
|---|---|
| **SFU** | *Selective Forwarding Unit*: recebe o stream de cada publicador e encaminha pacotes para cada assinante, sem decodificar/reencodar |
| **MCU** | *Multipoint Control Unit*: decodifica, compõe e reencoda. Caro em CPU; usado só para gravação/layout |
| **SDP** | Descrição textual da sessão (codecs, m-lines, ICE, feedback RTCP) |
| **m-line** | Uma linha de mídia do SDP (um áudio ou um vídeo); identificada por `mid` |
| **ICE / STUN / TURN** | Descoberta de caminho e relay para atravessar NAT. TURN é o fallback quando UDP direto falha |
| **DTLS-SRTP** | Criptografia obrigatória da mídia WebRTC, ponta a ponta por hop |
| **Simulcast / RID** | Publicador envia a mesma tela em 3 resoluções; o SFU escolhe qual camada mandar para cada assinante (`rid` = `h`/`m`/`l`) |
| **TWCC** | *Transport-Wide Congestion Control*: feedback por pacote que alimenta a estimativa de banda |
| **PLI / FIR** | Pedidos de keyframe. Em SFU, quem entra na sala precisa de um keyframe para começar a decodificar |
| **NACK** | Retransmissão de pacote perdido; o SFU mantém um buffer curto por assinante |
| **BWE** | *Bandwidth Estimation*: quanto cabe no link do assinante agora |
| **Egress** | Bytes que saem do servidor. É o custo dominante de qualquer plataforma de vídeo |
| **Glass-to-glass** | Latência da captura na origem até o pixel na tela do assinante |
| **QoE** | Qualidade percebida: freeze, troca de camada, perda, RTT, jitter |

---

## Convenções

- **Idioma:** docs e ADRs em pt-BR; código, identificadores, logs e mensagens de erro em inglês.
- **Unidades:** bitrate em **Mbps**, latência em **ms**, banda de servidor em **Gbps**, custo em **US$**.
- **Números sem fonte explícita são hipóteses** e estão marcados como tal; viram benchmark antes de virar orçamento.
- **Versões** em [02-stack.md](./02-stack.md) foram checadas no crates.io em 2026-11-19.
- **Diagramas** em Mermaid (renderizam no GitHub).

---

## Estrutura-alvo do repositório

```
drocsid/
├── docs/                     # esta documentação
├── Cargo.toml                # workspace
├── rust-toolchain.toml
├── crates/
│   ├── drocsid-domain/       # entidades, erros, traits (sem I/O)
│   ├── drocsid-config/       # config tipada (figment)
│   ├── drocsid-store/        # Postgres/sqlx
│   ├── drocsid-cache/        # Redis (presença, afinidade, rate limit)
│   ├── drocsid-auth/         # tokens, claims, verificação
│   ├── drocsid-rtc/          # adaptador fino sobre str0m + harness de teste
│   ├── drocsid-sfu/          # worker de mídia: salas, forwarding, camadas
│   ├── drocsid-signaling/    # WS: sessão, ofertas, ICE, presença
│   ├── drocsid-api/          # REST: salas, tokens, ICE config, OpenAPI
│   ├── drocsid-obs/          # tracing, métricas, QoE
│   └── drocsid-testkit/      # fakes, loadgen, fixtures de SDP
├── apps/
│   ├── drocsid-server/       # binário único (api + signaling + sfu)
│   └── drocsid-client/       # Tauri 2: Windows → mobile → Linux → macOS
└── web/harness/              # página de teste em browser (dev)
```

O binário único simplifica o MVP; os crates já têm fronteiras para separar processos depois
(API/sinalização em cloud, SFU em dedicado).

O cliente vive em workspace próprio (Tauri 2 compila para desktop e mobile) para não acoplar
toolchains de Windows/Android/iOS ao CI do backend.

---

## Próximos passos

1. Revisar `01`, `02` e `03` e fechar as decisões `Proposta`.
2. Rodar os spikes bloqueantes (S1–S4 em `03`) antes de escrever código de produção.
3. Só então criar o workspace Cargo e o esqueleto do backend.
