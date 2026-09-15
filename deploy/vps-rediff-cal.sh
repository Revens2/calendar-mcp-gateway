#!/bin/bash
# Re-diffusion unit canary + re-diff zero (apres correction portees token).
set -u
export HOME=/home/juliann
sudo install -m 0644 \
  /home/juliann/build/mcp-rust-migration/calendar-gateway-rs/deploy/calendar-gateway-rs.service \
  /etc/systemd/system/calendar-gateway-rs.service
sudo systemctl daemon-reload
sudo systemctl restart calendar-gateway-rs.service
sleep 3
systemctl is-active calendar-gateway-rs.service
curl -s http://127.0.0.1:18990/health; echo
echo "=== diff zero ==="
sudo -u calendar-app python3 /home/juliann/vps-diff-cal.py
