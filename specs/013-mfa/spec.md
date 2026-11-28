# 013 — MFA

> **Status:** approved · **Marco:** M1.5 · **Dono:** ambos · **Depende de:** [001](../001-identity/spec.md) · **Habilita:** 002

## Problema

Hoje uma senha comprometida dá acesso total à conta. O MFA ficou fora do MVP da 001, mas precisa
entrar antes da fase de mídia para não mudar o contrato de login depois que desktop, mobile e web
já estiverem consumindo sessões.

## Resultado esperado

O usuário pode ativar **TOTP + recovery codes** na própria conta. Quando ativo, o login por senha
deixa de emitir sessão: devolve um desafio de curta duração, e só o segundo fator emite
access/refresh. Quem não ativa continua entrando só com senha.

## Escopo

**Dentro:** TOTP (RFC 6238, 6 dígitos, 30 s, SHA-1, tolerância de ±1 passo), ativação com
confirmação, 10 recovery codes de uso único, desafio de login no Redis, verificação, desativação
com re-auth, regeneração de recovery codes, `mfa_enabled` no perfil.

**Fora:** WebAuthn/passkeys, SMS/e-mail como segundo fator, dispositivos confiáveis, “lembrar por
30 dias”, exigência de MFA por comunidade/organização, múltiplos fatores simultâneos.

## Requisitos

| ID | Requisito | Meta |
|---|---|---|
| RF-01 | Ativar TOTP com confirmação de código | segredo só vale após confirmar |
| RF-02 | Login com MFA ativo não emite tokens antes do segundo fator | desafio 5 min |
| RF-03 | Verificar TOTP ou recovery code | 5 tentativas por desafio |
| RF-04 | Desativar MFA exige senha + código | imediato |
| RF-05 | Regenerar recovery codes invalida os antigos | 10 novos |
| RF-06 | MFA é opcional por usuário | padrão desligado |
| RNF-01 | Segredo TOTP criptografado em repouso | AES-256-GCM |
| RNF-02 | Recovery codes só como hash | SHA-256 |
| RNF-03 | Nenhum segredo/código em log | — |

## Critérios de aceite

- [ ] Usuário sem MFA continua logando direto, sem mudança de comportamento.
- [ ] Após confirmar TOTP, login devolve `mfa_required` com desafio e **nenhum** access/refresh.
- [ ] Código TOTP válido (janela ±1) troca o desafio por sessão.
- [ ] Recovery code funciona uma vez e é invalidado depois.
- [ ] Desafio expirado ou com 5 falhas é rejeitado e removido.
- [ ] Desativar MFA volta o login a emitir sessão direto.
- [ ] Segredo não aparece em resposta após a ativação nem em log.
- [ ] `SelfUser.mfa_enabled` reflete o estado real.

## Contrato (resumo)

| Método | Rota | Uso |
|---|---|---|
| POST | `/v1/auth/login` | passa a devolver `LoginResponse` com `status: ok \| mfa_required` |
| POST | `/v1/auth/mfa/totp/enroll` | Bearer; devolve segredo + `otpauth_url` |
| POST | `/v1/auth/mfa/totp/confirm` | Bearer; confirma e devolve recovery codes |
| POST | `/v1/auth/mfa/verify` | challenge + código; devolve `AuthSession` |
| POST | `/v1/auth/mfa/disable` | Bearer + senha + código |
| POST | `/v1/auth/mfa/recovery-codes` | Bearer + senha + código; regenera |

Tabelas: `auth.mfa_factors`, `auth.recovery_codes`. Redis: `mfa:challenge:{hash}`.

## Riscos

| Risco | Mitigação |
|---|---|
| Perda do autenticador | recovery codes de uso único |
| Segredo vazado no banco | AES-256-GCM com chave só em env |
| Chave de criptografia perdida | documentar backup; rotação em V2 |
| Cliente antigo não entender `mfa_required` | nenhum cliente em produção ainda; mudança versionada |
| Brute force de código | 5 tentativas + TTL curto; rate limit global depois |

## Aberto

1. WebAuthn/passkeys na V2.
2. Rotação de chave de criptografia e `key_id` múltiplo.
