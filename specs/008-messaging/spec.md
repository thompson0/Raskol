# 008 — Messaging

> **Status:** backlog · **Marco:** M3 · **Dono:** ambos · **Depende de:** [007](../007-community/spec.md), [001](../001-identity/spec.md) · **Habilita:** 010, 011

## Problema

O chat é o que faz o app ser usado todos os dias, não só durante a call. Sem mensagem persistente,
DMs, anexos e leitura sincronizada, a comunidade não substitui o que o squad já usa.

## Resultado esperado

Conversar em canal, DM, grupo e sala com envio instantâneo, sem duplicar nem perder mensagem em
reconexão, com anexos e estado de leitura sincronizado entre dispositivos.

## Escopo

**Dentro:** mensagens em canal/DM/grupo/sala, editar/apagar, responder, reações, anexos, menções,
“digitando”, não lidas/menções, leitura sincronizada, paginação por cursor.

**Fora:** busca, fixadas, threads, prévia de links (V1); áudio/vídeo (specs 003–005).

## Requisitos

| ID | Requisito | Meta |
|---|---|---|
| RF-01 | Enviar/editar/apagar com `nonce` idempotente | sem duplicar |
| RF-02 | Responder e reagir | contador no servidor |
| RF-03 | Anexos por URL pré-assinada | API não transporta binário |
| RF-04 | Menções e não lidas | agregadas no servidor |
| RF-05 | Leitura sincronizada | `read.ack` idempotente |
| RF-06 | “Digitando…” | ≤ 1 evento / 8 s |
| RNF-01 | Entrega no mesmo continente | p95 ≤ 300 ms |
| RNF-02 | Cursor | `limit ≤ 100`, ordem UUIDv7 |
| RNF-03 | Canal com 10 mil mensagens | rolagem fluida |
| RNF-04 | Reconexão | sem gap nem duplicata |

## Critérios de aceite

- [ ] Reenvio com o mesmo `nonce` devolve a mesma mensagem.
- [ ] Apagar é soft delete; o conteúdo pode ser zerado depois.
- [ ] Só autor ou `manage_messages` edita/apaga.
- [ ] `read_state` propaga entre dispositivos em ≤ 2 s.
- [ ] Anexo órfão é varrido após 24 h.
- [ ] Reconectar não perde nem duplica mensagem (dedupe por `id`).
- [ ] Envio otimista não “pula” na confirmação.
- [ ] 10 mil mensagens carregadas mantêm rolagem fluida.

## Contrato (resumo)

- Gateway: `chat.send`, `message.edit/delete`, `reaction.add/remove`, `typing.start`, `read.ack`;
  eventos `chat.sent`, `message.*`, `reaction.updated`, `typing.started`, `read_state.updated`.
- REST: histórico `GET /v1/conversations/{id}/messages?before=&after=&limit=`.
- Tabelas: `conversations`, `conversation_members`, `messages`, `reactions`, `attachments`, `read_states`.
- Ordenação: `messages.id` UUIDv7 (cursor).

## Riscos

| Risco | Mitigação |
|---|---|
| Mensagem duplicada no reconnect | `id` + `nonce` idempotentes |
| Read state divergir | `read.ack` com `message_id` monotônico |
| Anexo grande travar a API | URL pré-assinada + limite por tipo |
| Markdown virar XSS | sanitização obrigatória no cliente |

## Aberto

1. Limite de mensagem (8 mil caracteres) e de anexo por tipo.
2. Grupo de DM: 10 pessoas é o teto?
3. Histórico: paginação por `before` basta ou precisamos de `around`?
4. Busca entra na V1 ou antes?
