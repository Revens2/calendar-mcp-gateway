# calendar-gateway-rs — facade Rust devant l'upstream docker fige

Miroir de `calendar_gateway` Python : validation Bearer + politique explicite
+ proxy transparent vers `calendar-mcp:2.6.3` (`:3000`, loopback, sans auth —
`authorization` jamais retransmis, comme le Python).

## Contrat conserve

7 lectures (`get-current-time`, `get-event`, `get-freebusy`, `list-calendars`,
`list-colors`, `list-events`, `search-events`), 3 ecritures (`create-event`,
`update-event`, `delete-event`), `manage-accounts` bloque meme en ecriture,
inconnu (`create-events`, `respond-to-event`, …) fail-closed. `resources/list`
(1) + `prompts/list` (2) relayes verbatim.

## Differences assumees (contrat outils intact)

401 au format framework (URL PRM exacte presente), PRM sans
`bearer_methods_supported`, metadata AS format framework (`none` seul) servie
a la racine + alias, rewrite `mcp-protocol-version`, ajout `/ready`. OAuth
JWT/Python vs opaque/Rust : canary via Bearer statique.

## Environnement (`CALENDAR_MCP_RS_*`)

| Variable | Defaut | Role |
|---|---|---|
| `CALENDAR_MCP_RS_ISSUER` | issuer prod | HTTPS requis |
| `CALENDAR_MCP_RS_UPSTREAM` | `http://127.0.0.1:3000` | loopback requis |
| `CALENDAR_MCP_RS_PORT` | `18990` (canary) | `8790` a la bascule |
| `CALENDAR_MCP_RS_TOKEN` / `_TOKEN_FILE` | `/opt/calendar-gateway-rs/.mcp_token` | Bearer >= 32, fail-closed |
| `CALENDAR_MCP_RS_CONSENT_HASH` | vide (= refuse) | PBKDF2 consentement |

## Preuves lot 2

- `cargo fmt --check` 0, `cargo clippy --all-targets -- -D warnings` 0.
- `cargo test` : 7/7 (politique 7+3+1, visibles 7/10, 401, health/PRM,
  filtrage tools/list par portees via mock, refus `manage-accounts` local).
- Canary VPS `:18990` + diff contrat zero vs `:8790` : voir `progress.md`.
