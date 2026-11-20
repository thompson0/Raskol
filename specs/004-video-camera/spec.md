# 004 — Video camera

> **Status:** backlog · **Marco:** M2 · **Dono:** ambos · **Depende de:** [002](../002-media-core/spec.md) · **Habilita:** 011

## Problema

Ver a pessoa muda a conversa, mas câmera é o maior consumidor de banda e CPU depois da transmissão.
Sem assinatura seletiva, 10 câmeras derrubam o cliente.

## Resultado esperado

Ligar a câmera em canal de voz ou DM, ver os participantes em grade, focar um deles em alta qualidade
e **não baixar** vídeo de quem está fora da tela.

## Escopo

**Dentro:** ligar/desligar câmera, prévia, escolha de dispositivo, simulcast `h/m/l`, grade, foco,
assinatura seletiva, pausa de tile fora da tela.

**Fora:** desfoque de fundo (futuro), fundo virtual, gravação.

## Requisitos

| ID | Requisito | Meta |
|---|---|---|
| RF-01 | Câmera em canal de voz e DM | 1 track por usuário |
| RF-02 | Grade automática e foco | troca suave |
| RF-03 | Assinatura seletiva | só tiles visíveis |
| RF-04 | Simulcast de câmera | `h/m/l` |
| RF-05 | Escolha de dispositivo a quente | sem renegociar |
| RNF-01 | 10 câmeras, 4 visíveis | assina 4 |
| RNF-02 | Foco troca para camada alta | ≤ 1 s |
| RNF-03 | CPU com 4 câmeras 720p | ≤ 15% de um núcleo (hipótese) |

## Critérios de aceite

- [ ] Com 10 câmeras e 4 tiles visíveis, o cliente assina apenas 4.
- [ ] Tile minimizado pausa a assinatura em ≤ 300 ms.
- [ ] Foco sobe para `h` em ≤ 1 s e volta para `m` ao sair do foco.
- [ ] Ligar câmera não derruba o áudio da call.
- [ ] Device desconectado cai para o padrão do sistema com aviso.
- [ ] Track de câmera tem `source=camera` e `kind=video`.

## Contrato (resumo)

- Sala: `publish.offer` com `tracks:[{kind:"video", source:"camera", rids}]`.
- Eventos: `track.added/removed`, `track.pause`, `track.layer`.
- Limite: no máximo 2 m-lines de vídeo por participante (câmera + tela).

## Riscos

| Risco | Mitigação |
|---|---|
| Decode de muitas câmeras no cliente | assinatura seletiva + camada baixa |
| Câmera competir com o jogo | simulcast e limite de resolução |
| Câmera + tela no mesmo PC | 2 m-lines de vídeo e orçamento por track |

## Aberto

1. Quantas câmeras simultâneas no MVP (proposta: 8 visíveis, 4 em `h`)?
2. Câmera no mobile usa o mesmo pipeline do RN?
