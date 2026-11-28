# Contrato cliente ↔ backend — v1

> **Status:** draft para revisão · **Última atualização:** 2026-11-19
> **Fonte primária:** `crates/raskol-protocol` (Rust) · **Artefatos:** `contracts/`
> **Regra:** o desktop abre o WebSocket no **core Rust** com `Authorization`; **não existe ticket**.

---

## 1. Princípios

1. **Code-first:** os tipos vivem em Rust; OpenAPI, JSON Schema e TS são gerados.
2. **Fonte única:** nenhum lado define mensagem fora de `raskol-protocol`/`contracts/`.
3. **Dono compartilhado:** PR que muda `contracts/` precisa da aprovação dos dois devs.
4. **Aditivo por padrão:** campo novo é opcional; cliente ignora campo desconhecido.
5. **`snake_case`** em todo o protocolo; IDs em UUIDv7.
6. **Mídia nunca no WebSocket**; WS só controle.
7. **Sem token em URL**, log ou telemetria.

---

## 2. Canais

| Canal | URL | Auth | Uso |
|---|---|---|---|
| REST | `https://api/v1/...` | `Authorization: Bearer <access>` | auth, leitura, administração, upload, join |
| Gateway | `wss://api/v1/gateway` | `Authorization: Bearer <access>` | chat, presença, typing, leitura, voz, chamadas |
| Sala | `wss://rtc/v1/ws` | `Authorization: Bearer <room_token>` | SDP, ICE, tracks, camadas, QoE |
| Mídia | SRTP/UDP | DTLS-SRTP | áudio/vídeo |

O desktop (**Tauri**) abre REST e os dois WS no **core Rust** (`reqwest`/`tokio-tungstenite`).
O JavaScript do WebView nunca vê token; recebe eventos via `invoke`/`emit`.
Mobile (React Native) usa o WS nativo com header; o contrato é o mesmo.

> **Por que não ticket:** o ticket existia para contornar a API `WebSocket` do navegador, que não
> aceita header. No core Rust o header funciona; o ticket foi descartado (ADR-024).

---

## 3. Autenticação

| Token | Formato | TTL | `aud` | Uso |
|---|---|---|---|---|
| **Access** | JWT EdDSA (Ed25519) | 10 min | `api` | REST e gateway |
| **Refresh** | opaco, rotativo | longo | — | renova o access; fica no keychain |
| **Room** | JWT EdDSA | 10 min | `sfu` | WS da sala; validado offline |

Claims do access:

```json
{ "iss": "raskol", "sub": "<user_id>", "aud": "api", "jti": "<uuid>",
  "iat": 1763500000, "exp": 1763500600 }
```

Claims do room:

```json
{ "iss": "raskol", "sub": "<user_id>", "aud": "sfu", "room": "<room_id>",
  "participant_id": "<uuid>", "role": "host|participant|viewer",
  "grants": ["publish_audio","publish_video","publish_screen","subscribe"],
  "jti": "<uuid>", "iat": 1763500000, "exp": 1763500600 }
```

Regras:

- `Authorization: Bearer <token>` em REST, gateway e sala.
- Access token expirado → `401 unauthorized`; o cliente renova e repete **uma** vez.
- Refresh rotativo: reutilização de refresh já usado revoga a família inteira.
- Revogação por `jti` no Redis; o WS verifica na conexão e ao receber `session.ping`/a cada 60 s.
- Room token é validado **offline** pelo SFU; não consulta banco no caminho de mídia.
- Convite/guest recebe access com escopo de sala por link; não cria servidor nem DM.
- Nenhum token em query string, log, URL de convite ou telemetria.

### 3.1 Entrar numa sala

```http
POST /v1/rooms/{room_id}/join
Authorization: Bearer <access>
Content-Type: application/json

{ "password": "opcional", "session_id": "opcional-para-reconexão" }
```

```json
{
  "room_id": "…",
  "room_token": "…",
  "ws_url": "wss://rtc/v1/ws",
  "ice_servers": [{ "urls": ["stun:…"], "username": "…", "credential": "…" }],
  "region": "us-east-2",
  "expires_in": 600
}
```

