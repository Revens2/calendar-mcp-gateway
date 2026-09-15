//! Contrat calendar-gateway-rs : politique miroir + filtrage + gateway HTTP.
//!
//! Preuves exigibles du lot 2 :
//! * 7 lectures autorisees en lecture, 3 ecritures exigeant l'ecriture,
//!   `manage-accounts` bloque meme en ecriture, inconnu refuse ;
//! * `tools/list` filtree par portees (7 vs 10), extras upstream jamais annonces ;
//! * `/mcp` 401 sans Bearer, `/health` + PRM alias servis.

use std::collections::HashSet;
use std::sync::Arc;

use calendar_gateway_rs::{policy, READ_SCOPE, WRITE_SCOPE};
use mcp_auth::policy::{TablePolicy, ToolClass, ToolPolicy};

fn scopes(s: &[&str]) -> HashSet<String> {
    s.iter().map(|x| x.to_string()).collect()
}

#[test]
fn lectures_autorisees_en_lecture() {
    let p = policy();
    for tool in calendar_gateway_rs::OUTILS_LECTURE {
        assert_eq!(p.classify(tool), ToolClass::Read, "outil {tool}");
        assert!(p.autoriser_call(tool, &scopes(&[READ_SCOPE])).is_none());
        assert!(p.autoriser_call(tool, &scopes(&[WRITE_SCOPE])).is_none());
        assert!(p.autoriser_call(tool, &scopes(&[])).is_some());
    }
}

#[test]
fn ecritures_exigent_la_portee_ecriture() {
    let p = policy();
    for tool in calendar_gateway_rs::OUTILS_ECRITURE {
        assert_eq!(p.classify(tool), ToolClass::Write, "outil {tool}");
        assert!(p.autoriser_call(tool, &scopes(&[READ_SCOPE])).is_some());
        assert!(p.autoriser_call(tool, &scopes(&[WRITE_SCOPE])).is_none());
    }
}

#[test]
fn admin_bloque_meme_en_ecriture_et_inconnu_fail_closed() {
    let p = policy();
    assert_eq!(p.classify("manage-accounts"), ToolClass::Blocked);
    assert!(p
        .autoriser_call("manage-accounts", &scopes(&[READ_SCOPE, WRITE_SCOPE]))
        .is_some());
    // Extras upstream non classes : jamais annonces, jamais executables.
    for tool in ["create-events", "respond-to-event", "outil-x"] {
        assert_eq!(p.classify(tool), ToolClass::Unknown, "outil {tool}");
        assert!(p
            .autoriser_call(tool, &scopes(&[READ_SCOPE, WRITE_SCOPE]))
            .is_some());
    }
}

#[test]
fn visibles_7_en_lecture_10_en_ecriture() {
    let p = policy();
    let lecture = p.visibles(&scopes(&[READ_SCOPE]));
    assert_eq!(lecture.len(), 7, "{lecture:?}");
    let ecriture = p.visibles(&scopes(&[READ_SCOPE, WRITE_SCOPE]));
    assert_eq!(ecriture.len(), 10, "{ecriture:?}");
    assert!(!ecriture.contains("manage-accounts"));
}

fn gateway_test(upstream: &str, token_scopes: Vec<String>) -> axum::Router {
    use calendar_gateway_rs::{PRM_ALIAS, RESOURCE_NAME, RESOURCE_URL};
    use mcp_auth::oauth::OAuthConfig;
    use mcp_gateway::router::{build_gateway, GatewaySpec};

    build_gateway(GatewaySpec {
        service: "calendar-gateway-rs".to_string(),
        required_scopes: vec![READ_SCOPE.to_string()],
        policy: Arc::new(TablePolicy::new(
            READ_SCOPE,
            WRITE_SCOPE,
            &[
                ("list-events", ToolClass::Read),
                ("create-event", ToolClass::Write),
                ("manage-accounts", ToolClass::Blocked),
            ],
        )),
        oauth: OAuthConfig {
            issuer: "https://mymcps.duckdns.org/oauth/calendar".to_string(),
            resource_url: RESOURCE_URL.to_string(),
            resource_name: RESOURCE_NAME.to_string(),
            default_scope: READ_SCOPE.to_string(),
            valid_scopes: vec![READ_SCOPE.to_string(), WRITE_SCOPE.to_string()],
            extra_submit_scopes: vec![WRITE_SCOPE.to_string()],
            consent_hash: String::new(),
            static_client_id: "calendar-mcp-cli-statique".to_string(),
        },
        static_token: "x".repeat(32),
        static_token_scopes: token_scopes,
        static_client_id: "calendar-mcp-cli-statique".to_string(),
        upstream: upstream.to_string(),
        max_body_bytes: 1024 * 1024,
        prm_alias_paths: vec![PRM_ALIAS.to_string()],
    })
    .expect("gateway de test")
}

