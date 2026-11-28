# Deploy

O backend roda numa única EC2 (perfil single-node, ver ADR de hospedagem). O
**deploy mora na máquina**: um script + unit systemd. O GitHub Actions é só um
gatilho manual (`workflow_dispatch`) que chama esse script por SSH.

```
GitHub Actions (manual) --> SSH --> ubuntu@16.58.253.131
                                      sudo /opt/raskol/deploy.sh --ref <ref>
                                        git fetch/checkout
                                        cargo build --release -p raskol-server -p raskol-migration
                                        instala binários + roda migrações
                                        systemctl restart raskol-server
                                        health check /healthz (rollback se falhar)
```

## Layout no host

| Caminho | Conteúdo |
|---|---|
| `/data/raskol` | checkout do repositório; `target/` do build fica em `/data` |
| `/opt/raskol/deploy.sh` | script de deploy instalado (cópia de `deploy/deploy.sh`) |
| `/opt/raskol/bin/` | `raskol-server`, `raskol-migration` (+ `.prev` para rollback) |
| `/etc/raskol/raskol.env` | variáveis do serviço (0600). Em dev é symlink para `/data/raskol/.env` |
| `/etc/raskol/jwt_*.pem` | chave Ed25519 do JWT (fora do repositório) |
| `/var/lib/raskol` | estado do usuário `raskol` |
| `/data/docker` | data-root do Docker (docker-compose dev) |

O disco raiz tem 6,7 G; tudo que cresce (checkout, `target`, Docker, volumes)
vive em `/data` (EBS separado, montado via `fstab`).

## Bootstrap (uma vez)

```bash
ssh ubuntu@16.58.253.131
git clone https://github.com/thompson0/Raskol.git /data/raskol
sudo /data/raskol/deploy/bootstrap.sh      # user, dirs, unit, env, chaves JWT
```

O `bootstrap.sh` é idempotente. Ele não sobe o serviço; o primeiro
`deploy.sh` é que instala os binários.

## Uso

```bash
sudo /opt/raskol/deploy.sh --ref main
sudo /opt/raskol/deploy.sh --ref feat/foo --no-migrate
sudo /opt/raskol/deploy.sh --no-build        # só reinicia com o binário atual
```

Logs: `journalctl -u raskol-server -f`.
Se o `/healthz` não responder em 60 s, o script restaura o binário `.prev` e
reinicia.

## GitHub Action

`.github/workflows/deploy.yml`, disparada à mão. Inputs: `ref`, `run_migrations`,
`build`. Secrets necessários (Environment `production`):

| Secret | Valor |
|---|---|
| `DEPLOY_SSH_KEY` | chave privada dedicada ao deploy (`~/.ssh/raskol-deploy` na máquina de quem opera) |

A chave pública correspondente está em `~/.ssh/authorized_keys` do usuário
`ubuntu`. Ela tem o mesmo poder do usuário (sudo NOPASSWD) — trate como
credencial de produção.

## Rede e segurança

- Security group: `22` (deploy), `80`, `443`, `3478/tcp+udp`, `49152-49252/udp+tcp`.
- SSH **somente chave** (`PasswordAuthentication no`); `fail2ban` ativo no jail `sshd`.
- Elastic IP `16.58.253.131` fixo; sem ele o IP muda ao parar a instância.
- `8080` não é exposto: o proxy reverso (TLS) ainda não foi definido; por ora o
  health check é local.

## Edge: DNS e TLS

O acesso público passa por **Caddy** (TLS automático) e o nome vem do **DuckDNS**
(gratuito). O certificado é emitido por HTTP-01, então as portas 80/443 precisam
estar abertas no security group.

```bash
sudo deploy/edge.sh --domain raskol-dev.duckdns.org   # instala/atualiza arquivos
sudo deploy/edge.sh --domain raskol-dev.duckdns.org --start   # habilita o Caddy
```

O script aplica, de forma idempotente:

| Caminho | Conteúdo |
|---|---|
| `/etc/caddy/Caddyfile` | proxy para `127.0.0.1:8080`, gzip/zstd, `/metrics` responde 404 |
| `/etc/systemd/system/caddy.service.d/raskol.conf` | `RASKOL_DOMAIN` usado pelo Caddyfile |
| `/usr/local/bin/duckdns-update.sh` | atualiza o registro A |
| `/etc/systemd/system/duckdns-update.{service,timer}` | timer diário |
| `/etc/duckdns.conf` | `DUCKDNS_DOMAIN`, `DUCKDNS_TOKEN`, `DUCKDNS_IP` (0600) |

