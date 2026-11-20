# 02 — Stack

> **Status:** rascunho para revisão · **Última atualização:** 2026-11-19
> **Regra:** toda escolha aqui responde "por que não a alternativa óbvia?".
> Versões verificadas no crates.io em 2026-11-19.

---

## 1. Princípios

1. **Rust no backend inteiro.** Um runtime, um toolchain, um modelo de erros.
2. **Nada de async no caminho de mídia.** O `str0m` é *sans-IO* e síncrono; o worker é um loop
   determinístico com socket não bloqueante. Async fica na borda (HTTP/WS).
3. **Sem locks no hot path.** Sala pertence a um worker; estado é `&mut`.
4. **Dependência mínima e pinada.** Especialmente `str0m` (0.x).
5. **Biblioteca chata > biblioteca nova.** Preferir o que já roda em produção por anos.

---

## 2. Workspace

```toml
# Cargo.toml (resumo)
[workspace]
resolver = "3"
members = [
  "crates/drocsid-domain",
  "crates/drocsid-config",
  "crates/drocsid-store",
  "crates/drocsid-cache",
  "crates/drocsid-auth",
  "crates/drocsid-obs",
  "crates/drocsid-rtc",
  "crates/drocsid-sfu",
  "crates/drocsid-signaling",
  "crates/drocsid-api",
  "crates/drocsid-testkit",
  "apps/drocsid-server",
]

[workspace.package]
edition = "2024"
rust-version = "1.85"   # mínimo da edition 2024; subir para o stable do início do projeto
license = "AGPL-3.0-or-later"

[workspace.lints.rust]
unsafe_code = "forbid"
unused_must_use = "deny"

[workspace.lints.clippy]
pedantic = { level = "warn", priority = -1 }
unwrap_used = "deny"        # exceto em testes e no crate de captura
```

### Fronteiras

| Crate | Responsabilidade | Depende de |
|---|---|---|
| `drocsid-domain` | entidades, IDs, erros, traits de repositório | nada de I/O |
| `drocsid-config` | config tipada + validação | `figment` |
| `drocsid-store` | Postgres (sqlx), migrações | domain |
| `drocsid-cache` | Redis: presença, afinidade, tickets, rate limit | domain |
| `drocsid-auth` | JWT Ed25519, claims, revogação | domain |
| `drocsid-obs` | tracing, métricas, QoE | domain |
| `drocsid-rtc` | **adaptador fino** do `str0m` + harness de teste | str0m |
| `drocsid-sfu` | salas, forwarding, camadas, keyframes | domain, rtc, obs |
| `drocsid-signaling` | sessão WS, ofertas, ICE | domain, sfu (via canal), auth |
| `drocsid-api` | REST, OpenAPI, tokens, ICE config | domain, store, cache, auth |
| `drocsid-testkit` | fakes, fixtures SDP, loadgen | tudo (dev) |
| `apps/drocsid-server` | composição e `main` | todos |

`unsafe_code = "forbid"` no workspace; o crate de captura nativa (fase 3) terá `allow(unsafe_code)`
com justificativa por bloco.

---

## 3. Backend

| Camada | Crate | Versão | Por quê |
|---|---|---|---|
| HTTP | **axum** | 0.8.9 | Torre de composição, hyper 1.x, extratores simples, WS nativo |
| Runtime | **tokio** | 1.54.1 | padrão de fato; `current_thread` por worker se necessário |
| Middleware | **tower-http** | 0.7.1 | CORS, trace, timeout, compressão, request-id |
| DB | **sqlx** | 0.9.1 | queries checadas em compile-time, sem ORM, pool async |
| Cache | **redis** | 1.8.2 | cliente async maduro, suporte a scripts |
| OpenAPI | **utoipa** | 6.0.0 | schema derivado do código + Swagger UI |
| JWT | **jsonwebtoken** | 12.0.0 | EdDSA/Ed25519, validação de claims |
| Hash | **argon2** | 0.6.0 | senha de sala / contas (Argon2id) |
| Config | **figment** | 0.10.19 | TOML + env, tipado, sem `unwrap` espalhado |
| Erros | **thiserror** | 2.0.21 | erros de domínio tipados |
| Logs/traces | **tracing** | 0.1.44 | spans estruturados, integração OTel |
| OTel | **opentelemetry** | 0.33.1 | OTLP para traces/métricas |
| HTTP client | **reqwest** | 0.13.5 | webhooks, OIDC, egress |
| IDs | **uuid** | 1.29.3 | v7 (ordenável por tempo) |
| Mídia | **str0m** | **0.25.0** | SFU sans-IO, frame + RTP mode, simulcast, NACK, TWCC |
| SDP | **sdp** | 0.17.3 | validação/parse independente do `str0m` |
| Socket | **socket2** | latest | `SO_REUSEPORT`, buffers, non-blocking |
| Readiness | **mio** | latest | loop do worker + `Waker` para comandos |
| NIC | **if-addrs** | latest | enumeração de candidatos (o `str0m` não faz) |
| TLS cert | **rcgen** | latest | certificado DTLS do SFU gerado no boot |
| Métricas | **metrics** + `metrics-exporter-prometheus` | latest | contadores/histogramas baratos |

