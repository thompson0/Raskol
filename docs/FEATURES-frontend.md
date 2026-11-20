# Drocsid — Funcionalidades

> **Status:** Rascunho v0.1, aguardando validação
> **Base:** `ARCHITECTURE.md` v1.0 (ordem de plataformas Windows → Mobile → macOS → Linux; backend em paralelo; E2EE adiada)
> **Próximo documento:** `STACK.md`, que vai escolher as tecnologias a partir das necessidades listadas aqui (seção 8)

---

## Sumário

1. [Como este documento funciona](#1-como-este-documento-funciona)
2. [Para quem é o produto](#2-para-quem-é-o-produto)
3. [Proposta de valor e diferenciais](#3-proposta-de-valor-e-diferenciais)
4. [Mapa de funcionalidades](#4-mapa-de-funcionalidades)
5. [Detalhamento por domínio](#5-detalhamento-por-domínio)
6. [Fora de escopo (por decisão)](#6-fora-de-escopo-por-decisão)
7. [O que o backend precisa entregar, por etapa](#7-o-que-o-backend-precisa-entregar-por-etapa)
8. [Necessidades que o STACK.md precisa resolver](#8-necessidades-que-o-stackmd-precisa-resolver)
9. [Questões para validação](#9-questões-para-validação)

---

## 1. Como este documento funciona

### 1.1 Origem das funcionalidades

- **Base definida pelo time:** chat, chamadas de voz e vídeo, compartilhamento de tela e captura de jogos.
- **Propostas deste documento:** todo o resto. Cada uma traz uma justificativa de produto (por que o usuário quer) e, quando relevante, uma justificativa técnica (por que é viável ou por que precisa ser feita de certo jeito). As propostas são marcadas com 💡.

### 1.2 Prioridades

| Nível | Significado |
|---|---|
| **MVP** | Sem isso não há produto utilizável. Entra nas etapas E1–E3 (Windows). |
| **Diferencial** | O que distingue o Drocsid. Entra na E4 e é o foco do portfólio. |
| **V1** | Esperado por quem já usa apps parecidos; entra assim que o MVP estabilizar. |
| **Futuro** | Faz sentido, mas só depois de V1. Mantido aqui para a arquitetura não impedir. |

As etapas (E0–E7) são as do `ARCHITECTURE.md`, seção 16.

### 1.3 Formato de cada funcionalidade

As funcionalidades principais usam o formato completo:

- **ID / Prioridade / Etapa / Plataformas**
- **Por quê:** justificativa de produto e técnica
- **Comportamento esperado**
- **Critérios de aceite:** verificáveis por teste
- **Dependências:** backend (contrato), nativo (Rust/RN) e outras funcionalidades

Funcionalidades simples e já conhecidas (editar mensagem, por exemplo) aparecem em formato de tabela.

---

## 2. Para quem é o produto

| Persona | Situação | O que mais importa |
|---|---|---|
| **O squad** | 3–5 amigos jogando juntos competitivo à noite | Voz estável e clara, push-to-talk que funciona dentro do jogo, consumo baixo de CPU (FPS do jogo não pode cair) |
| **O "streamer" de amigos** | Transmite a partida para quem está esperando a vez ou não tem o jogo | Transmissão nítida em 1080p60 com um clique, só com o áudio do jogo, sem travar o próprio jogo |
| **A comunidade** | Servidor com 50–500 pessoas de um jogo ou clã | Canais organizados, papéis e permissões, moderação, saber quem está jogando o quê |
| **Fora do PC** | No celular, no ônibus ou na cama | Acompanhar o chat, entrar na call do squad, assistir à transmissão de um amigo |

**Contexto de uso dominante:** o Drocsid fica aberto **ao lado de um jogo**. Isso vale como critério de desempate para várias decisões: se uma funcionalidade atrapalha o jogo, ela perde.

---

## 3. Proposta de valor e diferenciais

Funcionalidades de comunicação para gamers já existem. Os diferenciais propostos para o Drocsid são **de execução**, e cada um tem uma funcionalidade que o materializa:

| Diferencial | Funcionalidade que o prova |
|---|---|
| Transmitir um jogo é trivial e de alta qualidade | **STRM-02** Transmitir jogo com um clique (captura nativa, áudio só do jogo, encoder de hardware) |
| O app não rouba desempenho do jogo | **GAME-02** Modo jogo automático + metas de consumo do `ARCHITECTURE.md` |
| Momentos do jogo viram conversa | **GAME-03** Clipes instantâneos enviados direto no chat |
| A voz funciona do jeito que o jogador espera | **VOICE-03** Push-to-talk que não "rouba" a tecla do jogo + **VOICE-06** supressão de ruído |
| Transparência técnica | **DIAG-01** Painel de qualidade da chamada visível para o usuário |

Para um projeto de portfólio, esses itens também são os que melhor mostram engenharia: captura e codificação nativas, Rust, WebRTC e otimização medida.

---

## 4. Mapa de funcionalidades

| ID | Funcionalidade | Prioridade | Etapa | Plataformas | Backend | Nativo |
|---|---|---|---|---|---|---|
| **Conta e sessão** |
| ACC-01 | Cadastro e login | MVP | E1 | Todas | ✅ | Keychain |
| ACC-02 | Sessões e dispositivos conectados | V1 | E1+ | Todas | ✅ | — |
| ACC-03 | Perfil (avatar, nome, bio, banner) | MVP | E1 | Todas | ✅ | — |
| ACC-04 | Autenticação em dois fatores | V1 | — | Todas | ✅ | — |
| **Social** |
| SOC-01 | Amigos (pedidos, aceitar, remover, bloquear) | MVP | E1 | Todas | ✅ | — |
| SOC-02 | Presença (online, ausente, não perturbe, invisível) | MVP | E1 | Todas | ✅ | Detecção de inatividade |
| SOC-03 💡 | Atividade: "jogando X" detectado automaticamente | Diferencial | E4 | Desktop | ✅ | Detecção de processos |
| SOC-04 | Mensagens diretas e grupos de DM | MVP | E1 | Todas | ✅ | — |
| **Servidores (comunidades)** |
| SRV-01 | Criar servidor, convites, entrar e sair | MVP | E1 | Todas | ✅ | Deep link |
| SRV-02 | Canais de texto e voz, categorias, ordenação | MVP | E1 | Todas | ✅ | — |
| SRV-03 | Papéis e permissões | MVP (básico) / V1 (completo) | E1 | Todas | ✅ | — |
| SRV-04 | Moderação: expulsar, banir, apagar mensagens, silenciar em voz | MVP | E1–E2 | Todas | ✅ | — |
| SRV-05 | Registro de auditoria e modo lento | V1 | — | Todas | ✅ | — |
| **Mensagens** |
| MSG-01 | Enviar, editar e apagar mensagens | MVP | E1 | Todas | ✅ | — |
| MSG-02 | Formatação (markdown), menções, emojis | MVP | E1 | Todas | parcial | — |
| MSG-03 | Responder a mensagens e reações | MVP | E1 | Todas | ✅ | — |
| MSG-04 | Anexos e imagens | MVP | E1 | Todas | ✅ | — |
| MSG-05 | Prévia de links | V1 | — | Todas | ✅ (proxy) | — |
| MSG-06 | "Digitando…" | MVP | E1 | Todas | ✅ | — |
| MSG-07 | Não lidas e menções sincronizadas entre dispositivos | MVP | E1 | Todas | ✅ | — |
| MSG-08 | Busca | V1 | — | Todas | ✅ | — |
| MSG-09 | Mensagens fixadas | V1 | — | Todas | ✅ | — |
| MSG-10 | Threads | Futuro | — | Todas | ✅ | — |
| **Voz** |
| VOICE-01 | Canais de voz "entra e sai" (drop-in) | MVP | E2 | Todas | ✅ | — |
| VOICE-02 | Chamadas em DM (1:1 e grupo) | MVP | E2 | Todas | ✅ | CallKit (mobile) |
| VOICE-03 | Push-to-talk global e detecção de voz | MVP | E2 | Desktop | — | **Hook de teclado/mouse** |
| VOICE-04 | Mudo, ensurdecer, indicador de fala | MVP | E2 | Todas | ✅ | — |
| VOICE-05 | Volume por pessoa | MVP | E2 | Todas | — | — |
| VOICE-06 💡 | Supressão de ruído (teclado, ventoinha) | Diferencial | E2 / E7 | Todas | — | WASM → nativo |
| VOICE-07 | Escolha e troca de dispositivos a quente, teste de microfone | MVP | E2 | Todas | — | — |
| VOICE-08 💡 | Atenuação (ducking) do áudio de transmissões quando alguém fala | V1 | — | Todas | — | — |
| **Vídeo** |
| VID-01 | Câmera em chamadas e canais de voz | MVP | E3 | Todas | ✅ | — |
| VID-02 | Layout em grade e foco, assinatura seletiva | MVP | E3 | Todas | ✅ | — |
| VID-03 | Desfoque de fundo | Futuro | — | Desktop | — | GPU |
| **Transmissão de tela e jogos** |
| STRM-01 | Compartilhar tela ou janela | MVP | E3 | Desktop | ✅ | WebView (M1) |
| STRM-02 💡 | **Transmitir jogo com um clique** | Diferencial | E4 | Windows → macOS → Linux | ✅ | **Captura + encoder** |
| STRM-03 💡 | Áudio só do aplicativo transmitido | Diferencial | E4 | Windows → macOS → Linux | — | **Loopback por processo** |
| STRM-04 | Presets de qualidade para quem transmite | MVP / Diferencial | E3 / E4 | Desktop | ✅ | Encoder |
| STRM-05 | Assistir transmissões, escolher qualidade, várias ao mesmo tempo | MVP | E3 | Todas | ✅ | — |
| STRM-06 💡 | Janela destacada / picture-in-picture para assistir | V1 | — | Desktop, mobile | — | Multi-janela |
| **Jogos** |
| GAME-01 💡 | Detecção de jogos em execução | Diferencial | E4 | Desktop | ✅ (catálogo) | Lista de processos |
| GAME-02 💡 | Modo jogo automático | Diferencial | E4 | Desktop | — | Detecção de tela cheia |
| GAME-03 💡 | Clipes instantâneos (últimos N segundos) | Diferencial (V1 do diferencial) | E4+ | Desktop | ✅ (upload) | **Buffer do encoder** |
| GAME-04 💡 | Procurar grupo (LFG) por jogo | Futuro | — | Todas | ✅ | — |
| GAME-05 💡 | Agendar sessões de jogo com lembrete | Futuro | — | Todas | ✅ | Notificações |
| **Notificações** |
| NOTIF-01 | Notificações nativas no desktop | MVP | E1 | Desktop | — | ✅ |
| NOTIF-02 | Push no mobile | MVP (mobile) | E5 | Mobile | ✅ | APNs/FCM |
| NOTIF-03 | Configurações por servidor e canal | MVP | E1 | Todas | ✅ | — |
| NOTIF-04 💡 | Silenciar notificações durante jogo em tela cheia | Diferencial | E4 | Desktop | — | Integra GAME-02 |
| **Aplicativo desktop** |
| APP-01 | Bandeja do sistema, minimizar para bandeja | MVP | E0–E1 | Desktop | — | ✅ |
| APP-02 | Iniciar com o sistema | MVP | E1 | Desktop | — | ✅ |
| APP-03 | Atualização automática | MVP | E1 | Desktop | infra | ✅ |
| APP-04 | Links de convite abrindo o app | MVP | E1 | Todas | — | ✅ |
| **Configurações, acessibilidade, idioma** |
| SET-01 | Configurações de áudio, vídeo, atalhos, aparência | MVP | E1–E3 | Todas | parcial | — |
| SET-02 | Acessibilidade | MVP (base) | E1 | Todas | — | — |
| SET-03 | Idiomas: português e inglês | MVP | E1 | Todas | — | — |
| **Diagnóstico** |
| DIAG-01 💡 | Painel de qualidade da chamada | MVP | E2 | Todas | — | Estatísticas |
| DIAG-02 | Relatório de problema com logs | V1 | — | Todas | ✅ | Logs nativos |
| **Mobile** |
| MOB-01 | Chamadas integradas ao sistema (CallKit / ConnectionService) | MVP (mobile) | E5 | Mobile | ✅ | ✅ |
| MOB-02 | Áudio da chamada em segundo plano | MVP (mobile) | E5 | Mobile | — | ✅ |
| MOB-03 | Compartilhar a tela do celular | Futuro (avaliar) | — | Mobile | ✅ | ReplayKit / MediaProjection |
| **Futuro** |
| FUT-01 | Criptografia de ponta a ponta em chamadas | Futuro | — | Todas | ✅ | ✅ |
| FUT-02 | Bots e API pública | Futuro | — | — | ✅ | — |
| FUT-03 | Soundboard | Futuro (avaliar) | — | Todas | ✅ | — |
| FUT-04 | Cliente web no navegador | Futuro | — | Web | — | — |

---

## 5. Detalhamento por domínio

### 5.1 Conta e sessão

#### ACC-01 — Cadastro e login
- **Prioridade:** MVP · **Etapa:** E1 · **Plataformas:** todas
- **Por quê:** pré-requisito de tudo. Do lado técnico, o token precisa ficar no armazenamento seguro do SO (ver `ARCHITECTURE.md` §13).
- **Comportamento:** cadastro com e-mail, nome de usuário e senha; verificação de e-mail; login; "esqueci a senha"; sessão persistente até logout ou revogação. O app abre direto na última tela usada se a sessão for válida.
- **Critérios de aceite:**
  - O token não aparece em `localStorage`, logs ou arquivos de configuração em texto puro.
  - Abrir o app com sessão válida não mostra tela de login.
  - Token expirado ou revogado leva ao login sem travar o app nem perder rascunhos locais.
- **Dependências:** backend (endpoints de auth, renovação de token, revogação); nativo (keychain via Rust / Keychain/Keystore no mobile).
- **Em aberto com o backend:** formato do token (curta duração + refresh, ou sessão opaca) e se haverá login social (Google, Discord, Steam). 💡 Login com **Steam** combina com o público, mas pode ficar para V1.

#### ACC-02 — Sessões e dispositivos conectados *(V1)*
Lista dos dispositivos com sessão ativa (tipo, sistema, última atividade) e opção de encerrar cada um. Depende de o backend expor as sessões.

#### ACC-03 — Perfil
Avatar, nome de exibição, bio e banner. Imagens são redimensionadas e comprimidas **no cliente** antes do upload, o que economiza banda e armazenamento.

#### ACC-04 — Autenticação em dois fatores *(V1)*
TOTP (aplicativo autenticador) e códigos de recuperação.

### 5.2 Social

#### SOC-01 — Amigos
Pedidos por nome de usuário, aceitar e recusar, remover e bloquear. Usuários bloqueados não mandam DM nem pedidos, e suas mensagens em servidores ficam ocultas (com opção "mostrar").

#### SOC-02 — Presença
- **Comportamento:** online, ausente (automático após inatividade), não perturbe e invisível. Fechar o app para a bandeja **não** deixa o usuário offline.
- **Detalhe técnico:** a inatividade é medida pelo SO (último input do sistema), não pela janela do app. Isso evita marcar como "ausente" alguém que está jogando há uma hora sem tocar no Drocsid.
- **Dependências:** gateway (eventos de presença com assinatura preguiçosa, ver `ARCHITECTURE.md` §9.3).

#### SOC-03 💡 — Atividade: "jogando X"
- **Prioridade:** Diferencial · **Etapa:** E4 · **Plataformas:** desktop
- **Por quê:** é a informação social mais útil para um gamer ("quem está jogando o quê agora?"). Também alimenta LFG (GAME-04) e o "Transmitir jogo" (STRM-02).
- **Comportamento:** usa GAME-01 para mostrar "Jogando *Nome do Jogo* há 32 min" no perfil e na lista de membros. Pode ser desligada globalmente ou por jogo.
- **Critérios de aceite:** a atividade aparece em até 15 s após o jogo abrir e some em até 15 s após fechar; com a opção desligada, nada é enviado ao servidor.
- **Dependências:** GAME-01; contrato (campo de atividade na presença).

#### SOC-04 — Mensagens diretas e grupos de DM
Conversas 1:1 e grupos pequenos (até 10 pessoas), com as mesmas capacidades de mensagem dos canais (§5.4) e chamadas (VOICE-02).

### 5.3 Servidores

#### SRV-01 — Criar servidor e convites
Criar servidor (nome e ícone), gerar convite com validade e limite de usos, entrar por link (`drocsid://invite/…` e link web que redireciona). Ao entrar, o usuário cai no canal padrão.

#### SRV-02 — Canais e categorias
Canais de texto e de voz agrupados em categorias recolhíveis, com ordenação por arrastar (para quem tem permissão).

#### SRV-03 — Papéis e permissões
- **MVP:** papéis com cor e um conjunto pequeno de permissões (gerenciar servidor, gerenciar canais, expulsar/banir, gerenciar mensagens, falar, transmitir, mencionar todos).
- **V1:** permissões por canal (sobrescritas por papel e por membro).
- **Detalhe técnico:** o cliente calcula as permissões efetivas localmente, com a mesma regra do servidor, para esconder ações proibidas da UI. **O servidor continua sendo a autoridade.** A função de cálculo fica no `core` e é coberta por testes com os mesmos casos usados no backend (fixtures compartilhadas).

#### SRV-04 — Moderação básica
Expulsar, banir (com opção de apagar mensagens recentes), apagar mensagens de outros, silenciar e desconectar alguém da voz.

#### SRV-05 — Auditoria e modo lento *(V1)*
Registro de ações administrativas; limite de uma mensagem a cada N segundos por canal.

### 5.4 Mensagens

#### MSG-01 a MSG-04 — Núcleo do chat

| ID | Comportamento esperado | Detalhes técnicos |
|---|---|---|
| MSG-01 | Enviar com Enter; editar a própria mensagem (marca "editada"); apagar com confirmação | Envio otimista com `nonce` (`ARCHITECTURE.md` §9.4); mensagem com falha fica marcada e permite reenviar |
| MSG-02 | Negrito, itálico, código, blocos de código com destaque de sintaxe, spoiler, citação; menções a usuários, papéis e canais; emojis com autocompletar | Parser de markdown **restrito e seguro** (sem HTML); parsing com cache por mensagem para não reprocessar a cada render |
| MSG-03 | Responder (com prévia da mensagem original); reações com emoji e contador | Reações agregadas no servidor; o cliente atualiza de forma otimista |
| MSG-04 | Arrastar e soltar, colar imagem, múltiplos arquivos; prévia de imagens e vídeos curtos no chat | Upload direto para armazenamento de objetos com URL pré-assinada (sem passar pelo servidor de API); compressão opcional de imagens no cliente; limite de tamanho informado pelo servidor |

**Critérios de aceite do chat:**
- Rolar um canal com 10 mil mensagens carregadas sob demanda mantém a rolagem fluida (lista virtualizada).
- A mensagem enviada aparece instantaneamente; a confirmação do servidor não causa "pulo" visual.
- Ao voltar de uma queda de conexão, nenhuma mensagem fica faltando nem duplicada.

#### MSG-05 — Prévia de links *(V1)*
Título, descrição e imagem do link, gerados **pelo backend** (proxy). O cliente nunca acessa o site diretamente, o que protege o IP do usuário.

#### MSG-06 — "Digitando…"
Enviado no máximo a cada ~8 s enquanto o usuário digita; expira sozinho no cliente. Só é entregue a quem está vendo o canal.

#### MSG-07 — Não lidas e menções
Canal em negrito quando há mensagens não lidas; contador de menções em canais e servidores; separador "novas mensagens" ao abrir. O estado de leitura é **sincronizado entre dispositivos** (ler no celular limpa no PC).

#### MSG-08 a MSG-10
Busca com filtros (de, em, contém anexo, data) no V1; mensagens fixadas no V1; threads no futuro. Todas dependem principalmente do backend.

### 5.5 Voz

#### VOICE-01 — Canais de voz "entra e sai"
- **Prioridade:** MVP · **Etapa:** E2 · **Plataformas:** todas (Windows primeiro)
- **Por quê:** é o principal modo de uso dos squads: o canal fica "aberto" e as pessoas entram e saem sem chamar ninguém.
- **Comportamento:** clicar no canal conecta; a lista de participantes aparece abaixo do canal na barra lateral para todos do servidor, mesmo os que não estão conectados; um painel inferior mostra conexão, mudo, ensurdecer e desconectar. Trocar de canal de voz é instantâneo (sai de um, entra no outro). O usuário só pode estar em uma voz por vez.
- **Critérios de aceite:**
  - Do clique até ouvir os outros: ≤ 1 s na mesma região.
  - Uma queda de rede de até 10 s reconecta sozinha, sem ação do usuário.
  - Abrir uma segunda instância/dispositivo na mesma voz exibe aviso e permite migrar a conexão.
- **Dependências:** contrato de sinalização (`ARCHITECTURE.md` §9.5); servidor de mídia; `MediaEngine`.

#### VOICE-02 — Chamadas em DM
Ligar para um amigo ou grupo de DM: toca no destinatário (som + notificação), aceitar ou recusar, tempo limite. No mobile, integra com a tela de chamada do sistema (MOB-01).

#### VOICE-03 — Push-to-talk global e detecção de voz
- **Prioridade:** MVP · **Etapa:** E2 · **Plataformas:** desktop
- **Por quê:** muitos jogadores usam push-to-talk (PTT) para não transmitir barulho ou conversas paralelas. **Precisa funcionar com o jogo em foco.**
- **Por quê técnico:** a API comum de atalhos globais do Windows (`RegisterHotKey`, usada pelo plugin padrão do Tauri) **consome** a tecla (o jogo deixa de recebê-la) e **não informa quando a tecla é solta**, o que inviabiliza o "segurar para falar". O PTT precisa de um **hook de entrada de baixo nível no processo Rust**, que observe teclado e botões laterais do mouse sem bloquear o evento.
- **Comportamento:**
  - Modo **Detecção de voz** (padrão): transmite quando o volume passa de um limiar ajustável, com medidor ao vivo.
  - Modo **Push-to-talk**: transmite só enquanto a tecla ou botão do mouse está pressionado; atraso de liberação configurável (~200 ms por padrão, para não cortar o fim da frase); som opcional ao ativar e desativar.
  - Atalhos globais adicionais: alternar mudo e ensurdecer.
- **Critérios de aceite:**
  - Pressionar a tecla de PTT dentro de um jogo em tela cheia ativa a transmissão, e o jogo continua recebendo a tecla.
  - Latência entre pressionar e começar a transmitir ≤ 30 ms (medida no cliente).
  - Botões laterais do mouse (Mouse 4/5) podem ser usados.
- **Limitação conhecida (Windows):** se o jogo roda como administrador e o Drocsid não, o SO bloqueia a observação das teclas (proteção UIPI). O app deve **detectar e avisar** ("o jogo está rodando como administrador; o push-to-talk pode não funcionar"), sem pedir privilégios elevados por padrão.
- **Dependências:** nativo (hook de entrada em Rust; equivalentes no macOS exigem permissão de Monitoramento de Entrada; no Linux/Wayland, via portal de atalhos globais, com suporte variável).

#### VOICE-04 — Mudo, ensurdecer e indicador de fala
Mudo (não transmite), ensurdecer (não transmite nem ouve), estados visíveis para todos. Indicador de fala com contorno no avatar, atualizado a ~10–15 Hz e sem re-render global (`ARCHITECTURE.md` §10).

#### VOICE-05 — Volume por pessoa
De 0% a 200% por participante, salvo localmente e lembrado entre sessões. Também é possível silenciar alguém só para si.

#### VOICE-06 💡 — Supressão de ruído
- **Prioridade:** Diferencial · **Etapa:** E2 (versão WebView) → E7 (versão nativa) · **Plataformas:** todas
- **Por quê:** teclado mecânico, ventoinha e cliques de mouse são os ruídos típicos do público e os que mais incomodam em calls de jogo. Supressão por rede neural remove esses sons muito melhor que a supressão tradicional do WebRTC.
- **Por quê técnico:** precisa ser **leve**, porque roda em tempo real ao lado do jogo. Plano: na fase WebView, um modelo pequeno compilado para WebAssembly rodando num AudioWorklet (fora da thread principal); na fase de voz nativa (M4), o mesmo modelo em Rust, com menos overhead. O modelo exato será escolhido no `STACK.md`.
- **Comportamento:** liga e desliga em um clique (ligado por padrão); quando ligado, desativa a supressão de ruído nativa do WebRTC para não processar duas vezes (o cancelamento de eco continua ativo).
- **Critérios de aceite:** custo de CPU ≤ 1–2% de um núcleo; latência adicionada ≤ 20 ms; teste com gravações de teclado mecânico mostra redução perceptível (avaliação A/B com o time).

#### VOICE-07 — Dispositivos
Escolha de entrada e saída; troca a quente ao conectar ou desconectar um headset (sem sair da chamada); "seguir o padrão do sistema"; teste de microfone com retorno de áudio.

#### VOICE-08 💡 — Atenuação de transmissões *(V1)*
Quando alguém fala na call, o áudio das transmissões que o usuário está assistindo abaixa automaticamente (por exemplo, para 30%) e volta depois. Evita que o som do jogo de um amigo atrapalhe a conversa.

### 5.6 Vídeo

#### VID-01 — Câmera
Ligar e desligar câmera em DMs e canais de voz; prévia antes de ligar; escolha de dispositivo. Envia em **simulcast** (três qualidades) para que cada pessoa receba a resolução adequada ao tamanho em que está vendo.

#### VID-02 — Layout e assinatura seletiva
- Grade automática; clicar em alguém coloca a pessoa em foco.
- Participantes fora da tela **não são assinados** (banda zero); tiles pequenos recebem a camada baixa.
- **Critério de aceite:** com 10 câmeras ligadas e 4 visíveis, o cliente baixa vídeo de apenas 4.

#### VID-03 — Desfoque de fundo *(Futuro)*
Custa GPU e compete com o jogo; não é prioridade para o público.

### 5.7 Transmissão de tela e jogos

#### STRM-01 — Compartilhar tela ou janela
- **Prioridade:** MVP · **Etapa:** E3 · **Plataformas:** desktop (Windows primeiro)
- **Por quê:** é a base do produto. Na fase M1 usa o seletor da WebView (`getDisplayMedia`) e, depois, migra para a captura nativa sem mudar a experiência.
- **Comportamento:** botão "Transmitir" no painel de voz; seletor com miniaturas de telas e janelas; a transmissão aparece como um tile "AO VIVO" para os outros, que escolhem se querem assistir (assistir não é automático, o que economiza banda).
- **Privacidade:** o próprio Drocsid é excluído da captura de tela inteira; um indicador permanente mostra que há transmissão ativa.
- **Critérios de aceite:** começar a transmitir leva no máximo 2 cliques após abrir o seletor; parar de transmitir libera a captura imediatamente.

#### STRM-02 💡 — Transmitir jogo com um clique
- **Prioridade:** Diferencial · **Etapa:** E4 (Windows), E6 (macOS), E7 (Linux) · **Plataformas:** desktop
- **Por quê (produto):** é o "momento uau" do Drocsid. O jogador está na call, o jogo está aberto, e aparece um botão **"Transmitir *Nome do Jogo*"**. Um clique e os amigos estão assistindo, em boa qualidade, ouvindo só o jogo.
- **Por quê (técnico):** é onde o motor nativo (ADR-002, fase M2) se paga:
  - **Captura** da janela do jogo pelas APIs oficiais (Windows Graphics Capture), sem injeção (sem risco de anti-cheat).
  - **Frame na GPU do início ao fim:** captura → conversão de cor → encoder de hardware (NVENC/AMF/Quick Sync), sem cópia para a CPU.
  - **Áudio só do jogo** (STRM-03).
  - Encoder com perfil de **baixa latência** e controle de taxa adaptado à rede.
- **Comportamento:**
  - Quando GAME-01 detecta um jogo e o usuário está em voz, o painel mostra "Transmitir *Jogo*" com o ícone do jogo.
  - Um clique inicia com o preset padrão (STRM-04); clicar com o botão direito abre as opções.
  - Se o jogo for minimizado, a transmissão mostra uma tela "pausado" em vez de congelar.
  - Se o jogo fechar, a transmissão termina sozinha com aviso.
- **Critérios de aceite:**
  - 1080p60 transmitido com encoder de hardware gera **queda de FPS no jogo ≤ 5%** em relação a não transmitir (medido em cenário de referência).
  - Uso de CPU do Drocsid durante a transmissão: meta ≤ 5% em CPU de 6 núcleos (a calibrar).
  - Latência de captura até a exibição: ≤ 200 ms na mesma região (`ARCHITECTURE.md` §2).
  - Sem GPU com encoder compatível, o app cai para codificação em software com preset reduzido (720p30) e avisa o usuário.
- **Notas:**
  - No Windows 10, o SO desenha uma borda amarela na janela capturada; no Windows 11, ela pode ser removida.
  - Jogos em **tela cheia exclusiva** antigos podem não ser capturáveis por janela; nesse caso, o fallback é capturar o monitor inteiro, com aviso.
- **Dependências:** GAME-01, STRM-03, STRM-04; motor nativo (`drocsid-capture`, `drocsid-media`); contrato com múltiplas sessões de mídia por usuário (`ARCHITECTURE.md` §9.5).

#### STRM-03 💡 — Áudio só do aplicativo transmitido
- **Por quê:** transmitir o áudio do sistema inteiro vaza notificações, música e, pior, **a própria call** (eco para os amigos). Capturar só o processo do jogo resolve.
- **Técnico:** loopback de áudio por processo no Windows (disponível a partir do Windows 10 versão 2004; confirmar na prototipagem); ScreenCaptureKit no macOS; PipeWire no Linux.
- **Critério de aceite:** com música tocando em outro app e a call ativa, quem assiste ouve apenas o jogo.
- **Fallback (fase M1 / WebView):** sem áudio ou com o áudio do sistema, com aviso explícito.

#### STRM-04 — Presets de qualidade
| Preset | Resolução / FPS | Uso |
|---|---|---|
| Economia | 720p30 | Rede ou PC fracos |
| Padrão | 1080p30 | Telas e jogos lentos |
| Jogo fluido | 1080p60 | Jogos rápidos (padrão do STRM-02) |
| Alta | 1440p60 | Rede e GPU fortes |

O app sugere o preset a partir da GPU detectada e da banda medida, e reduz sozinho a resolução ou o FPS se a rede piorar (preferindo manter FPS em jogos e nitidez em telas de texto, por meio da "dica de conteúdo" da trilha de vídeo).

#### STRM-05 — Assistir transmissões
- Clique no tile "AO VIVO" para assistir; o espectador escolhe a qualidade (automática por padrão).
- Assistir a **várias** transmissões ao mesmo tempo (em grade), com áudio de cada uma controlável separadamente (volume da transmissão separado do volume da voz).
- Contagem de espectadores visível para quem transmite.
- No mobile (E5), assistir é suportado desde o início.

#### STRM-06 💡 — Janela destacada / picture-in-picture *(V1)*
Destacar uma transmissão para uma janela própria (por exemplo, no segundo monitor) que continua aberta ao navegar pelo app. No mobile, picture-in-picture do sistema.

### 5.8 Jogos

#### GAME-01 💡 — Detecção de jogos
- **Prioridade:** Diferencial · **Etapa:** E4 · **Plataformas:** desktop
- **Por quê:** alimenta SOC-03 (atividade), STRM-02 (transmitir jogo), GAME-02 (modo jogo) e NOTIF-04.
- **Técnico:** o processo Rust compara periodicamente (a cada ~10–15 s, com custo desprezível) a lista de processos em execução com um **catálogo de executáveis de jogos** fornecido pelo backend (sincronizado e guardado em cache). Sem injeção e sem ler a memória de outros processos.
- **Comportamento:** jogos reconhecidos aparecem com nome e ícone. O usuário pode **adicionar manualmente** um executável não reconhecido e **ocultar** qualquer jogo.
- **Dependências:** backend (catálogo de jogos e endpoint de sincronização); nativo (enumeração de processos por SO).

#### GAME-02 💡 — Modo jogo automático
- **Por quê:** é a forma concreta de cumprir "não roubar desempenho do jogo".
- **Gatilho:** jogo detectado **e** em primeiro plano (ou janela em tela cheia).
- **Efeitos:**
  - A UI do Drocsid suspende animações e renderizações não essenciais (se estiver visível em outro monitor, continua funcional, porém sem animações).
  - Os tiles de vídeo recebidos passam para a camada baixa, exceto o que está em foco.
  - Notificações viram silenciosas (NOTIF-04).
  - O áudio da voz recebe prioridade de thread.
- **Configurável:** automático (padrão), sempre ligado ou desligado.
- **Critério de aceite:** com o modo jogo ativo e o app na bandeja, o consumo de CPU do Drocsid em uma call de voz não passa da meta do `ARCHITECTURE.md` (≤ 2–3% de um núcleo).

#### GAME-03 💡 — Clipes instantâneos
- **Prioridade:** Diferencial (logo após o STRM-02) · **Etapa:** E4+ · **Plataformas:** desktop
- **Por quê (produto):** "você viu isso?!". Momentos de jogo viram conteúdo do chat, gerando engajamento orgânico no app.
- **Por quê (técnico):** com a captura e o encoder de hardware já existentes (STRM-02), o custo marginal é pequeno. O app mantém na memória um **buffer circular com os últimos N segundos já codificados** (não frames crus) e, ao apertar o atalho, grava esse trecho em um arquivo MP4 **sem recodificar**.
- **Comportamento:**
  - Recurso **opcional** (desligado por padrão); quando ligado, mostra o uso de memória estimado.
  - Atalho global (padrão `Alt+F10`, configurável) salva os últimos 30 s (configurável: 15–120 s), com aviso discreto.
  - Biblioteca de clipes no app: assistir, cortar início e fim (sem recodificar quando possível) e **enviar no chat** em um clique.
- **Custo estimado:** 30 s a 1080p60 em ~12 Mbps ≈ 45 MB de RAM no buffer.
- **Restrições técnicas:**
  - Placas de vídeo de consumo limitam o número de sessões simultâneas de encoder. Se o usuário estiver transmitindo e gravando ao mesmo tempo, o desenho deve **reaproveitar a mesma captura** e, se possível, o mesmo fluxo codificado.
  - O corte sem recodificação só acontece em quadros-chave, então o início do clipe pode variar em até um intervalo de quadro-chave.
- **Dependências:** STRM-02 (pipeline nativo), backend (limite de tamanho e armazenamento de anexos de vídeo), MSG-04.

#### GAME-04 💡 — Procurar grupo (LFG) *(Futuro)*
Em um servidor, um canal especial em que o usuário publica "procurando 2 para *Jogo*, ranqueada, ouro" e os interessados entram na voz com um clique. Usa GAME-01 para preencher o jogo automaticamente.

#### GAME-05 💡 — Agendar sessões de jogo *(Futuro)*
Eventos no servidor ("Raid quinta 21h") com confirmação de presença e lembrete por notificação, convertidos para o fuso de cada participante.

### 5.9 Notificações

| ID | Comportamento |
|---|---|
| NOTIF-01 | Notificações nativas do SO para DMs e menções; clicar leva à mensagem; badge no ícone da bandeja e da barra de tarefas |
| NOTIF-02 | Push no mobile (E5), com o conteúdo da mensagem quando permitido e agrupamento por conversa |
| NOTIF-03 | Por servidor e canal: todas as mensagens, só menções ou nada; silenciar por um período |
| NOTIF-04 💡 | Durante o modo jogo: sem som e sem pop-up; as notificações acumulam e aparecem num resumo quando o jogo sai do primeiro plano |

Regra geral: notificação de um dispositivo ativo **não** dispara push no celular (exige que o backend saiba qual sessão está ativa).

### 5.10 Aplicativo desktop

| ID | Comportamento |
|---|---|
| APP-01 | Fechar a janela minimiza para a bandeja (configurável); menu da bandeja com status, mudo e ensurdecer |
| APP-02 | Iniciar com o sistema, minimizado (configurável; ligado por padrão após perguntar no primeiro uso) |
| APP-03 | Atualização baixada em segundo plano e aplicada ao reiniciar; **nunca** reinicia durante uma chamada |
| APP-04 | Links `drocsid://` e links web de convite abrem o app na tela certa |

### 5.11 Configurações, acessibilidade e idioma

- **SET-01:** áudio (dispositivos, modo de entrada, supressão de ruído), vídeo, transmissão (preset padrão), atalhos, notificações, aparência (tema claro e escuro, densidade compacta), privacidade (atividade, quem pode mandar DM).
- **SET-02 (acessibilidade):** navegação completa por teclado; rótulos para leitores de tela; contraste AA; respeito à preferência "reduzir movimento" do SO; tamanho de fonte ajustável.
- **SET-03 (idioma):** português (Brasil) e inglês desde o MVP. Todo texto da UI passa por chaves de tradução desde o primeiro commit, porque adicionar isso depois é caro. Datas e números formatados conforme o idioma.

### 5.12 Diagnóstico

#### DIAG-01 💡 — Painel de qualidade da chamada
- **Por quê:** quando a call "fica robótica", o jogador quer saber se o problema é dele, do amigo ou do servidor. O painel também serve de vitrine técnica para o portfólio.
- **Comportamento:** ícone de sinal no painel de voz (verde, amarelo, vermelho); ao abrir, mostra ping, perda de pacotes, jitter, bitrate de envio e recebimento, codec, **encoder em uso (hardware ou software)**, resolução e FPS reais da transmissão. Gráfico dos últimos 60 s.
- **Dependências:** estatísticas da `MediaEngine` (`ARCHITECTURE.md` §14).

#### DIAG-02 — Relatório de problema *(V1)*
"Relatar problema" anexa logs recentes (sem conteúdo de mensagens) e informações do sistema, com consentimento explícito.

### 5.13 Mobile (E5)

| ID | Comportamento |
|---|---|
| MOB-01 | Chamadas recebidas aparecem na tela de chamada do sistema; atender pela tela bloqueada; integração com fone Bluetooth |
| MOB-02 | A call continua com o app em segundo plano ou com a tela desligada; troca automática para o fone ao conectar |
| MOB-03 | *(Futuro, avaliar)* Transmitir a tela do celular para jogos mobile; exige extensões nativas específicas no iOS e no Android |

O escopo do mobile segue a premissa P6 do `ARCHITECTURE.md`: chat, voz, vídeo, notificações e **assistir** transmissões.

---

## 6. Fora de escopo (por decisão)

| Item | Motivo |
|---|---|
| **Overlay dentro do jogo** (chat e voz desenhados sobre o jogo) | Exige injeção no processo do jogo, com risco de banimento por anti-cheat (`ARCHITECTURE.md` ADR-002). Reavaliar só se surgir uma abordagem sem injeção. |
| **Captura por injeção / hook gráfico** | Mesmo motivo. Usamos apenas as APIs oficiais de captura. |
| **Gravar chamadas de outras pessoas** | Questões de privacidade e consentimento; os clipes (GAME-03) gravam só a própria tela e o áudio do próprio jogo. |
| **Monetização (assinaturas, itens pagos)** | Projeto de portfólio; não influencia a arquitetura agora. |
| **Atividades e jogos embutidos no app** | Escopo grande, fora do diferencial. |

---

## 7. O que o backend precisa entregar, por etapa

Resumo para alinhar com o dev do backend (ver `ARCHITECTURE.md` §9.7). Cada linha vira itens no contrato v0/v1.

| Etapa | Funcionalidades | O que o backend precisa expor |
|---|---|---|
| **E1** | ACC-01, ACC-03, SOC-01, SOC-02, SOC-04, SRV-01–04, MSG-01–04, MSG-06, MSG-07, NOTIF-03 | Autenticação e renovação de token; usuários e perfis; amizades e bloqueios; servidores, canais, categorias, convites; papéis e permissões; mensagens (CRUD, paginação por cursor, `nonce`); reações; upload com URL pré-assinada; estado de leitura sincronizado; configurações de notificação; gateway com `READY`, eventos, presença, "digitando" e retomada de sessão |
| **E2** | VOICE-01–05, VOICE-07, SRV-04 (voz), DIAG-01 | Estados de voz (quem está em qual canal, mudo, ensurdecido); atribuição de servidor de mídia com token; sinalização de mídia; chamadas em DM (tocar, aceitar, recusar, tempo limite); moderação em voz |
| **E3** | VID-01–02, STRM-01, STRM-04, STRM-05 | Tracks com metadados (`source`, camadas); simulcast e assinatura seletiva no servidor de mídia; permissão "transmitir"; contagem de espectadores |
| **E4** | STRM-02, STRM-03, GAME-01–03, SOC-03, NOTIF-04 | **Várias sessões de mídia por usuário**; catálogo de jogos com sincronização; campo de atividade na presença; anexos de vídeo maiores (clipes) |
| **E5** | NOTIF-02, MOB-01–02 | Registro de tokens de push; envio de push (APNs/FCM) com regra de "dispositivo ativo"; payload de chamada recebida (VoIP push no iOS) |
| **V1** | ACC-02, ACC-04, SRV-05, MSG-05, MSG-08, MSG-09 | Sessões e dispositivos; 2FA; auditoria; modo lento; proxy de prévia de links; busca; fixados |

---

## 8. Necessidades que o STACK.md precisa resolver

Cada item abaixo é uma decisão de tecnologia gerada por uma funcionalidade:

| Necessidade | Gerada por |
|---|---|
| Framework de UI e roteamento para React (DOM) no desktop | Todo o app |
| Gerenciamento de estado com seletores granulares | MSG-*, VOICE-04, `ARCHITECTURE.md` §10 |
| Lista virtualizada performática | MSG-01, membros, servidores |
| Parser de markdown seguro e destaque de sintaxe leve | MSG-02 |
| Linguagem de schema + geradores TS e Rust; formato binário do gateway | `ARCHITECTURE.md` §9 |
| Cache local persistente (desktop e mobile) | MSG-07, inicialização rápida |
| Internacionalização | SET-03 |
| Hook de entrada de baixo nível em Rust (Windows/macOS/Linux) | VOICE-03 |
| Modelo de supressão de ruído (WASM e nativo) | VOICE-06 |
| Bindings de libwebrtc em Rust, captura por SO, encoders de hardware | STRM-02, STRM-03, GAME-03 |
| Mux de MP4 sem recodificação | GAME-03 |
| Enumeração de processos multiplataforma | GAME-01 |
| WebRTC, CallKit/ConnectionService e push no React Native | VOICE-02, MOB-01, NOTIF-02 |
| Ferramentas de teste (unitário, componentes, E2E Tauri, bancada de mídia) | `ARCHITECTURE.md` §15 |
| Monorepo, build e CI com runners Windows (e depois macOS) | `ARCHITECTURE.md` §7 |

---

## 9. Questões para validação

1. **Diferenciais:** concordam com STRM-02 (transmitir jogo), GAME-02 (modo jogo), GAME-03 (clipes), VOICE-03 (PTT que não rouba a tecla) e VOICE-06 (supressão de ruído) como o "núcleo de portfólio"? Algum deve sair ou entrar?
2. **Clipes (GAME-03):** entram junto com o STRM-02 na E4 ou logo depois?
3. **Login social:** Steam e/ou Google no MVP, ou só e-mail e senha?
4. **Funcionalidades futuras:** LFG (GAME-04), agendamento (GAME-05) e soundboard (FUT-03) fazem sentido para vocês? Alguma deveria subir de prioridade?
5. **Tamanho dos servidores:** a premissa de comunidades de até ~500 membros está adequada? (Influencia presença, lista de membros e permissões.)
6. **Escopo do mobile:** confirmar a premissa P6 (companheiro, sem transmitir a tela no início).

---

## Histórico de revisões

| Versão | Data | Mudanças |
|---|---|---|
| v0.1 | 19/11/2026 | Rascunho inicial: personas, diferenciais, mapa de funcionalidades, detalhamento, fora de escopo, dependências do backend e necessidades para o `STACK.md` |
