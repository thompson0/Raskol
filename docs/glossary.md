# Glossário

| Termo | Significado |
|---|---|
| **SFU** | *Selective Forwarding Unit*: encaminha pacotes por assinante sem decodificar/reencodar |
| **MCU** | *Multipoint Control Unit*: decodifica, compõe e reencoda; caro, só gravação/layout |
| **Guild** | Comunidade/servidor na API; “servidor” na UI |
| **Conversation** | Qualquer lugar com chat: canal, DM, grupo ou sala |
| **SDP** | Descrição da sessão (codecs, m-lines, ICE, feedback) |
| **m-line / mid** | Linha de mídia do SDP e seu identificador |
| **ICE / STUN / TURN** | Descoberta de caminho e relay para atravessar NAT |
| **DTLS-SRTP** | Criptografia obrigatória da mídia WebRTC |
| **Simulcast / RID** | Mesma tela em 3 resoluções (`h`/`m`/`l`); o SFU escolhe por assinante |
| **TWCC / BWE** | Feedback de congestionamento e estimativa de banda |
| **PLI / FIR / NACK** | Pedido de keyframe, pedido de intra, retransmissão |
| **Jitter buffer** | Absorve variação de chegada; o SFU não precisa, o cliente sim |
| **Egress** | Bytes que saem do servidor; custo dominante |
| **QoE** | Qualidade percebida: RTT, perda, jitter, freeze, camada |
| **READY** | Snapshot inicial enviado pelo gateway ao conectar |
| **nonce** | Chave de idempotência do envio otimista de mensagem |
| **WHIP** | Protocolo de publicação WebRTC (OBS 30+) |
| **FM1–FM4** | Fases do motor de mídia: WebView → nativo Windows → Linux → macOS |
| **Plan spec** | `spec.md` (o quê/por quê) → `plan.md` (como) → `tasks.md` (execução) |
| **Contrato** | Interface REST/WS entre cliente e backend, gerada de `drocsid-protocol` |
| **Access token** | JWT Ed25519 de 10 min usado em REST e no gateway |
| **Room token** | JWT `aud=sfu` que autoriza o WS da sala e os grants de mídia |
| **SeaORM** | ORM async em Rust usado para CRUD/relacionamentos |
| **Migração** | Módulo Rust do SeaORM Migrator (schema) + SQL embutido para RLS; não há `makemigrations` maduro |
