# Decisões (ADR log)

> Append-only. Uma decisão por seção, com contexto, escolha e consequência.
> Status: **aceita**, **proposta** (falta spike/aprovação) ou **revogada**.
> Alternativas detalhadas: histórico do git (PRs).

## Princípios técnicos

1. **Mídia em WebRTC/UDP**; WebSocket só controle.
2. **SFU próprio em Rust** (`str0m`), sem MCU e sem transcodificação.
3. **Nada de async nem lock no caminho de mídia**: sala pertence a um worker.
4. **Contrato code-first**: tipos Rust → `contracts/`; PR aprovado pelos dois devs.
5. **Postgres é a verdade**, Redis é efêmero, S3 guarda anexos.
6. **Nenhum frame de mídia** em WebSocket, Redis, Postgres ou IPC do Tauri.
7. **Permissão no servidor**; o cliente só esconde a ação.
8. IDs **UUIDv7** na aplicação; protocolo em **snake_case**.
9. **Egress é o custo nº 1**: simulcast, pausa de track, mídia em dedicado.
10. **Sem injeção/hook** em processo de jogo; só APIs oficiais de captura.

---

## ADR-001 — Tauri no desktop, React Native no mobile

**Status:** aceita · **Contexto:** WebRTC nas WebViews é desigual; mobile precisa de chamada nativa.
**Decisão:** desktop Tauri 2 + React/TS (DOM); mobile React Native + TS; núcleo TS em `packages/core`.
**Consequência:** componentes visuais não são compartilhados; domínio, casos de uso e tipos são.

## ADR-002 — Ordem de plataformas

**Status:** aceita · **Decisão:** Windows → mobile (Android, depois iOS) → Linux → macOS.
**Consequência:** Linux exige motor nativo completo (WebKitGTK não tem WebRTC).

## ADR-003 — Motor de mídia híbrido

**Status:** aceita · **Decisão:** porta `MediaEngine`; WebView primeiro, nativo (Rust + `str0m` +
GStreamer) depois; mobile usa WebRTC do RN.
**Consequência:** frames nunca passam pela IPC do Tauri (~190 MB/s a 1080p60).

## ADR-004 — Comunidade desde o MVP

**Status:** aceita · **Decisão:** comunidades, canais, DMs, amigos e chat persistente no MVP;
transmissão é a prioridade de entrega (M1–M2 antes de M3).
**Consequência:** escopo do backend cresce; comunidade entra em M3, antes do beta M4.

## ADR-005 — Contrato code-first

**Status:** aceita · **Decisão:** DTOs em `raskol-protocol`; `utoipa` (OpenAPI), `schemars`
(JSON Schema) e `ts-rs` (TS) geram `contracts/`, commitado.
**Consequência:** mudança de contrato começa no Rust e exige aprovação dos dois devs.

## ADR-006 — Gateway da conta + WS de sala

**Status:** aceita · **Contexto:** DMs, presença e notificações não pertencem a uma sala.
**Decisão:** duas conexões com o mesmo envelope; chat pelo gateway (`chat.send` com `nonce`),
persistido por conversa; sala só mídia. Auth por `Authorization` no core Rust; **sem ticket**.
**Consequência:** crate `raskol-gateway`; retomada por `session.ready` + REST (`?after=`), sem replay.

## ADR-007 — Vários participantes por usuário

**Status:** aceita · **Decisão:** um usuário pode ter N sessões de mídia (ex.: voz na WebView e
tela no processo nativo); `participant_id` é por sessão.
**Consequência:** `room_members` é por usuário; estado de mídia não vai ao Postgres.

## ADR-008 — WebRTC para mídia

**Status:** aceita · **Decisão:** SRTP sobre UDP; WS apenas sinalização/presença/chat.
**Consequência:** sem mídia em TCP; TURN só como fallback.

## ADR-009 — SFU próprio em Rust

**Status:** aceita · **Decisão:** `str0m`, sem MCU, sem transcodificação, 1 nó por sala no MVP.
**Consequência:** `str0m` é 0.x → pin exato + adaptador `raskol-rtc`.

## ADR-010 — RTP mode no MVP

**Status:** aceita (spike S1, `specs/002-media-core/spikes/S1.md`) · **Decisão:** **RTP mode**;
frame mode fica atrás da porta `MediaEngine` como experimento, não como default.
**Consequência:** forward sem copiar payload (`Arc<[u8]>`); 20 assinantes custam ~0,014% de um
núcleo, contra ~40 núcleos do frame mode (decode + encode software por assinante).

## ADR-011 — Cliente sempre ofertante, dois PCs

**Status:** proposta (spike S2) · **Decisão:** `pc-pub` e `pc-sub`; servidor nunca oferta.
**Consequência:** sem glare; assinatura nova exige renegociação agrupada em 150–300 ms.

