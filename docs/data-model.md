# Drocsid — Modelo de dados

> **Status:** draft para revisão · **Última atualização:** 2026-11-19
> **Escopo:** Postgres 17+ · RLS obrigatório em **todas** as tabelas de produto.
> **Relacionado:** [decisions.md](./decisions.md) (ADR-022) · [glossary.md](./glossary.md)

Este documento define **schemas, tabelas, índices, políticas de RLS, funções e grants**.
O backend nunca acessa o banco como superusuário, e nenhuma query roda sem contexto de usuário
quando o dado é de usuário.

---

## 1. Decisões

| Tema | Decisão |
|---|---|
| Schemas | `app` (produto), `auth` (credenciais), `media` (salas), `audit` (trilha) |
| IDs | **UUIDv7 gerado na aplicação**, sem `default` no banco |
| Texto/enums | `text` + `CHECK`, não `ENUM` do Postgres (migração mais barata) |
| Tempo | `timestamptz` sempre |
| Delete | **soft delete** (`deleted_at`) em mensagens; hard delete só em limpeza |
| JSON | só em `audit.payload` e metadados flexíveis; nunca para dado consultável |
| Nomes | tabelas/colunas em inglês, `snake_case`, plural |
| Dinheiro/limite | inteiros (`bigint`/`integer`), nunca `float` |
| Acesso | RLS **ENABLE + FORCE** em todas as tabelas; default deny |
| Contexto | `SET LOCAL app.user_id` por transação; `current_user_id()` lê o GUC |
| Segredos | colunas de hash/email não são concedidas ao papel da API |
| Mídia | o caminho de mídia **não consulta o banco**; RLS protege API/gateway |
| Acesso a dados | **SeaORM** no código; SQL puro só em migração, RLS (`set_config`) e views/funções |
| Deleção | soft delete/anonimização; hard delete só por job de retenção |

---

## 2. Papéis e mecanismo de RLS

### 2.1 Papéis

| Papel | Login | RLS | Uso |
|---|---|---|---|
| `drocsid_migrator` | sim | **BYPASSRLS** | dono das tabelas; só migração/DDL |
| `drocsid_definer` | não | **BYPASSRLS** | dono das funções `SECURITY DEFINER` |
| `drocsid_app` | sim | aplica | pool da API + gateway + sinalização |
| `drocsid_auth` | sim | aplica | login, identidades, tokens de auth |
| `drocsid_worker` | sim | **BYPASSRLS** | push, limpeza, egress; nunca no request path |
| `drocsid_readonly` | sim | aplica | leitura analítica; sem contexto não vê nada |

Regras:

1. **Runtime nunca usa superusuário.** `drocsid_app` não é dono de tabela.
2. `BYPASSRLS` é exceção explícita e auditada (migrator, definer, worker).
3. `drocsid_app` e `drocsid_auth` têm pools separados e credenciais separadas.
4. `drocsid_worker` não é importado por `drocsid-api`/`drocsid-gateway`.

### 2.2 Contexto por transação

```sql
-- toda transação de request
BEGIN;
SELECT set_config('app.user_id', $1, true);      -- true = LOCAL
SELECT set_config('app.request_id', $2, true);
-- queries...
COMMIT;                                           -- GUC volta ao padrão
```

```sql
CREATE OR REPLACE FUNCTION app.current_user_id()
RETURNS uuid
LANGUAGE sql STABLE
AS $$ SELECT nullif(current_setting('app.user_id', true), '')::uuid $$;

CREATE OR REPLACE FUNCTION app.current_request_id()
RETURNS text
LANGUAGE sql STABLE
AS $$ SELECT nullif(current_setting('app.request_id', true), '') $$;
```

- GUC ausente/vazio ⇒ `NULL` ⇒ policies de usuário negam (default deny).
- `set_config(..., true)` é **LOCAL**: não vaza para a próxima query do pool.
- O pool ainda roda `DISCARD ALL` no `after_release` como defesa extra.
- Endpoints anônimos (login, health) usam o pool `drocsid_auth` ou funções definer — **nunca**
  `drocsid_app` sem usuário.

### 2.3 Funções auxiliares (SECURITY DEFINER)

Policies que consultam outra tabela provocam recursão de RLS. A saída é função `SECURITY DEFINER`
com `search_path` fixo, dona `drocsid_definer` (BYPASSRLS), `row_security = off` e `EXECUTE` restrito.

```sql
REVOKE ALL ON FUNCTION app.is_guild_member(uuid) FROM PUBLIC;
GRANT EXECUTE ON FUNCTION app.is_guild_member(uuid) TO drocsid_app, drocsid_auth;
```

Nunca aceitar SQL dinâmico dentro dessas funções. Nunca `SECURITY DEFINER` sem `SET search_path`.

### 2.4 Modelo de ameaça

RLS protege contra **IDOR e bug de autorização** no backend (ex.: esquecer `WHERE guild_id`).
Não protege contra um backend comprometido: quem tem a credencial `drocsid_app` pode setar
`app.user_id` para qualquer UUID. Por isso:

- a autorização de negócio continua na aplicação (sempre);
- o token de sala é validado offline pelo SFU;
- segredos têm grant de coluna separado;
- `drocsid_worker` é o único com bypass e não atende request.

---

### 2.5 Política de deleção (auditoria)

Regra: **o caminho de request nunca faz `DELETE` em dado histórico.** Desativa, arquiva ou anonimiza.
Hard delete é um job de retenção/erasure (`drocsid_worker`), com evento em `audit.audit_events`
antes e depois (append-only).

| Dado | Ação normal | Hard delete |
|---|---|---|
| Usuário | `anonymized_at` (PII removida) | só por erasure explícito |
| Guild | `deleted_at` (some da UI) | após 30 dias |
| Canal | `deleted_at` | junto da guild |
| Mensagem | `deleted_at` (soft) | após retenção |
| Anexo | órfão > 24 h | junto da mensagem/erasure |
| Sala | `closed_at` | após 7 dias |
| Auditoria | append-only | nunca (retenção 90 dias) |

Recorte das FKs que envolvem deleção de usuário ou histórico (o DDL acima é a fonte completa):

| FK | Ação | Por quê |
|---|---|---|
| `auth.identities` → users | CASCADE | credencial não sobrevive ao usuário |
| `auth.auth_tokens` → users | CASCADE | idem |
| `relationships` → users | CASCADE | vínculo pessoal |
| `guilds.owner_id` → users | **RESTRICT** | não apagar dono; transferir ou apagar guild |
| `guild_members` → users | CASCADE | vínculo |
| `messages.author_id` → users | **SET NULL** | preserva a mensagem e o histórico |
| `attachments.uploader_id` → users | **SET NULL** | preserva anexo em uso |
| `invites.created_by` → users | **SET NULL** | convite não some com o criador |
| `reactions` → users | CASCADE | reação é efêmera |
| `conversation_members`/`read_states`/`notification_settings`/`push_tokens` → users | CASCADE | estado pessoal |
| `room_bans.user_id` → users | **SET NULL** + `subject_handle` | preserva o ban para moderação |
| `guild_bans.user_id` → users | **SET NULL** + `subject_handle` | idem |
| `recordings.room_id` → rooms | SET NULL | preserva o arquivo |
| `audit_events` | **sem FK** | IDs são snapshots imutáveis |
| `guilds` → channels/conversations | CASCADE | hard delete de guild só após retenção |
| `channels` → conversations | CASCADE | idem |
| `conversations` → messages | CASCADE | idem |
| `messages` → reactions/attachments | CASCADE | soft delete preserva; hard delete limpa |
| `media.rooms` → room_members/bans | CASCADE | hard delete de sala pelo worker |
| `media.rooms.owner_id` → users | SET NULL | sala sobrevive ao dono |
| `media.rooms.guild_id/channel_id` → guilds/channels | CASCADE | hard delete só após retenção |

O app **não recebe `DELETE`** em `users`, `guilds`, `channels`, `messages` nem `rooms`; ele só faz
soft delete/close via `UPDATE`. Hard delete é do `drocsid_worker`.

Erasure de usuário (ordem):

