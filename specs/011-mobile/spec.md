# 011 — Mobile

> **Status:** backlog · **Marco:** M6 · **Dono:** ambos · **Depende de:** [003](../003-voice/spec.md), [008](../008-messaging/spec.md), [010](../010-notifications/spec.md) · **Habilita:** —

## Problema

O squad não fica no PC o tempo todo. Sem um companheiro no celular, a pessoa perde chamada, mensagem
e a transmissão que o amigo começou.

## Resultado esperado

App React Native com chat, voz, vídeo e **assistir** transmissões, chamada na tela do sistema,
áudio em segundo plano e push confiável. Transmitir a tela do celular fica para depois.

## Escopo

**Dentro:** Android (primeiro) e iOS, login, comunidades/canais, chat, voz, câmera, assistir
transmissões, CallKit/ConnectionService, background audio, push.

**Fora:** transmitir a tela do celular (MOB-03), clipes, modo jogo.

## Requisitos

| ID | Requisito | Meta |
|---|---|---|
| RF-01 | Chat e comunidades completos | paridade de leitura |
| RF-02 | Voz em canal e DM | 4G/Wi-Fi |
| RF-03 | Assistir transmissões | escolha de qualidade |
| RF-04 | Chamada no sistema | atender com tela bloqueada |
| RF-05 | Background | tela desligada mantém áudio |
| RF-06 | Push | FCM/APNs + VoIP |
| RNF-01 | Bateria em call | a medir |
| RNF-02 | Reconexão ao trocar rede | ≤ 5 s |
| RNF-03 | Boot a frio | ≤ 3 s com cache |

## Critérios de aceite

- [ ] Atender pela tela bloqueada e continuar com o app em segundo plano.
- [ ] Trocar Wi-Fi ↔ 4G não derruba a call.
- [ ] Assistir transmissão em 720p30 com áudio separado da voz.
- [ ] Push de chamada abre a tela correta (não só uma notificação).
- [ ] Nenhum frame de vídeo de transmissão é decodificado quando o tile está fora da tela.
- [ ] Logout limpa cache local e token de push.

## Contrato (resumo)

- Consome os mesmos contratos REST/WS; WS nativo com `Authorization` (sem ticket).
- `react-native-webrtc` + `react-native-callkeep` + FCM/APNs.
- Cache local SQLite com o mesmo schema do desktop.

## Riscos

| Risco | Mitigação |
|---|---|
| Módulos nativos (WebRTC/CallKit) quebrarem | RN bare; testar em device real desde o início |
| iOS ReplayKit/CallKit reprovar na App Store | revisar política antes do M6 |
| Bateria em call | orçamento medido; camada baixa por padrão |
| Push atrasado | FCM + APNs com prioridade alta para chamada |

## Aberto

1. Android e iOS no mesmo marco ou iOS depois?
2. Expo (prebuild) ou RN bare? (recomendação: bare)
3. Quais features ficam de fora no primeiro release mobile?
