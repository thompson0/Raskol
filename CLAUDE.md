# Drocsid

Plataforma de comunicação em tempo real para gamers (comunidades, chat, voz, vídeo, compartilhamento de tela e transmissão de jogos), com foco em baixa latência, baixo consumo de CPU, memória e rede enquanto um jogo está rodando, e custo de egress baixo no servidor. Projeto de portfólio entre amigos.

## Documentação (fonte da verdade)

@docs/ARCHITECTURE.md
@docs/FEATURES.md

- `docs/ARCHITECTURE.md` é a arquitetura unificada (frontend + backend). Em caso de conflito, ela prevalece sobre `01-arquitetura.md`, `ARCHITECTURE-frontend.md` e os demais documentos de origem.
- `docs/FEATURES.md` unificado ainda não existe; até lá, as fontes são `FEATURES-frontend.md` e `03-features.md`.
- `docs/STACK.md` unificado ainda não existe. A stack do backend está em `02-stack.md`; a do frontend está pendente. Não escolha bibliotecas por conta própria: proponha alternativas com prós e contras e espere a decisão.

## Decisões já validadas (ARCHITECTURE.md §3)

- Produto: **comunidade desde o MVP** (comunidades, canais, DMs, amigos, chat persistente), com a **transmissão como prioridade** de entrega. A sala é a unidade de mídia no SFU.
- Desktop: **Tauri 2** (UI em React + TypeScript renderizada em DOM; processo nativo em Rust).
- Mobile: **React Native + TypeScript**, como companheiro (chat, voz, vídeo, assistir transmissões).
- Núcleo TypeScript compartilhado (`packages/core`), sem React, sem Tauri, sem DOM.
- Ordem de plataformas: **Windows → Mobile (Android, iOS) → Linux → macOS**.
- Motor de mídia híbrido atrás da porta `MediaEngine`: WebView primeiro; depois captura e codificação nativas em Rust (`str0m` como cliente + GStreamer + `scap`).
- Backend em Rust desenvolvido **em paralelo por outro dev**, com SFU próprio (`str0m`). Contrato **code-first**: os schemas são gerados do Rust e commitados em `contracts/`; qualquer mudança neles exige PR aprovado pelos dois (ARCHITECTURE.md §7.10).
- Protocolo: WebSocket com envelope `{v,id,type,ts,data}`, campos em snake_case, erros em `problem+json` com `code`.
- Sem E2EE e sem gravação no MVP; licença AGPL-3.0-or-later.

## Regras de trabalho

- Trabalhar de forma incremental: um documento ou uma etapa por vez, validando antes de avançar.
- Antes de decisões importantes, apresentar alternativas com vantagens e desvantagens e recomendar uma.
- Não implementar o backend.
- Respeitar as regras de dependência entre camadas (ARCHITECTURE.md §9.1): a UI não chama `fetch`, WebSocket, `invoke` nem WebRTC diretamente.
- Nunca passar frames de áudio ou vídeo pela IPC do Tauri.
- Nunca usar injeção ou hooks em processos de jogos (risco de anti-cheat); apenas APIs oficiais de captura do SO.
- Evitar dependências desnecessárias e complexidade prematura; toda escolha técnica precisa de justificativa.
- Documentação e textos da UI em português (Brasil); textos da UI sempre via chaves de tradução.