### 3.1 Por que `str0m` (e não `webrtc-rs`, Pion, mediasoup, LiveKit)

| Critério | `str0m` 0.25 | `webrtc-rs` 0.21 | Pion (Go) | mediasoup (C++/Node) | LiveKit (Go) |
|---|---|---|---|---|---|
| Linguagem | Rust | Rust | Go | C++/TS | Go |
| Modelo | sans-IO, sync, `&mut` | async, callbacks | async | worker C++ | servidor completo |
| Foco | **SFU server** | peer connection genérica | peer connection | SFU produção | produto completo |
| Simulcast | sim | sim | sim | sim | sim |
| RTP mode p/ SFU | **sim** (`StreamTx`) | parcial | sim | sim | sim |
| Jitter buffer | não | sim | sim | sim | sim |
| Controle de alocação | total | médio | médio | baixo | baixo |
| Maturidade de SFU | alta (Lookback) | média | alta | altíssima | altíssima |
| Curva | média (invariante de mutação) | baixa | baixa | alta | baixa |

**Decisão:** `str0m` porque o caso de uso **é** SFU (é o caso para o qual a lib foi feita), o modelo
sans-IO casa com o worker sem async e o RTP mode dá o controle que vamos precisar na fase de escala.
`webrtc-rs` foi preterido pelo histórico de manutenção e por não ter foco em SFU. LiveKit/mediasoup
seriam atalhos, mas foram descartados por D2 (controle e stack única).

**Custo aceito:** `str0m` não tem jitter buffer (não precisamos como SFU), não tem TURN client
(usamos coturn) e não enumera NICs (usamos `if-addrs`). É 0.x: **pin exato + adaptador**.

Backend de cripto do `str0m`: padrão `aws-lc-rs` (rápido, mantido). Não usar `openssl` (DTLS 1.2 only).

### 3.2 Por que axum

- `tower`/`tower-http` cobrem CORS, trace, timeout, body limit sem código próprio.
- WebSocket de primeira classe (`axum::extract::ws`), que é o coração da sinalização.
- Tipagem forte de extratores e erros (`IntoResponse`).
- `utoipa` integra bem.

`actix-web` é excelente, mas traz runtime próprio e ecossistema separado; não há ganho que pague
a divergência em um projeto que já tem dois runtimes (tokio na borda, loop sync na mídia).

---

## 4. Cliente (definido aqui, implementado depois)

| Camada | Escolha | Versão | Nota |
|---|---|---|---|
| Shell | **Tauri 2** | 2.12.7 | binário pequeno, core Rust, updater/assinatura |
| Webview | **WebView2** (Windows) | — | Chromium: WebRTC, WebCodecs, Insertable Streams |
| UI | **TypeScript + Vite + Svelte 5** | — | leve; trocar por React não muda a arquitetura |
| WebRTC (MVP) | API nativa do WebView2 | — | `RTCPeerConnection`, `getDisplayMedia` |
| Estado | stores do framework + `zod` nos schemas WS | — | validação das mensagens do contrato |
| Empacotamento | Tauri bundler (MSI/NSIS) | — | assinatura de código obrigatória no Windows |

**Ordem de plataformas:** Windows (MVP) → **mobile** (Android, depois iOS) → Linux → macOS.
Tauri 2 compila para mobile, mas a **mídia não**: WebView móvel não expõe `getDisplayMedia`.
No mobile, UI em Tauri + captura/encode/transporte nativos (ver §5.3).

**Por que Tauri e não 100% Rust (iced/egui):** UI de vídeo + chat + settings em Rust puro custa
semanas a mais e não agrega no diferencial (que é o pipeline de mídia). O core Rust continua
disponível para captura/encode nativos na fase 3.

