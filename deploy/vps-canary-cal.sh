#!/bin/bash
# Canary VPS lot 2 calendar-gateway-rs : build + token dedie + install + demarrage.
# Idempotent. Aucune modification du service prod calendar-mcp-gateway.service.
set -euo pipefail
export HOME=/home/juliann
export PATH="$HOME/.cargo/bin:$PATH"
BUILD=/home/juliann/build/mcp-rust-migration

cd "$BUILD/calendar-gateway-rs"
echo "[canary-cal] fmt/clippy/test…"
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test
echo "[canary-cal] build release…"
cargo build --release
echo "[canary-cal] installation /opt/calendar-gateway-rs…"
sudo install -d -o calendar-app -g calendar-app -m 0755 /opt/calendar-gateway-rs
sudo install -m 0755 target/release/calendar-gateway-rs /opt/calendar-gateway-rs/calendar-gateway-rs
if ! sudo test -s /opt/calendar-gateway-rs/.mcp_token; then
  echo "[canary-cal] generation Bearer dedie (600)…"
  sudo -u calendar-app python3 -c \
    'import secrets; open("/opt/calendar-gateway-rs/.mcp_token","w").write(secrets.token_urlsafe(48))'
  sudo chmod 600 /opt/calendar-gateway-rs/.mcp_token
fi
sudo install -m 0644 deploy/calendar-gateway-rs.service /etc/systemd/system/calendar-gateway-rs.service
sudo systemctl daemon-reload
echo "[canary-cal] demarrage calendar-gateway-rs.service (:18990)…"
sudo systemctl enable --now calendar-gateway-rs.service
sleep 3
sudo systemctl is-active calendar-gateway-rs.service
curl -s http://127.0.0.1:18990/health; echo
curl -s http://127.0.0.1:18990/ready; echo
echo "[canary-cal] OK"
