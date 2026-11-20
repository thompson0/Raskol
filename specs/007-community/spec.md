# 007 — Community

> **Status:** backlog · **Marco:** M3 · **Dono:** ambos · **Depende de:** [001](../001-identity/spec.md) · **Habilita:** 008

## Problema

Sem “servidor” (comunidade), canais e papéis, o app é só uma chamada. A retenção do squad depende de
um lugar fixo com canais de voz e texto, convites e moderação.

## Resultado esperado

Criar uma comunidade, organizar canais em categorias, convidar por link, definir papéis e moderar —
com o servidor sendo a autoridade de permissão.

## Escopo

**Dentro:** criar/editar comunidade, convites, membros, canais de texto/voz, categorias, ordenação,
papéis com cor e permissões básicas, expulsar/banir, apagar mensagem, silenciar/desconectar na voz.

**Fora:** permissões por canal (V1), auditoria e modo lento (V1), transferência de dono, templates.

## Requisitos

| ID | Requisito | Meta |
|---|---|---|
| RF-01 | Criar comunidade e convidar por código/link | expiração e limite de usos |
| RF-02 | Canais texto/voz + categorias + ordem | arrastar com permissão |
| RF-03 | Papéis e permissões (bitmask) | cálculo no servidor |
| RF-04 | Moderação básica | efeito imediato |
| RF-05 | Deep link de convite | `drocsid://invite/...` |
| RNF-01 | Limite de membros/canais | 500 / 200 (provisório) |
| RNF-02 | Ordenação transacional | sem “pular” durante drag |
| RNF-03 | Permissão consistente | fixtures iguais back/front |

## Critérios de aceite

- [ ] Convite com uso concorrente não ultrapassa `max_uses`.
- [ ] Todo servidor tem papel padrão (`@everyone`) que não pode ser apagado.
- [ ] Ação sem permissão devolve `missing_permission` mesmo se o cliente tentar.
- [ ] Expulsar/banir remove sessões de mídia e invalida tokens de sala do usuário.
- [ ] Entrar por convite cai no canal padrão.
- [ ] Categoria recolhida não afeta a ordem persistida.
- [ ] Cliente e servidor calculam a mesma permissão efetiva (fixtures).

## Contrato (resumo)

- REST: `/v1/guilds`, `/v1/guilds/{id}/channels`, `/v1/channels/{id}`, `/v1/guilds/{id}/roles`,
  `/v1/channels/{id}/invites`, `/v1/invites/{code}`, membros e banimentos.
- Gateway: `guild.*`, `channel.*`, `member.*`.
- Tabelas: `guilds`, `guild_members`, `roles`, `member_roles`, `channels`, `invites`.
- Bits de permissão em `docs/decisions.md` / `specs/007-community/plan.md` (a escrever).

## Riscos

| Risco | Mitigação |
|---|---|
| Permissão divergir entre cliente e servidor | mesma função no `core` + fixtures |
| Convite virar spam | rate limit + expiração + limite de usos |
| 500 membros pesar na presença | assinatura preguiçosa de presença |
| Ordenação concorrente | transação + `position` inteiro |

## Aberto

1. 500 membros e 200 canais são adequados?
2. Papéis múltiplos por membro no MVP?
3. Transferência de dono entra no MVP ou V1?