## ADR-012 — Simulcast de 3 camadas

**Status:** proposta (spike S2) · **Decisão:** `h`/`m`/`l` desde o MVP.
**Consequência:** 40–60% menos egress; keyframe por camada e dedupe de PLI.

## ADR-013 — Codecs

**Status:** proposta (spike S1/S2) · **Decisão:** H.264 `packetization-mode=1`, VP8 fallback, AV1
depois; áudio Opus 48 kHz; mic com DTX, jogo estéreo sem DTX.
**Consequência:** sem transcodificação, o assinante precisa decodificar o codec do publicador.

## ADR-014 — Limite de 8 áudios por cliente

**Status:** aceita · **Decisão:** no máximo 8 streams de áudio decodificados.
**Consequência:** em salas grandes, priorizar quem fala; mix no SFU é futuro.

## ADR-015 — Áudio do jogo por loopback da saída

**Status:** aceita, com risco · **Decisão:** WASAPI loopback / PipeWire monitor / ScreenCaptureKit.
**Consequência:** risco de capturar a própria call; mitigar com loopback por processo.

## ADR-016 — Motor nativo do cliente

**Status:** aceita · **Decisão:** `str0m` cliente + GStreamer + `scap`/WGC/PipeWire/ScreenCaptureKit.
**Consequência:** captura e encode nativos só a partir de M5; antes, WebView.

## ADR-017 — Erros `problem+json`

**Status:** aceita · **Decisão:** `type`, `title`, `status`, `detail`, `trace_id`, `code`,
`retry_after_ms`; WS usa o mesmo `code`.
**Consequência:** cliente trata por `code`, nunca por texto.

## ADR-018 — `snake_case` no protocolo

**Status:** aceita · **Decisão:** campos REST/WS em `snake_case`.
**Consequência:** o TS gerado mantém os nomes; sem camada de conversão.

## ADR-019 — Egress é a métrica nº 1

**Status:** aceita · **Decisão:** mídia em servidor dedicado; controle em cloud.
**Consequência:** simulcast, pausa de track e 4K opt-in.

## ADR-020 — Licença AGPL-3.0-or-later

**Status:** aceita · **Decisão:** licença do projeto.
**Consequência:** contribuições e forks seguem a mesma licença.

## ADR-021 — Sem injeção/hook em jogos

**Status:** aceita · **Decisão:** só APIs oficiais de captura e enumeração de processos.
**Consequência:** sem overlay in-game; anti-cheat não é acionado.

## ADR-022 — RLS em todas as tabelas de produto

**Status:** aceita · **Contexto:** IDOR e autorização esquecida no backend.
**Decisão:** `ENABLE` + `FORCE ROW LEVEL SECURITY` em toda tabela; contexto `app.user_id` por
transação (`set_config` local); funções auxiliares `SECURITY DEFINER`; `raskol_worker` com
`BYPASSRLS` só fora do request path.
**Consequência:** toda query de usuário precisa de transação com contexto; RLS complementa, não
substitui, a autorização de negócio.

## ADR-023 — SeaORM no código, SQL só em migração/RLS

**Status:** aceita · **Contexto:** produtividade e menos SQL espalhado; RLS exige `set_config`.
**Decisão:** **SeaORM 2.x** para CRUD/relacionamentos e **SeaORM Migrator** para o schema em Rust
(tabelas, colunas, índices, FKs, enums). SQL puro só no arquivo único de bootstrap/RLS embutido na
migração e no `raskol-store::session` (set_config).
**Consequência:** schema é código Rust; RLS/grants/funções são DDL explícito em um arquivo revisado
(o SeaQuery não tem builder de policy). DSL interno de policy foi descartado. `sqlx` é o driver;
`sea-orm-migration-gen` é experimental.

## ADR-024 — WebSocket no core Rust, sem ticket

**Status:** aceita · **Contexto:** o WebSocket do navegador não aceita `Authorization`; o Tauri tem
core Rust.
**Decisão:** REST e os dois WS rodam no core Rust (`reqwest`/`tokio-tungstenite`) com header. O
WebView nunca vê token. Ticket de WS foi **descartado**.
**Consequência:** sem `ticket:{id}` no Redis nem `session.auth`; SDP/ICE e eventos vão por IPC.
Cliente web futuro (fora do MVP) precisará de outra estratégia.

## ADR-025 — Tokens

**Status:** aceita · **Decisão:** access JWT Ed25519 (10 min, `aud=api`), refresh opaco rotativo,
room JWT (10 min, `aud=sfu`, `room`, `participant_id`, `grants`). Revogação por `jti` no Redis.
**Consequência:** SFU valida offline; WS não cai na expiração do access; kick usa `session.revoke`.

