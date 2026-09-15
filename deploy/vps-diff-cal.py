"""Diff contrat zero live : prod Python :8790 vs canary Rust :18990.

Tourne en calendar-app (lit calendar.env + token canary en processus, jamais
affiches). Sessions MCP gerees (mcp-session-id). Compare : initialize,
tools/list (noms + descriptions + schemas), resources/list, prompts/list,
tools/call get-current-time (lecture sans effet).
Sortie : PASS/FAIL + diffs. Exit 0 si diff zero outils.
"""
import json
import sys
import urllib.request

PROD = "http://127.0.0.1:8790"
CANARY = "http://127.0.0.1:18990"

# Scripts operateur : loopback VPS uniquement, jamais de valeur exterieure.
BASES_AUTORISEES = (PROD, CANARY)


def lire_env(path):
    env = {}
    with open(path, encoding="utf-8") as fh:
        for line in fh:
            line = line.strip()
            if line and not line.startswith("#") and "=" in line:
                k, _, v = line.partition("=")
                env[k.strip()] = v.strip().strip("'\"")
    return env


prod_env = lire_env("/opt/calendar-mcp/calendar.env")
TOKEN_PROD = prod_env.get("CALENDAR_MCP_TOKEN", "")
with open("/opt/calendar-gateway-rs/.mcp_token", encoding="utf-8") as fh:
    TOKEN_CANARY = fh.read().strip()
assert len(TOKEN_PROD) >= 32 and len(TOKEN_CANARY) >= 32, "Bearers invalides"

SESSIONS = {}


def sse_unwrap(raw):
    out = []
    for line in raw.decode("utf-8", "replace").splitlines():
        if line.startswith("data: "):
            try:
                out.append(json.loads(line[6:]))
            except ValueError:
                pass
    return out


def post(base, token, body):
    assert base in BASES_AUTORISEES, "loopback VPS uniquement"
    headers = {"content-type": "application/json",
               "accept": "application/json, text/event-stream",
               "authorization": "Bearer " + token,
               "mcp-protocol-version": "2025-11-25"}
    if SESSIONS.get(base):
        headers["mcp-session-id"] = SESSIONS[base]
    req = urllib.request.Request(
        base + "/mcp", data=json.dumps(body).encode(),
        headers=headers, method="POST")
    try:
        # base contrainte a BASES_AUTORISEES (loopback operateur, pas de file://)
        with urllib.request.urlopen(req, timeout=60) as res:  # nosemgrep: python.lang.security.audit.dynamic-urllib-use-detected.dynamic-urllib-use-detected
            payload = res.read()
            sid = res.headers.get("mcp-session-id") or res.headers.get("Mcp-Session-Id")
            if sid and body.get("method") == "initialize":
                SESSIONS[base] = sid
    except Exception as exc:  # noqa: BLE001
        return {"transport_error": str(exc)[:120]}
    try:
        return json.loads(payload)
    except ValueError:
        for m in sse_unwrap(payload):
            if m.get("id") == body.get("id"):
                return m
    return {"sse_sans_id": True}


def norm_tool(t):
    return {"name": t.get("name"), "description": t.get("description"),
            "inputSchema": t.get("inputSchema")}


diffs = []
rid = [0]


def call(base, token, method, params=None):
    rid[0] += 1
    return post(base, token, {"jsonrpc": "2.0", "id": rid[0], "method": method,
                              "params": params or {}})


for base, token in ((PROD, TOKEN_PROD), (CANARY, TOKEN_CANARY)):
    call(base, token, "initialize", {"protocolVersion": "2025-11-25", "capabilities": {},
                                     "clientInfo": {"name": "diff", "version": "0"}})

pi = call(PROD, TOKEN_PROD, "initialize", {"protocolVersion": "2025-11-25", "capabilities": {},
                                           "clientInfo": {"name": "diff", "version": "0"}})
ci = call(CANARY, TOKEN_CANARY, "initialize", {"protocolVersion": "2025-11-25", "capabilities": {},
                                               "clientInfo": {"name": "diff", "version": "0"}})
for key in ("protocolVersion", "capabilities"):
    if (pi.get("result") or {}).get(key) != (ci.get("result") or {}).get(key):
        diffs.append(f"initialize.{key}")

pl = call(PROD, TOKEN_PROD, "tools/list")
cl = call(CANARY, TOKEN_CANARY, "tools/list")
pm = {t["name"]: norm_tool(t) for t in
      ((pl.get("result") or {}).get("tools") or []) if t.get("name")}
cm = {t["name"]: norm_tool(t) for t in
      ((cl.get("result") or {}).get("tools") or []) if t.get("name")}
print(f"prod tools ({len(pm)}): {sorted(pm)}")
print(f"canary tools ({len(cm)}): {sorted(cm)}")
for name in sorted(set(pm) | set(cm)):
    if name not in pm:
        diffs.append(f"outil ajoute (canary seul) : {name}")
    elif name not in cm:
        diffs.append(f"outil perdu : {name}")
    elif pm[name] != cm[name]:
        diffs.append(f"outil modifie : {name}")

for method in ("resources/list", "prompts/list"):
    pr = call(PROD, TOKEN_PROD, method)
    cr = call(CANARY, TOKEN_CANARY, method)
    if pr.get("result") != cr.get("result"):
        diffs.append(f"{method}: documents differents")
    print(f"{method}: identique={pr.get('result') == cr.get('result')}")

pg = call(PROD, TOKEN_PROD, "tools/call", {"name": "get-current-time", "arguments": {}})
cg = call(CANARY, TOKEN_CANARY, "tools/call", {"name": "get-current-time", "arguments": {}})
ptext = json.dumps(pg.get("result") or pg.get("error"), sort_keys=True)[:200]
ctext = json.dumps(cg.get("result") or cg.get("error"), sort_keys=True)[:200]
print(f"get-current-time prod: {ptext}")
print(f"get-current-time canary: {ctext}")
if ("error" in pg) != ("error" in cg):
    diffs.append("get-current-time: erreur d'un seul cote")

pb = call(PROD, TOKEN_PROD, "tools/call", {"name": "manage-accounts", "arguments": {}})
cb = call(CANARY, TOKEN_CANARY, "tools/call", {"name": "manage-accounts", "arguments": {}})
if "error" not in pb or "error" not in cb:
    diffs.append("manage-accounts: devrait etre refuse des deux cotes")
print(f"manage-accounts refuse des deux cotes: {'error' in pb and 'error' in cb}")

if diffs:
    print("DIFFS:")
    for d in diffs:
        print(f"  - {d}")
    print("RESULT: FAIL")
    sys.exit(1)
print("RESULT: PASS (diff contrat zero)")