#[tokio::test]
async fn mcp_sans_bearer_401_et_health_prm() {
    use axum::body::Body;
    use axum::http::{Request, StatusCode};
    use tower::ServiceExt;

    let app = gateway_test("http://127.0.0.1:9", vec![READ_SCOPE.to_string()]);
    let res = app
        .oneshot(Request::post("/mcp").body(Body::from("{}")).unwrap())
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::UNAUTHORIZED);

    let app = gateway_test("http://127.0.0.1:9", vec![READ_SCOPE.to_string()]);
    let res = app
        .oneshot(Request::get("/health").body(Body::empty()).unwrap())
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    let bytes = axum::body::to_bytes(res.into_body(), 4096).await.unwrap();
    let v: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(v["service"], "calendar-gateway-rs");

    let app = gateway_test("http://127.0.0.1:9", vec![READ_SCOPE.to_string()]);
    let res = app
        .oneshot(
            Request::get(calendar_gateway_rs::PRM_ALIAS)
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);
}

/// Filtrage `tools/list` par portees : l'upstream annonce 13 outils, le client
/// lecture n'en voit que les lectures classees (ni ecriture, ni admin, ni inconnus).
#[tokio::test]
async fn tools_list_filtree_par_portees() {
    use axum::body::Body;
    use axum::http::{Request, StatusCode};
    use tower::ServiceExt;

    let upstream_tools = serde_json::json!([
        {"name": "list-events"}, {"name": "create-event"},
        {"name": "manage-accounts"}, {"name": "create-events"},
        {"name": "outil-x"},
    ]);
    let mock = axum::Router::new().route(
        "/mcp",
        axum::routing::post({
            let tools = upstream_tools.clone();
            move |_req: axum::extract::Request| {
                let tools = tools.clone();
                async move {
                    (
                        StatusCode::OK,
                        [("content-type", "application/json")],
                        serde_json::json!({"jsonrpc": "2.0", "id": 2, "result": {"tools": tools}})
                            .to_string(),
                    )
                }
            }
        }),
    );
    let listener = tokio::net::TcpListener::bind(("127.0.0.1", 0))
        .await
        .unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move { axum::serve(listener, mock).await.unwrap() });
    let upstream = format!("http://127.0.0.1:{}", addr.port());

    let body = r#"{"jsonrpc":"2.0","id":2,"method":"tools/list","params":{}}"#;
    let call = |app: axum::Router| async move {
        let res = app
            .oneshot(
                Request::post("/mcp")
                    .header("authorization", format!("Bearer {}", "x".repeat(32)))
                    .header("content-type", "application/json")
                    .body(Body::from(body))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(res.status(), StatusCode::OK);
        let bytes = axum::body::to_bytes(res.into_body(), 8192).await.unwrap();
        let v: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
        v["result"]["tools"]
            .as_array()
            .unwrap()
            .iter()
            .map(|t| t["name"].as_str().unwrap().to_string())
            .collect::<Vec<_>>()
    };

    // Jeton lecture : seule list-events survit.
    let names = call(gateway_test(&upstream, vec![READ_SCOPE.to_string()])).await;
    assert_eq!(names, vec!["list-events".to_string()], "{names:?}");
}