1. registrar `audit.audit_events` com `kind='user.erasure'` (snapshot mínimo);
2. `UPDATE app.messages SET author_id = NULL WHERE author_id = $1`;
3. `UPDATE app.attachments SET uploader_id = NULL` e apagar objetos do usuário, se aplicável;
4. nas duas tabelas de ban, `SET user_id = NULL, subject_handle = handle_atual`;
5. apagar credenciais (`auth.auth_tokens`, `auth.identities`);
6. anonimizar `app.users` (`email = NULL`, `handle = 'deleted_<id>'`, `display_name = 'Usuário removido'`);
7. **não** apagar `audit.audit_events`.

Se o usuário for dono de guild, `RESTRICT` bloqueia: transfira a posse ou apague a guild antes.

---

## 3. Schemas e ordem de migração

```text
app     users, relationships, guilds, guild_members, roles, member_roles,
        channels, invites, guild_bans, conversations, conversation_members,
        messages, reactions, attachments, read_states, notification_settings,
        push_tokens, games
auth    identities, auth_tokens
media   rooms, room_members, room_bans, recordings
audit   audit_events
```

Ordem:

```text
0001 schemas + roles + extensões
0002 app.users
0003 auth.identities + auth.auth_tokens
0004 app.relationships
0005 app.guilds + guild_members + roles + member_roles + channels + invites
0006 media.rooms + room_members + room_bans + recordings
0007 app.conversations + conversation_members + messages + reactions + attachments + read_states
0008 app.notification_settings + push_tokens + games + audit.audit_events
0009 funções auxiliares
0010 RLS + policies
0011 grants
```

`conversations` depende de `channels` e `rooms`; por isso `media` vem antes de `messaging`.

---

## 4. DDL e policies

> Convenção: `ALTER TABLE ... ENABLE ROW LEVEL SECURITY;` + `FORCE ROW LEVEL SECURITY;` em
> **todas** as tabelas. Sem policy = zero linhas.
> IDs são enviados pela aplicação; não há `default gen_random_uuid()`.

### 4.1 `app.users`

```sql
CREATE TABLE app.users (
  id            uuid PRIMARY KEY,
  handle        citext NOT NULL UNIQUE,
  display_name  text NOT NULL CHECK (length(display_name) BETWEEN 1 AND 64),
  email         citext,
  bio           text CHECK (length(bio) <= 500),
  avatar_url    text,
  banner_url    text,
  is_guest      boolean NOT NULL DEFAULT false,
  created_at    timestamptz NOT NULL DEFAULT now(),
  anonymized_at timestamptz
);
CREATE UNIQUE INDEX users_email_unique ON app.users (email) WHERE email IS NOT NULL;

ALTER TABLE app.users ENABLE ROW LEVEL SECURITY;
ALTER TABLE app.users FORCE ROW LEVEL SECURITY;

CREATE POLICY users_select ON app.users FOR SELECT TO drocsid_app
  USING (app.current_user_id() IS NOT NULL
         AND (anonymized_at IS NULL OR id = app.current_user_id()));

CREATE POLICY users_update_self ON app.users FOR UPDATE TO drocsid_app
  USING (id = app.current_user_id())
  WITH CHECK (id = app.current_user_id());

-- auth cria/edita conta; não apaga
CREATE POLICY users_auth_select ON app.users FOR SELECT TO drocsid_auth USING (true);
CREATE POLICY users_auth_insert ON app.users FOR INSERT TO drocsid_auth WITH CHECK (true);
CREATE POLICY users_auth_update ON app.users FOR UPDATE TO drocsid_auth USING (true) WITH CHECK (true);
```

**Colunas:** `drocsid_app` recebe `SELECT` em `id, handle, display_name, bio, avatar_url, banner_url,
is_guest, created_at, anonymized_at` e `UPDATE` em `display_name, bio, avatar_url, banner_url`.
`email` **não** é concedido ao app; só `drocsid_auth` lê.

### 4.2 `auth.identities`

```sql
CREATE TABLE auth.identities (
  id                uuid PRIMARY KEY,
  user_id           uuid NOT NULL REFERENCES app.users(id) ON DELETE CASCADE,
  provider          text NOT NULL CHECK (provider IN ('password','google','steam','discord')),
  subject           text NOT NULL,
  secret_hash       text,
  email_verified_at timestamptz,
  created_at        timestamptz NOT NULL DEFAULT now(),
  UNIQUE (provider, subject),
  CHECK (provider <> 'password' OR secret_hash IS NOT NULL)
);
CREATE INDEX identities_user_idx ON auth.identities (user_id);

ALTER TABLE auth.identities ENABLE ROW LEVEL SECURITY;
ALTER TABLE auth.identities FORCE ROW LEVEL SECURITY;

CREATE POLICY identities_select_self ON auth.identities FOR SELECT TO drocsid_app
  USING (user_id = app.current_user_id());

CREATE POLICY identities_auth_all ON auth.identities FOR ALL TO drocsid_auth
  USING (true) WITH CHECK (true);
```

**Colunas:** app vê `id, user_id, provider, email_verified_at, created_at`; `secret_hash` só `drocsid_auth`.

### 4.3 `auth.auth_tokens`

```sql
CREATE TABLE auth.auth_tokens (
  id         uuid PRIMARY KEY,
  user_id    uuid NOT NULL REFERENCES app.users(id) ON DELETE CASCADE,
  kind       text NOT NULL CHECK (kind IN ('email_verify','password_reset','refresh')),
  token_hash bytea NOT NULL UNIQUE,
  family_id  uuid NOT NULL,
  expires_at timestamptz NOT NULL,
  used_at    timestamptz,
  created_at timestamptz NOT NULL DEFAULT now()
);
CREATE INDEX auth_tokens_user_idx ON auth.auth_tokens (user_id, kind);
CREATE INDEX auth_tokens_family_idx ON auth.auth_tokens (family_id);

ALTER TABLE auth.auth_tokens ENABLE ROW LEVEL SECURITY;
ALTER TABLE auth.auth_tokens FORCE ROW LEVEL SECURITY;

CREATE POLICY auth_tokens_auth_all ON auth.auth_tokens FOR ALL TO drocsid_auth
  USING (true) WITH CHECK (true);
```

`drocsid_app` **não** recebe grant nesta tabela (nem policy). Refresh só é validado no serviço de auth.

### 4.4 `app.relationships`

```sql
CREATE TABLE app.relationships (
  user_id    uuid NOT NULL REFERENCES app.users(id) ON DELETE CASCADE,
  target_id  uuid NOT NULL REFERENCES app.users(id) ON DELETE CASCADE,
  kind       text NOT NULL CHECK (kind IN ('friend','request_out','request_in','blocked')),
  created_at timestamptz NOT NULL DEFAULT now(),
  PRIMARY KEY (user_id, target_id),
  CHECK (user_id <> target_id)
);
CREATE INDEX relationships_target_idx ON app.relationships (target_id, kind);

ALTER TABLE app.relationships ENABLE ROW LEVEL SECURITY;
ALTER TABLE app.relationships FORCE ROW LEVEL SECURITY;

CREATE POLICY relationships_select ON app.relationships FOR SELECT TO drocsid_app
  USING (user_id = app.current_user_id()
         OR (target_id = app.current_user_id() AND kind <> 'blocked'));

CREATE POLICY relationships_insert ON app.relationships FOR INSERT TO drocsid_app
  WITH CHECK (user_id = app.current_user_id());

CREATE POLICY relationships_update ON app.relationships FOR UPDATE TO drocsid_app
  USING (user_id = app.current_user_id() OR target_id = app.current_user_id())
  WITH CHECK (user_id = app.current_user_id() OR target_id = app.current_user_id());

CREATE POLICY relationships_delete ON app.relationships FOR DELETE TO drocsid_app
  USING (user_id = app.current_user_id() OR target_id = app.current_user_id());
```

Bloqueio é **assimétrico**: o bloqueado não vê a linha `blocked`, só o bloqueador.

### 4.5 `app.guilds`

