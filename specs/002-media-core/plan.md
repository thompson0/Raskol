# 002 — Plano

## 1. Abordagem

A mídia é **forwarding puro**: o SFU termina ICE/DTLS, autentica o join, decide quais camadas cada
assinante recebe e reescreve os cabeçalhos. Nenhum frame é decodificado, nada é gravado, nada é
transcodificado (ADR-009).

O caminho é construído em camadas, cada uma atrás de uma fronteira estável:

```
raskol-api (REST de sala)      raskol-signaling (WS /v1/ws)
            \                        /
             raskol-sfu (Room, Participant, Subscription)
                        |
             raskol-rtc (porta MediaEngine; hoje = str0m 0.26)
```

`raskol-rtc` é a única crate que conhece `str0m`. Isso permite trocar de motor (ou ter frame mode)
sem tocar em sinalização, sala ou API — a condição que a ADR-009 exige de um 0.x.

## 2. Fronteiras

| Crate | Responsabilidade | Não faz |
|---|---|---|
| `raskol-rtc` | wrapper de `str0m`: `PeerSession`, `RtpPacket`, `Mid/Rid`, portas UDP, `SO_REUSEPORT` | estado de sala, política de camada |
| `raskol-sfu` | `Room`, `Participant`, `Subscription`; aplica política de camada e dedupe de PLI | falar HTTP ou WS |
| `raskol-signaling` | tradução do contrato WS (`publish.offer`, `track.layer`, …) para chamadas do `raskol-sfu` | guardar timers de mídia |
| `raskol-api` | sala por link, token, `GET /v1/ice`, `room_full`/`session_expired` | tocar em RTP |
| `raskol-store` | `app.rooms`, `app.room_members`, `app.room_bans` | qualquer coisa no caminho de mídia |

Regra dura: **nenhuma consulta ao banco no caminho de mídia** (AGENTS §7). A sala é carregada no
join; o loop de mídia só lê estado em memória e Redis de presença.

## 3. Dados

Tabelas já fechadas em `docs/data-model.md`: `app.rooms` (com `region`), `app.room_members`,
`app.room_bans`. Redis: `presence:{room}:{user}` (TTL 60 s), `room:node`, `node`, `events:room`.

Nenhuma tabela nova. A 002 só as usa.

## 4. Contrato

Já fechado (ADR-034). A 002 implementa:

- REST: `POST /v1/rooms`, `GET/PATCH/DELETE /v1/rooms/{id}`, `POST /v1/rooms/{id}/join`, `GET /v1/ice`.
- WS `/v1/ws`: `publish.offer`, `publish.answer`, `subscribe.offer`, `subscribe.answer`,
  `ice.candidate`, `track.added`, `track.layer`, `track.pause`, `qoe`, `room.closed`, `leave`.
- Erros: `room_full` (409), `session_expired` (401), `offer_in_flight` (409), `unsupported_codec` (415).

## 5. Fluxos

**Join.** `POST /v1/rooms/{id}/join` devolve `room_token` (JWT curto, `room_id` + `user_id` +
grant) e `ice_servers`. O token morre com a sala ou em `expires_in`.

**Publicar.** Cliente abre `/v1/ws`, manda `publish.offer` (SDP com simulcast `h/m/l`); o SFU cria
uma `PeerSession`, negocia e responde `publish.answer`. ICE candidates chegam pelo WS.

**Assinar.** `subscribe.offer` com `track_id` + `desired_layer`; o SFU só encaminha a camada pedida
e **nunca envia delta antes do keyframe** da camada (buffer de GOP curto por track/rid).

**Trocar de camada.** `track.layer` → o SFU muda a subscription e pede keyframe da camada nova
(PLI com dedupe 1/500 ms por `(track, rid)`).

**Sair.** `leave` ou queda do WS: subscription some, presença expira por TTL, `room.closed` quando
o host fecha.

## 6. Segurança

- Token de sala assinado (mesma chave Ed25519 do access token, `aud=room`), TTL curto.
- O SFU valida grant por track: só publica quem tem `publish`, só assina quem tem `subscribe`.
- `room_bans` checado no join, nunca no caminho de mídia.
- ICE: TURN com `TURN_SECRET` HMAC (coturn já no compose). `GET /v1/ice` devolve credencial efêmera.
- Nenhum SDP, candidato ou payload em log.

## 7. Testes

| Nível | O que cobre |
|---|---|
| Unitário | demux por ufrag, dedupe de PLI, seleção de camada, política de `room_full` |
| Integração | `str0m` contra `str0m` (dois `Rtc` em processo) publicando/subscribindo um fixture RTP |
| Spike | S1–S3 (abaixo) com números reais de CPU, latência e egress |
| E2E | navegador headless (Playwright) publicando um vídeo sintético e um assinante recebendo |

O teste de "payload não é copiado" é um contador: cada pacote encaminhado incrementa um `Bytes`
compartilhado; o benchmark falha se o número de alocações crescer com assinantes.

## 8. Spikes que destravam as ADRs

| Spike | Pergunta | Como medir | Decide |
|---|---|---|---|
| **S1** | frame mode (decodifica/recodifica por assinante) vs RTP mode aguenta o alvo? | 1 publicador 1080p60 + 20 assinantes; CPU, latência p95, egress | ADR-010 |
| **S2** | dois PCs (`pc-pub`/`pc-sub`) com simulcast 3 camadas funcionam no `str0m` 0.26? | join + publish + subscribe em Chrome e WebView2 | ADR-011, ADR-012 |
| **S3** | qual codec entrega keyframe e layer switch dentro do alvo? | H.264 `packetization-mode=1` vs VP8: tempo até primeiro frame e troca de camada | ADR-013 |

Cada spike vira um relatório curto em `specs/002-media-core/spikes/S1.md` (números, máquina,
comando) e fecha a ADR correspondente em `docs/decisions.md`.

## 9. Observabilidade

Métricas por worker: `raskol_rtp_forwarded_bytes{room,track,rid}`, `raskol_pli_total{track,rid}`,
`raskol_subscription_layer{layer}`, `raskol_room_participants{room}`, `raskol_qoe_rtt_ms` (p50/p95),
`raskol_worker_cpu_ratio`. Nenhuma label com `user_id`.

## 10. Riscos e rollback

| Risco | Mitigação |
|---|---|
| `str0m` 0.x quebra API | pin exato + adaptador `raskol-rtc`; atualizar de propósito |
| frame mode não escala | S1 decide; RTP mode nunca é removido, só vira default |
| WebView2 não captura | S1 antecipa; captura nativa entra na 006 |
| PLI storm | dedupe global por `(track, rid)` + FIR como fallback |
| sala presa a um nó | ICE restart rápido; cascade é 012 |

Rollback de produto: `GET /v1/ice` pode apontar só para TURN e o SFU pode recusar publish com um
flag de configuração (`media.publish_enabled=false`), mantendo voz fora do ar sem derrubar a API.

## 11. Definition of Done

- 1 publicador + 20 assinantes em 1080p60 sem queda de worker (critério da spec).
- ADRs 010–013 fechadas com números dos spikes.
- Nenhum frame em WebSocket/Redis/Postgres/IPC; nenhuma query no caminho de mídia.
- Métricas e QoE por assinante visíveis em `/metrics`.
- `cargo nextest`, clippy e deny verdes; contrato regenerado sem drift.