**Risco conhecido:** `getDisplayMedia` no WebView2 depende de permissão do host
(`CoreWebView2.PermissionRequested` / `ScreenCaptureStarting`). Isso é o **spike S1**; se não
funcionar de forma aceitável, a captura passa a ser nativa desde o início (ver §5).

### 4.1 Evolução do cliente

| Marco | Plataforma | Captura | Transporte | Qualidade |
|---|---|---|---|---|
| M4 | Windows | `getDisplayMedia` no WebView2 (WGC por baixo) | WebRTC do WebView2 | 1080p60 |
| Q2 | Windows | `scap`/WGC + encode HW, frames via Insertable Streams | WebView2 ou `str0m` | 1440p60 |
| M5 | Android | MediaProjection + MediaCodec | `org.webrtc` (JNI) ou `str0m` | 1080p60 |
| M5 | iOS | ReplayKit Broadcast Extension | `WebRTC.framework` ou `str0m` | 1080p60 |
| M6 | Linux | PipeWire/portal + VA-API | `str0m` cliente | 1440p60 |
| M7 | macOS | ScreenCaptureKit + VideoToolbox | `str0m` cliente | 1440p60/4K |

O caminho nativo (M6–M7) é o que resolve Linux (WebKitGTK tem WebRTC limitado) e permite paridade
real entre SOs. Mobile (M5) já nasce nativo porque WebView móvel não expõe captura de tela.
O backend não muda: o contrato WS/SDP é o mesmo em todas as plataformas.

---

## 5. Captura e encode

### 5.1 Quem captura o quê

| Fase | Captura | Encode | Transporte | Código nosso de captura |
|---|---|---|---|---|
| **MVP (Windows)** | `getDisplayMedia` no WebView2 → **WGC** por baixo | encoder de HW do Chromium (NVENC/QSV/AMF) | WebRTC do WebView2 | **zero** |
| 2 | `scap`/WGC em Rust → frames | GStreamer (`nvh264enc`) | WebRTC do WebView2 ou `str0m` | pipeline de captura + encode |
| 3 | WGC / PipeWire / ScreenCaptureKit | GStreamer | `str0m` cliente | pipeline completo multiplataforma |

**Resposta curta: não escrevemos um capturador do zero em nenhuma fase.** Escrevemos a
**orquestração** em cima de APIs do SO (escolher fonte, permissão, ciclo de vida, áudio do jogo,
presets). No MVP nem isso: o WebView2 já entrega um `MediaStreamTrack` pronto.

O que **não** usamos: RTMP. RTMP adiciona 2–10 s de latência e exige transcodificação — é para
publicar em plataforma de streaming, não para chamada. O caminho interativo é WebRTC ponta a ponta.

```mermaid
flowchart LR
    A["Jogo / desktop"] --> B["WGC / DXGI<br/>textura D3D11 na GPU"]
    B --> C["Encoder HW<br/>NVENC / QSV / AMF"]
    C --> D["RTP + SRTP<br/>(WebRTC)"]
    D --> E["SFU str0m<br/>encaminha sem decodificar"]
    E --> F["Espectador<br/>decode por HW"]
```

### 5.2 O que é um "capturador" de verdade

Um capturador próprio é um conjunto de problemas, não uma função de screenshot:

| Problema | Como se resolve |
|---|---|
| Enumerar monitores e janelas | `GraphicsCaptureItem` / `EnumWindows` / portal PipeWire |
| Permissão e consentimento | picker do SO; no WebView2, evento do host |
| Adquirir frame **na GPU** | textura D3D11 do WGC (nunca `ReadPixels` para CPU) |
| Cursor | `IsCursorCaptureEnabled` (WGC já desenha o cursor) |
| HDR → SDR | WGC entrega FP16; tone map para SDR no MVP |
| Conteúdo protegido (DRM) | preto por design; não tem contorno |
| Fullscreen exclusivo | WGC pode falhar → fallback DXGI Desktop Duplication |
| Pacing de 60 fps | alinhar ao `Present`/`DwmFlush`, não a `sleep(16ms)` |
| Device loss / troca de monitor / resolução | recriar sessão de captura sem derrubar o track |
| Áudio do jogo | **WASAPI loopback** do endpoint de saída, separado do mic |

**Por que não capturar em CPU:** 1080p60 em BGRA é `1920 × 1080 × 4 × 60 ≈ 500 MB/s`. Copiar
isso para a CPU e voltar mata a máquina. O frame tem que nascer e morrer na GPU.

### 5.3 Pipeline nativo por SO (fase 2–3)