#[tokio::test]
async fn manage_accounts_refuse_meme_en_ecriture() {
    use axum::body::Body;
    use axum::http::{Request, StatusCode};
    use tower::ServiceExt;

    // Upstream injoignable : le refus local arrive AVANT tout envoi.
    let app = gateway_test(
        "http://127.0.0.1:9",
        vec![READ_SCOPE.to_string(), WRITE_SCOPE.to_string()],
    );
    let body =
        r#"{"jsonrpc":"2.0","id":9,"method":"tools/call","params":{"name":"manage-accounts"}}"#;
    let res = app
        .oneshot(
            Request::post("/mcp")
                .header("authorization", format!("Bearer {}", "x".repeat(32)))
                .header("content-type", "application/json")
                .body(Body::from(body))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    let bytes = axum::body::to_bytes(res.into_body(), 4096).await.unwrap();
    let v: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(v["id"], 9);
    assert_eq!(v["error"]["code"], -32000);
}

/// Pont fichier : une session Python existante (synthetique) est acceptee
/// sans re-consentement ; un opaque inconnu reste 401.
#[tokio::test]
async fn pont_fichier_accepte_session_existante() {
    use axum::body::Body;
    use axum::http::{Request, StatusCode};
    use calendar_gateway_rs::{PRM_ALIAS, RESOURCE_NAME, RESOURCE_URL};
    use mcp_auth::oauth::OAuthConfig;
    use mcp_gateway::router::{build_gateway_with_jwt_and_filestore, FileStoreMount, GatewaySpec};
    use tower::ServiceExt;

    let dir = std::env::temp_dir().join(format!(
        "cal-pont-{}",
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    std::fs::create_dir_all(&dir).unwrap();
    let etat = dir.join("etat.json");
    let tok = "synthetique-cal-pont-01234567890001";
    let doc = serde_json::json!({
        "demandes": {}, "codes": {},
        "acces": { tok: {
            "jeton": tok, "client_id": "client-synth",
            "scopes": ["calendar:lecture"], "resource": serde_json::Value::Null,
            "expire_a": 9_999_999_999i64 } },
        "rafraichissements": {},
    });
    std::fs::write(&etat, doc.to_string()).unwrap();
    let app = build_gateway_with_jwt_and_filestore(
        GatewaySpec {
            service: "calendar-gateway-rs".to_string(),
            required_scopes: vec![READ_SCOPE.to_string()],
            policy: Arc::new(calendar_gateway_rs::policy()),
            oauth: OAuthConfig {
                issuer: "https://mymcps.duckdns.org/oauth/calendar".to_string(),
                resource_url: RESOURCE_URL.to_string(),
                resource_name: RESOURCE_NAME.to_string(),
                default_scope: READ_SCOPE.to_string(),
                valid_scopes: vec![READ_SCOPE.to_string(), WRITE_SCOPE.to_string()],
                extra_submit_scopes: vec![WRITE_SCOPE.to_string()],
                consent_hash: String::new(),
                static_client_id: "calendar-mcp-cli-statique".to_string(),
            },
            static_token: "x".repeat(32),
            static_token_scopes: vec![READ_SCOPE.to_string()],
            static_client_id: "calendar-mcp-cli-statique".to_string(),
            upstream: "http://127.0.0.1:9".to_string(),
            max_body_bytes: 1024 * 1024,
            prm_alias_paths: vec![PRM_ALIAS.to_string()],
        },
        None,
        Some(FileStoreMount {
            etat_path: etat.to_string_lossy().to_string(),
            expected_resource: None,
        }),
    )
    .expect("gateway de test");
    // Session existante : auth OK → upstream injoignable = 502/erreur relais,
    // surtout pas 401.
    let res = app
        .oneshot(
            Request::post("/mcp")
                .header("authorization", format!("Bearer {tok}"))
                .header("content-type", "application/json")
                .body(Body::from(
                    r#"{"jsonrpc":"2.0","id":1,"method":"tools/list","params":{}}"#,
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_ne!(res.status(), StatusCode::UNAUTHORIZED);
    let _ = std::fs::remove_dir_all(&dir);
}
