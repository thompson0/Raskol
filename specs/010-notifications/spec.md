# 010 — Notifications

> **Status:** backlog · **Marco:** M4 (desktop) / M6 (mobile) · **Dono:** ambos · **Depende de:** [008](../008-messaging/spec.md), [009](../009-desktop-client/spec.md) · **Habilita:** 011

## Problema

Notificação demais atrapalha o jogo; de menos, a pessoa perde mensagem e chamada. E notificar o
celular enquanto o desktop está ativo é ruído puro.

## Resultado esperado

Notificação nativa no desktop e push no mobile, com regra de dispositivo ativo, configuração por
servidor/canal e silêncio automático durante o modo jogo.

## Escopo

**Dentro:** notificação nativa desktop, push FCM/APNs, configuração por servidor/canal, menções,
agrupamento por conversa, silêncio no modo jogo, badge, clique leva à mensagem, payload de chamada.

**Fora:** e-mail, SMS, digest, notificação de transmissão ao vivo (avaliar), som customizado.

## Requisitos

| ID | Requisito | Meta |
|---|---|---|
| RF-01 | Notificação desktop para DM/menção | clique abre a mensagem |
| RF-02 | Push mobile | FCM + APNs |
| RF-03 | Regra de dispositivo ativo | desktop online suprime push |
| RF-04 | Configuração por escopo | all/mentions/none |
| RF-05 | Modo jogo | sem som/pop-up; resumo depois |
| RF-06 | Chamada recebida no mobile | VoIP push (APNs) |
| RNF-01 | Latência de push | p95 ≤ 2 s (rede móvel) |
| RNF-02 | Token inválido | removido no primeiro erro definitivo |
| RNF-03 | Duplicata | mesma mensagem não notifica 2 dispositivos |

## Critérios de aceite

- [ ] Desktop online recebe notificação; celular **não** recebe push da mesma mensagem.
- [ ] Token inválido é removido e não gera retry infinito.
- [ ] `mentions` só notifica menção direta, `@everyone` conforme permissão.
- [ ] Modo jogo silencia e acumula; resumo aparece ao sair do jogo.
- [ ] Push de chamada abre a tela de chamada (CallKit/ConnectionService).
- [ ] Usuário pode silenciar um canal por tempo determinado.

## Contrato (resumo)

- REST: `POST/DELETE /v1/push/tokens`, `GET/PUT /v1/users/@me/notification-settings`.
- Tabelas: `push_tokens`, `notification_settings`.
- Redis: `presence:user:{id}` (dispositivo ativo), `gw:session:{id}`.
- Backend: worker de push com retry e remoção de token inválido.

## Riscos

| Risco | Mitigação |
|---|---|
| Push duplicado em dois aparelhos | presença + regra de dispositivo ativo |
| VoIP push no iOS | APNs direto, não FCM; testar cedo |
| Token mudando toda hora | atualizar no login e no foreground |
| Notificação vazar conteúdo | payload mínimo; conteúdo só se permitido |

## Aberto

1. FCM direto ou provedor (OneSignal)?
2. Push de mensagem leva conteúdo ou só “nova mensagem”?
3. Notificar transmissão ao vivo de um amigo?