| Etapa | Windows | Linux | macOS |
|---|---|---|---|
| Captura | **WGC** (`windows` crate) / DXGI Desktop Duplication p/ fullscreen exclusivo | PipeWire + portal (`ashpd`, `pipewire-rs`) | ScreenCaptureKit (`objc2-*`) |
| Abstração | `scap` 0.0.8 (pre-1.0 → **envolver em trait**) | idem | idem |
| Encode HW | NVENC / QSV / AMF via **GStreamer** | VA-API (`vah264enc`) | VideoToolbox (`vtenc_h264`) |
| Encode SW fallback | `openh264` 0.9.10 | idem | idem |
| Áudio do jogo | WASAPI loopback (`wasapi`) | PipeWire monitor | ScreenCaptureKit audio |
| Mic | `cpal` | `cpal` | `cpal` |
| Processamento | `webrtc-audio-processing` 2.1 (AEC/NS/AGC) + `nnnoiseless` 0.5 | idem | idem |
| Mux/RTP | `str0m` (frame mode) | idem | idem |

**Mobile (M5) — caminho nativo obrigatório:**

| Etapa | Android | iOS |
|---|---|---|
| Captura | `MediaProjection` (consentimento por sessão + foreground service) | `ReplayKit` (`RPScreenRecorder` / Broadcast Upload Extension) |
| Encode | `MediaCodec` (H.264 HW) | VideoToolbox |
| Áudio do jogo | `AudioPlaybackCapture` (Android 10+) | só via Broadcast Extension |
| Transporte | `org.webrtc` via JNI ou `str0m` | `WebRTC.framework` ou `str0m` |
| UI | Tauri 2 mobile (webview) | Tauri 2 mobile (webview) |

No mobile, o webview serve só de UI. Captura, encode e WebRTC rodam em código nativo; o contrato
WS/SDP com o backend é idêntico ao do desktop.

**Por que GStreamer e não FFmpeg puro:** um pipeline (`d3d11screencapturesrc → nvh264enc → appsink`)
já resolve captura zero-copy, encoder de hardware e negotiation em todas as plataformas, com
`gstreamer-rs` 0.25.4. FFmpeg (`ffmpeg-next` 9.1.0) fica como plano B e para ferramentas offline.
Bindings diretos de NVENC/AMF são a última opção (manutenção alta).

**Zero-copy:** textura D3D11 → encoder sem passar pela CPU. É o que permite 1440p60/4K60 com
poucos % de GPU. No MVP (webview) isso é feito pelo Chromium; na fase 3 passa a ser nosso.

**Áudio de jogo:** capturar o loopback do dispositivo de saída (WASAPI) e **não** o microfone;
são tracks separados (volume independente no espectador). AEC/NS só no microfone — aplicar
supressão de eco no áudio do jogo destrói a música e os graves.

### 5.4 Parâmetros de encode (jogo, baixa latência)

| Parâmetro | Valor | Por quê |
|---|---|---|
| Codec | H.264 High | compatibilidade + encoder em todo HW |
| Rate control | **CBR** | previsível para o BWE do SFU |
| Bitrate 1080p60 | 4–6 Mbps (8 em jogo rápido) | texto legível sem estourar egress |
| B-frames | **0** | latência |
| Lookahead | **off** | latência |
| GOP | 60–120 frames | PLI sob demanda manda mais que GOP curto |
| Tune | `screen` / `content` | preserva texto e bordas |
| Preset NVENC | P1/P2 (low latency) | menos fila, mais throughput |
| Keyframe | **on PLI** | quem entra na sala precisa de keyframe imediato |
| Perfil de cor | SDR no MVP | HDR no WebRTC ainda é nicho |

No MVP esses parâmetros são os do Chromium e não são todos controláveis — motivo pelo qual a
fase 2 existe. O que controlamos já no MVP: resolução enviada, nº de camadas, bitrate máximo via
SDP (`b=AS`/`maxBitrate`) e pausa de track.

### 5.5 O que costuma quebrar (e o teste de aceite)

- **Tela preta em jogo fullscreen exclusivo** → fallback DXGI; testar com 3 jogos.
- **Stutter a 60 fps** → pacing errado; medir `frame_age_ms` e descartar frame atrasado.
- **Texto borrado** → bitrate baixo ou tune errado; comparar 4 vs 6 Mbps em 1080p.
- **Áudio dessincronizado** → dois tracks independentes; compensar com `abs-capture-time`.
- **Device loss** (driver/GPU reset, troca de monitor) → recriar captura e `replaceTrack` sem renegociar.
- **Border amarelo do WGC** → no Windows 11 pode ser desligado com consentimento; no 10, é parte do SO.

