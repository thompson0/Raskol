# 01 — Arquitetura

> **Status:** rascunho para revisão · **Última atualização:** 2026-11-19
> **Escopo:** backend. O cliente aparece como contrato e como origem/destino de mídia.
> **Decisões citadas:** `D1`…`D12` em [00-README.md](./00-README.md#decisões).

---

## 1. Objetivos e não-objetivos

### Objetivos

1. Transmitir **tela de jogo em 1080p60** no MVP, com escada de qualidade 1440p60 → 4K60 → 120 fps
   depois (ver `03-features.md` §5.2).
2. **Custo por espectador-hora** uma ordem de grandeza abaixo de uma solução baseada em cloud com egress caro.
3. Arquitetura que aguente **1 publicador → N espectadores** (o caso de jogo) e também salas pequenas de conversa.
4. Backend em Rust com fronteiras claras: sinalização, mídia e dados podem virar processos separados sem reescrita.
5. Operação simples: um binário, um banco, um Redis, um coturn, métricas.

### Não-objetivos (MVP)

- Aplicativo mobile **no MVP**: é a primeira plataforma depois de Windows (M5).
- Transcodificação de codec (o SFU **não** reencoda).
- Gravação, clipes, transmissão para CDN.
- E2EE.
- 4K120, HDR, VRR, captura de jogo em tela cheia exclusiva com overlay.
- Billing, monetização, feed social.

> **Nota de escopo:** captura e encode são 100% cliente. O backend só recebe, roteia e entrega.
> O que o backend controla de custo é **egress**, **camadas** e **topologia** — é aí que o esforço vai.

---

## 2. Requisitos

### Funcionais

| ID | Requisito | Meta MVP |
|---|---|---|
| RF-01 | Criar sala e entrar por link | link curto, sala aberta ou com senha |
| RF-02 | Publicar tela + áudio do jogo + microfone | tela 1080p60; áudio Opus 48 kHz |
| RF-03 | Assistir N publicadores | até 8 publicadores, 50 participantes |
| RF-04 | Presença e chat de texto | tempo real, histórico só em memória no MVP |
| RF-05 | Controle de camada | automático por banda; override manual (qualidade) |
| RF-06 | Reconexão | troca de rede, ICE restart, retomada de assinaturas |

### Não-funcionais

| ID | Requisito | Meta | Como medir |
|---|---|---|---|
| RNF-01 | Latência glass-to-glass | **p95 ≤ 150 ms** intra-região; ≤ 250 ms cross-region | `abs-capture-time` + render timestamp no cliente |
| RNF-02 | Tempo de entrada | p95 ≤ 2 s do clique ao primeiro frame | span de join no backend + marca no cliente |
| RNF-03 | Resiliência a perda | 3% de perda sem freeze > 300 ms | loadgen com `str0m-netem` |
| RNF-04 | Custo de egress | ≤ US$ 0,02/GB efetivo | bytes de saída / fatura |
| RNF-05 | Capacidade por nó | **hipótese:** 600 Mbps de egress a 60% de 1 Gbps | benchmark S3 |
| RNF-06 | CPU por núcleo | **hipótese:** 500 Mbps em frame mode | benchmark S3 |
| RNF-07 | Reconexão | ≤ 5 s p95 | testes de caos |
| RNF-08 | Disponibilidade | 99,5% no MVP (single region) | uptime + synthetic join |

### 2.1 Escada de qualidade

A resolução/fps sobe por tier sem mudar a arquitetura — muda bitrate, encoder e capacidade.

| Tier | Resolução | fps | H.264 | Quando | Impacto |
|---|---|---|---|---|---|
| **Q1** | 1920×1080 | 60 | 4–6 Mbps | MVP | baseline |
| **Q2** | 2560×1440 | 60 | 8–12 Mbps | durante M5 | ~2× egress |
| **Q3** | 3840×2160 | 60 | 15–25 Mbps (AV1 ajuda) | após M6 | ~4× egress |
| **Q4** | 1080p/1440p | 120 | 8–14 Mbps | oportunista | pacing + display 120 Hz |

Custo de referência: 9 espectadores a 20 Mbps (Q3) = 180 Mbps ≈ 81 GB/h ≈ **US$ 7,3/h** em
`us-east-1`. Por isso 4K60 é opt-in; o default segue em 1080p60/1440p60.

Todos os números marcados como hipótese são **medidos antes de virar capacidade vendida**.

---

## 3. Contexto (C4 nível 1)

```mermaid
flowchart LR
    U["Jogador / streamer<br/>Windows"] -->|"publica tela + áudio"| P["Drocsid"]
    V["Espectador<br/>Windows / browser"] -->|"assiste + chat"| P
    P -->|"OIDC / e-mail"| IDP["Provedor de identidade"]
    P -->|"objetos (fase 3)"| OBJ["Object storage"]
    P -->|"métricas / traces"| OBS["Observabilidade"]
```

Atores: **host** (cria a sala, publica), **participante** (publica e/ou assiste), **espectador** (só assiste),
**operador** (observa e derruba salas).

---

## 4. Containers (C4 nível 2)

```mermaid
flowchart TB
    subgraph CLIENTE["Cliente"]
        APP["App Tauri 2<br/>WebView2 + core Rust"]
        HARNESS["Harness web<br/>(dev / teste)"]
    end

    subgraph BORDA["Borda"]
        TLS["TLS / reverse proxy<br/>443/tcp"]
    end

    subgraph CONTROLE["Plano de controle (cloud)"]
        API["API REST<br/>axum"]
        SIG["Sinalização WS<br/>axum"]
        COORD["Coordenador<br/>afinidade de sala"]
    end

    subgraph MIDIA["Plano de mídia (dedicado)"]
        SFU["SFU str0m<br/>7881/udp"]
        TURN["coturn<br/>3478 / 5349 / relay"]
    end

    subgraph DADOS["Dados"]
        PG[("Postgres")]
        RD[("Redis")]
        S3[("S3 / MinIO")]
    end

    subgraph OPS["Operação"]
        PROM["Prometheus"]
        OTEL["OTLP collector"]
    end

    APP -->|"HTTPS / WSS"| TLS
    HARNESS -->|"HTTPS / WSS"| TLS
    TLS --> API
    TLS --> SIG
    API --> COORD
    SIG --> COORD
    COORD --> RD
    API --> PG
    SIG --> PG
    SIG -->|"comandos"| SFU
    SFU -->|"eventos / stats"| SIG
    APP -.->|"SRTP/UDP"| SFU
    HARNESS -.->|"SRTP/UDP"| SFU
    APP -.->|"fallback UDP bloqueado"| TURN
    TURN -.-> SFU
    SFU --> PROM
    API --> PROM
    SFU --> OTEL
    SFU -.->|"fase 3"| S3
```

Containers do MVP rodam no mesmo binário (`drocsid-server`) atrás do proxy; SFU e API podem ser
implantados em máquinas diferentes desde o dia 1.

---

## 5. Planos

| Plano | Transporte | Conteúdo | Quem fala |
|---|---|---|---|
| **Controle** | HTTPS + WSS | salas, tokens, presença, SDP, ICE, chat | cliente ↔ API/sinalização |
| **Mídia** | SRTP sobre UDP | áudio e vídeo | cliente ↔ SFU (nunca via WS) |
| **Dados** | DataChannel (fase 2) | chat de baixa latência, reações | cliente ↔ cliente via SFU |
| **Operação** | OTLP / scrape | métricas, traces, logs | serviços → Prometheus/collector |

Regra dura: **nenhum frame de mídia cruza o WebSocket**. WS carrega JSON pequeno (SDP, ICE, eventos).

---

## 6. Fluxos

### 6.1 Criar sala e entrar

```mermaid
sequenceDiagram
    autonumber
    participant C as Cliente
    participant A as API
    participant R as Redis
    participant P as Postgres
    participant S as Sinalização WS
    participant F as SFU

    C->>A: POST /v1/rooms {name, visibility}
    A->>P: INSERT room
    A-->>C: {room_id, host_token}

    C->>A: POST /v1/rooms/{id}/join {display_name}
    A->>P: autoriza (senha / membro)
    A->>R: SET ticket:{id} (TTL 30s)
    A-->>C: {ticket, ws_url, ice_servers, region}

    C->>S: WSS /v1/ws
    C->>S: session.auth {ticket}
    S->>R: GETDEL ticket:{id}
    S->>F: AttachParticipant{room, participant, grants}
    F-->>S: Ok{participant_id}
    S-->>C: session.ready {participant_id, room, participants, tracks}
    S->>R: HSET presence:{room} ...
```

### 6.2 Publicar (cliente oferta)

```mermaid
sequenceDiagram
    autonumber
    participant C as Cliente
    participant S as Sinalização
    participant F as SFU

    Note over C: captura tela + áudio<br/>cria pc-pub e transceivers
    C->>S: publish.offer {pc:"pub", tracks:[{track_id,kind,mid,rids}], sdp}
    S->>F: PublishOffer{participant, offer, track_map}
    F->>F: str0m accept_offer<br/>Event::MediaAdded
    F-->>S: answer + candidates
    S-->>C: publish.answer {sdp, track_ids}
    F-->>C: (trickle) ice.candidate
    C-->>F: (trickle) ice.candidate
    Note over F: ICE connected →<br/>recebe frames e roteia
```

### 6.3 Assinar (renegociação)

```mermaid
sequenceDiagram
    autonumber
    participant C as Cliente
    participant S as Sinalização
    participant F as SFU

    S-->>C: track.added {track_id, publisher, kind, codecs, rids}
    Note over C: aguarda 200 ms e agrupa eventos<br/>addTransceiver(recvonly)
    C->>S: subscribe.offer {pc:"sub", subs:[{track_id,mid}], sdp}
    S->>F: SubscribeOffer{...}
    F->>F: aceita SDP, cria stream de saída
    F->>F: request_keyframe(rid)
    F-->>S: answer
    S-->>C: subscribe.answer {sdp}
    Note over F: só encaminha a partir do keyframe
```

### 6.4 Sair e falhar

- `leave` explícito → SFU remove streams, notifica `peer.left`, fecha PCs.
- Queda de rede → ICE `disconnected`; cliente tenta **ICE restart** no PC afetado em 1 s, 3 s e 8 s.
- Sem retorno em 20 s → sessão encerrada, presença expira (TTL 30 s).
- Host sai → sala sobrevive 5 min (grace) ou fecha se `visibility=closed`.

---

## 7. Negociação SDP (o contrato que costuma matar projetos)

### 7.1 Modelo: dois PeerConnections, cliente sempre ofertante

| PC | Direção | Conteúdo |
|---|---|---|
| `pc-pub` | cliente → SFU | tela (simulcast `h/m/l`) + áudio do jogo + mic |
| `pc-sub` | SFU → cliente | uma m-line recvonly por track assinada |

**Por que o cliente oferta sempre:** elimina *glare*. O servidor nunca inicia oferta; ele reage a
`publish.offer` / `subscribe.offer`. Quando surge um track novo, o servidor apenas **anuncia**
(`track.added`) e o cliente decide quando renegociar (agrupando eventos).

**Por que PCs separados:** um `subscribe` que falha não derruba o `publish`; ICE restart é isolado;
o ciclo de renegociação do espectador não mexe no stream que está sendo enviado.

### 7.2 Mapeamento de tracks

O cliente informa no `publish.offer` o mapa `mid → track_id` e os `rids` de simulcast.
O servidor valida:

- `mid` existe no SDP e a direção é compatível (`sendonly` do ponto de vista do cliente);
- `kind` do m-line bate com o declarado;
- `track_id` é único na sala;
- codec está na allowlist;
- no máximo 2 m-lines de vídeo e 2 de áudio por participante;
- SDP ≤ 64 KB, ≤ 32 m-lines, ≤ 64 candidatos.

### 7.3 Parâmetros negociados

| Item | MVP | Observação |
|---|---|---|
| Vídeo | H.264 `packetization-mode=1`; VP8 fallback | AV1 quando houver decoder HW majoritário |
| Áudio | Opus 48 kHz, `ptime=20`, in-band FEC | mic mono/DTX; jogo estéreo sem DTX |
| Simulcast | 3 `rids`: `h`, `m`, `l` | `a=simulcast:send h;m;l` |
| RTCP-FB | `nack`, `nack pli`, `ccm fir`, `transport-cc`, `goog-remb` | sem RED/ULPFEC no MVP |
| Extensões | mid, rid, repaired-rid, abs-send-time, transport-wide-cc, abs-capture-time | `abs-capture-time` alimenta RNF-01 |
| Bundle | sim, `max-bundle` | uma porta UDP por sessão |

### 7.4 Regras de renegociação

1. No máximo **1 oferta pendente** por PC; nova oferta enquanto pendente é rejeitada com `409`.
2. Cliente agrupa `track.added` por 150–300 ms → uma renegociação para N assinaturas.
3. Servidor só começa a encaminhar **após** `ICE connected` e o primeiro keyframe da camada escolhida.
4. `unsubscribe` usa `direction: inactive` (reuso de m-line) antes de remover m-line.
5. SDP inválido → `sdp.invalid {reason}` e a oferta é descartada sem alterar o estado.

---

## 8. SFU interno

### 8.1 Modelo de estado (por nó, em memória)

```text
Room
 ├─ id, worker_id, created_at
 ├─ participants: Map<ParticipantId, Participant>
 └─ tracks:       Map<TrackId, Track>

Participant
 ├─ user, role, grants
 ├─ rtc_pub: Option<Rtc>        // recebe do cliente
 ├─ rtc_sub: Option<Rtc>        // envia para o cliente
 ├─ subs:    Map<TrackId, Subscription>
 └─ budget_bps, last_seen

Track
 ├─ publisher, kind, codec, mid_pub
 ├─ layers: Map<Rid, LayerState>   // h/m/l, keyframe_at, bitrate
 ├─ subscribers: Set<ParticipantId>
 └─ last_pli_at

Subscription
 ├─ track_id, rid_atual, rid_desejado
 ├─ mid_sub, awaiting_keyframe
 ├─ last_pli_at, bytes_sent, freeze_count
 └─ budget_bps
```

### 8.2 Pipeline de forwarding (frame mode — D7)

O `str0m` entrega `Event::MediaData` com frame completo e `data: Arc<[u8]>`. Como `Writer::write`
aceita `Arc<[u8]>`, o payload **não é copiado** por assinante: só o `Arc` é clonado e o `str0m`
re-packetiza por saída.

```rust
// pseudocódigo ilustrativo — o worker real não usa unwrap
fn on_media(publisher: ParticipantId, md: MediaData, room: &mut Room) {
    let Some(track) = room.track_by_mid(publisher, md.mid) else { return };

    // vídeo com lacuna: descarta até o próximo keyframe
    if track.kind == Kind::Video && !md.contiguous {
        track.mark_gap();
        return;
    }

    for sub in room.subscribers_of(track.id) {
        let Some(rid) = sub.selected_rid(&md, track) else { continue };

        if sub.awaiting_keyframe && !(md.is_keyframe() && md.rid == Some(rid)) {
            continue;
        }

        let Ok(writer) = sub.rtc.writer(sub.mid_sub) else { continue };
        let writer = writer.rid(rid);

        // traduz o PT de entrada para o PT negociado com ESTE assinante
        let Some(pt) = writer.match_params(md.params.clone()) else { continue };

        let _ = writer.write(pt, md.network_time, md.time, md.data.clone());
        sub.awaiting_keyframe = false;
        sub.bytes_sent += md.data.len() as u64;
    }
}
```

**Invariante do `str0m`:** toda mutação em um `Rtc` deve ser seguida de drenagem de
`poll_output()` até `Output::Timeout`, **naquela instância**, antes da próxima mutação nela.
O worker é estruturado como: *mutar → drenar → mutar → drenar*.

### 8.3 Keyframe

- Ao criar assinatura ou trocar de camada: `request_keyframe(Some(rid), Pli)` no writer do publicador.
- **Deduplicação global por (track, rid):** no máximo 1 PLI a cada 500 ms; senão 30 espectadores
  entrando juntos viram uma tempestade de keyframes.
- Se o publicador não responder em 2 s, tenta FIR; em 5 s, marca a assinatura como degradada.
- Após troca de camada, o assinante **só** recebe frames a partir do keyframe da nova camada
  (evita artefato e referência quebrada).

### 8.4 Seleção de camada

```text
budget = bwe_sub * 0.90 - audio_bps - overhead
alvo   = maior rid cujo bitrate_medido <= budget
histerese: sobe se alvo > atual por 3 s; desce imediatamente se budget < 0.7 * bitrate_atual
```

- `bwe_sub` vem do TWCC do próprio assinante (eventos/estatísticas do `str0m`).
- Áudio tem prioridade absoluta; vídeo cede.
- Assinante invisível/minimizado envia `track.pause` → servidor para de enviar (economia direta de egress).
- Sem `bwe` confiável nos primeiros 2 s → começa em `m`, sobe para `h` se couber.

### 8.5 Áudio

- Opus **passthrough** (sem mix) no MVP; cada publicador tem seu próprio stream.
- Limite de 8 publicadores de áudio simultâneos por espectador (custo de decode no cliente).
- Áudio nunca é pausado por BWE; em congestão, cai a camada de vídeo.
- Fase 2: mix de áudio no SFU para salas grandes (aí sim há CPU, mas economiza streams).

### 8.6 Backpressure

- Socket UDP **não bloqueante**. Se `send_to` retornar `WouldBlock`, o pacote é **descartado**
  para aquele assinante — nunca se bloqueia o worker inteiro por um peer lento.
- Buffer de envio por assinante limitado; excesso ⇒ descarte + incremento de `sfu_tx_drop_total`.
- Pacer do `str0m` espalha os envios; o worker respeita os timeouts retornados.

---

## 9. Concorrência e threads

```mermaid
flowchart LR
    subgraph TOKIO["Runtime tokio (API + sinalização)"]
        AX["axum: REST / WS"]
        CH["canais mpsc por worker"]
    end
    subgraph W0["SFU worker 0"]
        R0["Rtc instances<br/>(salas afins)"]
        U0["socket UDP 7881<br/>SO_REUSEPORT"]
    end
    subgraph W1["SFU worker 1"]
        R1["Rtc instances"]
        U1["socket UDP 7881<br/>SO_REUSEPORT"]
    end
    AX --> CH
    CH --> W0
    CH --> W1
    R0 --> U0
    R1 --> U1
```

Regras:

1. **Sala pertence a um worker** (afinidade por `hash(room_id) % workers`). Todo o estado da sala é
   `&mut` dentro daquele worker ⇒ **zero locks no caminho de mídia**.
2. Cada worker tem seu socket UDP com `SO_REUSEPORT`; o kernel distribui datagramas.
3. Demux: mapa `(src_addr, dst_addr) → SessionId`. STUN *binding request* novo é resolvido pelo
   `ufrag` do `USERNAME` e registra a sessão; depois o par de endereços identifica a sessão.
4. API/sinalização falam com o worker por `mpsc` limitado (comandos) e recebem eventos por outro canal.
5. **`catch_unwind` por lote de mutação**: `str0m` é *fail-fast*; um bug deve derrubar **uma** sessão,
   não o processo. A sessão panica é descartada e o cliente reconecta.
6. Estado de sala que precisa sobreviver ao processo (presença, afinidade) vive no Redis; o resto é derivável.

Sala maior que um núcleo: worker dedicado (pool de 1). Sala maior que um nó: cascade (fase 4).

---

## 10. Escala e capacidade

### 10.1 Unidade de escala

| Recurso | Limite prático | Consequência |
|---|---|---|
| Egress de rede | 1–10 Gbps por nó | principal limitador |
| CPU de forwarding | ~500 Mbps/núcleo (hipótese) | 1 core por ~125 assinantes a 4 Mbps |
| Portas UDP | 1 porta por worker (demux) | não limita |
| Salas por nó | limitado por CPU + banda | ~10–40 salas típicas |

### 10.2 Cenário de referência (1 publicador → 20 espectadores, 1080p60)

| Item | Valor |
|---|---|
| Bitrate publicado (h/m/l) | 5,0 / 2,0 / 0,6 Mbps |
| Mix médio entregue | ~2,2 Mbps (maioria em `m`, alguns em `h`) |
| Egress da sala | ~44 Mbps |
| 1 hora de sala | ~20 GB |
| Salas por Gbps | ~22 |

### 10.3 Fases de escala

1. **MVP:** 1 região, 1 nó SFU, 1 worker por núcleo, sala em 1 worker.
2. **Multi-nó:** coordenador escolhe nó por região/carga; afinidade em Redis; mesma região.
3. **Cascade:** nó A encaminha para nó B (trunk SRTP) quando a sala não cabe em um nó.
4. **Multi-região:** sala criada na região do host; espectadores entram na região mais próxima e,
   se necessário, recebem via cascade cross-region (custa 2× egress — evitar por padrão).

---

## 11. Custo (o ponto central do produto)

### 11.1 A conta que decide a arquitetura

1.000 espectadores × 2 Mbps × 1 hora:

```text
2 Mbps × 3.600 s = 7.200 Mbit = 900 MB por espectador
900 MB × 1.000     = 900 GB por hora
900 GB × US$ 0,09  = US$ 81 por hora  (egress de cloud típico)
```

Em servidor dedicado com 10 Gbps **unmetered** a ~€400/mês:

```text
€400 / 720 h = €0,56 por hora no pior caso (servidor ocioso)
≈ US$ 0,60 por hora — NIC de 10 Gbps serve ~5.000 espectadores a 2 Mbps
(na prática a CPU limita antes; o ponto é a ordem de grandeza do GB)
```

**≈ 100× de diferença.** Conclusão: API/sinalização podem viver em cloud; **mídia vai para dedicado**.

### 11.2 Alavancas de redução (ordem de impacto)

| Alavanca | Ganho | Custo de implementação |
|---|---|---|
| Simulcast + seleção por BWE | 40–60% de egress | média (D9) |
| `track.pause` quando ninguém assiste / aba oculta | 10–40% | baixa |
| Não transcodificar (SFU puro) | elimina CPU de transcoding | zero |
| Dedicated/unmetered para mídia | ~100× no preço do GB | baixa |
| Espectadores em massa via LL-HLS/CDN (fase 4) | 5–10× no GB | alta |
| AV1 (quando HW) | 30–50% de bitrate | alta |

### 11.3 Regra de ouro

> Nenhum byte de mídia deve atravessar um serviço com egress caro, proxy reverso ou CDN paga
> sem necessidade. O caminho cliente → SFU é direto em UDP.

---

## 12. Contrato cliente ↔ backend

### 12.1 REST

| Método | Rota | Descrição |
|---|---|---|
| `POST` | `/v1/auth/guest` | identidade efêmera (device id) → `access_token`, `refresh_token` |
| `POST` | `/v1/rooms` | cria sala → `{room_id, host_token}` |
| `GET` | `/v1/rooms/{id}` | metadados públicos |
| `PATCH` | `/v1/rooms/{id}` | nome, visibilidade, senha, limite (host) |
| `DELETE` | `/v1/rooms/{id}` | encerra (host) |
| `POST` | `/v1/rooms/{id}/join` | autoriza e devolve `{ticket, ws_url, ice_servers, region}` |
| `GET` | `/v1/ice` | STUN/TURN com credencial efêmera (TTL 10 min) |
| `GET` | `/healthz`, `/readyz`, `/metrics`, `/version` | operação |

> **Previsto (não MVP):** `POST /v1/whip/{room}` para publicar via **WHIP** — OBS 30+ e
> encoders compatíveis entram sem o nosso cliente. Mesmo SFU, mesmo contrato de tracks.

Erros: `application/problem+json` (`type`, `title`, `status`, `detail`, `trace_id`).

### 12.2 WebSocket

- URL: `/v1/ws` · subprotocolo `drocsid.v1` · binário **não** usado (JSON texto).
- Primeira mensagem obrigatória: `session.auth` com o `ticket` (TTL 30 s, uso único).
  Nada de token em query string (vaza em log de proxy).
- Envelope: `{"v":1,"id":"<uuid>","type":"...","ts":<ms>,"data":{...}}`
- `id` correlaciona requisição/resposta; erros vêm como `type:"error"` com `data.code`.

**Cliente → servidor**

| Tipo | Dados |
|---|---|
| `session.auth` | `{ticket}` |
| `publish.offer` | `{sdp, tracks:[{track_id,kind,mid,rids}]}` |
| `subscribe.offer` | `{sdp, subs:[{track_id,mid}]}` |
| `unsubscribe` | `{track_ids:[...]}` |
| `ice.candidate` | `{pc:"pub"\|"sub", candidate}` |
| `track.layer` | `{track_id, rid \| "auto"}` |
| `track.pause` | `{track_ids, paused:bool}` |
| `chat.send` | `{text}` |
| `ping` | `{}` |
| `leave` | `{}` |

**Servidor → cliente**

| Tipo | Dados |
|---|---|
| `session.ready` | `{participant_id, room, participants[], tracks[]}` |
| `publish.answer` | `{sdp, track_ids[]}` |
| `subscribe.answer` | `{sdp}` |
| `sdp.invalid` | `{pc, reason}` |
| `ice.candidate` | `{pc, candidate}` |
| `track.added` | `{track_id, publisher, kind, codecs, rids}` |
| `track.removed` | `{track_id}` |
| `peer.joined` / `peer.left` | `{participant}` / `{participant_id}` |
| `track.layer.changed` | `{track_id, rid, reason}` |
| `qoe` | `{track_id, rtt_ms, loss_pct, freeze_count}` (a cada 5 s) |
| `room.closed` | `{reason}` |
| `pong` | `{}` |
| `error` | `{code, message, retryable}` |

### 12.3 Token

JWT **EdDSA (Ed25519)**, TTL 10 min, claims:

```json
{
  "iss": "drocsid",
  "sub": "<user_id>",
  "aud": "sfu",
  "room": "<room_id>",
  "role": "host | participant | viewer",
  "grants": {"publish": true, "subscribe": true, "chat": true, "record": false},
  "jti": "<uuid>",
  "iat": 1763500000,
  "exp": 1763500600
}
```

- SFU valida **offline** com a chave pública (sem ida ao banco no join).
- Revogação: `jti` em denylist no Redis + TTL curto. Renovação via `POST /v1/token/refresh`
  (o refresh token é opaco e fica no keychain do SO).

---

## 13. Segurança

| Tema | MVP |
|---|---|
| Mídia | DTLS-SRTP por hop; chaves nunca saem dos endpoints |
| Transporte | TLS 1.3 na borda; HSTS; WSS obrigatório |
| AuthZ | claims do token; `grants` verificados no SFU **e** na sinalização |
| Entrada | limite de SDP (64 KB), m-lines (32), candidatos (64), taxa de ICE (50/s), mensagens WS (30/s) |
| Abuso | limite por IP e por sala; senha de sala; host pode `kick`/`ban`; rate limit em chat |
| Segredos | env/systemd credentials; nunca em imagem Docker |
| Privacidade | sem gravação por padrão; se houver, consentimento explícito e aviso na sala |
| E2EE (fase 4) | SFrame; SFU deixa de ver frames (perde gravação e inspeção) |

Ameaças modeladas: token roubado (TTL curto + binding de sala), SSRF via SDP/ICE (allowlist de
transportes e IPs), amplificação (nada de UDP aberto sem ICE), sala invadida (senha + ticket de uso único).

---

## 14. Falhas e degradação

| Falha | Comportamento |
|---|---|
| Perda de rede do cliente | ICE restart 1/3/8 s; assinaturas retomam; publish mantém o track |
| UDP bloqueado | TURN/TLS 443; se indisponível, erro claro `network.udp_blocked` |
| Worker panica | `catch_unwind` descarta a sessão; processo e demais salas seguem |
| Nó SFU morre | clientes reconectam em outro nó; sala é reconstruída; ~2–5 s sem mídia |
| Redis cai | mídia em curso segue; novos joins falham (fail-closed); alarme |
| Postgres cai | novos joins/criação falham; sessões ativas seguem |
| Publicador sai | `track.removed`; assinantes renegociam para inactive |
| Congestão no assinante | desce camada; áudio preservado; se persistir, corta vídeo e mantém áudio |
| Keyframe não chega | FIR após 2 s; assinatura marcada degradada; métrica |

---

## 15. Observabilidade

### Métricas mínimas

| Grupo | Métricas |
|---|---|
| Sessão | `ws_connections`, `joins_total{result}`, `join_duration_ms` |
| Sala | `rooms_active`, `participants_active`, `publishers_active` |
| Mídia | `rtp_in_bytes`, `rtp_out_bytes`, `packets_lost`, `jitter_ms`, `rtt_ms` (por sessão) |
| Camadas | `layer_changes_total{from,to}`, `keyframe_requests_total`, `pli_dedup_total` |
| Qualidade | `freezes_total`, `qoe_score` (histograma), `time_to_first_frame_ms` |
| Sistema | `cpu_per_worker`, `nic_tx_mbps`, `tx_drop_total`, `udp_recv_errors` |

### SLOs e alertas

| SLO | Alvo | Alerta |
|---|---|---|
| Join com sucesso | ≥ 99% | < 97% por 5 min |
| p95 time-to-first-frame | ≤ 2 s | > 3 s por 10 min |
| Perda média por sessão | ≤ 1% | > 3% por 5 min |
| Egress do nó | ≤ 60% do NIC | > 80% por 5 min |
| CPU do worker | ≤ 70% | > 85% por 5 min |

Logs estruturados com `room_id`, `participant_id`, `session_id`; **nunca** logar SDP completo
(contém credenciais ICE) nem token. Traces OTLP com spans `join`, `publish`, `subscribe`, `renegotiate`.

---

## 16. Deploy

```mermaid
flowchart TB
    DNS["DNS geo / latency"] --> EDGE1["Borda região A<br/>TLS 443"]
    DNS --> EDGE2["Borda região B<br/>TLS 443"]
    EDGE1 --> API1["API + sinalização"]
    EDGE2 --> API2["API + sinalização"]
    API1 --> PG[("Postgres primary")]
    API1 --> RD[("Redis")]
    API2 --> PG
    API2 --> RD
    API1 --> SFU1["SFU dedicado A<br/>10 Gbps"]
    API2 --> SFU2["SFU dedicado B<br/>10 Gbps"]
    SFU1 --> TURN1["coturn A"]
    SFU2 --> TURN2["coturn B"]
```

| Componente | Onde | Por quê |
|---|---|---|
| API + sinalização | cloud (container) | baixo tráfego, escala horizontal |
| SFU | **bare metal / dedicado** | egress e UDP; evitar NAT e cloud cara |
| coturn | junto do SFU | relay só como fallback |
| Postgres | gerenciado | simplicidade |
| Redis | gerenciado | presença e afinidade |

Portas: `443/tcp` (TLS/WSS), `7881/udp` (mídia), `3478/udp+tcp` (STUN/TURN), `5349/tcp` (TURNS),
`49152–65535/udp` (relay TURN). Firewall fecha todo o resto.

Kubernetes **não** para o SFU no MVP (hostNetwork + UDP + CPU pinning é melhor em bare metal).
API/sinalização podem ir para k8s depois.

---

## 17. Riscos

| Risco | Impacto | Mitigação |
|---|---|---|
| `str0m` é 0.x, API muda | retrabalho | pin exato + crate adaptadora `drocsid-rtc` |
| Frame mode não escala em CPU | custo por nó | benchmark S3; migrar para RTP mode atrás do mesmo trait |
| WebView2 limita `getDisplayMedia` | bloqueia captura | spike S1; fallback captura nativa em Rust |
| WebKitGTK sem WebRTC no Linux | atrasa Linux/macOS | caminho nativo (str0m + captura própria) |
| Mobile não tem `getDisplayMedia` no WebView | atrasa M5 | captura nativa (MediaProjection/ReplayKit) + WebRTC nativo |
| Sala = 1 nó (SPOF) | queda derruba sala | reconexão rápida; cascade na fase 4 |
| Codec do publicador incompatível | espectador não assiste | preferir H.264 + VP8; validar no join |
| Tempestade de PLI | engasgo na entrada | dedupe 500 ms + keyframe sob demanda |
| Egress estimado errado | prejuízo | medir bytes reais por sessão desde o dia 1 |

---

## 18. Decisões em aberto

1. **D7** — frame mode vs RTP mode: decidir com o benchmark S3 (CPU por Mbps e por assinante).
2. **D8** — confirmar dois PCs vs um PC com renegociação; medir tempo de entrada.
3. **D9** — 3 camadas fixas ou SVC (VP9/AV1) quando HW permitir.
4. **D10** — H.264 High vs Constrained Baseline para texto nítido em tela.
5. Coturn próprio vs TURN gerenciado no início (custo x operação).
6. Limite de participantes por sala no MVP (proposta: 50, 8 publicando).
7. Estratégia de região: sala fixa na região do host ou escolha por maioria dos espectadores.
8. Chat: DataChannel (baixa latência, sem histórico) vs WS (histórico, moderação) — provável WS no MVP.

Cada item vira um ADR curto quando fechado. Formato sugerido: contexto, decisão, consequências.

---

## 19. Apêndice — Perfil single-node (EC2, ≤ 10 pessoas)

Premissa: **1 publicador + 9 espectadores**, 1080p60, uso hobby (sem fins de lucro), ~2 h/dia.

### 19.1 Capacidade

10 pessoas é ~2% de um nó SFU. Encaminhar 45 Mbps custa fração de vCPU e < 500 MB de RAM.
O limite deste perfil **não é a arquitetura**: é a **fatura de egress** e a instância ser
pequena/burstable. Tudo do §10.3 fase 1 vale; cascade e multi-região são desnecessários.

### 19.2 Dimensionamento

| Item | Mínimo | Confortável |
|---|---|---|
| vCPU | 2 | 2–4 |
| RAM | 2 GB | 4 GB |
| Disco | 20 GB gp3 | 30 GB gp3 |
| Rede | baseline ≥ 128 Mbps | ≥ 256 Mbps |
| IP | IPv4 público (EIP) | EIP fixo |

Evitar `t2.micro`/`t3.micro` (1 vCPU, 1 GB) rodando Postgres + Redis + SFU juntos.
Se for o que existe: habilitar **CPU credits unlimited** e criar 2 GB de swap;
aceitar que picos de CPU viram jitter.

### 19.3 Custo de egress (9 assinantes, 60 h/mês)

| Cenário | Bitrate/assinante | Egress | GB/h | GB/mês | @ US$ 0,09/GB |
|---|---|---|---|---|---|
| 1080p60 sem simulcast | 5,0 Mbps | 45 Mbps | 20,3 | 1.215 | ~US$ 109 |
| 1080p60 + simulcast | 2,0 Mbps | 18 Mbps | 8,1 | 486 | ~US$ 44 |
| 720p30 (default p/ espectador) | 1,5 Mbps | 13,5 Mbps | 6,1 | 365 | ~US$ 33 |

Fórmula: `GB/mês × tarifa da região`. `us-east-1` ≈ US$ 0,09/GB; regiões como
`sa-east-1` costumam ser mais caras — confira a tabela da sua região.
Se a conta ainda tiver os 100 GB/mês de free tier, isso cobre ~12 h/mês no cenário de 2 Mbps.

> Simulcast não é otimização opcional neste perfil: é o que corta a conta pela metade.

### 19.4 Ajustes específicos de EC2

1. **Região perto dos usuários.** Para Brasil, `sa-east-1`; latência domina a percepção
   (RTT de 120 ms cross-region já estoura o RNF-01).
2. **Elastic IP.** O EC2 faz NAT 1:1: a ENI tem IP privado e o EIP é traduzido. Anuncie o
   **EIP como candidato host** (`sfu.public_ip`), senão o ICE oferece um IP privado inalcançável.
3. **Security group de entrada:** `80/tcp` (ACME), `443/tcp`, `7881/udp`, `3478/udp+tcp`,
   `5349/tcp`, `49152–65535/udp` (relay TURN). Saída liberada.
4. **`network_mode: host`** para SFU e coturn se usar Docker. Bridge + NAT masquerade quebra
   o candidato ICE e esconde o IP real do cliente.
5. **coturn:** `external-ip=<ip-privado>/<EIP>` e `relay-ip=<ip-privado>`.
6. **sysctl:** `net.core.rmem_max=26214400`, `net.core.wmem_max=26214400`.
7. **Budget alarm** na AWS (ex.: US$ 25/mês). Egress é o único custo que pode surpreender.

### 19.5 O que desligar neste perfil

Cascade, multi-região, gravação, LL-HLS, DataChannel e mix de áudio. **Manter** simulcast,
pausa de track e limite de camada — são as alavancas de custo do §11.2.

### 19.6 Quando sair do single-node

- Egress passou de ~US$ 50/mês: um VPS com tráfego incluso (ex.: Hetzner) cai para a casa de
  €5–10/mês e paga o esforço de migração em poucos meses.
- Mais de ~30 espectadores simultâneos ou 2+ publicadores 1080p60.
- Necessidade de HA: segundo nó + coordenador (fase 2 do §10.3).

---

## 20. Apêndice — Dados (Postgres + Redis)

### 20.1 Divisão de responsabilidade

| Onde | Papel | O que guarda | Se cair |
|---|---|---|---|
| **Postgres** | fonte da verdade | usuários, salas, papéis, bans, auditoria, gravações | joins e criação falham; mídia ativa segue |
| **Redis** | estado efêmero / tempo real | tickets, presença, afinidade sala→nó, denylist, rate limit | mídia ativa segue; joins falham (fail-closed) |
| **Memória do SFU** | hot path | `Rtc`, tracks, assinaturas, buffers | é derivável; cliente reconecta |

Regra: **nada de SDP, frame ou histórico de presença no Redis**. O caminho de mídia nunca consulta
banco.

### 20.2 Schema (Postgres)

```sql
create extension if not exists citext;

create table users (
  id            uuid primary key,              -- UUIDv7 gerado na aplicação
  handle        citext unique,
  display_name  text not null,
  avatar_url    text,
  is_guest      boolean not null default true,
  created_at    timestamptz not null default now(),
  anonymized_at timestamptz
);

create table identities (
  id         uuid primary key,
  user_id    uuid not null references users(id) on delete cascade,
  provider   text not null,                    -- guest | google | github
  subject    text not null,
  created_at timestamptz not null default now(),
  unique (provider, subject)
);

create table rooms (
  id               uuid primary key,
  short_code       text not null unique,       -- link curto
  owner_id         uuid references users(id) on delete set null,
  name             text not null,
  visibility       text not null check (visibility in ('open','password','closed')),
  password_hash    text,                       -- argon2id; null em open/closed
  max_participants int  not null default 50 check (max_participants between 2 and 500),
  max_publishers   int  not null default 8  check (max_publishers between 1 and 50),
  region           text not null,
  created_at       timestamptz not null default now(),
  closed_at        timestamptz,
  check (visibility <> 'password' or password_hash is not null)
);

create index rooms_open_idx on rooms (region) where closed_at is null;

create table room_members (
  room_id   uuid not null references rooms(id) on delete cascade,
  user_id   uuid not null references users(id) on delete cascade,
  role      text not null check (role in ('host','participant','viewer')),
  joined_at timestamptz not null default now(),
  left_at   timestamptz,
  primary key (room_id, user_id)
);

create index room_members_user_idx on room_members (user_id);

create table room_bans (
  room_id    uuid not null references rooms(id) on delete cascade,
  user_id    uuid not null references users(id) on delete cascade,
  banned_by  uuid references users(id) on delete set null,
  reason     text,
  created_at timestamptz not null default now(),
  expires_at timestamptz,
  primary key (room_id, user_id)
);

create table recordings (            -- fase 3
  id          uuid primary key,
  room_id     uuid not null references rooms(id) on delete cascade,
  status      text not null check (status in ('recording','processing','ready','failed')),
  object_key  text,
  duration_ms bigint,
  size_bytes  bigint,
  started_at  timestamptz not null default now(),
  ended_at    timestamptz
);

create table audit_events (
  id       bigserial primary key,
  at       timestamptz not null default now(),
  actor_id uuid,
  room_id  uuid,
  kind     text not null,
  payload  jsonb not null default '{}'::jsonb
);

create index audit_room_idx on audit_events (room_id, at desc);
```

Notas:

- **UUIDv7 na aplicação** (crate `uuid`), não no banco: mantém o schema portátil entre versões do Postgres.
- `room_members` com PK `(room_id, user_id)` torna reentrada idempotente.
- `password_hash` só existe quando `visibility='password'` (garantido por `check`).
- `audit_events` é *append-only*; nunca atualizar linha.
- Migrações versionadas em `migrations/` com `sqlx migrate`; nenhum `ALTER` manual em produção.

### 20.3 Chaves Redis

| Chave | Tipo | TTL | Uso |
|---|---|---|---|
| `ticket:{id}` | string (JSON) | 30 s | ticket de WS de uso único (`GETDEL`) |
| `presence:{room}` | set | — | IDs dos participantes presentes |
| `presence:{room}:{pid}` | string (JSON) | 45 s | sessão, nó, tracks, `last_seen` |
| `room:node:{room}` | string | 1 h | afinidade sala → nó SFU |
| `node:{id}` | string (JSON) | 15 s | registro e carga do nó (heartbeat) |
| `revoked:{jti}` | string | até `exp` | denylist de token |
| `rl:{scope}:{key}` | string (contador) | janela | rate limit (join, chat, ICE) |
| `chat:{room}` | list | 24 h | últimas 200 mensagens (opcional) |
| `events:room:{id}` (pub/sub) | canal | — | leque entre réplicas de API/sinalização |

Regras:

- `maxmemory-policy noeviction` com TTLs explícitos: ticket não pode sumir por pressão de memória.
- Presença reconcilia na leitura (`SMEMBERS` + `MGET`; ausente = expirou).
- `revoked:{jti}` usa TTL igual ao tempo restante do token — a denylist se limpa sozinha.
- Redis **não** é fonte de verdade: perder tudo só derruba joins e presença, não dados de produto.

### 20.4 Consistência e ciclo de vida

| Evento | Efeito |
|---|---|
| Join | Postgres autoriza → ticket no Redis → worker cria sessão em memória |
| Heartbeat (15 s) | renova `presence:*` e `node:*` |
| Queda sem `leave` | presença expira em 45 s; sala e mídia dos outros seguem |
| Fechar sala | `UPDATE rooms SET closed_at` + `room.closed` + limpeza de presença |
| Revogar token | `SET revoked:{jti}` com TTL restante |
| Restart do nó | estado em memória é descartado; clientes reconectam e repovoam presença |

Retenção e backup:

- `audit_events`: 90 dias (job diário de purge).
- Contas guest: anonimizadas após 30 dias (`anonymized_at` preenchido, PII removida).
- Postgres: `pg_dump` noturno para S3; PITR se for gerenciado.
- Redis: **sem backup** (efêmero por definição).
- Gravações (fase 3): lifecycle de 30 dias no bucket.

### 20.5 Single-node (EC2 ≤ 10 pessoas)

Postgres e Redis em containers com volume local, `shared_buffers=256MB`, Redis com 128 MB e
`noeviction`. Para 10 pessoas isso ocupa < 1 GB de RAM somando os dois. Se o host tiver 2 GB,
deixe o Postgres fora do mesmo cgroup do SFU ou limite a memória de ambos com `mem_limit`.
