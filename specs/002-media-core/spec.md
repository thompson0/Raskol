# 002 — Media core

> **Status:** approved · **Marco:** M1–M2 · **Dono:** back · **Depende de:** [001](../001-identity/spec.md) · **Habilita:** 003, 004, 005, 006

## Problema

O produto é transmissão, mas não existe caminho de mídia: nem sala, nem sinalização, nem SFU. Sem
isso, nada de voz, câmera ou tela pode ser entregue.

## Resultado esperado

Uma pessoa publica a tela e N pessoas assistem, com entrada rápida, camadas adaptativas, áudio
separado e recuperação de rede — sem o servidor decodificar nada.

## Escopo

**Dentro:** sala por link, entrada/saída, token de sala, sinalização SDP/ICE, SFU
publish/subscribe, simulcast `h/m/l`, keyframe sob demanda, seleção de camada por BWE, QoE por
assinante, TURN fallback, reconexão com ICE restart.

**Fora:** captura nativa (spec 006), chat (008), comunidade (007), gravação/cascade (012).

## Requisitos

| ID | Requisito | Meta |
|---|---|---|
| RF-01 | Criar sala por link; entrar/sair | host + convidados |
| RF-02 | Publicar tela + áudio do jogo + mic | 1 vídeo + 2 áudios |
| RF-03 | Assinar N tracks com camada adaptativa | 20 assinantes por publicador |
| RF-04 | Keyframe sob demanda com dedupe | 1 PLI / 500 ms por (track, rid) |
| RF-05 | QoE por assinante | a cada 5 s |
| RF-06 | Reconexão e ICE restart | 1/3/8 s |
| RF-07 | TURN quando UDP direto falha | ≤ 5 s para conectar |
| RNF-01 | Latência glass-to-glass | p95 ≤ 150 ms mesma região |
| RNF-02 | Tempo até o primeiro frame | p95 ≤ 2 s |
| RNF-03 | Capacidade por nó | 600 Mbps a 60% de 1 Gbps (hipótese) |
| RNF-04 | CPU do SFU | 500 Mbps/núcleo em frame mode (hipótese) |

## Critérios de aceite

- [ ] 1 publicador + 20 assinantes em 1080p60 sem queda de worker.
- [ ] Assinante nunca recebe delta antes do keyframe.
- [ ] 30 joins simultâneos geram no máximo 1 PLI por (track, rid) a cada 500 ms.
- [ ] Troca de camada entrega o primeiro frame da nova camada em ≤ 300 ms.
- [ ] Áudio Opus passa sem reencodificar (hash do payload preservado).
- [ ] Payload não é copiado por assinante (validação no benchmark).
- [ ] Queda de rede de 10 s reconecta sozinha em ≤ 5 s p95.
- [ ] `track.pause` interrompe egress em ≤ 200 ms.
- [ ] Sala cheia devolve `room_full`; token de sala expirado `session_expired`.

## Contrato (resumo)

- REST: `POST /v1/rooms`, `GET/PATCH/DELETE /v1/rooms/{id}`, `POST /v1/rooms/{id}/join`, `GET /v1/ice`.
- WS `/v1/ws`: `publish.offer`, `subscribe.offer`, `ice.candidate`, `track.layer`, `track.pause`,
  `leave`; respostas `publish.answer`, `subscribe.answer`, `track.added`, `qoe`, `room.closed`.
- Tabelas: `rooms`, `room_members`, `room_bans`.
- Redis: `presence:{room}*`, `room:node`, `node`, `events:room`.

## Riscos

| Risco | Mitigação |
|---|---|
| `str0m` 0.x mudar API | pin exato + `raskol-rtc` |
| Frame mode não escalar | spike S3; RTP mode atrás da mesma trait |
| WebView2 não capturar (S1) | spike S1; captura nativa antecipada |
| Tempestade de PLI | dedupe global + FIR fallback |
| Sala = 1 nó | reconexão rápida; cascade em 012 |

## Decisões de mídia (fechadas)

| Tema | Decisão |
|---|---|
| Porta | **7881/udp por worker**, `SO_REUSEPORT`, demux por endereço/ufrag |
| Simulcast | `h` 1080p60 ~5 Mbps · `m` 720p30 ~2 Mbps · `l` 540p30 ~0,8 Mbps |
| Áudio | Opus 48 kHz; jogo 64k stereo, mic 32k mono; FEC on; DTX só no mic |
| Região | **us-east-2** (região do host; ADR-040) |
| Limites | **50 participantes / 8 publicando**; 8 áudios/cliente; 8 câmeras |
| Codec | H.264 High + VP8 fallback; AV1 depois (valida em S1/S2) |

## Aberto

1. ADR-010–013 fecham com S1–S3 (frame vs RTP, dois PCs, simulcast, codec).