```sql
CREATE TABLE app.guilds (
  id         uuid PRIMARY KEY,
  name       text NOT NULL CHECK (length(name) BETWEEN 1 AND 100),
  icon_url   text,
  owner_id   uuid NOT NULL REFERENCES app.users(id) ON DELETE RESTRICT,
  created_at timestamptz NOT NULL DEFAULT now(),
  deleted_at timestamptz
);

ALTER TABLE app.guilds ENABLE ROW LEVEL SECURITY;
ALTER TABLE app.guilds FORCE ROW LEVEL SECURITY;

CREATE POLICY guilds_select ON app.guilds FOR SELECT TO drocsid_app
  USING (
    owner_id = app.current_user_id()
    OR app.has_guild_permission(id, 1)
    OR (deleted_at IS NULL AND app.is_guild_member(id))
  );

CREATE POLICY guilds_insert ON app.guilds FOR INSERT TO drocsid_app
  WITH CHECK (owner_id = app.current_user_id());

CREATE POLICY guilds_update ON app.guilds FOR UPDATE TO drocsid_app
  USING (app.has_guild_permission(id, 1))
  WITH CHECK (app.has_guild_permission(id, 1));

-- sem policy de DELETE: hard delete é do worker (retenção)
```

### 4.6 `app.guild_members`

```sql
CREATE TABLE app.guild_members (
  guild_id  uuid NOT NULL REFERENCES app.guilds(id) ON DELETE CASCADE,
  user_id   uuid NOT NULL REFERENCES app.users(id) ON DELETE CASCADE,
  nickname  text CHECK (length(nickname) <= 64),
  joined_at timestamptz NOT NULL DEFAULT now(),
  PRIMARY KEY (guild_id, user_id)
);
CREATE INDEX guild_members_user_idx ON app.guild_members (user_id, guild_id);

ALTER TABLE app.guild_members ENABLE ROW LEVEL SECURITY;
ALTER TABLE app.guild_members FORCE ROW LEVEL SECURITY;

CREATE POLICY guild_members_select ON app.guild_members FOR SELECT TO drocsid_app
  USING (user_id = app.current_user_id() OR app.is_guild_member(guild_id));

CREATE POLICY guild_members_insert ON app.guild_members FOR INSERT TO drocsid_app
  WITH CHECK (user_id = app.current_user_id());

CREATE POLICY guild_members_update ON app.guild_members FOR UPDATE TO drocsid_app
  USING (user_id = app.current_user_id() OR app.has_guild_permission(guild_id, 1))
  WITH CHECK (user_id = app.current_user_id() OR app.has_guild_permission(guild_id, 1));

CREATE POLICY guild_members_delete ON app.guild_members FOR DELETE TO drocsid_app
  USING (user_id = app.current_user_id() OR app.has_guild_permission(guild_id, 8));
```

Entrar por convite usa `app.redeem_invite(code)` (§5); o insert direto é só para si.

### 4.7 `app.roles` e `app.member_roles`

```sql
CREATE TABLE app.roles (
  id          uuid PRIMARY KEY,
  guild_id    uuid NOT NULL REFERENCES app.guilds(id) ON DELETE CASCADE,
  name        text NOT NULL CHECK (length(name) BETWEEN 1 AND 64),
  color       integer NOT NULL DEFAULT 0,
  permissions bigint NOT NULL DEFAULT 0,
  position    integer NOT NULL DEFAULT 0,
  is_default  boolean NOT NULL DEFAULT false,
  created_at  timestamptz NOT NULL DEFAULT now()
);
CREATE UNIQUE INDEX roles_one_default ON app.roles (guild_id) WHERE is_default;

CREATE TABLE app.member_roles (
  guild_id uuid NOT NULL,
  user_id  uuid NOT NULL,
  role_id  uuid NOT NULL REFERENCES app.roles(id) ON DELETE CASCADE,
  PRIMARY KEY (guild_id, user_id, role_id),
  FOREIGN KEY (guild_id, user_id)
    REFERENCES app.guild_members(guild_id, user_id) ON DELETE CASCADE
);

ALTER TABLE app.roles ENABLE ROW LEVEL SECURITY;
ALTER TABLE app.roles FORCE ROW LEVEL SECURITY;
ALTER TABLE app.member_roles ENABLE ROW LEVEL SECURITY;
ALTER TABLE app.member_roles FORCE ROW LEVEL SECURITY;

CREATE POLICY roles_select ON app.roles FOR SELECT TO drocsid_app
  USING (app.is_guild_member(guild_id));
CREATE POLICY roles_write ON app.roles FOR ALL TO drocsid_app
  USING (app.has_guild_permission(guild_id, 4))
  WITH CHECK (app.has_guild_permission(guild_id, 4));

CREATE POLICY member_roles_select ON app.member_roles FOR SELECT TO drocsid_app
  USING (app.is_guild_member(guild_id));
CREATE POLICY member_roles_write ON app.member_roles FOR ALL TO drocsid_app
  USING (app.has_guild_permission(guild_id, 4))
  WITH CHECK (app.has_guild_permission(guild_id, 4));
```

`FOR ALL` cobre SELECT/INSERT/UPDATE/DELETE com a mesma regra; a policy de SELECT específica é
redundante para escrita, mas deixa a leitura explícita. Em produção, prefira policies separadas se a
regra divergir.

### 4.8 `app.channels`

```sql
CREATE TABLE app.channels (
  id         uuid PRIMARY KEY,
  guild_id   uuid NOT NULL REFERENCES app.guilds(id) ON DELETE CASCADE,
  kind       text NOT NULL CHECK (kind IN ('text','voice','category')),
  name       text NOT NULL CHECK (length(name) BETWEEN 1 AND 100),
  topic      text CHECK (length(topic) <= 1000),
  position   integer NOT NULL DEFAULT 0,
  parent_id  uuid REFERENCES app.channels(id) ON DELETE SET NULL,
  created_at timestamptz NOT NULL DEFAULT now(),
  deleted_at timestamptz
);
CREATE INDEX channels_guild_idx ON app.channels (guild_id, position);

ALTER TABLE app.channels ENABLE ROW LEVEL SECURITY;
ALTER TABLE app.channels FORCE ROW LEVEL SECURITY;

CREATE POLICY channels_select ON app.channels FOR SELECT TO drocsid_app
  USING (app.can_view_channel(id));

CREATE POLICY channels_insert ON app.channels FOR INSERT TO drocsid_app
  WITH CHECK (app.has_guild_permission(guild_id, 2));

CREATE POLICY channels_update ON app.channels FOR UPDATE TO drocsid_app
  USING (app.has_guild_permission(guild_id, 2))
  WITH CHECK (app.has_guild_permission(guild_id, 2));

-- sem policy de DELETE: hard delete é do worker (retenção)
```

### 4.9 `app.invites`

```sql
CREATE TABLE app.invites (
  code       text PRIMARY KEY,
  guild_id   uuid NOT NULL REFERENCES app.guilds(id) ON DELETE CASCADE,
  channel_id uuid REFERENCES app.channels(id) ON DELETE SET NULL,
  created_by uuid REFERENCES app.users(id) ON DELETE SET NULL,
  max_uses   integer CHECK (max_uses IS NULL OR max_uses > 0),
  uses       integer NOT NULL DEFAULT 0,
  expires_at timestamptz,
  created_at timestamptz NOT NULL DEFAULT now(),
  CHECK (max_uses IS NULL OR uses <= max_uses)
);
CREATE INDEX invites_guild_idx ON app.invites (guild_id);

ALTER TABLE app.invites ENABLE ROW LEVEL SECURITY;
ALTER TABLE app.invites FORCE ROW LEVEL SECURITY;

CREATE POLICY invites_manage ON app.invites FOR ALL TO drocsid_app
  USING (app.has_guild_permission(guild_id, 1))
  WITH CHECK (app.has_guild_permission(guild_id, 1));
```

Quem entra por convite **não** lê a tabela: chama `app.redeem_invite(code)`, que valida código,
expiração, usos, banimento e insere `guild_members` atomicamente.

### 4.9.1 `app.guild_bans`

```sql
CREATE TABLE app.guild_bans (
  id             uuid PRIMARY KEY,
  guild_id       uuid NOT NULL REFERENCES app.guilds(id) ON DELETE CASCADE,
  user_id        uuid REFERENCES app.users(id) ON DELETE SET NULL,
  subject_handle citext NOT NULL,                -- snapshot para auditoria
  banned_by      uuid REFERENCES app.users(id) ON DELETE SET NULL,
  reason         text,
  created_at     timestamptz NOT NULL DEFAULT now(),
  expires_at     timestamptz
);
CREATE UNIQUE INDEX guild_bans_guild_user ON app.guild_bans (guild_id, user_id)
  WHERE user_id IS NOT NULL;

ALTER TABLE app.guild_bans ENABLE ROW LEVEL SECURITY;
ALTER TABLE app.guild_bans FORCE ROW LEVEL SECURITY;

CREATE POLICY guild_bans_select ON app.guild_bans FOR SELECT TO drocsid_app
  USING (user_id = app.current_user_id() OR app.has_guild_permission(guild_id, 16));

CREATE POLICY guild_bans_write ON app.guild_bans FOR ALL TO drocsid_app
  USING (app.has_guild_permission(guild_id, 16))
  WITH CHECK (app.has_guild_permission(guild_id, 16));
```