Duas armadilhas:

- **O DuckDNS apaga registros sem update por 30 dias** — por isso o timer não é opcional.
- **A API do DuckDNS não cria domínio**: o nome precisa existir no painel primeiro;
  a API só atualiza o IP. O mesmo vale para o host do TURN.

Rode `--start` apenas quando o nome já resolver para este host; caso contrário o
ACME falha e o Let's Encrypt pode bloquear novas tentativas por uma hora.

Caddy 2 vem do repositório oficial (não automatizado aqui):

```bash
sudo apt install -y debian-keyring debian-archive-keyring apt-transport-https
curl -fsSL https://dl.cloudsmith.io/public/caddy/stable/gpg.key |
  sudo gpg --dearmor -o /usr/share/keyrings/caddy-stable-archive-keyring.gpg
curl -fsSL https://dl.cloudsmith.io/public/caddy/stable/debian.deb.txt |
  sudo tee /etc/apt/sources.list.d/caddy-stable.list
sudo apt update && sudo apt install -y caddy
```

## Objeto storage: SeaweedFS só em dev

`docker-compose.yml` sobe SeaweedFS + `seaweedfs-init` (bucket `attachments`)
com credenciais de desenvolvimento em `docker/seaweedfs/s3.json`.

- **dev**: `S3_ENDPOINT=http://127.0.0.1:8333`, região de assinatura `us-east-2`
  (igual à de produção, para o código de assinatura não mudar entre ambientes).
- **prod**: AWS S3 em `us-east-2` (ADR-039), bucket
  `raskol-attachments-426714791200`, acesso público bloqueado. **Sem chave estática**:
  a credencial vem da role `raskol-server-s3` no instance profile, com
  `Get/Put/Delete/ListBucket` restrito a esse bucket.

A organização AWS aplica um SCP que nega `s3:CreateBucket` fora das regiões
permitidas — por isso o bucket não pode ficar em `sa-east-1`. O upload é por URL
pré-assinada: a API assina e o cliente fala direto com o S3, então a latência
relevante é cliente ↔ S3.


## Observabilidade

Métricas expostas em `/metrics` (bloqueado de fora pelo Caddy):

| Métrica | Labels | Uso |
|---|---|---|
| `raskol_auth_login_total` | `outcome` (`ok`, `mfa_required`, `invalid_credentials`, `invalid_input`, `error`) | ataque de força bruta, regressão de login |
| `raskol_auth_register_total` | `outcome` (`ok`, `conflict`, `invalid_input`, `error`) | abuso de cadastro |
| `raskol_rate_limited_total` | `scope` | quando o limite dispara |
| `raskol_rate_limit_unavailable_total` | `scope` | Redis fora: limite não aplicado |
| `raskol_mail_total` | `kind` (`verification`, `password_reset`), `outcome` (`sent`, `failed`) | entrega de e-mail |
| `raskol_presence_updates_total` | `outcome` | escrita de presença no Redis |
| `raskol_http_healthz_total` | — | liveness |

Spans não carregam PII: o HTTP span registra método, rota e `trace_id`; e-mail,
senha e token só existem no corpo da requisição e nunca são logados.

Alertas mínimos sugeridos (quando existir Prometheus/Alertmanager):

- `rate(raskol_auth_login_total{outcome="invalid_credentials"}[5m])` acima do normal → possível força bruta;
- qualquer `raskol_rate_limit_unavailable_total` → Redis degradado;
- `raskol_mail_total{outcome="failed"} > 0` por 15 min → SES/relay quebrado;
- `raskol_presence_updates_total{outcome="failed"} > 0` → presença inconsistente.

## Primeira configuração de produção

1. Trocar o symlink `/etc/raskol/raskol.env` por um arquivo real com segredos
   (ver `deploy/raskol.env.example`) e `RASKOL_ENV=production`.
2. `RASKOL_PUBLIC_IP` = IP do Elastic IP; `DATABASE_URL`/`*_DATABASE_URL` do
   Postgres gerenciado.
3. S3 da AWS e `TURN_SECRET` real.
4. Rodar `deploy.sh --ref main` e conferir `curl -fsS http://127.0.0.1:8080/readyz`.
