# 006 — Game streaming

> **Status:** backlog · **Marco:** M5 · **Dono:** ambos · **Depende de:** [005](../005-screen-share/spec.md) · **Habilita:** —

## Problema

Transmitir tela é genérico; o diferencial é “o jogo está aberto, um clique e os amigos assistem”.
Isso exige captura e encode nativos, áudio **só do jogo** e detecção de processos — sem injeção.

## Resultado esperado

O painel mostra “Transmitir *Jogo*” quando o jogo abre. Um clique inicia em 1080p60 com áudio só do
jogo, queda de FPS ≤ 5% e CPU do Drocsid ≤ 5%. Ao fechar o jogo, a transmissão termina sozinha.

## Escopo

**Dentro:** motor nativo (`str0m` cliente + GStreamer + captura por SO), detecção de jogos por
catálogo de processos, atividade “jogando X”, áudio por processo (excluindo o Drocsid), modo jogo,
presets, 1440p60 (Q2), clipes de 15–120 s (V1 do diferencial).

**Fora:** overlay in-game, injeção/hook, transmissão do celular, HDR/VRR, LFG/agenda.

## Requisitos

| ID | Requisito | Meta |
|---|---|---|
| RF-01 | Detectar jogo e oferecer transmissão | ≤ 15 s |
| RF-02 | Transmitir com 1 clique | preset padrão 1080p60 |
| RF-03 | Áudio só do jogo | sem voz da call e sem outros apps |
| RF-04 | Modo jogo automático | sem animações; notificações silenciosas |
| RF-05 | Atividade na presença | “jogando X há N min” |
| RF-06 | Clipes (V1) | últimos 15–120 s, sem recodificar |
| RNF-01 | Queda de FPS no jogo | ≤ 5% |
| RNF-02 | CPU do Drocsid transmitindo | ≤ 5% (6 núcleos) |
| RNF-03 | Latência | ≤ 200 ms mesma região |
| RNF-04 | Memória do buffer de clipe | ~45 MB / 30 s a 1080p60 |

## Critérios de aceite

- [ ] Botão “Transmitir *Jogo*” aparece em ≤ 15 s após abrir o jogo.
- [ ] Um clique inicia; botão direito abre presets.
- [ ] Fechar o jogo encerra a transmissão com aviso.
- [ ] Minimizar mostra “pausado”, não congela.
- [ ] Com música em outro app, o espectador ouve só o jogo.
- [ ] Sem GPU compatível: 720p30 software com aviso.
- [ ] Nenhuma leitura de memória, injeção ou hook em processo de jogo.
- [ ] Buffer de clipe não cresce sem limite e mostra o uso estimado.
- [ ] 1440p60 funciona com encoder de hardware (Q2).

## Contrato (resumo)

- REST: `GET /v1/games/catalog` (versionado, `ETag`), `POST /v1/attachments` (clipes).
- Presença: campo `activity` (`game_id`, `since`).
- Sala: **várias sessões de mídia por usuário** (ADR-007) — voz na WebView, jogo no processo nativo.
- Track: `source=screen` + `source=screen_audio`; simulcast `h/m/l`.

## Riscos

| Risco | Mitigação |
|---|---|
| Anti-cheat | só APIs oficiais; nunca hook/injeção |
| Loopback capturar a própria call | loopback por processo com exclusão do Drocsid |
| Fullscreen exclusivo antigo | fallback para monitor, com aviso |
| Limite de sessões de encoder da GPU | reaproveitar captura/encode entre transmitir e gravar |
| Catálogo desatualizado | versão + `ETag` + atualização incremental |

## Aberto

1. Clipes entram no M5 ou logo depois?
2. 1440p60 no M5 ou só quando AV1 for viável?
3. Catálogo de jogos: curadoria manual ou fonte externa?
4. Limite de tamanho/armazenamento de clipe por usuário.