### 4.10 `media.rooms`

```sql
CREATE TABLE media.rooms (
  id               uuid PRIMARY KEY,
  kind             text NOT NULL CHECK (kind IN ('voice_channel','dm_call','link')),
  guild_id         uuid REFERENCES app.guilds(id) ON DELETE CASCADE,
  channel_id       uuid REFERENCES app.channels(id) ON DELETE CASCADE,
  owner_id         uuid REFERENCES app.users(id) ON DELETE SET NULL,
  name             text,
  visibility       text NOT NULL DEFAULT 'open'
                     CHECK (visibility IN ('open','password','closed')),
  password_hash    text,
  max_participants integer NOT NULL DEFAULT 50
                     CHECK (max_participants BETWEEN 2 AND 500),
  max_publishers   integer NOT NULL DEFAULT 8
                     CHECK (max_publishers BETWEEN 1 AND 50),
  region           text NOT NULL DEFAULT 'sa-east-1',
  created_at       timestamptz NOT NULL DEFAULT now(),
  closed_at        timestamptz,
  CHECK (visibility <> 'password' OR password_hash IS NOT NULL),
  CHECK (
    (kind = 'voice_channel' AND channel_id IS NOT NULL AND guild_id IS NOT NULL) OR
    (kind IN ('dm_call','link') AND channel_id IS NULL)
  )
);
CREATE UNIQUE INDEX rooms_one_active_voice ON media.rooms (channel_id)
  WHERE kind = 'voice_channel' AND closed_at IS NULL;
CREATE INDEX rooms_open_idx ON media.rooms (region) WHERE closed_at IS NULL;

ALTER TABLE media.rooms ENABLE ROW LEVEL SECURITY;
ALTER TABLE media.rooms FORCE ROW LEVEL SECURITY;

CREATE POLICY rooms_select ON media.rooms FOR SELECT TO drocsid_app
  USING (
    owner_id = app.current_user_id()
    OR app.is_room_participant(id)
    OR (kind IN ('link','dm_call') AND closed_at IS NULL)
    OR (kind = 'voice_channel' AND app.can_view_channel(channel_id))
  );

CREATE POLICY rooms_insert ON media.rooms FOR INSERT TO drocsid_app
  WITH CHECK (owner_id = app.current_user_id());

CREATE POLICY rooms_update ON media.rooms FOR UPDATE TO drocsid_app
  USING (owner_id = app.current_user_id() OR app.is_room_host(id))
  WITH CHECK (owner_id = app.current_user_id() OR app.is_room_host(id));

-- sem policy de DELETE: fechar sala = UPDATE closed_at; hard delete é do worker
```

Sala `link`/`dm_call` é legível por quem tem o UUID; **entrar** exige token de sala emitido pela API
(valida senha, banimento, capacidade e convite de chamada). RLS não substitui essa checagem.

### 4.11 `media.room_members` e `media.room_bans`

```sql
CREATE TABLE media.room_members (
  room_id   uuid NOT NULL REFERENCES media.rooms(id) ON DELETE CASCADE,
  user_id   uuid NOT NULL REFERENCES app.users(id) ON DELETE CASCADE,
  role      text NOT NULL DEFAULT 'participant'
              CHECK (role IN ('host','participant','viewer')),
  joined_at timestamptz NOT NULL DEFAULT now(),
  left_at   timestamptz,
  PRIMARY KEY (room_id, user_id)
);
CREATE INDEX room_members_user_idx ON media.room_members (user_id);

CREATE TABLE media.room_bans (
  id             uuid PRIMARY KEY,
  room_id        uuid NOT NULL REFERENCES media.rooms(id) ON DELETE CASCADE,
  user_id        uuid REFERENCES app.users(id) ON DELETE SET NULL,
  subject_handle citext NOT NULL,                -- snapshot para auditoria
  banned_by      uuid REFERENCES app.users(id) ON DELETE SET NULL,
  reason         text,
  created_at     timestamptz NOT NULL DEFAULT now(),
  expires_at     timestamptz
);
CREATE UNIQUE INDEX room_bans_room_user ON media.room_bans (room_id, user_id)
  WHERE user_id IS NOT NULL;

ALTER TABLE media.room_members ENABLE ROW LEVEL SECURITY;
ALTER TABLE media.room_members FORCE ROW LEVEL SECURITY;
ALTER TABLE media.room_bans ENABLE ROW LEVEL SECURITY;
ALTER TABLE media.room_bans FORCE ROW LEVEL SECURITY;

CREATE POLICY room_members_select ON media.room_members FOR SELECT TO drocsid_app
  USING (user_id = app.current_user_id() OR app.is_room_participant(room_id));

CREATE POLICY room_members_insert ON media.room_members FOR INSERT TO drocsid_app
  WITH CHECK (user_id = app.current_user_id());

CREATE POLICY room_members_delete ON media.room_members FOR DELETE TO drocsid_app
  USING (user_id = app.current_user_id() OR app.is_room_host(room_id));

CREATE POLICY room_bans_select ON media.room_bans FOR SELECT TO drocsid_app
  USING (user_id = app.current_user_id() OR app.is_room_host(room_id));

CREATE POLICY room_bans_write ON media.room_bans FOR ALL TO drocsid_app
  USING (app.is_room_host(room_id))
  WITH CHECK (app.is_room_host(room_id));
```

### 4.12 `app.conversations`

```sql
CREATE TABLE app.conversations (
  id         uuid PRIMARY KEY,
  kind       text NOT NULL CHECK (kind IN ('channel','dm','group_dm','room')),
  guild_id   uuid REFERENCES app.guilds(id) ON DELETE CASCADE,
  channel_id uuid REFERENCES app.channels(id) ON DELETE CASCADE,
  room_id    uuid REFERENCES media.rooms(id) ON DELETE CASCADE,
  created_at timestamptz NOT NULL DEFAULT now(),
  CHECK (
    (kind = 'channel' AND channel_id IS NOT NULL AND guild_id IS NOT NULL AND room_id IS NULL) OR
    (kind IN ('dm','group_dm') AND channel_id IS NULL AND guild_id IS NULL AND room_id IS NULL) OR
    (kind = 'room' AND room_id IS NOT NULL AND channel_id IS NULL AND guild_id IS NULL)
  )
);
CREATE UNIQUE INDEX conversations_channel ON app.conversations (channel_id)
  WHERE channel_id IS NOT NULL;
CREATE UNIQUE INDEX conversations_room ON app.conversations (room_id)
  WHERE room_id IS NOT NULL;

ALTER TABLE app.conversations ENABLE ROW LEVEL SECURITY;
ALTER TABLE app.conversations FORCE ROW LEVEL SECURITY;

CREATE POLICY conversations_select ON app.conversations FOR SELECT TO drocsid_app
  USING (app.is_conversation_member(id));

CREATE POLICY conversations_insert ON app.conversations FOR INSERT TO drocsid_app
  WITH CHECK (
    (kind IN ('dm','group_dm') AND app.current_user_id() IS NOT NULL)
    OR (kind = 'channel' AND app.has_guild_permission(guild_id, 2))
    OR (kind = 'room' AND app.is_room_participant(room_id))
  );
```

### 4.13 `app.conversation_members`

```sql
CREATE TABLE app.conversation_members (
  conversation_id uuid NOT NULL REFERENCES app.conversations(id) ON DELETE CASCADE,
  user_id         uuid NOT NULL REFERENCES app.users(id) ON DELETE CASCADE,
  joined_at       timestamptz NOT NULL DEFAULT now(),
  PRIMARY KEY (conversation_id, user_id)
);
CREATE INDEX conversation_members_user_idx ON app.conversation_members (user_id);

ALTER TABLE app.conversation_members ENABLE ROW LEVEL SECURITY;
ALTER TABLE app.conversation_members FORCE ROW LEVEL SECURITY;

CREATE POLICY conversation_members_select ON app.conversation_members FOR SELECT TO drocsid_app
  USING (user_id = app.current_user_id() OR app.is_conversation_member(conversation_id));

CREATE POLICY conversation_members_insert ON app.conversation_members FOR INSERT TO drocsid_app
  WITH CHECK (user_id = app.current_user_id() OR app.is_conversation_member(conversation_id));

CREATE POLICY conversation_members_delete ON app.conversation_members FOR DELETE TO drocsid_app
  USING (user_id = app.current_user_id() OR app.is_conversation_member(conversation_id));
```

