//! calendar-gateway-rs — facade Rust devant l'upstream docker fige (`:3000`).
//!
//! Assemble `mcp_gateway::router::build_gateway` (aucune auth upstream requise,
//! comme le Python). Metier conserve : conteneur `calendar-mcp:2.6.3` + OAuth.
//!
//! Environnement (prefixe `CALENDAR_MCP_RS_*`) :
//! * `CALENDAR_MCP_RS_ISSUER` (defaut issuer prod, HTTPS requis),
//! * `CALENDAR_MCP_RS_UPSTREAM` (defaut `http://127.0.0.1:3000`, loopback requis),
//! * `CALENDAR_MCP_RS_PORT` (defaut `18990` canary ; `8790` a la bascule),
//! * `CALENDAR_MCP_RS_TOKEN` (>= 32 car.) OU `CALENDAR_MCP_RS_TOKEN_FILE`
//!   (defaut `/opt/calendar-gateway-rs/.mcp_token`) — fail-closed,
//! * `CALENDAR_MCP_RS_CONSENT_HASH` (empreinte PBKDF2, vide = consentement refuse).
//! * `CALENDAR_MCP_RS_OAUTH_ETAT` (defaut `/opt/calendar-mcp/oauth/etat.json` :
//!   pont READ-ONLY vers le magasin Python, sessions existantes sans
//!   re-consentement ; vide = pont desactive).

use std::sync::Arc;

use calendar_gateway_rs::{
    ISSUER_DEFAULT, PRM_ALIAS, READ_SCOPE, RESOURCE_NAME, RESOURCE_URL, WRITE_SCOPE,
};
use mcp_auth::oauth::OAuthConfig;
use mcp_gateway::router::GatewaySpec;

/// Charge le Bearer statique : variable directe, sinon fichier. Fail-closed.
fn load_static_token() -> Result<String, String> {
    if let Ok(v) = std::env::var("CALENDAR_MCP_RS_TOKEN") {
        let v = v.trim().to_string();
        if !v.is_empty() {
            if v.len() < 32 {
                return Err("CALENDAR_MCP_RS_TOKEN trop court (<32 car.)".to_string());
            }
            return Ok(v);
        }
    }
    let path = std::env::var("CALENDAR_MCP_RS_TOKEN_FILE")
        .ok()
        .filter(|v| !v.trim().is_empty())
        .unwrap_or_else(|| "/opt/calendar-gateway-rs/.mcp_token".to_string());
    let raw = std::fs::read_to_string(&path)
        .map_err(|e| format!("token Bearer illisible ({path}) : {e}"))?;
    let tok = raw.trim().to_string();
    if tok.len() < 32 {
        return Err("token Bearer trop court (<32 car.), refuse de demarrer".to_string());
    }
    Ok(tok)
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    mcp_observe::init("calendar-gateway-rs");

    if std::env::var("CALENDAR_MCP_RS_ISSUER")
        .unwrap_or_default()
        .trim()
        .is_empty()
    {
        // `set_var` est `unsafe` sur cette toolchain : init mono-thread.
        unsafe { std::env::set_var("CALENDAR_MCP_RS_ISSUER", ISSUER_DEFAULT) };
    }
    if std::env::var("CALENDAR_MCP_RS_UPSTREAM")
        .unwrap_or_default()
        .trim()
        .is_empty()
    {
        unsafe { std::env::set_var("CALENDAR_MCP_RS_UPSTREAM", "http://127.0.0.1:3000") };
    }
    // Pont fichier OAuth (transition) : Python = AS/control-plane, Rust =
    // data-plane. Meme utilisateur UNIX que le Python (fichiers 0600).
    if std::env::var("CALENDAR_MCP_RS_OAUTH_ETAT")
        .unwrap_or_default()
        .trim()
        .is_empty()
    {
        unsafe {
            std::env::set_var(
                "CALENDAR_MCP_RS_OAUTH_ETAT",
                "/opt/calendar-mcp/oauth/etat.json",
            )
        };
    }
    let token = load_static_token().map_err(|e| {
        tracing::error!("fail-closed: pas de Bearer valide");
        std::io::Error::new(std::io::ErrorKind::PermissionDenied, e)
    })?;
    unsafe { std::env::set_var("CALENDAR_MCP_RS_TOKEN", &token) };

    let env = mcp_gateway::config::from_prefix(
        "CALENDAR_MCP_RS",
        18990,
        READ_SCOPE,
        &[READ_SCOPE, WRITE_SCOPE],
    )?;

    let port = env.port;
    let upstream_log = env.upstream.clone();
    let jwt = mcp_gateway::config::jwt_config(&env);
    let mount = mcp_gateway::config::filestore_mount(&env);
    let app = mcp_gateway::router::build_gateway_with_jwt_and_filestore(
        GatewaySpec {
            service: "calendar-gateway-rs".to_string(),
            required_scopes: vec![READ_SCOPE.to_string()],
            policy: Arc::new(calendar_gateway_rs::policy()),
            oauth: OAuthConfig {
                issuer: env.issuer,
                resource_url: RESOURCE_URL.to_string(),
                resource_name: RESOURCE_NAME.to_string(),
                default_scope: READ_SCOPE.to_string(),
                valid_scopes: vec![READ_SCOPE.to_string(), WRITE_SCOPE.to_string()],
                extra_submit_scopes: vec![WRITE_SCOPE.to_string()],
                consent_hash: env.consent_hash,
                static_client_id: "calendar-mcp-cli-statique".to_string(),
            },
            static_token: env.static_token,
            static_token_scopes: env.token_scopes,
            static_client_id: "calendar-mcp-cli-statique".to_string(),
            upstream: env.upstream,
            max_body_bytes: mcp_http::hardening::DEFAULT_MAX_BODY_BYTES,
            prm_alias_paths: vec![PRM_ALIAS.to_string()],
        },
        jwt,
        mount,
    )?;
    let listener = tokio::net::TcpListener::bind(("127.0.0.1", port)).await?;
    tracing::info!(
        port,
        upstream = %upstream_log,
        "calendar-gateway-rs prete (boucle locale uniquement)"
    );
    axum::serve(listener, app)
        .with_graceful_shutdown(mcp_core::lifecycle::shutdown_signal())
        .await?;
    Ok(())
}