Reconexão: novo `join` com o mesmo `session_id` reusa `participant_id` e grants; sem `session_id`,
cria uma sessão nova.

---

## 4. Envelope WebSocket

```jsonc
{ "v": 1, "id": "<uuid>", "type": "chat.send", "ts": 1763500000000, "data": { } }
```

- `id` correlaciona requisição/resposta; a resposta tem `type` próprio e o mesmo `id`.
- `type: "error"` carrega `{code, message, retryable, retry_after_ms?}`.
- Heartbeat: `ping`/`pong` a cada 15 s; 3 sem resposta fecham a conexão.
- Limites: 30 mensagens/s; SDP ≤ 64 KB; ≤ 32 m-lines; ≤ 64 candidatos; ICE ≤ 50/s.
- Mensagem fora do schema → `error` e a conexão continua.
- JSON texto no MVP; binário só se a medição justificar.

---

## 5. REST

| Grupo | Rotas |
|---|---|
| Auth | `POST /v1/auth/register`, `/login`, `/guest`, `/refresh`, `/logout`, `/verify-email`, `/password-reset` |
| MFA | `POST /v1/auth/mfa/totp/enroll`, `/totp/confirm`, `/verify`, `/disable`, `/recovery-codes` |
| Usuário | `GET/PATCH /v1/users/@me`, `GET /v1/users/{id}` |
| Relações | `GET /v1/relationships`, `PUT/DELETE /v1/relationships/{user_id}` |
| Guilds | `POST /v1/guilds`, `GET/PATCH/DELETE /v1/guilds/{id}`, membros, papéis, banimentos |
| Canais | `POST /v1/guilds/{id}/channels`, `PATCH/DELETE /v1/channels/{id}` |
| Convites | `POST /v1/channels/{id}/invites`, `POST /v1/invites/{code}` (resgatar) |
| Conversas | `POST /v1/dms`, `GET /v1/conversations/{id}/messages?before=&after=&limit=` |
| Anexos | `POST /v1/attachments` → URL pré-assinada |
| Voz/salas | `POST /v1/channels/{id}/voice/join`, `POST /v1/dms/{id}/call`, `POST /v1/rooms`, `POST /v1/rooms/{id}/join` |
| Push | `POST/DELETE /v1/push/tokens`, `GET/PUT /v1/users/@me/notification-settings` |
| Jogos | `GET /v1/games/catalog` (M5) |
| Infra | `GET /v1/ice`, `/healthz`, `/readyz`, `/metrics`, `/version`, `/openapi.json` |

**Paginação:** cursor `before`/`after` + `limit ≤ 100`; nunca `offset`. Ordem por UUIDv7.
**Login:** `POST /v1/auth/login` devolve `status: "ok"` + `session` ou, para contas com MFA ativo,
`status: "mfa_required"` + `challenge_token` e `expires_in`. O challenge vai em
`POST /v1/auth/mfa/verify` com o código TOTP ou recovery.
**Idempotência:** `nonce` nas mensagens; `Idempotency-Key` nas escritas REST.
**Relações:** `PUT` com `kind=friend` envia pedido ou aceita um recebido; `kind=blocked` bloqueia;
`DELETE` remove amizade, cancela pedido ou desbloqueia.
**Erros:** `application/problem+json` com `type`, `title`, `status`, `detail`, `trace_id`, `code`,
`retry_after_ms?`.
**Upload:** binário nunca passa pela API; URL pré-assinada, limite por tipo informado pelo servidor.
**Rate limit:** `429` com `Retry-After` e `retry_after_ms`.

---

## 6. Gateway (`/v1/gateway`)

Conecta com access token. O servidor envia `session.ready` imediatamente; **não há `session.auth`**.

### 6.1 Cliente → servidor

