# Drocsid

Plataforma de comunicação em tempo real para gamers (comunidades, chat, voz, vídeo, compartilhamento de tela e transmissão de jogos), com foco em baixa latência, baixo consumo de CPU, memória e rede enquanto um jogo está rodando, e custo de egress baixo no servidor. Projeto de portfólio entre amigos.

## Documentação (fonte da verdade)

@README.md
@docs/decisions.md

- Uma spec por feature em `specs/<nome>/`: `spec.md` (o quê/por quê), `plan.md` (como) e `tasks.md` (execução).
- Índice e status em `README.md`; decisões transversais em `docs/decisions.md`; vocabulário em `docs/glossary.md`.
- Não escolha bibliotecas por conta própria: proponha alternativas com prós e contras e espere a decisão.
- `AGENTS.md` rege o backend; este arquivo rege o frontend.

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
- **Commits e PRs em inglês** (título, corpo e comentários); documentação e UI em pt-BR.
- Documentação e textos da UI em português (Brasil); textos da UI sempre via chaves de tradução.
