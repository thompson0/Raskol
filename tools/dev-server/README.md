# dev-server — mock do contrato

Servidor local mínimo para o frontend trabalhar sem o backend. Não é produção: nenhuma regra de
negócio, nenhuma persistência e nenhum token real.

## Rodar

```bash
cargo run -p drocsid-dev-server
# padrão: http://127.0.0.1:8787
DROCSID_MOCK_PORT=9000 cargo run -p drocsid-dev-server
```

O harness do frontend é servido na raiz: <http://127.0.0.1:8787/>.

## O que responde

| Rota | Comportamento |
|---|---|
| `GET /healthz` | `{"status":"ok"}` |
| `GET /readyz` | `ready` com dependências `not_configured` |
| `GET /version` | versão do binário e `protocol_version` |
| `GET /metrics` | Prometheus |
| `GET /openapi.json` | mesmo documento do `drocsid-server` |
| `GET /v1/users/@me` | usuário fictício (`UserSummary`) |
| `GET /v1/ice` | servidores ICE de exemplo |
| `WS /v1/gateway` | envia `session.ready`; responde `ping` → `pong`; demais tipos → `error` |

O WebSocket segue o envelope `{v,id,type,ts,data}` do `contracts/`. Não há `session.auth`: o
contrato v1 (ADR-034) envia `session.ready` assim que a conexão abre.
