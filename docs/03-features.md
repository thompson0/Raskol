# 03 — Features

> **Status:** rascunho para revisão · **Última atualização:** 2026-11-19
> **Escopo:** backend. Itens de cliente aparecem só quando definem contrato ou critério de aceite conjunto.
> Requisitos citados: `RF-*` / `RNF-*` de [01-arquitetura.md](./01-arquitetura.md#2-requisitos).

---

## 1. North star

> Um jogador abre um link, compartilha a tela em 1080p60 e 20 amigos assistem com menos de 150 ms
> de latência, sem instalar nada além do app de 15 MB, a um custo de egress que não inviabiliza o produto.

**Personas**

| Persona | Precisa de |
|---|---|
| **Host/streamer** | compartilhar tela + áudio do jogo + mic, ver quem está assistindo, moderar |
| **Espectador** | entrar por link, assistir com qualidade adaptativa, chat |
| **Convidado** | publicar a própria tela/mic em salas pequenas |
| **Operador** | métricas por sala, derrubar sessão, diagnosticar QoE |

---

## 2. Escopo do MVP (MoSCoW)

### Must

| ID | Feature |
|---|---|
| F-01 | Identidade guest + token de sala (JWT Ed25519, TTL 10 min) |
| F-02 | Criar/entrar/encerrar sala por link; sala aberta ou com senha |
| F-03 | Presença em tempo real (entrou/saiu, TTL 30 s) |
| F-04 | Sinalização WS (auth, oferta/resposta, ICE trickle, erros tipados) |
| F-05 | Publicar tela 1080p60 + áudio do jogo + mic (1 vídeo simulcast + 2 áudios) |
| F-06 | Assinar N tracks (1 publicador → até 20 espectadores por sala no beta) |
| F-07 | Keyframe sob demanda com deduplicação |
| F-08 | Seleção automática de camada por BWE + pausa de track invisível |
| F-09 | Chat de texto via WS |
| F-10 | Reconexão com ICE restart e retomada de assinaturas |
| F-11 | TURN fallback (coturn) + configuração de ICE via API |
| F-12 | Métricas, traces e QoE por sessão |
| F-13 | Loadgen e harness de teste (sem cliente nativo) |

### Should

| ID | Feature |
|---|---|
| F-14 | Override manual de camada (`track.layer`) |
| F-15 | Host pode kick/ban e transferir host |
| F-16 | Senha de sala com Argon2id + rate limit de tentativa |
| F-17 | Dashboard por sala (Grafana) |
| F-18 | Limite de publicadores e de participantes por plano/config |
| F-19 | Feature flags para rollout (simulcast on/off, codec) |

### Could (pós-MVP)

| ID | Feature |
|---|---|
| F-20 | Gravação para S3 (tap de RTP + fMP4) |
| F-21 | Espectadores em massa via LL-HLS/CDN |
| F-22 | E2EE (SFrame) |
| F-23 | Cascade entre nós SFU |
| F-24 | Mix de áudio para salas grandes |
| F-25 | DataChannel para chat/reações de baixa latência |
| F-26 | Legendas/transcrição |
| F-27 | Clipes e highlights |
| F-28 | Publicação via WHIP (OBS 30+ e encoders compatíveis) |
| F-29 | Mobile: Android → iOS |
| F-30 | Qualidade 1440p60 |
| F-31 | Qualidade 4K60 |
| F-32 | 120 fps (opcional, requer display 120 Hz) |
| F-33 | Linux (PipeWire/portal) |
| F-34 | macOS (ScreenCaptureKit) |

### Won't (explicitamente fora)

- Mobile nativo **no MVP** (entra em M5, logo após Windows).
- 4K120, HDR, VRR.
- Transcodificação de codec no servidor.
- Overlay in-game / injeção no processo do jogo.
- Feed social, descoberta, monetização.
- Multi-tenant enterprise (SSO/SAML) no MVP.

---

## 3. Spikes bloqueantes

Nenhum código de produção antes destes resultados. Cada spike tem prazo e critério de saída.

| ID | Spike | Prazo | Critério de saída | Decisão afetada |
|---|---|---|---|---|
| **S1** | `getDisplayMedia` no WebView2: permissão do host, 1080p60, simulcast 3 rids | 3 dias | captura funciona; SDP tem `a=simulcast:send h;m;l`; 60 fps estável; CPU < 25% em 1080p60 | D4 / caminho nativo |
| **S2** | `str0m` como SFU: 1 pub browser → 2 subs em camadas diferentes | 5 dias | keyframe inicial < 1 s; troca de camada < 300 ms; PLI deduplicado; sem artefato | D7 / D8 / D9 |
| **S3** | Benchmark frame mode vs RTP mode | 3 dias | Mbps/núcleo e CPU/assinante medidos; decisão registrada | D7 |
| **S4** | Matriz de rede: NAT simétrico, UDP bloqueado, TURN/TLS 443 | 2 dias | conexão estabelece em ≤ 5 s em todos os cenários | F-11 |
| **S5** | WebKitGTK/WebRTC no Linux (informativo, não bloqueia Windows) | 2 dias | relatório: viável / exige caminho nativo | D5 |

Regra: spike que falha **não** vira dívida escondida — vira mudança de decisão em `01`.

---

## 4. Épicos e critérios de aceite

### E1 — Identidade e acesso

**Histórias**
- Como visitante, quero entrar sem criar conta para reduzir atrito.
- Como host, quero um token que só valha para a minha sala.
- Como operador, quero revogar um token rapidamente.

**Aceite**
- [ ] `POST /v1/auth/guest` devolve `access_token` + `refresh_token`; device id persistido no cliente.
- [ ] Token de sala valida offline no SFU (sem query no join) e expira em 10 min.
- [ ] Token de outra sala é rejeitado com `403 room_mismatch`.
- [ ] `jti` revogado é rejeitado em ≤ 5 s (denylist Redis).
- [ ] Refresh rotaciona o refresh token e invalida o anterior.
- [ ] Nenhum token aparece em log (teste com regex no pipeline de log).

### E2 — Salas e presença

**Histórias**
- Como host, quero criar uma sala e compartilhar um link curto.
- Como espectador, quero ver quem está na sala.
- Como host, quero fechar a sala e derrubar as sessões.

**Aceite**
- [ ] `POST /v1/rooms` gera `room_id` curto e único (colisão testada).
- [ ] Sala com senha exige `password` no join; 5 tentativas erradas ⇒ 429 por 10 min.
- [ ] Limite de participantes e de publicadores aplicado **no join** e revalidado no publish.
- [ ] Presença expira em 30 s após queda sem `leave`.
- [ ] `DELETE /v1/rooms/{id}` só pelo host; envia `room.closed` e fecha os PCs.
- [ ] Transferência de host não derruba mídia.

### E3 — Sinalização

**Histórias**
- Como cliente, quero negociar SDP e ICE por um canal único e tipado.
- Como operador, quero que uma mensagem inválida não derrube a conexão.

**Aceite**
- [ ] Primeira mensagem precisa ser `session.auth`; sem ela, fecha em 5 s com `4401`.
- [ ] Envelope `v/id/type/ts/data`; mensagem fora do schema ⇒ `error` com `code`, conexão permanece.
- [ ] SDP > 64 KB ou > 32 m-lines ⇒ `sdp.invalid`, sem alterar estado.
- [ ] Duas ofertas pendentes no mesmo PC ⇒ `409 offer_in_flight`.
- [ ] > 30 msg/s ⇒ throttle com `429` lógico, sem queda.
- [ ] Heartbeat 15 s; 3 `pong` perdidos ⇒ sessão encerrada e presença expirada.
- [ ] Reconexão em ≤ 5 s reanexa a sessão e reenvia `session.ready` com estado atual.

### E4 — Núcleo do SFU

**Histórias**
- Como host, quero publicar minha tela e ter certeza de que todos recebem.
- Como espectador, quero entrar e ver imagem em menos de 2 s.

**Aceite**
- [ ] 1 publicador + 20 assinantes em 1080p60 sem queda de worker.
- [ ] Time-to-first-frame p95 ≤ 2 s (medido no cliente e no servidor).
- [ ] Payload não é copiado por assinante (`Arc` compartilhado; validado no benchmark B2).
- [ ] Áudio Opus passthrough; sem reencodificação (verificado por hash de payload no teste).
- [ ] `track.added` antes do primeiro frame; assinante nunca recebe delta sem keyframe.
- [ ] 30 joins simultâneos ⇒ no máximo 1 PLI por (track, rid) a cada 500 ms.
- [ ] Worker nunca bloqueia em peer lento: `tx_drop` incrementa, resto da sala segue.

### E5 — Qualidade adaptativa

**Histórias**
- Como espectador com internet ruim, quero continuar vendo sem travar.
- Como host, quero forçar qualidade máxima para gravar.

**Aceite**
- [ ] Com 3% de perda injetada, camada desce em ≤ 2 s e não há freeze > 300 ms (RNF-03).
- [ ] Sem perda, camada sobe em ≤ 3 s de banda estável (histerese de 20%).
- [ ] `track.pause` interrompe egress em ≤ 200 ms e retoma com keyframe.
- [ ] `track.layer` manual é respeitado e não é sobrescrito pelo automático por 60 s.
- [ ] `qoe` enviado a cada 5 s com RTT, perda, jitter, freezes e camada atual.

### E6 — Resiliência

**Histórias**
- Como usuário, quero trocar de Wi-Fi sem cair da chamada.
- Como operador, quero que um bug em uma sala não derrube o processo.

**Aceite**
- [ ] Troca de rede: ICE restart em 1/3/8 s; mídia volta em ≤ 5 s p95.
- [ ] `catch_unwind` isola panic de sessão; 100 salas seguem ativas no teste.
- [ ] `leave` limpa estado em ≤ 1 s (sem leak de `Rtc`, verificado com contador).
- [ ] Graceful shutdown drena 30 s e envia `room.closed`.
- [ ] Nó morto: cliente reconecta em outro nó em ≤ 5 s (teste de caos em staging).

### E7 — Operação e teste

**Histórias**
- Como operador, quero ver por sala quem está sofrendo.
- Como dev, quero reproduzir carga sem abrir 50 navegadores.

**Aceite**
- [ ] Todas as métricas do §15 de `01` exportadas e com dashboard.
- [ ] Span `join` mostra cada etapa (auth, attach, SDP, ICE, primeiro frame).
- [ ] Loadgen: 1 pub sintético + 50 subs, duração 10 min, QoE exportado.
- [ ] `docker-compose up` sobe Postgres, Redis, MinIO e coturn em ≤ 60 s.
- [ ] Alerta de perda > 3% dispara em staging (teste com netem).

### E8 — Contrato e harness

**Histórias**
- Como dev de cliente, quero tipos gerados a partir do contrato.
- Como dev de backend, quero testar sem o app nativo.

**Aceite**
- [ ] OpenAPI 3.1 publicado em `/openapi.json` e validado no CI.
- [ ] Schema WS versionado (`v:1`) com testes de compatibilidade (campo novo opcional não quebra).
- [ ] Tipos TypeScript gerados (`openapi-typescript` + schema WS → `zod`).
- [ ] Harness web publica tela e assina em Chrome/WebView2 sem o app Tauri.
- [ ] Teste de contrato falha se um campo obrigatório for removido.

---

## 5. Fases

Premissa: 1 dev sênior full-time. Faixas, não promessas.
Plataformas seguem ordem fixa: **Windows → mobile → Linux → macOS**.

### 5.1 Trilha de plataformas

| Ordem | Plataforma | Captura | Transporte | Marco |
|---|---|---|---|---|
| 1 | **Windows** | WGC (via WebView2 no MVP; nativa no Q2) | WebRTC do WebView2 | M1–M4 |
| 2 | **Android** | MediaProjection (nativo) | `org.webrtc` ou `str0m` | M5 |
| 3 | **iOS** | ReplayKit Broadcast Extension | `WebRTC.framework` ou `str0m` | M5 |
| 4 | **Linux** | PipeWire + portal | `str0m` cliente | M6 |
| 5 | **macOS** | ScreenCaptureKit | `str0m` cliente | M7 |

Mobile vem antes de Linux/macOS porque é onde está o público de jogo — mas WebView móvel não
captura tela, então M5 já exige o caminho nativo (não dá para adiar).

### 5.2 Trilha de qualidade (paralela)

| Tier | Entrega | Pré-requisito | Marco |
|---|---|---|---|
| **Q1** | 1080p60 | MVP | M4 |
| **Q2** | 1440p60 | encoder HW + ~10 Mbps por espectador | durante M5 |
| **Q3** | 4K60 | AV1 (preferível) ou H.264 L5.2 + 20 Mbps | após M6 |
| **Q4** | 120 fps | display 120 Hz + pacing de captura | oportunista |

Custo de referência: Q3 com 9 espectadores = 180 Mbps ≈ 81 GB/h ≈ US$ 7,3/h em `us-east-1`.
Por isso 4K60 é **opt-in**; o default continua 1080p60/1440p60.

### 5.3 Marcos

| Fase | Entrega | Duração | Critério de saída |
|---|---|---|---|
| **M0** | Docs + spikes S1–S4 | 2–3 sem | decisões D7–D10 fechadas com dados |
| **M1** | Walking skeleton: auth, salas, WS, 1:1 (1 pub → 1 sub) | 3 sem | dois browsers trocam tela por 10 min sem cair |
| **M2** | 1:N + simulcast + keyframe + camada | 3 sem | 1 pub + 20 subs, TTF p95 ≤ 2 s |
| **M3** | Hardening: reconexão, TURN, limites, observabilidade | 2–3 sem | SLOs verdes em staging por 72 h |
| **M4** | Beta fechado **Windows 1080p60** | 2 sem | 20 salas simultâneas, custo medido por viewer-hour |
| **M5** | **Mobile:** Android, depois iOS | 6–8 sem | publicar tela + áudio do jogo em 4G/Wi-Fi |
| **M6** | **Linux** | 3–4 sem | PipeWire/portal + 1440p60 |
| **M7** | **macOS** | 3–4 sem | ScreenCaptureKit + 1440p60 |
| **M8** | Escala: multi-nó, cascade, LL-HLS, gravação | 6+ sem | 1.000 espectadores em 1 sala via CDN |

**M1 é o ponto de não-retorno:** se 1:1 com `str0m` não ficar estável, reavaliar D2 antes de M2.
**M5 é o segundo:** mobile exige pipeline nativo; não iniciar antes de M4 verde.

---

## 6. Backlog priorizado

| Ordem | ID | Item | Prioridade | Depende de |
|---|---|---|---|---|
| 1 | S1–S4 | Spikes | P0 | — |
| 2 | F-01 | Guest + token | P0 | S2 |
| 3 | F-02 | Salas | P0 | F-01 |
| 4 | F-04 | Sinalização WS | P0 | F-01 |
| 5 | F-05/F-06 | Publish/subscribe 1:1 | P0 | F-04, S2 |
| 6 | F-07 | Keyframe + dedupe | P0 | F-05 |
| 7 | F-08 | Simulcast + BWE | P0 | F-07, S3 |
| 8 | F-03 | Presença | P1 | F-02 |
| 9 | F-09 | Chat | P1 | F-04 |
| 10 | F-10 | Reconexão/ICE restart | P1 | F-05 |
| 11 | F-11 | TURN | P1 | S4 |
| 12 | F-12/F-13 | Observabilidade + loadgen | P1 | F-06 |
| 13 | F-14/F-15/F-16 | Camada manual, moderação, senha | P2 | F-08 |
| 14 | F-20+ | Gravação, LL-HLS, E2EE, cascade | P3 | M8 |
| 15 | F-29 | Android (captura + WebRTC nativo) | P2 | M4 |
| 16 | F-29 | iOS (ReplayKit) | P2 | Android |
| 17 | F-30/F-31 | 1440p60 / 4K60 | P2 | M4 |
| 18 | F-28 | WHIP (OBS) | P3 | M6 |
| 19 | F-33/F-34 | Linux / macOS | P3 | M5 |

---

## 7. Métricas de sucesso

| Métrica | Alvo MVP | Fonte |
|---|---|---|
| Join com sucesso | ≥ 99% | `joins_total{result}` |
| Time-to-first-frame p95 | ≤ 2 s | span + cliente |
| Freezes por 10 min | < 1 | QoE |
| Latência glass-to-glass p95 | ≤ 150 ms intra-região | `abs-capture-time` |
| Custo por viewer-hour (2 Mbps) | ≤ US$ 0,02 | bytes de egress / fatura |
| Salas simultâneas em staging | 20 (1 pub + 20 subs) | loadgen |
| Uptime do plano de controle | 99,5% | probe sintético |

---

## 8. Definition of Done (por item)

- [ ] Teste unitário do caso feliz **e** dos erros de borda.
- [ ] Teste de integração quando cruza crate/processo.
- [ ] Métrica + span com `room_id`/`participant_id`.
- [ ] Erro tipado, documentado no OpenAPI/WS schema e sem `unwrap`.
- [ ] Limites aplicados (tamanho, taxa, quantidade).
- [ ] Sem regressão nos benchmarks de mídia (quando tocar o hot path).
- [ ] Doc atualizada (`01`/`02`/`03`) se mudou contrato ou decisão.
- [ ] Feature flag se o comportamento for arriscado (simulcast, codec, camada).

---

## 9. Riscos por feature

| Feature | Risco | Mitigação |
|---|---|---|
| F-05 publish | WebView2 não captura como esperado | S1 + caminho nativo planejado |
| F-06 subscribe | renegociação em cascata ao entrar | agrupar `track.added` em 200 ms |
| F-07 keyframe | tempestade de PLI | dedupe global + FIR fallback |
| F-08 camada | oscilação (flapping) | histerese 20%/3 s + histerese assimétrica |
| F-10 reconexão | duplicação de sessão | `session_id` idempotente + TTL de presença |
| F-11 TURN | custo do relay | só fallback; métrica de % relayado |
| F-12 QoE | métrica cara | agregação no worker a cada 5 s, não por pacote |
| F-20 gravação | custo/latência | tap assíncrono, nunca no caminho crítico |
| F-29 mobile | WebView móvel não captura tela | pipeline nativo desde M5 (MediaProjection/ReplayKit) |
| F-29 iOS | ReplayKit exige Broadcast Extension; App Store | validar em M5 antes de prometer data |
| F-31 4K | egress 4× e decode pesado | opt-in, default 1440p, AV1 quando houver HW |
| F-28 WHIP | interoperabilidade de encoder | tratar como publisher normal, sem caso especial |

---

## 10. Perguntas que o MVP precisa responder

1. Frame mode aguenta 1 pub + 50 subs por núcleo? (B1/B3)
2. 3 camadas fixas são suficientes ou SVC muda o jogo? (D9)
3. O cliente aguenta 8 áudios + 1 vídeo 1080p60 sem aquecer? (decode no webview)
4. Qual o custo real por viewer-hour com simulcast em produção? (F-12)
5. Vale a pena TURN próprio ou gerenciado no primeiro trimestre?
6. A sala deve ficar na região do host ou da maioria dos espectadores?
7. WebView2 é suficiente para o beta ou a captura nativa entra já no M1?
8. 1440p60 justifica o dobro de egress para o público de jogo? (Q2)
9. Mobile precisa de 60 fps ou 30 fps já resolve? (bateria e rede)
10. WHIP/OBS substitui o cliente próprio para streamers?
