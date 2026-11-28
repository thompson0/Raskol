# 001 — Identity

> **Status:** approved · **Marco:** M1 (auth) / M3 (social) · **Dono:** ambos · **Depende de:** [000](../000-foundation/spec.md) · **Habilita:** todas

## Problema

Sem conta não há comunidade, DMs, amigos nem permissões. Sem sessão segura, o token vaza ou expira no
meio da call. Sem presença, a lista de membros mente.

## Resultado esperado

O usuário cria conta (ou entra como convidado em sala por link), mantém a sessão entre reinícios,
aparece online/ausente conforme o uso real do SO e gerencia amigos e bloqueios.

## Escopo

**Dentro:** cadastro/login por e-mail e senha, verificação, reset, guest, refresh rotativo, perfil,
amigos (pedido/aceite/remoção), bloqueio, presença (online/ausente/dnd/invisível), atividade opcional.

**Fora:** OAuth (Google/Steam/Discord), lista de dispositivos, sessões ativas (V1). MFA agora é a
spec [`013-mfa`](../013-mfa/spec.md).

## Requisitos

| ID | Requisito | Meta |
|---|---|---|
| RF-01 | Cadastro com e-mail, handle e senha; verificação por e-mail | Argon2id |
| RF-02 | Login, logout, refresh rotativo | access 10 min |
| RF-03 | Guest com escopo de sala por link | sem criar servidor/DM |
| RF-04 | Perfil: nome, bio, avatar, banner | upload pré-assinado |
| RF-05 | Amizade e bloqueio | efeito imediato em DM/pedido |
| RF-06 | Presença e atividade | TTL 60 s; inatividade do SO |
| RNF-01 | Revogação de token | ≤ 5 s |
| RNF-02 | Presença para assinantes visíveis | ≤ 2 s |

## Critérios de aceite

- [ ] Senha só existe como Argon2id; nunca em log, resposta ou telemetria.
- [ ] Refresh reutilizado revoga a família inteira.
- [ ] Token revogado (`jti`) é rejeitado em ≤ 5 s.
- [ ] Guest não cria servidor, não abre DM e só entra em sala por link.
- [ ] Guest pode enviar no chat da sala por link, com rate limit.
- [ ] Não verificado pode assistir, mas não cria guild/DM.
- [ ] Bloqueado não envia DM nem pedido; mensagens dele ficam ocultas.
- [ ] Invisível aparece offline para os outros e online para si.
- [ ] Presença expira em ≤ 60 s após queda sem `close`.
- [ ] `handle` é único e normalizado (case-insensitive).

## Contrato (resumo)

- REST: `/v1/auth/*`, `/v1/users/@me`, `/v1/users/{id}`, `/v1/relationships`.
- WS gateway: `presence.updated`, `relationship.*`, `session.ready` (parte de usuário).
- Tabelas: `users`, `identities`, `auth_tokens`, `relationships`.
- Redis: `presence:user:{id}`, `gw:session:{id}`, `revoked:{jti}`.
- Eventos: presença com assinatura preguiçosa (`subscribe`).

## Riscos

| Risco | Mitigação |
|---|---|
| Formato de token divergir entre as frentes | contrato v0 + fixtures antes do código |
| Presença “ausente” errada durante o jogo | inatividade pelo SO, não pela janela |
| Upload de avatar virar binário na API | URL pré-assinada desde o primeiro commit |

## Decisões

| Tema | Decisão |
|---|---|
| Login social | **V1**; ordem dos provedores (Steam/Google/Discord) a definir |
| Guest no chat | **pode** enviar no chat da sala por link, com rate limit |
| Rate limit | login 5/min/IP e 10/h/conta; registro 5/h/IP; reset 3/h/e-mail |
| E-mail | **SES** (AWS); Resend/Postmark só se a entrega atrasar |
| Não verificado | pode logar e assistir; não cria guild/DM; chat de sala é permitido |

## Aberto

1. Ordem dos provedores sociais (Steam primeiro?).
2. Limite de contas guest por IP/dispositivo.
