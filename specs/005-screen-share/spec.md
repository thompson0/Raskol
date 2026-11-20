# 005 — Screen share

> **Status:** backlog · **Marco:** M1–M2 · **Dono:** ambos · **Depende de:** [002](../002-media-core/spec.md) · **Habilita:** 006

## Problema

Compartilhar tela é a base do produto, mas o caso de jogo exige mais que “espelhar o monitor”:
texto legível, 60 fps, áudio separado e privacidade (não vazar notificações).

## Resultado esperado

Transmitir uma tela ou janela em ≤ 2 cliques, com preset adequado, indicador visível, contagem de
espectadores e parada que libera a captura imediatamente.

## Escopo

**Dentro:** compartilhar tela/janela, seletor com miniaturas, presets (720p30, 1080p30, 1080p60,
1440p60), exclusão do próprio Drocsid, indicador, pausa/retomada, contagem de espectadores, assistir
várias transmissões, escolha de qualidade.

**Fora:** captura nativa com encoder próprio (006), clipes (006), PiP (V1), HDR.

## Requisitos

| ID | Requisito | Meta |
|---|---|---|
| RF-01 | Escolher tela ou janela | miniaturas |
| RF-02 | Preset de qualidade | 4 presets |
| RF-03 | Assistir várias transmissões | grade + áudio individual |
| RF-04 | Contagem de espectadores | em tempo real |
| RF-05 | Pausar/retomar transmissão | ≤ 200 ms |
| RF-06 | Privacidade | excluir o próprio app; indicador |
| RNF-01 | 1080p60 | 4–6 Mbps |
| RNF-02 | Latência captura→exibição | ≤ 200 ms |
| RNF-03 | Parar libera a captura | imediato |

## Critérios de aceite

- [ ] Começar a transmitir leva ≤ 2 cliques após abrir o seletor.
- [ ] Parar libera a captura imediatamente (sem processo pendurado).
- [ ] Tela inteira não mostra o próprio Drocsid.
- [ ] Espectador escolhe qualidade; “auto” muda de camada sem travar.
- [ ] Assistir 3 transmissões mantém o áudio de cada uma controlável.
- [ ] Track de tela tem `source=screen` e o áudio do sistema `source=screen_audio`.
- [ ] Sem encoder/GPU adequado, cai para 720p30 e avisa (fase nativa).
- [ ] Jogo minimizado mostra “pausado”, não frame congelado (fase nativa).

## Contrato (resumo)

- Sala: `publish.offer` com `source=screen` e `source=screen_audio`.
- `track.pause`, `track.layer`, `subscribe.offer`.
- `room`/`track` expõem `viewer_count`.
- REST: presets e limites vêm da config da sala.

## Riscos

| Risco | Mitigação |
|---|---|
| WebView2 não expor `getDisplayMedia` (S1) | spike S1; captura nativa antecipada |
| Fullscreen exclusivo não capturável | fallback para monitor, com aviso |
| Texto borrado em 1080p | preset 1080p60 + bitrate 6 Mbps + tune screen |
| Vazamento de notificações | excluir o app da captura; indicador permanente |

## Aberto

1. 1080p60 é o default de jogo ou 1080p30 até M5?
2. Preset “alta” (1440p60) já no MVP ou só com captura nativa?
3. Quem pode transmitir: todos ou permissão `stream`?