### 4.14 `app.messages`

```sql
CREATE TABLE app.messages (
  id              uuid PRIMARY KEY,
  conversation_id uuid NOT NULL REFERENCES app.conversations(id) ON DELETE CASCADE,
  author_id       uuid REFERENCES app.users(id) ON DELETE SET NULL,
  content         text NOT NULL DEFAULT '' CHECK (length(content) <= 8000),
  reply_to_id     uuid REFERENCES app.messages(id) ON DELETE SET NULL,
  nonce           uuid,
  created_at      timestamptz NOT NULL DEFAULT now(),
  edited_at       timestamptz,
  deleted_at      timestamptz
);
CREATE INDEX messages_conversation_idx ON app.messages (conversation_id, id DESC);
CREATE UNIQUE INDEX messages_nonce ON app.messages (author_id, nonce)
  WHERE nonce IS NOT NULL;

ALTER TABLE app.messages ENABLE ROW LEVEL SECURITY;
ALTER TABLE app.messages FORCE ROW LEVEL SECURITY;

CREATE POLICY messages_select ON app.messages FOR SELECT TO drocsid_app
  USING (
    app.is_conversation_member(conversation_id)
    AND (deleted_at IS NULL OR app.can_moderate_conversation(conversation_id))
  );

CREATE POLICY messages_insert ON app.messages FOR INSERT TO drocsid_app
  WITH CHECK (author_id = app.current_user_id() AND app.can_send_message(conversation_id));

CREATE POLICY messages_update ON app.messages FOR UPDATE TO drocsid_app
  USING (author_id = app.current_user_id() OR app.can_moderate_conversation(conversation_id))
  WITH CHECK (author_id = app.current_user_id() OR app.can_moderate_conversation(conversation_id));

-- sem policy de DELETE: apagar mensagem = UPDATE deleted_at; hard delete é do worker
```

### 4.15 `app.reactions` e `app.attachments`

```sql
CREATE TABLE app.reactions (
  message_id uuid NOT NULL REFERENCES app.messages(id) ON DELETE CASCADE,
  user_id    uuid NOT NULL REFERENCES app.users(id) ON DELETE CASCADE,
  emoji      text NOT NULL CHECK (length(emoji) BETWEEN 1 AND 64),
  created_at timestamptz NOT NULL DEFAULT now(),
  PRIMARY KEY (message_id, user_id, emoji)
);

CREATE TABLE app.attachments (
  id           uuid PRIMARY KEY,
  uploader_id  uuid REFERENCES app.users(id) ON DELETE SET NULL,
  message_id   uuid REFERENCES app.messages(id) ON DELETE CASCADE,
  object_key   text NOT NULL UNIQUE,
  filename     text NOT NULL,
  content_type text NOT NULL,
  size_bytes   bigint NOT NULL CHECK (size_bytes > 0),
  width        integer,
  height       integer,
  created_at   timestamptz NOT NULL DEFAULT now(),
  claimed_at   timestamptz
);
CREATE INDEX attachments_message_idx ON app.attachments (message_id)
  WHERE message_id IS NOT NULL;
CREATE INDEX attachments_orphan_idx ON app.attachments (created_at)
  WHERE message_id IS NULL;

ALTER TABLE app.reactions ENABLE ROW LEVEL SECURITY;
ALTER TABLE app.reactions FORCE ROW LEVEL SECURITY;
ALTER TABLE app.attachments ENABLE ROW LEVEL SECURITY;
ALTER TABLE app.attachments FORCE ROW LEVEL SECURITY;

CREATE POLICY reactions_select ON app.reactions FOR SELECT TO drocsid_app
  USING (app.can_view_message(message_id));

CREATE POLICY reactions_write ON app.reactions FOR ALL TO drocsid_app
  USING (user_id = app.current_user_id() AND app.can_view_message(message_id))
  WITH CHECK (user_id = app.current_user_id() AND app.can_view_message(message_id));

CREATE POLICY attachments_select ON app.attachments FOR SELECT TO drocsid_app
  USING (uploader_id = app.current_user_id()
         OR (message_id IS NOT NULL AND app.can_view_message(message_id)));

CREATE POLICY attachments_insert ON app.attachments FOR INSERT TO drocsid_app
  WITH CHECK (uploader_id = app.current_user_id() AND message_id IS NULL);

CREATE POLICY attachments_update ON app.attachments FOR UPDATE TO drocsid_app
  USING (uploader_id = app.current_user_id() AND message_id IS NULL)
  WITH CHECK (uploader_id = app.current_user_id());

CREATE POLICY attachments_delete ON app.attachments FOR DELETE TO drocsid_app
  USING (uploader_id = app.current_user_id());
```

### 4.16 `app.read_states`

```sql
CREATE TABLE app.read_states (
  conversation_id      uuid NOT NULL REFERENCES app.conversations(id) ON DELETE CASCADE,
  user_id              uuid NOT NULL REFERENCES app.users(id) ON DELETE CASCADE,
  last_read_message_id uuid,
  mention_count        integer NOT NULL DEFAULT 0 CHECK (mention_count >= 0),
  updated_at           timestamptz NOT NULL DEFAULT now(),
  PRIMARY KEY (conversation_id, user_id)
);

ALTER TABLE app.read_states ENABLE ROW LEVEL SECURITY;
ALTER TABLE app.read_states FORCE ROW LEVEL SECURITY;

CREATE POLICY read_states_own ON app.read_states FOR ALL TO drocsid_app
  USING (user_id = app.current_user_id())
  WITH CHECK (user_id = app.current_user_id());
```

### 4.17 `app.notification_settings` e `app.push_tokens`

```sql
CREATE TABLE app.notification_settings (
  user_id     uuid NOT NULL REFERENCES app.users(id) ON DELETE CASCADE,
  scope_type  text NOT NULL CHECK (scope_type IN ('guild','channel','conversation')),
  scope_id    uuid NOT NULL,
  level       text NOT NULL CHECK (level IN ('all','mentions','none')),
  muted_until timestamptz,
  PRIMARY KEY (user_id, scope_type, scope_id)
);

CREATE TABLE app.push_tokens (
  token        text PRIMARY KEY,
  user_id      uuid NOT NULL REFERENCES app.users(id) ON DELETE CASCADE,
  platform     text NOT NULL CHECK (platform IN ('ios','android')),
  device_id    text NOT NULL,
  created_at   timestamptz NOT NULL DEFAULT now(),
  last_seen_at timestamptz NOT NULL DEFAULT now()
);
CREATE INDEX push_tokens_user_idx ON app.push_tokens (user_id);

ALTER TABLE app.notification_settings ENABLE ROW LEVEL SECURITY;
ALTER TABLE app.notification_settings FORCE ROW LEVEL SECURITY;
ALTER TABLE app.push_tokens ENABLE ROW LEVEL SECURITY;
ALTER TABLE app.push_tokens FORCE ROW LEVEL SECURITY;

CREATE POLICY notification_settings_own ON app.notification_settings FOR ALL TO drocsid_app
  USING (user_id = app.current_user_id())
  WITH CHECK (user_id = app.current_user_id());

CREATE POLICY push_tokens_own ON app.push_tokens FOR ALL TO drocsid_app
  USING (user_id = app.current_user_id())
  WITH CHECK (user_id = app.current_user_id());
```

### 4.18 `app.games`

```sql
CREATE TABLE app.games (
  id         uuid PRIMARY KEY,
  name       text NOT NULL,
  executable text NOT NULL UNIQUE,
  icon_url   text,
  updated_at timestamptz NOT NULL DEFAULT now()
);

ALTER TABLE app.games ENABLE ROW LEVEL SECURITY;
ALTER TABLE app.games FORCE ROW LEVEL SECURITY;

CREATE POLICY games_select ON app.games FOR SELECT TO drocsid_app
  USING (app.current_user_id() IS NOT NULL);
-- escrita só pelo worker (BYPASSRLS); app não recebe INSERT/UPDATE/DELETE
```

