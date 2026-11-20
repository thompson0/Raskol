# Drocsid — Arquitetura do Frontend

> **Status:** v1.0, validado com ajustes em 19/11/2026 (ver [Histórico](#histórico-de-revisões))
> **Escopo:** frontend (desktop e mobile) e contratos com o backend em Rust, desenvolvido em paralelo por outro integrante
> **Documentos relacionados:** `STACK.md` (próximo), `FEATURES.md` (depois)
> **Convenção:** decisões importantes vêm no formato *ADR* (Architecture Decision Record): contexto → alternativas → decisão → consequências.

---

## Sumário

1. [Análise da proposta](#1-análise-da-proposta)
2. [Requisitos não funcionais e metas](#2-requisitos-não-funcionais-e-metas)
3. [ADR-001 — Estratégia de plataformas: React Native, Tauri ou ambos?](#3-adr-001--estratégia-de-plataformas-react-native-tauri-ou-ambos)
4. [ADR-002 — Motor de mídia: WebView, nativo ou híbrido?](#4-adr-002--motor-de-mídia-webview-nativo-ou-híbrido)
5. [ADR-003 — Topologia de mídia assumida pelo cliente](#5-adr-003--topologia-de-mídia-assumida-pelo-cliente)
6. [Visão geral da arquitetura](#6-visão-geral-da-arquitetura)
7. [Organização do repositório](#7-organização-do-repositório)
8. [Camadas, responsabilidades e regras de dependência](#8-camadas-responsabilidades-e-regras-de-dependência)
9. [Contratos com o backend](#9-contratos-com-o-backend)
10. [Estado e fluxo de dados](#10-estado-e-fluxo-de-dados)
11. [Fronteira nativa (Rust / módulos nativos)](#11-fronteira-nativa-rust--módulos-nativos)
12. [Estratégias de desempenho](#12-estratégias-de-desempenho)
13. [Segurança](#13-segurança)
14. [Observabilidade e qualidade de chamada](#14-observabilidade-e-qualidade-de-chamada)
15. [Estratégia de testes](#15-estratégia-de-testes)
16. [Plano de implementação incremental](#16-plano-de-implementação-incremental)
17. [Riscos e mitigações](#17-riscos-e-mitigações)
18. [Questões em aberto](#18-questões-em-aberto)

---

## 1. Análise da proposta

### 1.1 O que o produto é

Uma plataforma de comunicação em tempo real para jogadores: texto, voz, vídeo, compartilhamento de tela e **captura de jogos**. O diferencial anunciado não está nas funcionalidades em si, que o mercado já oferece, mas na **qualidade da execução**: latência baixa, transmissão nítida e consumo pequeno de CPU, memória e rede **enquanto um jogo está rodando**.

Esse último ponto define a arquitetura. O usuário típico deixa o Drocsid aberto em segundo plano, ao lado de um jogo que disputa os mesmos recursos (CPU, GPU, encoder de vídeo, banda). Cada milissegundo de CPU e cada megabyte de RAM que o app usa é tirado do jogo.

### 1.2 Consequências diretas para a arquitetura

| Observação | Consequência |
|---|---|
| O app passa a maior parte do tempo em segundo plano | O custo em repouso (RAM ociosa, wakeups de CPU, timers, re-renderizações) importa tanto quanto o custo em uso. |
| Captura de jogos é o diferencial | Captura e codificação de vídeo **não podem** depender só das APIs genéricas do navegador. É preciso usar APIs do sistema operacional e encoders de hardware (NVENC, AMF, Quick Sync, VideoToolbox). |
| O jogo usa a GPU intensamente | Codificar na GPU via blocos dedicados de encoder (que não competem com os shaders do jogo) é melhor que codificar na CPU. A cópia de frames entre GPU e CPU deve ser evitada. |
| Público gamer é majoritariamente Windows no PC | Windows é a plataforma prioritária; macOS e Linux vêm depois, com nível de suporte explícito. |
| Mobile é uso complementar (conversar e ouvir fora do PC) | Mobile não precisa de captura de jogos no lançamento, mas precisa de voz, texto e notificações confiáveis. |
| Backend em Rust desenvolvido **em paralelo** por outro integrante | O **contrato** é o ponto de coordenação entre as duas frentes e precisa de dono, processo de mudança e testes automáticos (seção 9.7). O frontend trabalha contra um mock do contrato até o backend real estar disponível. Partes nativas do cliente em Rust podem compartilhar tipos com o servidor. |
| Projeto de portfólio entre amigos | O tamanho da equipe é pequeno: a arquitetura precisa evitar manter várias bases de UI em paralelo sem necessidade e permitir entregas incrementais demonstráveis. |

### 1.3 Premissas

Validadas:

1. **P1 — Ordem de plataformas: Windows → Mobile (Android/iOS) → macOS → Linux.** A primeira versão utilizável é desktop Windows. O mobile vem em seguida, reaproveitando a lógica de negócio, mas não a UI. macOS e Linux vêm depois; o Linux depende do motor de mídia nativo (ADR-002).
2. **P2 — O backend é desenvolvido em paralelo** por outro integrante, com documentação própria. Os contratos (seção 9) são a interface entre as duas frentes.
3. **P3 — A criptografia de ponta a ponta em chamadas é evolução futura**, não requisito de lançamento. O desenho atual deve apenas não impedi-la (seção 13).

Ainda não validadas (adotadas como padrão até decisão contrária):

4. **P4 — Sem cliente web no navegador no início.** A arquitetura não impede um cliente web no futuro (o núcleo é TypeScript puro), mas ele não é meta.
5. **P5 — Grupos de voz pequenos a médios** (até ~25 pessoas falando numa sala; espectadores de transmissão podem ser mais).
6. **P6 — Mobile como companheiro:** chat, voz, vídeo, notificações e assistir transmissões. Transmitir a tela do celular fica para avaliação no `FEATURES.md`.

---

## 2. Requisitos não funcionais e metas

Os números abaixo são **metas iniciais de engenharia**, não promessas. Servem para orientar decisões e criar testes de regressão de desempenho; serão recalibrados com medições reais.

| Categoria | Meta inicial | Como medir |
|---|---|---|
| Latência de voz (boca → ouvido), mesma região | ≤ 150 ms (limite clássico de conversação confortável) | `getStats()` / estatísticas do motor nativo: RTT + jitter buffer + captura/reprodução |
| Latência de tela (captura → exibição), mesma região | ≤ 200 ms a 1080p60 | Marca d'água temporal em frames de teste |
| CPU em chamada de voz (sem vídeo), desktop | ≤ 2–3% de um núcleo médio | Contadores do SO em cenário padronizado |
| CPU durante transmissão de jogo 1080p60 | Codificação em hardware; sem codificação em software fora do fallback | Telemetria do encoder ativo |
| RAM ociosa (desktop, app em bandeja) | Meta de ≤ 150 MB no total de processos | Working set somado dos processos |
| Tempo de inicialização a frio | ≤ 2 s até a lista de servidores renderizada a partir do cache | Marcação de desempenho na inicialização |
| Rede em repouso | Apenas heartbeat e eventos; sem polling | Captura de tráfego |
| Recuperação de conexão | Retomada de sessão sem recarregar o estado completo após quedas curtas | Testes de caos no gateway mock |

**Atributos de qualidade priorizados** (em ordem): desempenho em uso concorrente com jogos → confiabilidade das chamadas → manutenibilidade com equipe pequena → portabilidade.

---

## 3. ADR-001 — Estratégia de plataformas: React Native, Tauri ou ambos?

### 3.1 Contexto

A proposta original cita React Native + TypeScript no frontend e considera o Tauri (WebView do sistema) como parte da solução. Primeiro é preciso esclarecer o que cada tecnologia faz, porque elas **não se combinam em tempo de execução**:

- **React Native** renderiza **componentes nativos** do sistema (UIView, Android View, XAML no Windows) a partir de JavaScript. Não usa DOM nem HTML.
- **Tauri** é um processo nativo em **Rust** que abre uma **WebView do sistema** (WebView2/Chromium no Windows, WKWebView no macOS, WebKitGTK no Linux, WebViews do sistema no mobile) e renderiza **HTML/CSS/DOM**.

Não há como "colocar React Native dentro do Tauri" nem o contrário. O que é possível:
(a) usar cada um em plataformas diferentes, compartilhando código TypeScript que não seja de UI; ou
(b) rodar componentes escritos para React Native **dentro da WebView do Tauri** por meio de `react-native-web`, que traduz primitivas RN para DOM.

Fatos atuais relevantes (novembro de 2026):

- O Tauri 2 é estável e ativo; a versão 2.12 saiu em 26/09/2026 e suporta desktop e mobile.
- O suporte a WebRTC nas WebViews é **desigual**: WebView2 (Chromium) é completo. No WKWebView, o `getDisplayMedia` só é oficialmente suportado a partir do macOS Ventura e tem histórico de bugs de permissão no próprio wry/Tauri. No Linux, **o WebRTC vem desativado no WebKitGTK** (bug aberto no WebKit), e os mantenedores do wry o apontam como a principal desvantagem do Tauri nessa plataforma.
- O React Native 0.88 é a versão estável atual (0.89 prevista para dezembro/2026), com a Nova Arquitetura obrigatória. O React Native for Windows está algumas versões atrás (0.83 em junho/2026) e **não existe RN oficial para Linux**.

### 3.2 Alternativas avaliadas

#### A) React Native em todas as plataformas (iOS, Android, RN Windows, RN macOS)

| Vantagens | Desvantagens |
|---|---|
| Uma única tecnologia de UI | Sem Linux |
| UI nativa de verdade, RAM baixa | RN Windows/macOS ficam versões atrás do core; ecossistema de bibliotecas desktop pequeno |
| | WebRTC no RN Windows é imaturo; toda a mídia viraria C++/WinRT próprio de qualquer forma |
| | UX de desktop (menus de contexto, atalhos, arrastar e soltar, janelas múltiplas, densidade de informação) exige muito trabalho nativo |

#### B) Tauri em todas as plataformas (desktop + Tauri Mobile)

| Vantagens | Desvantagens |
|---|---|
| Uma base de UI (web) e uma base nativa (Rust) | No mobile, a WebView dá UX inferior em listas longas, teclado, gestos e animações |
| Rust no cliente e no servidor | Background audio, CallKit (iOS), ConnectionService/foreground service (Android) e push exigem plugins nativos próprios; ecossistema muito menor que o do RN |
| Binário pequeno no desktop | Os mesmos problemas de WebRTC das WebViews, agora também no mobile |

#### C) Electron no desktop + React Native no mobile

| Vantagens | Desvantagens |
|---|---|
| Chromium igual em todos os SOs: WebRTC, `getDisplayMedia` e codecs consistentes, inclusive no Linux | Custo de RAM e disco alto (um Chromium inteiro por app), o que contraria o objetivo central do produto |
| Ecossistema maduro, caminho já validado por concorrentes | Node.js no processo principal; partes nativas exigiriam N-API em C++/Rust |
| | Perde-se a sinergia com o backend em Rust |

#### D) Tauri no desktop + React Native no mobile, com núcleo TypeScript compartilhado ⭐

| Vantagens | Desvantagens |
|---|---|
| Cada plataforma usa o runtime em que é melhor: WebView leve no desktop, UI nativa no mobile | Duas camadas de UI (React DOM e React Native) |
| Rust no processo nativo do desktop: captura, encoder e mídia em Rust, com tipos compartilháveis com o backend | WebRTC da WebView no Linux é inviável → Linux depende do motor nativo (ADR-002) |
| Tudo abaixo da UI é compartilhado: domínio, estado, contratos, transporte, regras de negócio | Duas cadeias de build (Cargo + Metro) |
| RN tem o melhor ecossistema mobile para chamadas (WebRTC, CallKit, push, áudio em segundo plano) | |

#### E) Variante de D: UI única com React Native + `react-native-web` dentro do Tauri

| Vantagens | Desvantagens |
|---|---|
| Uma única base de componentes para desktop e mobile | Primitivas RN são pobres para desktop: hover, menus de contexto, seleção de texto, foco/teclado, scroll virtualizado com milhares de mensagens |
| | Camada extra de abstração (RN → RNW → DOM) com custo de desempenho e depuração |
| | Na prática, as telas de desktop e mobile de apps de chat são muito diferentes (3 colunas vs navegação em pilha), então o reaproveitamento real de componentes fica baixo |

### 3.3 Decisão

**Adotar a alternativa D:**

- **Desktop:** Tauri 2, com a UI em **React + TypeScript renderizada em DOM** e o processo nativo em **Rust**.
- **Mobile:** **React Native + TypeScript** (fase posterior).
- **Compartilhado:** um núcleo TypeScript sem dependência de React nem de plataforma (domínio, casos de uso, estado, cliente de API/gateway, contratos gerados), mais hooks React compartilhados e design tokens.

O que **não** se compartilha: componentes visuais. Desktop e mobile têm UIs próprias, alimentadas pelo mesmo núcleo. Isso troca algum trabalho duplicado de UI por uma UX adequada a cada plataforma e por menos abstrações.

### 3.4 Consequências

- React Native continua no projeto, mas onde ele é forte: mobile.
- O Tauri se justifica **somente se** o projeto se comprometer com um motor de mídia nativo em Rust a médio prazo (ADR-002). Sem isso, o Electron seria a escolha mais segura para a mídia. Essa dependência entre as decisões é intencional e precisa ser aceita em conjunto.
- A alternativa E fica registrada como opção revisável: se a equipe perceber que está duplicando muitos componentes de baixo nível, pode-se compartilhar **primitivas** (tokens, ícones, formatação de texto rico) sem migrar a UI inteira.
- **Gatilho para reavaliar:** o Tauri vem trabalhando em bindings para CEF (Chromium embutido). Se um runtime CEF oficial e estável aparecer para o Tauri, ele resolveria o problema de WebRTC no Linux com custo de RAM controlado e deve ser reavaliado.

---

## 4. ADR-002 — Motor de mídia: WebView, nativo ou híbrido?

### 4.1 Contexto

"Motor de mídia" é tudo que captura, processa, codifica, transporta, decodifica e reproduz áudio e vídeo. Ele concentra o diferencial do produto e quase todo o custo de CPU e GPU.

### 4.2 Alternativas

| | **1. WebRTC da WebView** | **2. Motor nativo em Rust (libwebrtc)** | **3. Híbrido incremental** ⭐ |
|---|---|---|---|
| Descrição | `getUserMedia`/`getDisplayMedia`/`RTCPeerConnection` dentro da WebView | Processo Rust do Tauri usa libwebrtc (via bindings Rust da LiveKit) com captura e encoders do SO | Começa com a WebView; migra a **publicação** de tela/jogo para o nativo; o resto migra conforme métricas |
| Windows | ✅ Completo (WebView2 = Chromium) | ✅ | ✅ |
| macOS | ⚠️ Funciona, mas com bugs de permissão e de seletor | ✅ (ScreenCaptureKit) | ✅ |
| Linux | ❌ WebRTC desativado no WebKitGTK | ✅ (PipeWire + portal) | ⚠️ Linux só ganha chamadas quando o nativo existir |
| Controle de captura de jogos | ❌ Apenas o seletor genérico do navegador; sem escolha de encoder, sem áudio por processo | ✅ Captura de janela via Windows Graphics Capture, áudio por processo, escolha de encoder de hardware, taxa de quadros e bitrate | ✅ (na fase 2) |
| Esforço inicial | Baixo | Alto (build de libwebrtc, FFI, renderização) | Baixo → crescente |
| Risco | Teto de qualidade baixo | Atraso grande antes da primeira chamada funcionando | Dois caminhos de mídia convivendo por um tempo |

Os bindings Rust da LiveKit para libwebrtc já expõem captura de tela/janela via `DesktopCapturer`, inclusive com Windows Graphics Capture (WGC). Isso reduz bastante o custo da alternativa 2/3 em relação a escrever tudo do zero.

### 4.3 O problema central do nativo: **exibir** vídeo remoto

Codificar e enviar no nativo é direto. **Exibir** vídeo decodificado no nativo dentro de uma UI em WebView é difícil:

- **Enviar frames pela IPC para a WebView:** 1080p60 em I420 dá cerca de 190 MB/s de cópia. É inviável e anula a vantagem.
- **Janela/superfície nativa sobreposta à WebView** (posicionada sobre um placeholder no DOM): desempenho máximo, mas causa problemas de ordem de camadas (menus e tooltips por cima do vídeo), redimensionamento, DPI e acessibilidade.
- **Deixar a WebView receber e decodificar** (decodificação por hardware do próprio Chromium/WebKit): simples e eficiente no Windows e macOS.

### 4.4 Decisão

**Alternativa 3 (híbrida incremental), atrás de uma interface única `MediaEngine`:**

```
Fase M1  WebView faz tudo (voz, câmera, tela via getDisplayMedia)          → Windows
Fase M2  Publicação de tela/jogo passa a ser nativa (Rust):
         captura do SO + encoder de hardware + PeerConnection própria    → Windows
         Recepção e exibição continuam na WebView
   ──    Mobile usa seu próprio motor (MobileMediaEngine, WebRTC nativo do RN), sem relação com M1–M4
Fase M3  macOS: voz/câmera pela WebView + captura nativa (ScreenCaptureKit) já no lançamento,
         evitando depender do getDisplayMedia do WKWebView
Fase M4  Voz nativa (áudio por processo, supressão de ruído nativa, push-to-talk de baixa latência)
         → habilita Linux (que não tem WebRTC na WebView)
Fase M5  (Condicional) Recepção/exibição nativa via superfície sobreposta, só se as métricas justificarem
```

A UI **nunca** sabe qual implementação está ativa. Ela fala com a porta `MediaEngine` (seção 8), que pode ser `WebMediaEngine`, `NativeMediaEngine` (Tauri/Rust) ou `MobileMediaEngine` (React Native).

### 4.5 Consequências

- **Exigência de contrato:** um usuário pode ter **mais de uma sessão de mídia simultânea** (por exemplo, voz pela WebView e tela pela PeerConnection nativa). O protocolo de sinalização precisa modelar isso desde o início (seção 9.5).
- Frames de vídeo **nunca** atravessam a IPC Tauri. Pela IPC passam apenas controle (iniciar, parar, trocar fonte), metadados e estatísticas.
- **Sem injeção em processos de jogos.** Técnicas de "game capture" por hooking/injeção de DLL (usadas por alguns softwares de streaming) podem ser interpretadas como trapaça por sistemas anti-cheat e trazem risco de banimento ao usuário. A captura usará apenas APIs oficiais do SO (WGC/DXGI no Windows, ScreenCaptureKit no macOS, PipeWire no Linux). O mesmo vale para overlays in-game, que ficam fora de escopo até haver uma abordagem sem injeção.

---

## 5. ADR-003 — Topologia de mídia assumida pelo cliente

A escolha do servidor de mídia é do backend, mas o cliente precisa assumir um modelo.

| Opção | Prós | Contras |
|---|---|---|
| **Mesh P2P** (todos com todos) | Sem servidor de mídia; menor latência com 2 participantes | O upload cresce com N; inviável acima de 3–4 pessoas com vídeo, e especialmente ruim para quem está jogando |
| **SFU** (servidor encaminha pacotes sem decodificar) ⭐ | Upload constante (envia 1 vez); simulcast/SVC permitem que cada receptor pegue a qualidade adequada | Exige servidor de mídia (backend futuro) |
| **MCU** (servidor mistura) | Cliente recebe um único fluxo | Custo de servidor alto, latência maior, perde flexibilidade |

**Decisão:** o cliente é projetado para **SFU** com **simulcast** (vídeo de câmera) e camadas adaptativas para tela. Para desenvolvimento antes do backend existir, usa-se um servidor de desenvolvimento que respeite **o nosso contrato de sinalização** (seção 9.5), sem acoplar o cliente ao protocolo de um produto de terceiros. Chamadas 1:1 podem usar P2P como otimização futura, sem mudar a API da UI.

---

## 6. Visão geral da arquitetura

```mermaid
flowchart TB
    subgraph Desktop["Desktop — Tauri 2"]
        direction TB
        UI_D["UI Desktop<br/>React (DOM)"]
        subgraph RustProc["Processo nativo (Rust)"]
            Shell["Shell: janelas, bandeja,<br/>atalhos globais, updater, keychain"]
            NME["drocsid-media<br/>(libwebrtc + captura + HW encode)"]
        end
    end

    subgraph Mobile["Mobile — React Native"]
        UI_M["UI Mobile<br/>React Native"]
        NM["Módulos nativos<br/>(WebRTC, CallKit, push)"]
    end

    subgraph Shared["Pacotes TypeScript compartilhados"]
        Hooks["react-bindings (hooks)"]
        Core["core: domínio, casos de uso, stores"]
        Ports["Portas: Transport, MediaEngine,<br/>Storage, Platform, Notifications"]
        Client["client: HTTP + Gateway WS"]
        Contracts["contracts (gerado)"]
    end

    UI_D --> Hooks
    UI_M --> Hooks
    Hooks --> Core
    Core --> Ports
    Client -.implementa.-> Ports
    Client --> Contracts
    Shell -.adapters Tauri.-> Ports
    NME -.NativeMediaEngine.-> Ports
    NM -.MobileMediaEngine.-> Ports

    Client <-->|HTTPS / WSS| API["Backend Rust (futuro)<br/>API + Gateway"]
    NME <-->|WebRTC| SFU["Servidor de mídia (futuro)"]
    UI_D <-->|WebRTC via WebView| SFU
    NM <-->|WebRTC| SFU
```

Estilo arquitetural: **Portas e Adaptadores (hexagonal), de forma pragmática**. O núcleo define interfaces do que precisa (transporte, mídia, armazenamento, recursos da plataforma) e cada plataforma fornece implementações. Não há camadas de abstração além dessas portas: o objetivo é isolar o que **varia por plataforma ou por backend**, e nada mais.

---

## 7. Organização do repositório

**Monorepo** único, com espaço reservado para o backend futuro. Assim, contratos e crates Rust compartilhados ficam no mesmo histórico, e uma mudança de contrato quebra o build de ambos os lados no mesmo PR.

```
drocsid/
├── apps/
│   ├── desktop/                     # Aplicação Tauri
│   │   ├── src/                     # UI React (DOM): rotas, telas, componentes
│   │   │   ├── app/                 # bootstrap, providers, injeção de adapters
│   │   │   ├── features/            # fatias verticais de UI (chat, voice, servers, settings…)
│   │   │   ├── components/          # componentes visuais reutilizáveis (desktop)
│   │   │   └── platform/            # adapters TS que chamam comandos Tauri
│   │   └── src-tauri/               # crate Rust do app: setup, comandos, permissões
│   └── mobile/                      # Aplicação React Native (fase posterior)
│
├── packages/                        # TypeScript compartilhado
│   ├── contracts/                   # schemas-fonte + código TS gerado (não editar à mão)
│   ├── core/                        # domínio, casos de uso, stores, portas — TS puro, sem React
│   ├── client/                      # adapters de transporte: HTTP, Gateway WS, reconexão
│   ├── media-web/                   # WebMediaEngine (WebRTC do navegador/WebView)
│   ├── react-bindings/              # hooks React sobre o core (servem a DOM e RN)
│   ├── design-tokens/               # cores, tipografia, espaçamentos (gerados p/ CSS e RN)
│   └── test-kit/                    # fakes das portas, fábricas de dados, gateway em memória
│
├── crates/                          # Rust compartilhado (cliente agora, servidor depois)
│   ├── drocsid-protocol/            # tipos gerados dos mesmos schemas de `contracts`
│   ├── drocsid-media/               # motor de mídia nativo (fase M2+)
│   ├── drocsid-capture/             # captura por SO: WGC/DXGI, ScreenCaptureKit, PipeWire
│   └── tauri-plugin-drocsid-media/  # ponte Tauri ↔ drocsid-media
│
├── services/                        # backend Rust (se o dev do backend optar pelo monorepo; ver 9.7)
├── tools/
│   └── dev-server/                  # servidor mock do contrato (HTTP + Gateway + sinalização)
└── docs/                            # ARCHITECTURE.md, STACK.md, FEATURES.md, ADRs, specs de protocolo
```

**Organização interna de `apps/desktop/src/features/`:** cada feature é uma fatia vertical (telas, componentes específicos e hooks locais). Uma feature **não importa outra feature**; o que for comum sobe para `components/` ou para o `core`.

---

## 8. Camadas, responsabilidades e regras de dependência

| Camada | Pacote(s) | Responsabilidade | Pode depender de |
|---|---|---|---|
| **Contratos** | `contracts`, `drocsid-protocol` | Tipos e schemas das mensagens trocadas com o backend | nada |
| **Domínio** | `core/domain` | Entidades (Guild, Channel, Message, Member, VoiceState…), regras puras (permissões, ordenação, menções) | contratos |
| **Aplicação** | `core/app` | Casos de uso (`sendMessage`, `joinVoice`, `startScreenShare`), stores, aplicação de eventos do gateway | domínio, **interfaces** das portas |
| **Portas** | `core/ports` | Interfaces: `ApiTransport`, `GatewayTransport`, `MediaEngine`, `KeyValueStorage`, `SecureStorage`, `PlatformShell`, `Notifier`, `Clock` | domínio |
| **Adaptadores** | `client`, `media-web`, `apps/*/platform`, crates Rust | Implementações concretas das portas | portas, contratos, libs externas |
| **Bindings** | `react-bindings` | Hooks que expõem stores e casos de uso para React | aplicação |
| **UI** | `apps/desktop/src`, `apps/mobile/src` | Renderização, interação, navegação, acessibilidade | bindings, design-tokens |
| **Composição** | `apps/*/src/app` | Instancia os adapters e injeta no core (o único lugar que conhece tudo) | todos |

**Regras (verificadas por lint de fronteiras no CI):**

1. `core` não importa React, React Native, Tauri, `window`/DOM nem APIs de Node.
2. A UI **não chama** `fetch`, WebSocket, `invoke` do Tauri nem APIs WebRTC diretamente: tudo passa por casos de uso ou hooks.
3. Código gerado em `contracts` nunca é editado à mão.
4. Features de UI não importam umas às outras.
5. Dependências externas novas no `core` exigem justificativa no PR (o core deve ser quase livre de dependências).

### 8.1 A porta `MediaEngine` (esboço)

```ts
interface MediaEngine {
  readonly capabilities: MediaCapabilities;          // ex.: { nativeCapture, hwEncoders, processAudio, … }

  // Sessões (uma por conexão com o servidor de mídia)
  connect(params: MediaSessionParams): Promise<MediaSession>;

  // Dispositivos
  listDevices(kind: DeviceKind): Promise<MediaDevice[]>;
  onDevicesChanged(cb: () => void): Unsubscribe;

  // Fontes de captura (janelas, monitores, jogos detectados)
  listCaptureSources(filter?: CaptureSourceFilter): Promise<CaptureSource[]>;
}

interface MediaSession {
  publishMicrophone(opts: MicOptions): Promise<LocalTrack>;
  publishCamera(opts: CameraOptions): Promise<LocalTrack>;
  publishScreen(source: CaptureSource, opts: ScreenShareOptions): Promise<LocalTrack>;
  subscribe(trackId: TrackId, prefs: SubscriptionPrefs): Promise<RemoteTrack>;
  setSubscriptionPrefs(trackId: TrackId, prefs: SubscriptionPrefs): void;   // qualidade/visibilidade
  stats(): AsyncIterable<SessionStats>;
  close(): Promise<void>;
}
```

A renderização de um `RemoteTrack` é feita por um **componente de vídeo específico de cada plataforma**, que recebe um *handle* opaco do track. A UI não manipula `MediaStream` diretamente fora desse componente.

---

## 9. Contratos com o backend

### 9.1 Princípios

- **Schema-first:** os contratos são escritos uma vez, numa linguagem de definição neutra, e geram tipos **TypeScript** (cliente) e **Rust** (crate `drocsid-protocol`, usada pelo cliente nativo e pelo backend futuro). A ferramenta específica será escolhida no `STACK.md`.
- **Versionamento explícito:** versão de API na URL HTTP (`/api/v1`) e versão do protocolo no handshake do gateway. Mudanças compatíveis (campos novos opcionais) não mudam a versão; mudanças incompatíveis exigem nova versão e período de convivência.
- **Tolerância no cliente:** campos desconhecidos são ignorados; valores de enum desconhecidos são mapeados para `Unknown`, nunca causam erro.
- **IDs como strings** (ordenáveis por tempo, gerados pelo servidor) para evitar perda de precisão em inteiros de 64 bits no JavaScript.
- **Datas em UTC**, ISO-8601 ou epoch em ms, nunca em fuso local.

### 9.2 Canais de comunicação

| Canal | Uso | Por quê |
|---|---|---|
| **HTTP (REST)** | Comandos e consultas: enviar mensagem, editar perfil, listar histórico, upload | Cacheável, idempotente quando necessário, fácil de testar |
| **Gateway (WebSocket)** | Eventos do servidor para o cliente (mensagens novas, presença, digitando, estado de voz) | Push com baixa latência e uma única conexão |
| **Sinalização de mídia (WebSocket separado)** | Negociação WebRTC com o nó de mídia (SDP/ICE, publicar/assinar tracks) | Os nós de mídia escalam e falham separadamente do gateway principal |
| **Mídia (WebRTC: SRTP/DTLS sobre UDP)** | Áudio e vídeo | Padrão para tempo real, com controle de congestionamento |

Comandos vão por HTTP; o resultado chega como resposta **e** como evento no gateway, o que mantém outras sessões do mesmo usuário sincronizadas. O cliente deduplica pelo `nonce` (seção 9.4).

### 9.3 Gateway — envelope e ciclo de vida (proposta)

```jsonc
{ "op": "DISPATCH", "t": "MESSAGE_CREATE", "s": 1042, "d": { /* payload */ } }
```

- `op`: tipo de operação (`HELLO`, `IDENTIFY`, `READY`, `DISPATCH`, `HEARTBEAT`, `HEARTBEAT_ACK`, `RESUME`, `RESUMED`, `RECONNECT`, `INVALID_SESSION`).
- `t`: nome do evento (apenas em `DISPATCH`).
- `s`: número de sequência monotônico por sessão, que permite **retomar** sem perder eventos.
- `d`: dados.

Fluxo: `HELLO` (intervalo de heartbeat) → `IDENTIFY` (token, versão, capacidades, codificação) → `READY` (estado inicial enxuto) → `DISPATCH`… Em uma queda curta, o cliente envia `RESUME` com o último `s` recebido e o servidor reenvia o que faltou. Se não for possível, responde `INVALID_SESSION` e o cliente refaz o `IDENTIFY`.

**Codificação negociável:** JSON durante o desenvolvimento e para depuração; formato binário (definido no `STACK.md`) em produção, para reduzir CPU de parsing e banda. Compressão por fluxo pode ser negociada.

**Assinaturas preguiçosas:** o servidor não envia presença e "digitando" de todos os servidores; o cliente informa o que está visível. Isso reduz rede e CPU em contas com muitos servidores.

### 9.4 Regras de comandos

- **Idempotência:** comandos de criação levam um `nonce` gerado pelo cliente. Reenvios após timeout não duplicam mensagens, e o `nonce` permite casar o evento recebido com a mensagem otimista local.
- **Erros padronizados:** `{ code: string, message: string, details?: object, retryAfterMs?: number }`, em que `code` é estável e tratável por programa (`RATE_LIMITED`, `MISSING_PERMISSION`, …).
- **Paginação por cursor** (por ID), nunca por offset.
- **Rate limits** expostos em cabeçalhos; o cliente respeita `retryAfterMs`.

### 9.5 Sinalização de voz/vídeo (proposta)

1. O cliente pede para entrar no canal de voz (HTTP ou op no gateway).
2. O backend responde (via gateway) com `VOICE_SERVER_ASSIGNED { endpoint, token, sessionId }`.
3. O cliente abre a conexão de sinalização com o nó de mídia e negocia WebRTC.
4. **Várias sessões de mídia por usuário são permitidas** (`mediaSessionId` distinto, mesmo `userId` e `voiceSessionId`). Isso cobre o modelo híbrido do ADR-002 (voz pela WebView e tela pelo nativo) e o uso em vários dispositivos.
5. Tracks têm metadados: `kind` (audio/video), `source` (`microphone`, `camera`, `screen`, `screen_audio`), resolução, taxa de quadros e camadas disponíveis.
6. Assinatura **seletiva**: o cliente informa quais tracks quer e em que qualidade (por exemplo, miniatura a 180p para tiles pequenos e 1080p60 para o foco). Fora da tela significa sem assinatura e banda zero.

### 9.6 Desenvolvimento antes do backend

- `tools/dev-server` implementa o contrato **em memória** (HTTP + gateway + sinalização), com dados semeados e modos de caos (latência, quedas, reordenação).
- `packages/test-kit` fornece um gateway e uma API **falsos no próprio processo** para testes unitários e de integração do core.
- **Testes de contrato:** os mesmos fixtures JSON validam o gerador TS, o mock e o backend Rust.

### 9.7 Governança do contrato com o backend em paralelo

Com duas frentes avançando ao mesmo tempo, o maior risco é cada lado implementar uma versão diferente do protocolo. Regras propostas:

1. **Uma única fonte da verdade:** os schemas ficam em `packages/contracts` (ou num repositório próprio `drocsid-contracts`, se o backend ficar em outro repositório). Nenhum dos lados define tipos de mensagem fora dela.
2. **Dono compartilhado:** toda mudança de contrato é feita por PR aprovado pelos **dois** desenvolvedores (frontend e backend).
3. **Contrato antes do código:** uma funcionalidade que precisa de endpoint ou evento novo começa com o PR do contrato; as duas implementações começam depois do merge.
4. **Códigos gerados nos dois lados no CI:** se o schema mudar e um lado não compilar, o build quebra.
5. **Fixtures de exemplo versionadas** junto com os schemas, usadas pelos testes do mock e do backend.
6. **Mock como implementação de referência temporária:** o `tools/dev-server` mantém o frontend independente do ritmo do backend. Quando um endpoint real estiver pronto, o cliente pode apontar para ele por configuração (mock, backend local ou ambiente de testes), funcionalidade por funcionalidade.

**Ação imediata:** comparar este documento com a documentação de estrutura que o dev do backend está escrevendo e alinhar os pontos 9.1 a 9.5 (formato do gateway, autenticação, IDs, erros, sinalização de mídia) antes de escrever o contrato v0.

---

## 10. Estado e fluxo de dados

```
 Evento do gateway ─┐
                    ├─► core: reducers puros de eventos ─► stores normalizadas ─► seletores ─► UI
 Resposta HTTP ─────┘                                            ▲
                                                                 │
 Ação do usuário ─► caso de uso ─► atualização otimista ─────────┘
                              └──► comando HTTP ─► confirmação/rollback
```

- **Stores normalizadas por entidade** (`messagesByChannel`, `members`, `voiceStates`…), atualizadas por **funções puras** que recebem eventos. São fáceis de testar e reproduzir.
- **Seletores granulares:** um componente se inscreve apenas no recorte que usa. Uma mensagem nova num canal não re-renderiza a lista de servidores.
- **Atualizações otimistas** para envio e reação de mensagens, com estado `pending/failed` e reenvio.
- **Cache persistente** local (últimas mensagens dos canais recentes, metadados de servidores) para inicialização instantânea; o gateway reconcilia depois.
- **Estado de mídia separado do estado de chat:** o `MediaEngine` emite eventos (track publicado, nível de áudio, qualidade) para uma store própria. Níveis de áudio (indicador de "falando") são amostrados a uma taxa baixa (~10–15 Hz) e **nunca** passam por re-render global.
- **Janela de memória:** canais fora de foco descartam mensagens antigas da memória (ficam só no cache em disco).

---

## 11. Fronteira nativa (Rust / módulos nativos)

### 11.1 Desktop (Tauri)

| Mecanismo Tauri | Uso no Drocsid |
|---|---|
| **Comandos** (requisição/resposta) | Listar fontes de captura, iniciar/parar publicação nativa, ler/gravar no keychain |
| **Eventos** | Mudanças de baixa frequência: dispositivo conectado, atualização disponível |
| **Canais** (streaming ordenado) | Estatísticas de mídia, níveis de áudio, progresso de upload |
| **Plugins próprios** | `tauri-plugin-drocsid-media` encapsula `drocsid-media` |
| **Capabilities/permissões** | Cada janela recebe apenas os comandos de que precisa |

**Regras:**

- Nada de frames de áudio ou vídeo pela IPC (ver ADR-002).
- Toda chamada nativa é **assíncrona** e não bloqueia a thread da UI do Rust; o trabalho pesado roda em threads dedicadas do motor de mídia.
- Os adapters TS em `apps/desktop/src/platform` são a **única** camada que chama `invoke`.

**Responsabilidades do processo Rust no desktop:** janelas e bandeja; atalhos globais (push-to-talk funciona com o jogo em foco); inicialização com o sistema; atualizações automáticas; armazenamento seguro de tokens; detecção de jogos em execução (lista de processos, sem injeção); motor de mídia nativo (M2+).

### 11.2 Captura por sistema operacional (fase M2+)

| SO | Vídeo | Áudio do jogo | Encoders de hardware |
|---|---|---|---|
| Windows | Windows Graphics Capture (janela/monitor); DXGI Desktop Duplication como alternativa para monitor | Loopback por processo (captura só o áudio do jogo, não o sistema inteiro) | NVENC, AMF, Quick Sync, via Media Foundation ou SDKs |
| macOS | ScreenCaptureKit | ScreenCaptureKit (áudio por aplicativo) | VideoToolbox |
| Linux | PipeWire via xdg-desktop-portal (Wayland e X11) | PipeWire | VA-API / NVENC |

O caminho ideal mantém o frame **na GPU** do início ao fim (textura capturada → conversão de cor na GPU → encoder de hardware) e evita cópias para a CPU.

### 11.3 Mobile (React Native, fase posterior)

- Módulos nativos via Nova Arquitetura (Turbo Modules / Fabric).
- Integrações obrigatórias para chamadas: sessão de áudio em segundo plano, CallKit (iOS) e ConnectionService/foreground service (Android), push (APNs/FCM).
- Compartilhamento de tela no mobile (MediaProjection/ReplayKit) fica como funcionalidade a avaliar no `FEATURES.md`.

---

## 12. Estratégias de desempenho

**UI e JavaScript**
- Listas virtualizadas para mensagens, membros e servidores.
- Carregamento sob demanda (code splitting) para telas raras: configurações, perfil, administração.
- Parsing de payloads grandes e de markdown fora da thread principal (Web Worker) quando o custo for mensurável.
- Animações apenas com `transform/opacity`; nada de animação contínua em repouso.
- **Modo em segundo plano:** com a janela oculta ou minimizada, a UI suspende renderizações não essenciais, desliga animações e reduz assinaturas de presença.

**Mídia**
- Encoders de hardware por padrão; software só como fallback e com resolução e taxa de quadros reduzidas.
- Supressão de envio em silêncio (DTX) na voz.
- Assinatura seletiva e simulcast para que cada receptor só baixe o que exibe.
- Codec de vídeo negociado por capacidade (decisão no `STACK.md`).
- **Modo jogo:** perfil que limita a resolução de tiles recebidos e prioriza o áudio quando a CPU ou a GPU estiverem pressionadas.

**Rede**
- Uma conexão de gateway por cliente; protocolo binário com compressão em produção.
- Sem polling. Heartbeat com intervalo definido pelo servidor.
- Imagens e anexos com tamanhos responsivos e cache HTTP.

**Orçamentos no CI:** tamanho do bundle JS, tempo de inicialização e RAM ociosa medidos a cada PR em cenário padronizado; regressões acima do limite bloqueiam o merge.

---

## 13. Segurança

- **Tokens** ficam no armazenamento seguro do SO (Credential Manager, Keychain, Secret Service) via Rust no desktop e Keychain/Keystore no mobile. Nunca em `localStorage`.
- **WebView fechada:** carrega apenas os assets empacotados; CSP restritiva; nenhum conteúdo remoto executável. Links externos abrem no navegador do sistema.
- **Capabilities do Tauri** com privilégio mínimo por janela.
- **Conteúdo de usuários** (markdown, embeds) é sanitizado; prévias de links passam pelo backend (proxy) para não expor o IP do usuário a terceiros.
- **Privacidade na captura:** indicador sempre visível quando há captura ativa; a janela do próprio Drocsid é excluída da captura por padrão; confirmação explícita antes de capturar o monitor inteiro.
- **Criptografia de ponta a ponta em chamadas:** decidido como evolução futura (premissa P3). O desenho permite adicioná-la depois (criptografia de frames inserida entre o encoder e o empacotamento, no estilo SFrame). Isso precisa ser suportado tanto pelo `WebMediaEngine` quanto pelo nativo.
- **Atualizações assinadas** (updater do Tauri com verificação de assinatura) e binários com assinatura de código.

---

## 14. Observabilidade e qualidade de chamada

- **Painel de diagnóstico de chamada** acessível ao usuário: RTT, perda de pacotes, jitter, bitrate, codec, encoder ativo (hardware ou software), resolução e taxa de quadros reais.
- **Telemetria opcional (opt-in)** com métricas agregadas de qualidade (sem conteúdo), para orientar a otimização.
- **Logs estruturados** com níveis, rotação local e exportação manual para relatórios de bug.
- **Relatório de falhas** do processo Rust e da UI.

---

## 15. Estratégia de testes

| Nível | Alvo | Observações |
|---|---|---|
| Unitário | `core` (reducers, casos de uso, regras de domínio) | Rápido, sem DOM; a maior parte da cobertura fica aqui |
| Contrato | `contracts` ↔ dev-server ↔ (futuro) backend | Fixtures compartilhadas validam serialização dos dois lados |
| Integração | `core` + `client` contra o gateway em memória | Reconexão, retomada, ordenação, otimismo/rollback |
| Componentes | UI desktop | Comportamento e acessibilidade, não snapshots visuais frágeis |
| E2E | App Tauri contra o dev-server | Fluxos críticos: login, enviar mensagem, entrar em voz, compartilhar tela |
| Mídia | Bancada de teste com fontes sintéticas | Latência ponta a ponta, CPU por cenário, regressões de qualidade |
| Rust | `cargo test` nas crates; testes por SO no CI | Captura e encoders precisam de runners Windows e macOS reais |

---

## 16. Plano de implementação incremental

Cada etapa termina com algo **demonstrável**.

| Etapa | Entrega | Inclui |
|---|---|---|
| **E0 — Fundação** | Monorepo, CI, lint de fronteiras, contrato v0 alinhado com o backend, dev-server mínimo | Esqueleto Tauri (Windows) abrindo uma janela e consumindo o `core` |
| **E1 — Chat** | Login, servidores, canais, mensagens em tempo real, cache local | Gateway com retomada, otimismo, virtualização |
| **E2 — Voz (M1)** | Canais de voz pela WebView, mute/deafen, indicador de fala, push-to-talk global | Porta `MediaEngine` + `WebMediaEngine`; sinalização v0 |
| **E3 — Vídeo e tela (M1)** | Câmera e compartilhamento de tela via `getDisplayMedia` | Assinatura seletiva, painel de diagnóstico |
| **E4 — Captura nativa (M2)** | Publicação de jogo/janela pelo Rust no Windows, com encoder de hardware e áudio por processo | `drocsid-capture`, `drocsid-media`, plugin Tauri; sessões múltiplas no contrato |
| **E5 — Mobile** | App RN (Android e iOS) com chat, voz, vídeo, push e assistir transmissões | Reuso do `core`, `client` e `react-bindings`; `MobileMediaEngine` |
| **E6 — macOS (M3)** | Build macOS com captura nativa via ScreenCaptureKit | Voz/câmera pela WebView; captura nativa desde o início |
| **E7 — Linux e voz nativa (M4)** | Voz nativa, supressão de ruído nativa, build Linux | PipeWire; Linux deixa de depender do WebRTC da WebView |

As etapas E5 em diante podem começar parcialmente em paralelo se a equipe crescer, porque dependem do `core` e do contrato, não umas das outras.

---

## 17. Riscos e mitigações

| Risco | Impacto | Probabilidade | Mitigação |
|---|---|---|---|
| Build e integração da libwebrtc em Rust (tamanho, tempo de compilação, FFI) | Alto | Média | Usar os bindings já mantidos pela LiveKit; isolar em crate própria; binários pré-compilados no CI |
| Contrato divergir entre frontend e backend desenvolvidos em paralelo | Alto | Média | Governança da seção 9.7: fonte única, PR aprovado pelos dois, código gerado e testes de contrato no CI |
| Bugs de permissão/WebRTC no WKWebView (macOS) | Médio | Alta | macOS já nasce com captura nativa (E6); testes no CI com runners macOS |
| Linux sem chamadas até a fase M4 | Médio | Certa | Comunicar o nível de suporte; reavaliar caso surja runtime CEF oficial no Tauri |
| Dois caminhos de mídia convivendo | Médio | Alta | Porta `MediaEngine` única, suíte de testes comum a todas as implementações |
| Duplicação de UI entre desktop e mobile | Médio | Média | Maximizar `core` e `react-bindings`; reavaliar a alternativa E se a duplicação ficar cara |
| Escopo grande para equipe pequena | Alto | Alta | Etapas com entregas demonstráveis; mobile só após E3 |
| Anti-cheat e captura de jogos | Alto | Baixa (com as APIs oficiais) | Proibição explícita de injeção/hooking |
---

## 18. Questões em aberto

Resolvidas em 19/11/2026: estratégia de plataformas (ADR-001), ordem de plataformas (P1), backend em paralelo (P2) e criptografia de ponta a ponta adiada (P3).

Pendentes (não bloqueiam o `STACK.md`):

1. **Alinhamento com a documentação do backend:** formato do gateway, autenticação, IDs, erros e sinalização de mídia (seção 9.7). Também definir se o backend fica no mesmo monorepo (`services/`) ou em repositório separado.
2. **Servidor de mídia nas fases de desenvolvimento:** depende do plano do backend. Se o servidor de mídia em Rust não estiver pronto até a etapa E2, a recomendação é implementar a **nossa** sinalização no dev-server com P2P para poucos participantes, em vez de acoplar o cliente ao protocolo de um SFU de terceiros.
3. **Escopo do mobile:** confirmar a premissa P6 (companheiro).
4. **Cliente web no navegador:** confirmar a premissa P4 (fora do escopo inicial).

---

## Histórico de revisões

| Versão | Data | Mudanças |
|---|---|---|
| v0.1 | 19/11/2026 | Rascunho inicial: análise, ADR-001 a 003, camadas, contratos, plano |
| v1.0 | 19/11/2026 | Validação: Tauri no desktop + RN no mobile confirmados; ordem Windows → Mobile → macOS → Linux; backend em paralelo (nova seção 9.7 de governança do contrato); E2EE adiada; fases de mídia e plano de etapas reordenados |

---

*Fontes consultadas para o estado atual das tecnologias (nov/2026): changelog do Tauri (v2.12), documentação de releases do React Native e blog do React Native for Windows, bug tracker do WebKit (WebRTC no WebKitGTK, `getDisplayMedia` no WKWebView), discussões do wry/Tauri sobre backends de WebView e documentação das crates Rust da LiveKit (`libwebrtc`, `webrtc-sys`).*
