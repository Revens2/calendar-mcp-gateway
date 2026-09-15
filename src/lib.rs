//! Bibliotheque partagee `calendar-gateway-rs` (contrat + politique).
//!
//! Miroir de `calendar_gateway/politique.py` :
//! 7 outils de lecture, 3 mutateurs, `manage-accounts` bloque (meme en
//! ecriture), inconnu -> fail-closed. L'upstream docker (`:3000`) est joint
//! sans auth (loopback, comme le Python : `authorization` jamais retransmis).

use mcp_auth::policy::{TablePolicy, ToolClass};

/// Outils de lecture (aucune donnee Google modifiee).
pub const OUTILS_LECTURE: &[&str] = &[
    "get-current-time",
    "get-event",
    "get-freebusy",
    "list-calendars",
    "list-colors",
    "list-events",
    "search-events",
];

/// Mutateurs calendriers/evenements (delete-event inclus : blocs de planning).
pub const OUTILS_ECRITURE: &[&str] = &["create-event", "delete-event", "update-event"];

/// Administration des comptes Google : jamais accessible via la passerelle.
pub const OUTILS_ADMIN: &[&str] = &["manage-accounts"];

pub const READ_SCOPE: &str = "calendar:lecture";
pub const WRITE_SCOPE: &str = "calendar:ecriture";

/// URLs publiques a l'identique du Python (`app.py` : emetteur/resource).
pub const ISSUER_DEFAULT: &str = "https://mymcps.duckdns.org/oauth/calendar";
pub const RESOURCE_URL: &str = "https://mymcps.duckdns.org/calendar/mcp";
pub const RESOURCE_NAME: &str = "Google Calendar MCP (passerelle)";
pub const PRM_ALIAS: &str = "/.well-known/oauth-protected-resource/calendar/mcp";

/// Politique fail-closed du service (table lue par `build_gateway`).
pub fn policy() -> TablePolicy {
    let mut entries: Vec<(&str, ToolClass)> = Vec::with_capacity(11);
    for t in OUTILS_LECTURE {
        entries.push((t, ToolClass::Read));
    }
    for t in OUTILS_ECRITURE {
        entries.push((t, ToolClass::Write));
    }
    for t in OUTILS_ADMIN {
        entries.push((t, ToolClass::Blocked));
    }
    TablePolicy::new(READ_SCOPE, WRITE_SCOPE, &entries)
}