### 4.19 `media.recordings`

```sql
CREATE TABLE media.recordings (
  id          uuid PRIMARY KEY,
  room_id     uuid REFERENCES media.rooms(id) ON DELETE SET NULL,
  status      text NOT NULL CHECK (status IN ('recording','processing','ready','failed')),
  object_key  text,
  duration_ms bigint,
  size_bytes  bigint,
  started_at  timestamptz NOT NULL DEFAULT now(),
  ended_at    timestamptz
);

ALTER TABLE media.recordings ENABLE ROW LEVEL SECURITY;
ALTER TABLE media.recordings FORCE ROW LEVEL SECURITY;

CREATE POLICY recordings_select ON media.recordings FOR SELECT TO drocsid_app
  USING (room_id IS NOT NULL AND app.is_room_participant(room_id));
-- insert/update só pelo worker de egress
```

### 4.20 `audit.audit_events`

```sql
CREATE TABLE audit.audit_events (
  id       bigserial PRIMARY KEY,
  at       timestamptz NOT NULL DEFAULT now(),
  actor_id uuid,
  guild_id uuid,
  room_id  uuid,
  kind     text NOT NULL,
  payload  jsonb NOT NULL DEFAULT '{}'::jsonb
);
CREATE INDEX audit_guild_idx ON audit.audit_events (guild_id, at DESC);

ALTER TABLE audit.audit_events ENABLE ROW LEVEL SECURITY;
ALTER TABLE audit.audit_events FORCE ROW LEVEL SECURITY;

CREATE POLICY audit_select ON audit.audit_events FOR SELECT TO drocsid_app
  USING (actor_id = app.current_user_id()
         OR (guild_id IS NOT NULL AND app.has_guild_permission(guild_id, 1)));

CREATE POLICY audit_insert ON audit.audit_events FOR INSERT TO drocsid_app
  WITH CHECK (actor_id IS NULL OR actor_id = app.current_user_id());
-- sem UPDATE/DELETE: append-only
```

---

## 5. Funções auxiliares

Todas `STABLE`, `SECURITY DEFINER`, donas `drocsid_definer`, `search_path` fixo,
`row_security = off`. `EXECUTE` só para `drocsid_app`/`drocsid_auth`.

```sql
CREATE OR REPLACE FUNCTION app.is_guild_member(gid uuid)
RETURNS boolean LANGUAGE sql STABLE SECURITY DEFINER
SET search_path = pg_catalog, app
SET row_security = off
AS $$
  SELECT EXISTS (
    SELECT 1 FROM app.guild_members gm
    WHERE gm.guild_id = gid AND gm.user_id = app.current_user_id()
  );
$$;

CREATE OR REPLACE FUNCTION app.has_guild_permission(gid uuid, bit bigint)
RETURNS boolean LANGUAGE sql STABLE SECURITY DEFINER
SET search_path = pg_catalog, app
SET row_security = off
AS $$
  SELECT EXISTS (
    SELECT 1 FROM app.guilds g
    WHERE g.id = gid AND g.owner_id = app.current_user_id()
  ) OR EXISTS (
    SELECT 1
    FROM app.guild_members gm
    JOIN app.roles r
      ON r.guild_id = gm.guild_id
     AND (r.is_default OR EXISTS (
           SELECT 1 FROM app.member_roles mr
           WHERE mr.guild_id = gm.guild_id
             AND mr.user_id = gm.user_id
             AND mr.role_id = r.id
         ))
    WHERE gm.guild_id = gid
      AND gm.user_id = app.current_user_id()
      AND (r.permissions & bit) <> 0
  );
$$;

CREATE OR REPLACE FUNCTION app.can_view_channel(cid uuid)
RETURNS boolean LANGUAGE sql STABLE SECURITY DEFINER
SET search_path = pg_catalog, app
SET row_security = off
AS $$
  SELECT EXISTS (
    SELECT 1 FROM app.channels c
    JOIN app.guilds g ON g.id = c.guild_id
    WHERE c.id = cid
      AND (c.deleted_at IS NULL OR app.has_guild_permission(c.guild_id, 2))
      AND (g.deleted_at IS NULL OR app.has_guild_permission(c.guild_id, 1))
      AND app.is_guild_member(c.guild_id)
      AND app.has_guild_permission(c.guild_id, 512)  -- view_channel
  );
$$;

CREATE OR REPLACE FUNCTION app.is_conversation_member(cid uuid)
RETURNS boolean LANGUAGE sql STABLE SECURITY DEFINER
SET search_path = pg_catalog, app, media
SET row_security = off
AS $$
  SELECT EXISTS (
    SELECT 1 FROM app.conversations c
    WHERE c.id = cid AND (
      (c.kind = 'channel' AND app.can_view_channel(c.channel_id))
      OR (c.kind IN ('dm','group_dm') AND EXISTS (
            SELECT 1 FROM app.conversation_members m
            WHERE m.conversation_id = c.id
              AND m.user_id = app.current_user_id()))
      OR (c.kind = 'room' AND app.is_room_participant(c.room_id))
    )
  );
$$;

CREATE OR REPLACE FUNCTION app.can_send_message(cid uuid)
RETURNS boolean LANGUAGE sql STABLE SECURITY DEFINER
SET search_path = pg_catalog, app, media
SET row_security = off
AS $$
  SELECT EXISTS (
    SELECT 1 FROM app.conversations c
    WHERE c.id = cid AND (
      (c.kind = 'channel'
       AND EXISTS (
         SELECT 1 FROM app.channels ch
         JOIN app.guilds g ON g.id = ch.guild_id
         WHERE ch.id = c.channel_id
           AND ch.deleted_at IS NULL
           AND g.deleted_at IS NULL)
       AND app.has_guild_permission(c.guild_id, 1024))  -- send_messages
      OR (c.kind IN ('dm','group_dm') AND EXISTS (
            SELECT 1 FROM app.conversation_members m
            WHERE m.conversation_id = c.id
              AND m.user_id = app.current_user_id()))
      OR (c.kind = 'room' AND app.is_room_participant(c.room_id))
    )
  );
$$;

CREATE OR REPLACE FUNCTION app.can_moderate_conversation(cid uuid)
RETURNS boolean LANGUAGE sql STABLE SECURITY DEFINER
SET search_path = pg_catalog, app, media
SET row_security = off
AS $$
  SELECT EXISTS (
    SELECT 1 FROM app.conversations c
    WHERE c.id = cid
      AND c.kind = 'channel'
      AND app.has_guild_permission(c.guild_id, 32)  -- manage_messages
  );
$$;

CREATE OR REPLACE FUNCTION app.can_view_message(mid uuid)
RETURNS boolean LANGUAGE sql STABLE SECURITY DEFINER
SET search_path = pg_catalog, app, media
SET row_security = off
AS $$
  SELECT EXISTS (
    SELECT 1 FROM app.messages m
    WHERE m.id = mid
      AND app.is_conversation_member(m.conversation_id)
      AND (m.deleted_at IS NULL OR app.can_moderate_conversation(m.conversation_id))
  );
$$;

CREATE OR REPLACE FUNCTION app.is_room_participant(rid uuid)
RETURNS boolean LANGUAGE sql STABLE SECURITY DEFINER
SET search_path = pg_catalog, media
SET row_security = off
AS $$
  SELECT EXISTS (
    SELECT 1 FROM media.room_members rm
    WHERE rm.room_id = rid AND rm.user_id = app.current_user_id()
  );
$$;

CREATE OR REPLACE FUNCTION app.is_room_host(rid uuid)
RETURNS boolean LANGUAGE sql STABLE SECURITY DEFINER
SET search_path = pg_catalog, media
SET row_security = off
AS $$
  SELECT EXISTS (
    SELECT 1 FROM media.rooms r
    WHERE r.id = rid AND r.owner_id = app.current_user_id()
  ) OR EXISTS (
    SELECT 1 FROM media.room_members rm
    WHERE rm.room_id = rid AND rm.user_id = app.current_user_id() AND rm.role = 'host'
  );
$$;

CREATE OR REPLACE FUNCTION app.redeem_invite(code text)
RETURNS uuid LANGUAGE plpgsql SECURITY DEFINER
SET search_path = pg_catalog, app
SET row_security = off
AS $$
DECLARE
  inv app.invites%ROWTYPE;
BEGIN
  SELECT * INTO inv FROM app.invites i
  WHERE i.code = redeem_invite.code FOR UPDATE;

  IF NOT FOUND THEN
    RAISE EXCEPTION 'invite_not_found' USING ERRCODE = 'P0002';
  END IF;
  IF inv.expires_at IS NOT NULL AND inv.expires_at < now() THEN
    RAISE EXCEPTION 'invite_expired' USING ERRCODE = 'P0001';
  END IF;
  IF inv.max_uses IS NOT NULL AND inv.uses >= inv.max_uses THEN
    RAISE EXCEPTION 'invite_exhausted' USING ERRCODE = 'P0001';
  END IF;

  INSERT INTO app.guild_members (guild_id, user_id)
  VALUES (inv.guild_id, app.current_user_id())
  ON CONFLICT (guild_id, user_id) DO NOTHING;

  UPDATE app.invites SET uses = uses + 1 WHERE code = inv.code;
  RETURN inv.guild_id;
END
$$;
```