## ADR-026 — Ferramentas do contrato

**Status:** aceita · **Decisão:** `utoipa` (OpenAPI), `schemars` (JSON Schema) e `ts-rs` (TS) geram
`contracts/` a partir de `raskol-protocol`.
**Consequência:** CI compara gerado vs commitado; PR de contrato exige dois devs.

## ADR-027 — Monorepo

**Status:** aceita · **Decisão:** backend, cliente e packages TS no mesmo repositório, com workspaces
separados (Cargo/pnpm).
**Consequência:** mudança de contrato quebra os dois lados no mesmo PR.

## ADR-028 — Bootstrap SQL

**Status:** aceita · **Decisão:** schemas, extensões, roles e grants vivem em
`crates/raskol-migration/src/sql/0001_bootstrap.sql`, embutido na migração SeaORM.
**Consequência:** o SeaQuery não tem builder para isso; o restante do schema é Rust.

## ADR-029 — Retenção de auditoria

**Status:** aceita · **Decisão:** `audit.audit_events` fica **1 ano**, append-only; particionar por
mês quando passar de ~10 GB.
**Consequência:** purge anual via worker; sem FK para sobreviver à exclusão de usuário.

## ADR-030 — Senha de sala

**Status:** aceita · **Decisão:** Argon2id verificado na aplicação; `raskol_app` lê
`password_hash`, que nunca volta na API.
**Consequência:** sem função definer para verificação; o risco fica no backend confiável.

## ADR-031 — Login próprio com verificação de e-mail; social depois

**Status:** aceita · **Contexto:** reduzir dependência externa no MVP.
**Decisão:** e-mail + senha com verificação e reset no MVP; guest só para sala por link; Steam/Google/
Discord ficam para fase posterior.
**Consequência:** `identities` já aceita provedores externos, mas o MVP usa só `password` e `guest`.
A ordem dos provedores sociais fica aberta.

## ADR-032 — Transporte de mídia

**Status:** aceita · **Decisão:** uma porta `7881/udp` por worker com `SO_REUSEPORT` e demux por
endereço/ufrag; simulcast `h` 1080p60 ~5 Mbps, `m` 720p30 ~2 Mbps, `l` 540p30 ~0,8 Mbps; Opus 48 kHz,
jogo 64k stereo, mic 32k mono, FEC on, DTX só no mic.
**Consequência:** um range de portas a menos no firewall; ajustar bitrates com o benchmark S3.

## ADR-033 — Capacidade e região do MVP

**Status:** aceita · **Decisão:** SFU em **us-east-2**, a região do host (ADR-040); **50 participantes** e
**8 publicando** por sala; 8 áudios decodificados por cliente; 8 câmeras (4 em `h`).
**Consequência:** revisar os números depois do M2; egress é o limitador real.

## ADR-034 — Defaults do contrato v1

**Status:** aceita · **Decisão:** eventos de comunidade **um por ação** (`guild.created`, etc.);
`session.ready` enxuto (sem membros/histórico); chamada em DM toca 30 s com `reason` explícito;
header no WS do RN a validar no M6 (fallback: token na primeira mensagem, só mobile); cliente web
fora do MVP.
**Consequência:** o contrato v1 está fechado; resta validação empírica de RN e S1–S3.

## ADR-035 — Imagem do S3 local

**Status:** aceita · **Contexto:** a MinIO encerrou a distribuição da edição comunitária em out/2025;
`minio/minio` e `minio/mc` saíram do Docker Hub (404), o Quay recusa pull anônimo (401) e o
`dl.min.io` responde `410 Gone`. O repositório comunitário foi arquivado em abr/2026.
**Decisão:** o ambiente local e o CI usam `bitnamilegacy/minio:2025.7.23-debian-12-r5` e
`bitnamilegacy/minio-client:2025.7.21-debian-12-r3`, que empacotam o MinIO 2025-07-23 (AGPLv3).
Tags pinadas; o bucket é criado por um container de init separado.
**Consequência:** a API S3 para a aplicação não muda. A imagem está congelada e sem patches;
reavaliar antes de produção entre ELS pago (`dhi.io/minio`), build do source ou alternativa
mantida (Garage/SeaweedFS). Nenhum código de aplicação depende do empacotamento.
**Substituída por:** ADR-037.

## ADR-036 — MFA opcional antes da fase de mídia

**Status:** aceita · **Contexto:** o login vai ser consumido por desktop, mobile e web; mudar o
shape de sucesso depois da mídia é caro. A 001 deixou 2FA para V1.
**Decisão:** MFA **opcional por usuário** com TOTP + recovery codes, segredo AES-256-GCM, desafio
no Redis e `LoginResponse` tagueado (`ok`/`mfa_required`). A `013-mfa` roda como M1.5, antes da 002.
**Consequência:** clientes precisam tratar `mfa_required`; contas sem fator continuam só com senha;
WebAuthn/passkeys ficam para a V2.