---

## 6. Alternativas descartadas

| Escolha | Alternativa | Por que não |
|---|---|---|
| `str0m` | `webrtc-rs` | manutenção, foco em peer connection, sem RTP mode maduro p/ SFU |
| SFU próprio | LiveKit | D2: controle do pipeline e stack única; LiveKit é Go e vira dependência de produto |
| SFU próprio | mediasoup | C++/Node no meio de um backend Rust; operação mais complexa |
| `axum` | `actix-web` | runtime duplicado, ecossistema separado |
| `sqlx` | Diesel/SeaORM | async + queries checadas sem DSL/ORM |
| JSON no WS | protobuf/MessagePack | MVP: debug e compatibilidade; protobuf só no trunk SFU↔SFU |
| Tauri | Electron | 100+ MB, Chromium próprio, mas IPC pesado; Tauri usa WebView2 do SO |
| Tauri | iced/egui | UI de vídeo/chat em Rust puro custa semanas sem diferencial |
| GStreamer | FFmpeg CLI | subprocesso, sem controle de frame/zero-copy |
| JWT próprio | Keycloak/Auth0 | MVP sem multi-tenant; OIDC entra como provedor depois |
| coturn | TURN gerenciado | custo por GB no fallback; coturn no dedicado é barato |
| Docker no SFU | Kubernetes | UDP + hostNetwork + CPU pinning: bare metal ganha |

---

## 7. Qualidade e toolchain

```toml
# rust-toolchain.toml
[toolchain]
channel = "stable"
components = ["rustfmt", "clippy", "rust-src"]
profile = "minimal"
```

| Item | Ferramenta |
|---|---|
| Testes | `cargo-nextest` 0.9.152 |
| Snapshot | `insta` (SDP, mensagens WS, OpenAPI) |
| Property-based | `proptest` (parse de SDP, tokens, IDs) |
| Bench | `criterion` (forward loop, seleção de camada, PT match) |
| Simulação de rede | `str0m-netem` 0.5 (dev) — perda, jitter, reorder |
| HTTP fake | `wiremock` |
| Infra de teste | `docker-compose` (Postgres, Redis, MinIO, coturn) |
| Licenças/segurança | `cargo-deny`, `cargo-audit` |
| Cobertura | `cargo-llvm-cov` (informativo, sem gate no MVP) |
| Lint | `clippy -- -D warnings`; `rustfmt` em CI |
| Migrações | `sqlx-cli` 0.9.1 (`sqlx migrate`) |

### Portões de CI (PR)

1. `cargo fmt --check`
2. `cargo clippy --workspace --all-targets -- -D warnings`
3. `cargo nextest run --workspace`
4. `cargo deny check` (licenças, advisories, duplicatas)
5. `cargo sqlx prepare --check` (queries offline)
6. `cargo build --release` + imagem Docker
7. (a partir da fase 2) build Windows do cliente Tauri

### Convenções de código

- Erros de domínio em `thiserror`; `anyhow` só no binário.
- Nenhum `unwrap`/`expect` fora de testes e de invariantes documentadas.
- `#[instrument(skip_all, fields(room_id, participant_id))]` nas fronteiras.
- IDs: `Uuid` v7; `ParticipantId`/`TrackId` newtypes.
- Tempo: `std::time::Instant` no hot path; `time`/`chrono` na borda.
- Nada de `Clone` em structs grandes por conveniência; `Arc` explícito.

---

## 8. Observabilidade

| Sinal | Stack |
|---|---|
| Logs | `tracing` + `tracing-subscriber` (JSON em prod, pretty em dev) |
| Traces | `tracing-opentelemetry` → OTLP → Tempo/Jaeger |
| Métricas | `metrics` → `metrics-exporter-prometheus` → Prometheus → Grafana |
| Alertas | Alertmanager (SLOs do `01-arquitetura.md` §15) |
| Perfil | `pprof` (feature opcional) para o worker de mídia |

QoE por assinante é **calculado no backend** (RTT, perda, jitter, freezes, trocas de camada) e
enviado ao cliente em `qoe` a cada 5 s — o cliente só exibe; a fonte da verdade é o servidor.

---

## 9. Configuração e segredos