Bits de permissão: `manage_guild=1`, `manage_channels=2`, `manage_roles=4`, `kick=8`, `ban=16`,
`manage_messages=32`, `view_channel=512`, `send_messages=1024`. Lista completa: `docs/decisions.md`.

---

## 6. Grants

```sql
-- schemas
GRANT USAGE ON SCHEMA app, auth, media, audit
  TO drocsid_app, drocsid_auth, drocsid_worker, drocsid_readonly;

-- app (runtime)
GRANT SELECT, INSERT, UPDATE, DELETE ON ALL TABLES IN SCHEMA app TO drocsid_app;
REVOKE DELETE ON app.guilds, app.channels, app.messages FROM drocsid_app;
REVOKE ALL ON app.users FROM drocsid_app;
GRANT SELECT (id, handle, display_name, bio, avatar_url, banner_url, is_guest, created_at, anonymized_at)
  ON app.users TO drocsid_app;
GRANT UPDATE (display_name, bio, avatar_url, banner_url) ON app.users TO drocsid_app;

-- auth (nunca dá tabela users inteira ao app)
GRANT SELECT, INSERT, UPDATE, DELETE ON ALL TABLES IN SCHEMA auth TO drocsid_auth;
REVOKE ALL ON auth.identities FROM drocsid_app, drocsid_auth;
GRANT SELECT (id, user_id, provider, email_verified_at, created_at)
  ON auth.identities TO drocsid_app;
GRANT ALL ON auth.identities TO drocsid_auth;

-- media
GRANT SELECT, INSERT, UPDATE, DELETE ON ALL TABLES IN SCHEMA media TO drocsid_app;
REVOKE DELETE ON media.rooms FROM drocsid_app;

-- audit: append-only para o app
GRANT SELECT, INSERT ON audit.audit_events TO drocsid_app;

-- worker: cross-user explícito
GRANT SELECT, INSERT, UPDATE, DELETE ON ALL TABLES IN SCHEMA app, media, audit TO drocsid_worker;

-- readonly: lê, mas RLS sem contexto nega
GRANT SELECT ON ALL TABLES IN SCHEMA app, media, audit TO drocsid_readonly;

-- funções
REVOKE ALL ON ALL FUNCTIONS IN SCHEMA app FROM PUBLIC;
GRANT EXECUTE ON ALL FUNCTIONS IN SCHEMA app TO drocsid_app, drocsid_auth;
```

Defaults para tabelas futuras:

```sql
ALTER DEFAULT PRIVILEGES FOR ROLE drocsid_migrator IN SCHEMA app
  GRANT SELECT, INSERT, UPDATE, DELETE ON TABLES TO drocsid_app;
```

Pools e timeouts:

```sql
ALTER ROLE drocsid_app SET statement_timeout = '5s';
ALTER ROLE drocsid_app SET idle_in_transaction_session_timeout = '10s';
ALTER ROLE drocsid_app SET lock_timeout = '2s';
ALTER ROLE drocsid_auth SET statement_timeout = '5s';
```

---

## 7. Acesso a dados (SeaORM)

Regra: **o código de aplicação usa SeaORM** (entidades, `find`, `insert`, `update`, `delete`,
`select`). Não usar `sqlx::query!`, `sqlx::query` nem SQL montado por string em handlers/repos.

SQL puro é permitido **apenas** em:

1. `crates/drocsid-migration/src/sql/*.sql` — bootstrap (schemas, extensões, roles, grants) e
   RLS (policies e funções). O schema de tabelas, índices e FKs é Rust.
2. `drocsid-store::session` — o `set_config` que define o usuário da transação (RLS).

Consulta complexa usa o query builder do SeaORM (join, subquery, CTE, window). **Não usar views** no
MVP; se uma view for inevitável, ela entra no mesmo arquivo SQL e é consultada como entidade.

### 7.1 Sessão

```rust
pub async fn bind_session(
    tx: &DatabaseTransaction,
    user_id: Uuid,
    request_id: &str,
) -> Result<(), DbErr> {
    // única SQL fora de migrations; LOCAL morre no commit/rollback
    tx.execute(Statement::from_sql_and_values(
        DatabaseBackend::Postgres,
        "SELECT set_config('app.user_id', $1, true), set_config('app.request_id', $2, true)",
        vec![user_id.to_string().into(), request_id.into()],
    ))
    .await?;
    Ok(())
}
```

### 7.2 Consulta

```rust
let txn = db.begin().await?;
bind_session(&txn, user_id, &request_id).await?;

let msgs = message::Entity::find()
    .filter(message::Column::ConversationId.eq(conv_id))
    .filter(message::Column::DeletedAt.is_null())
    .order_by_desc(message::Column::Id)
    .limit(50)
    .all(&txn)
    .await?;

txn.commit().await?;
```

Regras:

- Entidades em `drocsid-store/src/entities/`, geradas por `sea-orm-cli generate entity` e versionadas.
- Toda transação de request: `begin` → `bind_session` → queries → `commit`/`rollback`.
- **Nunca** `SET app.user_id` sem `LOCAL`: vaza no pool.
- Pool com `after_release` rodando `DISCARD ALL` (defesa extra).
- `SET ROLE` só em migração/teste; runtime usa o usuário do pool.
- Query que não é de usuário (health, catálogo de jogos) usa o pool certo, mas continua sujeita a RLS
  e precisa de policy explícita.
- Nada de `SELECT *` manual: a entidade define as colunas; para esconder coluna sensível, use
  entidade/view separada.
- `drocsid-app` não recebe `SELECT` em `email` nem em `secret_hash` (§6).

---

## 8. Performance de RLS

| Ponto | Regra |
|---|---|
| Predicados | usar funções `STABLE` com `EXISTS` sobre índice |
| Índices | `guild_members(guild_id, user_id)`, `member_roles(guild_id, user_id, role_id)`, `conversation_members(conversation_id, user_id)`, `room_members(room_id, user_id)` |
| InitPlan | `current_user_id()` é estável por query; o planner pode avaliar uma vez |
| `SELECT *` | evitar em tabelas com coluna sensível; usar lista explícita |
| Contagem | `count(*)` com RLS pode ser caro; preferir contadores materializados |
| EXPLAIN | revisar `EXPLAIN (ANALYZE, BUFFERS)` com RLS ligado |
| Pool | 1 transação por request; nada de transação aberta esperando I/O de rede |

Metas: policy predicate ≤ 1 ms p95; lista de mensagens com RLS ≤ 20 ms p95 para 50 linhas.

---

## 9. Testes de RLS (obrigatórios)

Seed fixo: `alice` (dona), `bob` (membro), `carol` (não membro), `mod` (moderador), guild `G`,
canal `C`, mensagem `M`, sala `R`.

Matriz mínima:

| Ator | `app.users` | `app.guilds` | `app.messages` | `media.rooms` |
|---|---|---|---|---|
| anônimo (sem `app.user_id`) | 0 linhas | 0 | 0 | 0 |
| carol (não membro) | vê perfis | 0 | 0 | 0 |
| bob (membro) | vê perfis | vê G | vê M | vê sala do canal |
| mod | vê perfis | vê G | edita M | vê sala |
| alice (owner) | vê perfis | vê G | tudo | tudo |
| worker | cross-user | cross-user | cross-user | cross-user |