## ADR-037 — S3 local com SeaweedFS

**Status:** aceita · **Contexto:** a ADR-035 manteve a imagem Bitnami legacy do MinIO porque a
edição comunitária saiu do ar, mas ela está congelada e sem patches. É preciso um S3 local mantido e
de operação simples em single-node.
**Decisão:** o ambiente local e o CI usam **SeaweedFS 4.55** all-in-one (`server -s3`), com S3 em
`8333`, master em `9333`, volume em `8081` e filer em `8888`. O bucket é criado por um container de
init via `weed shell`; as credenciais de desenvolvimento ficam em `docker/seaweedfs/s3.json`.
**Consequência:** o S3 local volta a ter manutenção ativa e a API S3 para a aplicação continua a
mesma. Produção segue em S3 compatível (AWS S3). As credenciais do arquivo são apenas de
desenvolvimento. ADR-035 fica substituída.

---

## ADR-038 — Sem clipes de transmissão

**Status:** aceita · **Contexto:** a 006 previa clipes de 15–120 s como “V1 do diferencial” do game
streaming. Isso exige buffer circular de encode, armazenamento por usuário, retenção e moderação de
conteúdo derivado — custo que não se paga antes do marco de escala.
**Decisão:** a plataforma **não** oferece clipes nem gravação da transmissão de jogo. O S3 guarda
apenas avatar, banner, imagens e vídeos enviados pelo usuário como anexo de mensagem.
**Consequência:** `POST /v1/attachments` de clipes sai do contrato da 006, junto do buffer e do RNF
de memória. A gravação por sala da 012 (M9) não é afetada por esta ADR.

---

## ADR-039 — S3 de anexos em us-east-2

**Status:** aceita · **Contexto:** a ADR-033 fixa a mídia em `sa-east-1`, mas o S3 da 001/008
(avatar, banner, anexo) não é mídia em tempo real. A organização AWS aplica um SCP
(`p-evemx0po`) que nega `s3:CreateBucket` fora das regiões permitidas; a criação em
`sa-east-1` foi negada.
**Decisão:** o bucket de anexos (`raskol-attachments-426714791200`) fica em **us-east-2**,
mesma região da EC2. A credencial vem da role `raskol-server-s3` no instance profile, sem
chave estática, com permissão restrita a esse bucket.
**Consequência:** a AWS passa a ser a fonte da verdade para a região do S3. O servidor só
assina URLs; quem transfere o binário é o cliente, então a latência relevante é cliente ↔ S3.
A região da mídia em tempo real não é decidida por esta ADR.

---

## ADR-040 — Região única em us-east-2

**Status:** aceita · **Contexto:** a ADR-033 fixava a mídia em `sa-east-1` para cortar latência no
Brasil, mas o SCP da organização (`p-evemx0po`) nega ações fora das regiões permitidas: criação de
bucket e `ssm:GetParameter` em `sa-east-1` foram recusados explicitamente. O projeto opera com um
nó único, então API e mídia compartilham a máquina de qualquer forma.
**Decisão:** toda a plataforma — API, SFU/coturn, S3 e volumes — fica em **us-east-2**, a mesma
região do host. A região passa a seguir o que a AWS permite.
**Consequência:** o RTT até o Brasil é maior que o planejado. A ADR-033 é revisada apenas no trecho
de região; 50 participantes, 8 publicando e os demais números continuam. Se o SCP liberar
`sa-east-1` ou houver outra conta, a decisão volta à mesa antes do M2.

---

## ADR-041 — E-mail transacional por SMTP

**Status:** aceita · **Contexto:** verificação de e-mail e reset de senha precisam de entrega real;
a 001 prevê SES. O ambiente local não pode depender da AWS nem vazar mensagens para endereços reais.
**Decisão:** uma porta `Mailer` com um único adaptador SMTP (`lettre`, rustls). Em dev aponta para o
Mailpit do compose (`1025`/`8025`); em produção aponta para o endpoint SMTP do SES. Nenhuma
credencial no código: o `/etc/raskol/raskol.env` guarda a URL.
**Consequência:** o SES v2 pela API (que usaria a role da instância, sem senha SMTP) fica como
otimização futura; hoje o SES exige credencial SMTP dedicada. Trocar de provedor é trocar a URL.

---

## Pendentes

| ADR | Depende de |
|---|---|
| ADR-010 | spike S3 (frame vs RTP) |
| ADR-011 | spike S2 |
| ADR-012 | spike S2 |
| ADR-013 | spikes S1/S2 |
