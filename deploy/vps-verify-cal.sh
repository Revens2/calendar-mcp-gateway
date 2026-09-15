#!/bin/bash
# Verification post-cycle lot 2 : unites restaurees, prod intacte, journaux propres.
set -u
export HOME=/home/juliann
echo "=== port canary restaure ==="
grep -E "^Environment=CALENDAR_MCP_RS_(PORT|UPSTREAM)" /etc/systemd/system/calendar-gateway-rs.service
echo "=== prod unit intacte ==="
md5sum /etc/systemd/system/calendar-mcp-gateway.service
systemctl show calendar-mcp-gateway.service -p ExecStart,ActiveState,SubState
systemctl show calendar-gateway-rs.service -p ExecStart,ActiveState,SubState
echo "=== diff unit canary vs deployee ==="
diff /etc/systemd/system/calendar-gateway-rs.service \
  /home/juliann/build/mcp-rust-migration/calendar-gateway-rs/deploy/calendar-gateway-rs.service \
  && echo "UNIT-IDENTIQUE"
echo "=== journaux canary (erreurs) ==="
journalctl -u calendar-gateway-rs.service --since "30 min ago" -p err --no-pager | tail -5 || true
echo "=== journaux prod (erreurs) ==="
journalctl -u calendar-mcp-gateway.service --since "30 min ago" -p err --no-pager | tail -5 || true
echo "=== ecoutes finales ==="
ss -ltn | grep 8790 || true
ss -ltn | grep 18990 || true
