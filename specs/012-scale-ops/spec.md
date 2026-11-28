# 012 — Scale & ops

> **Status:** backlog · **Marco:** M9 · **Dono:** back · **Depende de:** [002](../002-media-core/spec.md) · **Habilita:** —

## Problema

Uma sala por nó e uma região bastam para o começo, mas não para audiência grande nem para
disponibilidade. Sem plano de escala, o primeiro pico vira incidente.

## Resultado esperado

Salas distribuídas entre nós, cascade quando não couberem em um, espectadores em massa por CDN e
gravação sem tocar no caminho crítico da mídia.

## Escopo

**Dentro:** coordenador de nós, afinidade sala→nó, multi-região, cascade, LL-HLS para espectadores,
gravação (tap de RTP + fMP4), multi-nó de gateway, failover.

**Fora:** tudo que já está no MVP; isto só começa depois do M8.

## Requisitos

| ID | Requisito | Meta |
|---|---|---|
| RF-01 | Coordenador escolhe nó por região/carga | sala fixa |
| RF-02 | Cascade entre nós | 1 salto |
| RF-03 | Espectadores em massa | LL-HLS via CDN |
| RF-04 | Gravação | sem recodificar |
| RF-05 | Failover de gateway | sessão retomada |
| RNF-01 | Egress em massa | ≤ US$ 0,02/GB efetivo |
| RNF-02 | Nó morto | reconexão ≤ 5 s |
| RNF-03 | Gravação | nunca no caminho crítico |

## Critérios de aceite

- [ ] Sala de 1.000 espectadores via CDN sem derrubar o SFU.
- [ ] Nó morre e os clientes reconectam em outro em ≤ 5 s.
- [ ] Cascade entre regiões não duplica áudio nem quebra timestamp.
- [ ] Gravação gera fMP4 reproduzível e não aumenta a latência da sala.
- [ ] Coordenador não vira ponto único (mínimo 2 réplicas).

## Contrato (resumo)

- REST: `/v1/rooms/{id}/recording`, `/v1/rooms/{id}/playback`.
- Interno: `room:node`, `node:{id}`, trunk SFU↔SFU.
- Artefatos: S3 compatível (SeaweedFS local) com lifecycle.

## Riscos

| Risco | Mitigação |
|---|---|
| Cascade dobrar egress | só quando a sala não couber; preferir região única |
| LL-HLS atrasar a interação | CDN só para espectador, nunca para participante |
| Gravação quebrar chave/PLI | tap passivo, sem alterar o fluxo |
| Coordenador virar SPOF | réplicas + Redis |

## Aberto

1. Quando vale a pena cascade vs. dividir a sala?
2. LL-HLS ou WebRTC para 1.000 espectadores?
3. Gravação: por sala, por track ou composição?
