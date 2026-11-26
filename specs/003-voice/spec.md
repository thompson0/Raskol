# 003 — Voice

> **Status:** backlog · **Marco:** M2 · **Dono:** ambos · **Depende de:** [002](../002-media-core/spec.md) · **Habilita:** 006, 011

## Problema

O uso diário do squad é voz: entrar e sair de um canal sem “ligar” para ninguém. Sem voz estável e
com latência baixa, a comunidade não acontece — e jogar com push-to-talk é requisito.

## Resultado esperado

Entrar em um canal de voz em ≤ 1 s, falar com PTT sem o jogo perder a tecla, trocar de headset sem
cair, e ouvir todo mundo com volume individual.

## Escopo

**Dentro:** canal de voz drop-in, chamada em DM (1:1 e grupo), mudo/ensurdecer, indicador de fala,
volume por pessoa, PTT global, detecção de voz, supressão de ruído (WebView), troca de dispositivo,
teste de microfone, QoE de voz.

**Fora:** mix de áudio no SFU, ducking (V1), soundboard (futuro), transcrição.

## Requisitos

| ID | Requisito | Meta |
|---|---|---|
| RF-01 | Entrar/sair de canal de voz | ≤ 1 s mesma região |
| RF-02 | Chamada em DM com toque/aceite/recusa | timeout configurável |
| RF-03 | PTT global (teclado e Mouse 4/5) | ≤ 30 ms para falar |
| RF-04 | Detecção de voz com limiar | medidor ao vivo |
| RF-05 | Volume por pessoa | 0–200%, local |
| RF-06 | Troca de dispositivo a quente | sem sair da call |
| RF-07 | Supressão de ruído | ≤ 1–2% de um núcleo |
| RNF-01 | Latência boca→ouvido | ≤ 150 ms |
| RNF-02 | Um usuário em uma voz por vez | com migração explícita |
| RNF-03 | Máximo de áudios decodificados | 8 por cliente |

## Critérios de aceite

- [ ] Clique no canal conecta e os outros ouvem em ≤ 1 s.
- [ ] Queda de rede de até 10 s reconecta sozinha.
- [ ] Segunda sessão na mesma voz avisa e permite migrar a conexão.
- [ ] PTT funciona com jogo em tela cheia e o jogo **continua** recebendo a tecla.
- [ ] PTT respeita botões laterais do mouse.
- [ ] Jogo como administrador: detectar UIPI e avisar, sem pedir elevação.
- [ ] Mudo/ensurdecer/expulsar refletem em todos em ≤ 1 s.
- [ ] Headset trocado a quente continua a call.
- [ ] Com 10 pessoas, o cliente não decodifica mais de 8 áudios.

## Contrato (resumo)

- Gateway: `voice.join`, `voice.leave`, `voice.state`, `call.ring/accept/reject`;
  eventos `voice_state.updated`, `call.ringing/ended`.
- REST: `POST /v1/channels/{id}/voice/join`, `POST /v1/dms/{id}/call`.
- Salas: `rooms.kind = voice_channel | dm_call`; uma sala ativa por canal.
- Redis: `voice:{channel_id}` (estado), `presence:{room}*`.
- Token de sala com grants `publish_audio`, `subscribe`.

## Riscos

| Risco | Mitigação |
|---|---|
| PTT bloqueado por jogo admin (UIPI) | detectar e avisar; não elevar por padrão |
| Loopback captura a própria call | loopback por processo na fase nativa |
| Supressão de ruído custar CPU | WASM em AudioWorklet; orçamento 1–2% |
| 8 áudios insuficiente | priorizar quem fala; mix no futuro |
| macOS exigir permissão de input | onboarding claro; testar em M8 |

## Aberto

1. A partir de quantos participantes mixamos áudio no SFU?
2. PTT no Linux/Wayland via portal é aceitável no M7?
3. Modelo de supressão de ruído (decidir no plano).