| Tipo | `data` |
|---|---|
| `chat.send` | `{conversation_id, nonce, content, reply_to_id?, attachment_ids?}` |
| `message.edit` | `{message_id, content}` |
| `message.delete` | `{message_id}` |
| `reaction.add` / `reaction.remove` | `{message_id, emoji}` |
| `typing.start` | `{conversation_id}` (≤ 1 a cada 8 s) |
| `read.ack` | `{conversation_id, message_id}` |
| `presence.set` | `{status: "online"\|"idle"\|"dnd"\|"invisible", activity?}` |
| `subscribe` | `{guild_ids?, conversation_ids?}` (presença/typing do que está visível) |
| `voice.join` | `{channel_id}` |
| `voice.leave` | `{}` |
| `voice.state` | `{self_mute, self_deaf}` |
| `call.ring` | `{conversation_id}` |
| `call.accept` / `call.reject` | `{call_id}` |
| `ping` | `{}` |

### 6.2 Servidor → cliente

| Tipo | `data` |
|---|---|
| `session.ready` | snapshot: usuário, guilds, canais, DMs, read states, voice states |
| `chat.sent` | `{message}` (mesmo `id` do `chat.send`) |
| `message.created` / `message.updated` / `message.deleted` | `{message}` / `{message}` / `{conversation_id, message_id}` |
| `reaction.updated` | `{message_id, emoji, count, me}` |
| `typing.started` | `{conversation_id, user_id}` |
| `read_state.updated` | `{conversation_id, last_read_message_id, mention_count}` |
| `presence.updated` | `{user_id, status, activity?}` |
| `voice.joined` | `{room_id, room_token, ws_url, ice_servers, region}` |
| `voice_state.updated` | `{room_id, channel_id?, user_id, self_mute, self_deaf, streaming}` |
| `guild.*` / `channel.*` / `member.*` | criação/edição/remoção |
| `relationship.updated` | `{user, kind}` relativo ao destinatário |
| `relationship.removed` | `{user_id}` |
| `call.ringing` / `call.ended` | `{call_id, conversation_id, from_user_id}` |
| `session.revoke` | `{reason}` — servidor fecha com `4403` |
| `error` | `{code, message, retryable, retry_after_ms?}` |
| `pong` | `{}` |

**Entrega:** at-least-once. Cliente deduplica por `id` (mensagem) e `nonce` (envio).
**Reconexão:** novo `session.ready` + REST `?after=<último id>` nas conversas abertas. Sem replay.
**Expiração do token:** a conexão **não** cai aos 10 min; o token vale na conexão. Revogação/kick
usa `session.revoke`. Se a conexão cair, reconecta com token novo.

---

## 7. Sala (`/v1/ws`)

Conecta com room token. O servidor envia `session.ready` com participantes e tracks.

### 7.1 Cliente → servidor

| Tipo | `data` |
|---|---|
| `publish.offer` | `{sdp, tracks:[{track_id, kind, source, mid, rids}]}` |
| `subscribe.offer` | `{sdp, subs:[{track_id, mid}]}` |
| `unsubscribe` | `{track_ids}` |
| `ice.candidate` | `{pc: "pub"\|"sub", candidate}` |
| `track.layer` | `{track_id, rid \| "auto"}` |
| `track.pause` | `{track_ids, paused}` |
| `voice.state` | `{self_mute, self_deaf}` |
| `ping` / `leave` | `{}` |

### 7.2 Servidor → cliente

| Tipo | `data` |
|---|---|
| `session.ready` | `{participant_id, room, participants[], tracks[]}` |
| `publish.answer` | `{sdp, track_ids}` |
| `subscribe.answer` | `{sdp}` |
| `sdp.invalid` | `{pc, reason}` |
| `ice.candidate` | `{pc, candidate}` |
| `track.added` | `{track_id, participant_id, user_id, kind, source, codecs, rids}` |
| `track.removed` | `{track_id}` |
| `peer.joined` / `peer.left` | `{participant}` / `{participant_id}` |
| `track.layer.changed` | `{track_id, rid, reason}` |
| `qoe` | `{track_id, rtt_ms, loss_pct, jitter_ms, freeze_count, rid}` |
| `room.closed` | `{reason}` |
| `error` / `pong` | idem gateway |

### 7.3 SDP

| PC | Direção | Conteúdo |
|---|---|---|
| `pc-pub` | cliente → SFU | tela, câmera, áudio do jogo, mic |
| `pc-sub` | SFU → cliente | uma m-line recvonly por track assinada |

