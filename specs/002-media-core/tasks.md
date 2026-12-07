# 002 — Tarefas

> Uma tarefa por vez. `[ ]` pendente · `[~]` em andamento · `[x]` concluída.
> Ordem: spikes primeiro (fecham as ADRs), depois o caminho de mídia.

## Spikes (destravam as ADRs)

- [x] S1: harness frame vs RTP — custo de fanout em 0/1/5/10/20/50 assinantes + custo medido de decode/encode
- [x] S1: relatório `spikes/S1.md` com máquina, comando e números → fecha **ADR-010** (RTP mode)
- [ ] S2: dois PCs (`pc-pub`/`pc-sub`) no `str0m` 0.26 com Chrome e WebView2 → fecha **ADR-011**
- [ ] S2: simulcast `h/m/l` negociando as três camadas → fecha **ADR-012**
- [ ] S3: H.264 `packetization-mode=1` vs VP8 — tempo até primeiro frame e troca de camada → fecha **ADR-013**
- [~] Atualizar `docs/decisions.md` com o veredito de cada ADR (ADR-010 fechada; 011–013 pendentes)

## Fundação de mídia

- [ ] `raskol-rtc`: porta `MediaEngine` (`PeerSession`, `RtpPacket`, `Mid/Rid`) com adaptador `str0m`
- [x] `raskol-rtc`: socket UDP `7881` por worker com `SO_REUSEPORT` e demux por ufrag
- [ ] `raskol-rtc`: testes de integração `str0m`×`str0m` (offer/answer, ICE em loopback)
- [ ] `raskol-store`: repositório de `rooms`, `room_members`, `room_bans` (SeaORM)
- [ ] `raskol-api`: `POST /v1/rooms`, `GET/PATCH/DELETE /v1/rooms/{id}`, `room_full`, `session_expired`
- [ ] `raskol-api`: `GET /v1/ice` com credencial TURN efêmera (`TURN_SECRET` HMAC)
- [ ] `raskol-api`: `POST /v1/rooms/{id}/join` com `room_token` (Ed25519, `aud=room`, TTL curto)

## Sinalização

- [ ] `raskol-signaling`: `/v1/ws` autenticado por `room_token`, uma sessão por conexão
- [ ] `publish.offer`/`publish.answer` com validação de `is_guest`, ban e `publish` grant
- [ ] `subscribe.offer`/`subscribe.answer` com `desired_layer`
- [~] `ice.candidate` nos dois sentidos (remoto injetado; `leave`/queda de WS ainda não liberam subscription)
- [ ] `offer_in_flight` para ofertas concorrentes na mesma sessão

## SFU

- [~] `Room`: participantes e publicadores (máquina de estados pronta); assinaturas e presença no Redis pendentes
- [~] Encaminhamento RTP: política, fan-out e loop do engine prontos; adaptador str0m (RTP reescrito) pendente
- [x] **Nunca envia delta antes do keyframe**: gate por `(track, rid)` (buffer de GOP no engine pendente)
- [ ] `track.layer`: troca de camada + PLI da camada nova
- [x] Dedupe de PLI: no máximo 1 por `(track, rid)` a cada 500 ms (FIR como fallback ainda não)
- [~] `track.pause`: estado e mensagem prontos; interrupção do egress depende do adaptador str0m
- [ ] Keyframe sob demanda ao entrar um assinante (sem PLI storm)

## Qualidade e robustez

- [~] QoE por assinante a cada 5 s: forma da mensagem pronta; amostragem depende das estatísticas do engine
- [ ] Reconexão com ICE restart em 1/3/8 s
- [ ] TURN fallback quando o UDP direto falha (≤ 5 s para conectar)
- [ ] Política de `room_full` (50 participantes / 8 publicando) e `room.closed` no fechamento do host
- [ ] `track.pause`/`leave` propagados no gateway para os demais assinantes

## Observabilidade

- [ ] Métricas: `raskol_rtp_forwarded_bytes{room,track,rid}`, `raskol_pli_total{track,rid}`, `raskol_subscription_layer{layer}`, `raskol_room_participants{room}`
- [ ] Spans sem PII no join e no publish (sem SDP, sem candidato, sem payload)
- [ ] QoE exportado para `/metrics` (histograma de RTT, jitter, perda)

## Benchmarks e aceite

- [ ] Benchmark 1 publicador + 20 assinantes em 1080p60 sem queda de worker
- [ ] Validar "payload não copiado por assinante" (contador de alocações por pacote)
- [ ] 30 joins simultâneos ≤ 1 PLI por `(track, rid)` a cada 500 ms
- [ ] Troca de camada entrega o primeiro frame em ≤ 300 ms
- [ ] Áudio Opus sem reencode (hash do payload preservado)
- [ ] E2E Playwright: navegador publica vídeo sintético, segundo navegador assiste
- [ ] `docs/contract.md` e `docs/data-model.md` atualizados com o que a implementação revelou
- [ ] `fmt`, `clippy -D warnings`, `nextest`, `deny`, contrato sem drift
