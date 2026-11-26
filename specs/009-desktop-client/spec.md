# 009 — Desktop client

> **Status:** backlog · **Marco:** M0–M4 · **Dono:** front · **Depende de:** [000](../000-foundation/spec.md) · **Habilita:** 003–006

## Problema

Um app de voz precisa ficar na bandeja, iniciar com o sistema, atualizar sem atrapalhar a call e
abrir por link de convite. Sem esse shell, cada feature inventa seu ciclo de vida.

## Resultado esperado

App Tauri instalável, com bandeja, autostart, updater, deep link, configurações, i18n e painel de
diagnóstico — e atualização que **nunca** reinicia durante uma chamada.

## Escopo

**Dentro:** instalar/desinstalar, bandeja, iniciar com o sistema, updater assinado, deep links,
configurações (áudio, vídeo, atalhos, aparência, privacidade), acessibilidade base, pt-BR/en,
painel de QoE.

**Fora:** auto-update de feature flag, telemetria de produto, temas customizados.

## Requisitos

| ID | Requisito | Meta |
|---|---|---|
| RF-01 | Bandeja com status/mudo/ensurdecer | fechar minimiza |
| RF-02 | Iniciar com o sistema | configurável |
| RF-03 | Updater em background | aplica ao reiniciar |
| RF-04 | Deep link `drocsid://` | convite e sala |
| RF-05 | Configurações persistentes | por usuário/dispositivo |
| RF-06 | i18n pt-BR/en | chave desde o primeiro commit |
| RF-07 | Painel de QoE | RTT, perda, jitter, encoder, FPS |
| RNF-01 | RAM ociosa | ≤ 150 MB somando processos |
| RNF-02 | Boot a frio | ≤ 2 s até a lista de comunidades |
| RNF-03 | Updater | nunca durante call ativa |

## Critérios de aceite

- [ ] Fechar a janela vai para a bandeja (configurável) e a call continua.
- [ ] Autostart inicia minimizado após o primeiro uso.
- [ ] Updater baixa em background e pede reinício; bloqueia durante call.
- [ ] `drocsid://invite/<code>` abre o app na tela de convite.
- [ ] Idioma troca sem reiniciar; todo texto passa por chave.
- [ ] Navegação completa por teclado e contraste AA.
- [ ] Painel mostra encoder (HW/SW), resolução e FPS reais.
- [ ] Nenhum frame de mídia passa pela IPC (auditável no código).

## Contrato (resumo)

- REST e WS no **core Rust**; o WebView só renderiza UI e WebRTC. Token nunca no JS.
- Config local: `tauri-plugin-store` + `config/local.toml` (dev).
- Updater: assinatura de código obrigatória no Windows.
- Deep link: `drocsid://invite/{code}` e `drocsid://room/{id}`.

## Riscos

| Risco | Mitigação |
|---|---|
| Updater reiniciar no meio da call | bloquear com estado de mídia ativa |
| Assinatura de código custar caro | certificado EV/OV ou build não assinado no beta |
| Deep link sequestrado por outro app | validar esquema no instalador |
| i18n adicionada depois | chave desde o primeiro componente |

## Aberto

1. Instalador: MSI, NSIS ou ambos?
2. Autostart ligado por padrão ou só após perguntar?
3. Quais atalhos globais além de PTT e mudo?