```toml
# config/default.toml (sem segredos)
[server]
bind = "0.0.0.0:8080"
public_url = "https://api.example.com"

[sfu]
media_bind = "0.0.0.0:7881"
public_ip = "203.0.113.10"
workers = 0                 # 0 = núcleos disponíveis
max_rooms_per_worker = 64

[limits]
max_participants = 50
max_publishers = 8
sdp_max_bytes = 65536
ws_msgs_per_sec = 30
```

- Override por env: `DROCSID__SFU__PUBLIC_IP=...` (figment).
- Segredos: `JWT_PRIVATE_KEY`, `DATABASE_URL`, `REDIS_URL`, `TURN_SECRET` via env/systemd credentials.
- Config é validada no boot: se `public_ip` for loopback em produção, **aborta**.
- Hot reload só de limites (via `arc-swap`), nunca de socket/IP.

---

## 10. Build e deploy

| Artefato | Como |
|---|---|
| Servidor | Docker multi-stage (`rust:1.x` → `debian:bookworm-slim`), binário estático possível com `rust-crypto` |
| SFU bare metal | binário + `systemd` unit com `LimitNOFILE`, `CPUAffinity`, `AmbientCapabilities=CAP_NET_BIND_SERVICE` |
| Cliente | Tauri bundler → MSI/NSIS assinado |
| Migrações | `sqlx migrate run` no deploy (job separado) |

Exemplo de tuning do host do SFU:

```ini
# /etc/systemd/system/drocsid-sfu.service (resumo)
[Service]
EnvironmentFile=/etc/drocsid/sfu.env
ExecStart=/usr/local/bin/drocsid-server sfu
LimitNOFILE=1048576
Restart=always
RestartSec=1
# sysctl: net.core.rmem_max=26214400, net.core.wmem_max=26214400
#         net.ipv4.udp_mem, somaxconn; irqbalance/CPU pinning nas NICs
```

### Perfil single-node (EC2 / hobby, ≤ 10 pessoas)

| Componente | Como |
|---|---|
| API + sinalização + SFU | binário `drocsid-server` |
| Postgres + Redis | containers com volume local (ou pacotes do SO) |
| coturn | host network, `external-ip=<privado>/<EIP>` |
| TLS | Caddy + Let's Encrypt (precisa de domínio) |

Regras que evitam horas de debug:

- **`network_mode: host`** no SFU e no coturn (bridge/NAT quebra candidato ICE e source IP).
- `sfu.public_ip` = **Elastic IP** (EC2 faz NAT 1:1; IP privado não é roteável).
- Security group: `80, 443/tcp`, `7881/udp`, `3478/udp+tcp`, `5349/tcp`, `49152–65535/udp`.
- `sysctl` de buffers UDP; CPU credits **unlimited** se a instância for burstable.
- Budget alarm de egress. Detalhes e contas em `01-arquitetura.md` §19.

---

## 11. Benchmarks obrigatórios (viram número de capacidade)

| ID | O que mede | Critério de sucesso |
|---|---|---|
| B1 | CPU por Mbps em frame mode (1 pub → 10 subs) | ≥ 500 Mbps/núcleo (hipótese) |
| B2 | Custo de 1 assinante extra | ≤ 3% de CPU a 2 Mbps |
| B3 | Frame mode vs RTP mode | decidir D7 com dados |
| B4 | Latência interna do SFU (in → out) | p95 ≤ 8 ms |
| B5 | Tempestade de PLI (30 joins simultâneos) | 1 keyframe por rid, sem pico > 2× |
| B6 | Troca de camada | ≤ 300 ms até o primeiro frame da nova camada |
| B7 | Memória por sessão | ≤ 2 MB por assinante (sem gravação) |

Loadgen: `drocsid-testkit` com clientes sintéticos `str0m` que publicam fixtures de H.264
(keyframe + deltas 1080p60) e assinam N streams, reportando QoE. Sem isso não há como validar
RNF-01/03/05/06.

---

## 12. O que **não** vamos usar (e por quê)

- **WebSocket para mídia** — TCP, head-of-line blocking, sem jitter buffer/FEC.
- **MCU/transcodificação** — CPU cara e latência; só gravação/layout no futuro.
- **Redis pub/sub no caminho de mídia** — latência e ponto único; só controle.
- **Kubernetes para o SFU** — UDP, hostNetwork, pinning: bare metal é melhor e mais barato.
- **ORM** — sqlx cobre sem esconder SQL.
- **`anyhow` no domínio** — perde tipagem de erro.
- **`openssl` no `str0m`** — DTLS 1.2 apenas; `aws-lc-rs` é o padrão.
- **Gravação no MVP** — dobra o custo e adiciona um pipeline inteiro de mux/upload.