Teste em Rust:

```rust
let txn = testkit::begin_as(&pool, bob_id, "rls-test").await?; // SET ROLE + bind_session
let n = message::Entity::find().count(&txn).await?;
assert_eq!(n, 1);
txn.rollback().await?;
```

Checklist por tabela nova:

- [ ] `ENABLE` + `FORCE ROW LEVEL SECURITY`.
- [ ] Policy de SELECT com `current_user_id() IS NOT NULL` quando aplicável.
- [ ] Policy de INSERT com `WITH CHECK`.
- [ ] Policy de UPDATE com `USING` + `WITH CHECK`.
- [ ] Policy de DELETE (ou ausência explícita).
- [ ] Teste anônimo, outro usuário, membro, moderador, owner.
- [ ] Índice para o predicado da policy.
- [ ] Grant mínimo (coluna para segredo).

---

## 10. Migrações e operação

### 10.1 Ferramenta

**SeaORM Migrator** (`sea-orm-migration` 2.x): migração em Rust com `Table::create`, `ColumnDef`,
`Index::create`, `ForeignKey::create` e `Table::alter`. Controle em `seaql_migrations`.

```bash
sea-orm-cli migrate init
sea-orm-cli migrate generate create_users
sea-orm-cli migrate up
sea-orm-cli migrate status
sea-orm-cli migrate down -n 1   # só em dev
```

Tabelas, colunas, índices, FKs e enums são 100% Rust — o equivalente aos `operations` do Django.
`sea-orm-migration-gen` 0.3.1 faz diff entidade → schema, mas depende de SeaORM 1.x, não gera FK nem
índice e deixa TODOs; é experimental. A migração é escrita à mão em Rust e revisada.

Exemplo (os dois modelos de auditoria do Django):

```rust
use sea_orm_migration::prelude::*;

#[derive(DeriveMigrationName)]
pub struct Migration;

#[async_trait::async_trait]
impl MigrationTrait for Migration {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        manager.create_table(
            Table::create()
                .table(AuditCoverage::Table)
                .col(ColumnDef::new(AuditCoverage::Id).big_integer().auto_increment().primary_key())
                .col(ColumnDef::new(AuditCoverage::TenantId).string_len(128).not_null().unique_key())
                .col(ColumnDef::new(AuditCoverage::SchemaVersion).string_len(32).not_null().default("0001"))
                .col(ColumnDef::new(AuditCoverage::LastSyncedSeq).big_integer().not_null().default(0))
                .col(ColumnDef::new(AuditCoverage::LastSyncedAt).timestamp_with_time_zone().null())
                .to_owned(),
        ).await?;

        manager.create_table(
            Table::create()
                .table(ClientEvidence::Table)
                .col(ColumnDef::new(ClientEvidence::Id).big_integer().auto_increment().primary_key())
                .col(ColumnDef::new(ClientEvidence::TenantId).string_len(128).not_null())
                .col(ColumnDef::new(ClientEvidence::EventUuid).uuid().not_null().unique_key())
                .col(ColumnDef::new(ClientEvidence::OperationId).uuid().null())
                .col(ColumnDef::new(ClientEvidence::TableName).string_len(64).not_null())
                .col(ColumnDef::new(ClientEvidence::Operation).string_len(8).not_null())
                .col(ColumnDef::new(ClientEvidence::RowId).string_len(64).not_null())
                .col(ColumnDef::new(ClientEvidence::ChangedFields).json_binary().not_null())
                .col(ColumnDef::new(ClientEvidence::OldValues).json_binary().not_null())
                .col(ColumnDef::new(ClientEvidence::NewValues).json_binary().not_null())
                .col(ColumnDef::new(ClientEvidence::ActorId).string_len(256).null())
                .col(ColumnDef::new(ClientEvidence::Source).string_len(32).not_null())
                .col(ColumnDef::new(ClientEvidence::OccurredAt).timestamp_with_time_zone().not_null())
                .to_owned(),
        ).await?;

        manager.create_index(
            Index::create()
                .name("idx_evidence_tenant_time")
                .table(ClientEvidence::Table)
                .col(ClientEvidence::TenantId)
                .col(ClientEvidence::OccurredAt)
                .to_owned(),
        ).await?;

        Ok(())
    }

    async fn down(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        manager.drop_table(Table::drop().table(ClientEvidence::Table).to_owned()).await?;
        manager.drop_table(Table::drop().table(AuditCoverage::Table).to_owned()).await?;
        Ok(())
    }
}

#[derive(DeriveIden)]
enum AuditCoverage { Table, Id, TenantId, SchemaVersion, LastSyncedSeq, LastSyncedAt }

#[derive(DeriveIden)]
enum ClientEvidence {
    Table, Id, TenantId, EventUuid, OperationId, TableName, Operation,
    RowId, ChangedFields, OldValues, NewValues, ActorId, Source, OccurredAt,
}
```

| Django | SeaORM |
|---|---|
| `makemigrations` | `sea-orm-migration-gen` (experimental) ou migração manual em Rust |
| `migrate` | `sea-orm-cli migrate up` |
| `showmigrations` | `sea-orm-cli migrate status` |
| `sqlmigrate` | abrir o módulo Rust |
| `--fake` | não usar |

### 10.2 RLS (a única DDL fora do ORM)

`CREATE POLICY`, `CREATE FUNCTION` e `CREATE VIEW` **não têm builder** no SeaORM/SeaQuery. São DDL
de segurança, não query de aplicação. Ficam em **um** arquivo SQL embutido na migração:

```rust
manager.get_connection()
    .execute_unprepared(include_str!("sql/0010_rls.sql"))
    .await?;
```

- um arquivo, revisado como código de segurança;
- `ENABLE`/`FORCE RLS`, policies e funções vivem nele;
- bootstrap (schemas, extensões, roles, grants) também fica nele: o SeaQuery não tem builder para isso;
- nenhuma query de negócio em SQL; o app usa SeaORM;
- `bind_session` continua sendo a única chamada de `set_config` (§7.1).

**Decisão:** manter o arquivo único. Um DSL interno (`drocsid-rls`) que gerasse `CREATE POLICY` a
partir de tipos Rust foi avaliado e **descartado**: ~300 linhas de gerador de código de segurança,
com risco maior que o SQL explícito e revisável. O SQL aqui é DDL de segurança, não query de
aplicação.

### 10.3 Regras

- uma migração por mudança lógica; nunca editar migração já aplicada;
- produção só sobe (`up`); `down` é para dev;
- DDL de tabela em Rust; RLS/funções no arquivo embutido;
- deploy roda `sea-orm-cli migrate up` em job separado, antes da nova versão;
- CI sobe Postgres limpo, roda todas as migrações e a matriz de RLS;
- `drocsid_migrator` (BYPASSRLS) é o único que aplica migração;
- não usar `cargo sqlx prepare`;
- Papéis são de cluster: criar com `DO $$ ... IF NOT EXISTS` e senha fora da migração.
- Tabelas pertencem a `drocsid_migrator`; funções a `drocsid_definer`.
- `ALTER TABLE ... FORCE ROW LEVEL SECURITY` depois de criar as policies.
- Migração de dados em lote: rodar como `drocsid_migrator` (BYPASSRLS), nunca como app.
- Backup/restore: `pg_dump` não preserva RLS se você restaurar só dados; recrie schema/policies.
- Auditoria: `audit.audit_events` é append-only; purge de 90 dias via worker.
- Limpeza: anexos órfãos > 24 h, guests anonimizados > 30 dias, tokens expirados > 30 dias.

---

## 11. Aberto

1. RLS com particionamento de `messages` por conversa (futuro) muda as policies?
2. `drocsid_readonly` precisa de views agregadas (sem RLS) para analytics — criar quais?
3. Hash de senha de sala: Argon2id na aplicação; validar se a leitura de `password_hash` pelo
   `drocsid_app` é aceitável ou se migra para função definer.
4. Per-channel permission overwrites (V1) adicionam `channel_overwrites`; a policy de
   `view_channel` passa a consultar a tabela.
5. 2FA e dispositivos (V1) entram em `auth` com policies próprias.
6. Qual o limite de conexões por pool (`drocsid_app`) no single-node?
