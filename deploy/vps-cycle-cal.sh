#!/bin/bash
# Cycle complet lot 2 : diff zero + rollback teste + bascule + validation + rollback.
# La prod termine inchangee (calendar-mcp-gateway.service Python actif) ; le
# canary reste en observation sur :18990. Bascule finale = decision exploitant.
set -u
export HOME=/home/juliann
T0=$(date +%s)

echo "=== 0. diff contrat zero prod :8790 vs canary :18990 ==="
sudo -u calendar-app python3 /home/juliann/vps-diff-cal.py

echo "=== 1. rollback teste AVANT bascule : stop canary, prod intacte ==="
sudo systemctl stop calendar-gateway-rs.service
sleep 2
systemctl is-active calendar-mcp-gateway.service
curl -s -o /dev/null -w "prod :8790 sans-auth -> %{http_code} (401)\n" \
  -X POST http://127.0.0.1:8790/mcp -H "content-type: application/json" -d '{}'
curl -s -o /dev/null -w "canary :18990 -> %{http_code} (000 attendu)\n" \
  --max-time 5 http://127.0.0.1:18990/health || true

echo "=== 2. redemarrage canary ==="
sudo systemctl start calendar-gateway-rs.service
sleep 3
systemctl is-active calendar-gateway-rs.service

echo "=== 3. bascule : Python stoppe, Rust sur :8790 ==="
sudo cp /etc/systemd/system/calendar-gateway-rs.service /tmp/calendar-gateway-rs.service.bak
sudo sed -i 's/^Environment=CALENDAR_MCP_RS_PORT=.*/Environment=CALENDAR_MCP_RS_PORT=8790/' \
  /etc/systemd/system/calendar-gateway-rs.service
sudo systemctl daemon-reload
sudo systemctl stop calendar-mcp-gateway.service
sudo systemctl stop calendar-gateway-rs.service
sudo systemctl start calendar-gateway-rs.service
sleep 3
systemctl is-active calendar-gateway-rs.service || echo "CANARY-8790 ECHEC"
ss -ltn | grep 8790 || true

echo "=== 4. validation live sur :8790 (Rust) ==="
curl -s http://127.0.0.1:8790/health; echo
curl -s -o /dev/null -w "sans-auth -> %{http_code} (401 attendu)\n" \
  -X POST http://127.0.0.1:8790/mcp -H "content-type: application/json" -d '{}'

echo "=== 5. rollback : Rust stoppe, Python restaure ==="
sudo systemctl stop calendar-gateway-rs.service
sudo cp /tmp/calendar-gateway-rs.service.bak /etc/systemd/system/calendar-gateway-rs.service
sudo sed -i 's/^Environment=CALENDAR_MCP_RS_PORT=.*/Environment=CALENDAR_MCP_RS_PORT=18990/' \
  /etc/systemd/system/calendar-gateway-rs.service
sudo systemctl daemon-reload
sudo systemctl start calendar-mcp-gateway.service
sudo systemctl start calendar-gateway-rs.service
sleep 4
systemctl is-active calendar-mcp-gateway.service calendar-gateway-rs.service

echo "=== 6. validation post-rollback ==="
curl -s -o /dev/null -w "prod :8790 sans-auth -> %{http_code} (401 attendu)\n" \
  -X POST http://127.0.0.1:8790/mcp -H "content-type: application/json" -d '{}'
curl -s http://127.0.0.1:18990/health; echo
ss -ltn | grep 8790 || true
ss -ltn | grep 18990 || true
echo "=== cycle termine en $(( $(date +%s) - T0 ))s, prod inchangee ==="
