//! Embedded sync node: the server library runs on the app's SQLCipher database.

#![cfg(not(target_os = "android"))]

use axum::body::Body;
use axum::http::{Request, StatusCode};
use rusqlite::Connection;
use tower::ServiceExt;
use workflowice_sync::{App, Store, router};

const KEY: &str = "x'00112233445566778899aabbccddeeff00112233445566778899aabbccddeeff'";

fn keyed(path: &std::path::Path) -> Connection {
    let c = Connection::open(path).unwrap();
    c.pragma_update(None, "key", KEY).unwrap();
    c
}

async fn call(
    app: &App,
    method: &str,
    uri: &str,
    body: Option<serde_json::Value>,
) -> (StatusCode, serde_json::Value) {
    let mut req = Request::builder().method(method).uri(uri);
    let body = match body {
        Some(v) => {
            req = req.header("content-type", "application/json");
            Body::from(v.to_string())
        }
        None => Body::empty(),
    };
    let resp = router(app.clone())
        .oneshot(req.body(body).unwrap())
        .await
        .unwrap();
    let status = resp.status();
    let bytes = axum::body::to_bytes(resp.into_body(), usize::MAX)
        .await
        .unwrap();
    (
        status,
        serde_json::from_slice(&bytes).unwrap_or(serde_json::Value::Null),
    )
}

#[tokio::test]
async fn the_hub_serves_from_an_encrypted_database_that_is_unreadable_without_the_key() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("hub.db");
    let app = App::new(Store::from_connection(keyed(&path)).unwrap());

    let (status, health) = call(&app, "GET", "/v1/health", None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(health["ok"], true);

    let code = app.store.lock().unwrap().invite(None, 60_000).unwrap();
    let (status, joined) = call(
        &app,
        "POST",
        "/v1/claim",
        Some(serde_json::json!({ "code": code, "name": "PC" })),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(joined["fresh"], true);
    drop(app);

    // Without the key the database is noise; with the key the schema and device are in place.
    let plain = Connection::open(&path).unwrap();
    assert!(
        plain
            .query_row("SELECT count(*) FROM sqlite_master", [], |r| r
                .get::<_, i64>(0))
            .is_err()
    );
    let again = keyed(&path);
    let devices: i64 = again
        .query_row("SELECT count(*) FROM devices", [], |r| r.get(0))
        .unwrap();
    assert_eq!(devices, 1);
}