- Cliente **sempre oferta**; servidor nunca inicia oferta.
- PCs separados; no máximo 1 oferta pendente por PC (`offer_in_flight`).
- Renegociação agrupada em 150–300 ms.
- Validação: `mid` existe, direção/kind batem, `track_id` único, codec na allowlist.
- `unsubscribe` reusa a m-line (`inactive`).

| Item | MVP |
|---|---|
| Vídeo | H.264 `packetization-mode=1`; VP8 fallback |
| Áudio | Opus 48 kHz, `ptime=20`, FEC; mic DTX, jogo sem DTX |
| Simulcast | `a=simulcast:send h;m;l` |
| RTCP-FB | `nack`, `nack pli`, `ccm fir`, `transport-cc`, `goog-remb` |
| Extensões | mid, rid, repaired-rid, abs-send-time, transport-wide-cc, abs-capture-time, audio-level |
| Bundle | `max-bundle` |

`source` ∈ `microphone`, `camera`, `screen`, `screen_audio`. Máximo 2 m-lines de vídeo e 2 de áudio
por participante.

---

## 8. Erros

| `code` | HTTP/WS | Quando |
|---|---|---|
| `unauthorized` | 401 | token ausente/expirado |
| `invalid_credentials` | 401 | e-mail/senha inválidos (sempre genérico) |
| `invalid_input` | 400 | payload inválido (handle, senha, e-mail) |
| `email_not_verified` | 403 | conta não verificada tentando ação que exige verificação |
| `mfa_invalid` | 401 | código TOTP/recovery inválido |
| `mfa_not_enabled` | 409 | operação de MFA sem fator ativo |
| `challenge_expired` | 401 | desafio de MFA ausente/expirado |
| `missing_permission` | 403 | sem permissão |
| `not_found` | 404 | inexistente/invisível |
| `conflict` | 409 | estado incompatível |
| `offer_in_flight` | 409 | segunda oferta no mesmo PC |
| `room_full` | 409 | limite de participantes |
| `rate_limited` | 429 | com `retry_after_ms` |
| `payload_too_large` | 413 | SDP, mensagem ou anexo |
| `unsupported_codec` | 415 | codec fora da allowlist |
| `session_expired` | WS 4401 | token de sala inválido/expirado |
| `revoked` | WS 4403 | sessão revogada/banida |
| `internal` | 500 | com `trace_id` |

---

## 9. Versionamento

- REST: `/v1`; WS: `v: 1` no envelope.
- Adicionar campo/tipo/valor de enum é **compatível**; remover/renomear exige `v2`.
- Cliente ignora campos desconhecidos e valores de enum desconhecidos.
- Depreciação: aviso em `contracts/CHANGELOG.md` por 2 releases.

---

## 10. Geração e governança

1. Tipos em `raskol-protocol` (sem I/O).
2. `utoipa` → `contracts/openapi.json`; `schemars` → `contracts/ws-*.schema.json`;
   `ts-rs` → `packages/contracts/`.
3. CI compara o gerado com o commitado; divergência quebra o build.
4. Fixtures em `contracts/fixtures/` usadas pelo backend, mock e cliente.
5. Desktop consome os tipos Rust; mobile/mock consomem os TS gerados.
6. PR em `contracts/` exige aprovação dos dois devs.

---

## 11. Fixtures mínimas

`session.ready`, `chat.send`, `chat.sent`, `message.created`, `presence.updated`,
`publish.offer`, `publish.answer`, `track.added`, `ice.candidate`, `qoe`, `error`.

---

## 12. Decisões fechadas do contrato v1

| Tema | Decisão |
|---|---|
| Eventos de comunidade | **um por ação**: `guild.created/updated/deleted`, `channel.created/...` |
| `session.ready` | snapshot **enxuto** (user, guilds, canais, DMs, read states, voice states); membros/histórico por REST |
| Chamada em DM | `call.ring` 30 s; `call.ended.reason` = `accepted`/`declined`/`timeout`/`cancelled` |
| WS do mobile | header no RN a validar no M6; fallback: token na primeira mensagem, **só mobile** |
| Cliente web | fora do MVP; se existir, cookie httpOnly ou primeira mensagem |

Aberto: nada bloqueante. Resta validação empírica (RN header e spikes S1–S3).
