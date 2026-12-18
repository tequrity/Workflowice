use axum::body::Body;
use axum::http::{Request, StatusCode};
use http_body_util::BodyExt;
use serde_json::{Value, json};
use tower::ServiceExt;

use crate::api::{App, TrustProxy, router};
use crate::store::Store;

struct T {
    app: App,
}

struct Resp {
    status: StatusCode,
    head: Option<i64>,
    epoch: Option<String>,
    body: Vec<u8>,
}

impl Resp {
    fn json(&self) -> Value {
        serde_json::from_slice(&self.body).unwrap()
    }
}

impl T {
    fn new() -> Self {
        Self {
            app: App::new(Store::memory()),
        }
    }

    fn invite(&self, join: Option<&str>) -> String {
        self.app.store.lock().unwrap().invite(join, 60_000).unwrap()
    }

    async fn call(
        &self,
        method: &str,
        uri: &str,
        token: Option<&str>,
        body: Body,
        json: bool,
    ) -> Resp {
        let mut b = Request::builder().method(method).uri(uri);
        if let Some(t) = token {
            b = b.header("authorization", format!("Bearer {t}"));
        }
        if json {
            b = b.header("content-type", "application/json");
        }
        self.send(b.body(body).unwrap()).await
    }

    async fn send(&self, req: Request<Body>) -> Resp {
        let r = router(self.app.clone()).oneshot(req).await.unwrap();
        let status = r.status();
        let head = r
            .headers()
            .get("x-head")
            .and_then(|v| v.to_str().ok()?.parse().ok());
        let epoch = r
            .headers()
            .get("x-epoch")
            .and_then(|v| v.to_str().ok())
            .map(str::to_string);
        assert!(
            r.headers().contains_key("x-server-time"),
            "every response states the server time"
        );
        let body = r.into_body().collect().await.unwrap().to_bytes().to_vec();
        Resp {
            status,
            head,
            epoch,
            body,
        }
    }

    async fn post(&self, uri: &str, token: Option<&str>, v: Value) -> Resp {
        self.call("POST", uri, token, Body::from(v.to_string()), true)
            .await
    }

    /// A new device via an invite: (vault, token).
    async fn join(&self, join: Option<&str>, name: &str) -> (String, String) {
        let r = self
            .post(
                "/v1/claim",
                None,
                json!({ "code": self.invite(join), "name": name }),
            )
            .await;
        assert_eq!(r.status, StatusCode::OK);
        let j = r.json();
        (
            j["vault"].as_str().unwrap().into(),
            j["token"].as_str().unwrap().into(),
        )
    }

    async fn push(&self, token: &str, data: &[u8]) -> Resp {
        self.call(
            "POST",
            "/v1/push",
            Some(token),
            Body::from(data.to_vec()),
            false,
        )
        .await
    }
}

/// Parsing a binary pull response: (kind, seq, data).
fn frames(b: &[u8]) -> Vec<(u8, i64, Vec<u8>)> {
    assert_eq!(&b[..4], b"WFS1");
    let mut out = vec![];
    let mut i = 4;
    while i < b.len() {
        let kind = b[i];
        let seq = i64::from_be_bytes(b[i + 1..i + 9].try_into().unwrap());
        let len = u32::from_be_bytes(b[i + 9..i + 13].try_into().unwrap()) as usize;
        out.push((kind, seq, b[i + 13..i + 13 + len].to_vec()));
        i += 13 + len;
    }
    out
}

#[tokio::test]
async fn health_answers_without_a_token() {
    let t = T::new();
    let r = t
        .call("GET", "/v1/health", None, Body::empty(), false)
        .await;
    assert_eq!(
        (r.status, r.json()["ok"].as_bool()),
        (StatusCode::OK, Some(true))
    );
}

#[tokio::test]
async fn invite_code_creates_a_vault_once() {
    let t = T::new();
    let code = t.invite(None);
    let r = t
        .post("/v1/claim", None, json!({ "code": code, "name": "PC" }))
        .await;
    assert_eq!(
        (r.status, r.json()["fresh"].as_bool()),
        (StatusCode::OK, Some(true)),
        "the first device creates the vault"
    );
    let vault = r.json()["vault"].as_str().unwrap().to_string();
    let join = t
        .post(
            "/v1/claim",
            None,
            json!({ "code": t.invite(Some(&vault)), "name": "Laptop" }),
        )
        .await;
    assert_eq!(
        (
            join.json()["vault"].as_str(),
            join.json()["fresh"].as_bool()
        ),
        (Some(vault.as_str()), Some(false)),
        "an invite into an existing vault"
    );
    let again = t
        .post(
            "/v1/claim",
            None,
            json!({ "code": code, "name": "stranger" }),
        )
        .await;
    assert_eq!(again.status, StatusCode::GONE, "the code is single-use");
    let wrong = t
        .post("/v1/claim", None, json!({ "code": "aaaa", "name": "x" }))
        .await;
    assert_eq!(wrong.status, StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn expired_invite_is_refused() {
    let t = T::new();
    let code = t.app.store.lock().unwrap().invite(None, -1).unwrap();
    let r = t
        .post("/v1/claim", None, json!({ "code": code, "name": "PC" }))
        .await;
    assert_eq!(r.status, StatusCode::GONE);
}

#[tokio::test]
async fn pushed_changes_come_back_in_order_and_the_head_is_reported() {
    let t = T::new();
    let (_, tok) = t.join(None, "PC").await;
    for d in [b"one".as_slice(), b"two", b"three"] {
        assert_eq!(t.push(&tok, d).await.status, StatusCode::OK);
    }
    let r = t
        .call("GET", "/v1/pull?after=0", Some(&tok), Body::empty(), false)
        .await;
    let f = frames(&r.body);
    assert_eq!(
        f.iter().map(|x| x.2.clone()).collect::<Vec<_>>(),
        vec![b"one".to_vec(), b"two".to_vec(), b"three".to_vec()]
    );
    assert_eq!(r.head, Some(f[2].1));
    let r = t
        .call(
            "GET",
            &format!("/v1/pull?after={}", f[1].1),
            Some(&tok),
            Body::empty(),
            false,
        )
        .await;
    assert_eq!(frames(&r.body).len(), 1, "only what's new after the cursor");
}

#[tokio::test]
async fn without_a_valid_token_nothing_is_readable_or_writable() {
    let t = T::new();
    let (_, tok) = t.join(None, "PC").await;
    t.push(&tok, b"secret").await;
    for (m, u) in [
        ("GET", "/v1/pull"),
        ("GET", "/v1/devices"),
        ("POST", "/v1/pair"),
        ("DELETE", "/v1/vault"),
        ("GET", "/v1/events"),
    ] {
        assert_eq!(
            t.call(m, u, None, Body::empty(), false).await.status,
            StatusCode::UNAUTHORIZED,
            "{m} {u}"
        );
        assert_eq!(
            t.call(m, u, Some("wrong"), Body::empty(), false)
                .await
                .status,
            StatusCode::UNAUTHORIZED,
            "{m} {u}"
        );
    }
    assert_eq!(t.push("wrong", b"x").await.status, StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn vaults_are_isolated_from_each_other() {
    let t = T::new();
    let (_, a) = t.join(None, "My PC").await;
    let (_, b) = t.join(None, "Other PC").await;
    t.push(&a, b"mine").await;
    let r = t
        .call("GET", "/v1/pull?after=0", Some(&b), Body::empty(), false)
        .await;
    assert!(frames(&r.body).is_empty(), "another vault isn't visible");
    let devs = t
        .call("GET", "/v1/devices", Some(&b), Body::empty(), false)
        .await
        .json();
    assert_eq!(devs["devices"].as_array().unwrap().len(), 1);
}

#[tokio::test]
async fn qr_pairing_adds_a_device_once_and_only_to_the_same_vault() {
    let t = T::new();
    let (vault, pc) = t.join(None, "PC").await;
    let secret = t.post("/v1/pair", Some(&pc), json!({})).await.json()["secret"]
        .as_str()
        .unwrap()
        .to_string();
    let r = t
        .post(
            "/v1/pair/claim",
            None,
            json!({ "vault": "other", "secret": secret, "name": "Phone" }),
        )
        .await;
    assert_eq!(
        r.status,
        StatusCode::UNAUTHORIZED,
        "the code is bound to the vault"
    );
    let r = t
        .post(
            "/v1/pair/claim",
            None,
            json!({ "vault": vault, "secret": secret, "name": "Phone" }),
        )
        .await;
    assert_eq!(r.status, StatusCode::OK);
    let phone = r.json()["token"].as_str().unwrap().to_string();
    t.push(&pc, b"from pc").await;
    let f = frames(
        &t.call(
            "GET",
            "/v1/pull?after=0",
            Some(&phone),
            Body::empty(),
            false,
        )
        .await
        .body,
    );
    assert_eq!(f[0].2, b"from pc");
    let again = t
        .post(
            "/v1/pair/claim",
            None,
            json!({ "vault": vault, "secret": secret, "name": "One more" }),
        )
        .await;
    assert_eq!(again.status, StatusCode::GONE, "the QR is single-use");
}

#[tokio::test]
async fn revoked_device_loses_access_immediately() {
    let t = T::new();
    let (vault, pc) = t.join(None, "PC").await;
    let (_, phone) = t.join(Some(&vault), "Phone").await;
    let devs = t
        .call("GET", "/v1/devices", Some(&pc), Body::empty(), false)
        .await
        .json();
    let phone_id = devs["devices"]
        .as_array()
        .unwrap()
        .iter()
        .find(|d| d["name"] == "Phone")
        .unwrap()["id"]
        .as_str()
        .unwrap()
        .to_string();
    let r = t
        .call(
            "DELETE",
            &format!("/v1/devices/{phone_id}"),
            Some(&pc),
            Body::empty(),
            false,
        )
        .await;
    assert_eq!(r.status, StatusCode::NO_CONTENT);
    assert_eq!(
        t.call("GET", "/v1/pull", Some(&phone), Body::empty(), false)
            .await
            .status,
        StatusCode::UNAUTHORIZED
    );
    let r = t
        .call(
            "DELETE",
            &format!("/v1/devices/{phone_id}"),
            Some(&pc),
            Body::empty(),
            false,
        )
        .await;
    assert_eq!(r.status, StatusCode::NOT_FOUND, "can't be revoked twice");
}

#[tokio::test]
async fn device_that_fell_behind_a_snapshot_gets_the_snapshot_then_the_rest() {
    let t = T::new();
    let (_, tok) = t.join(None, "PC").await;
    for d in [b"a".as_slice(), b"b", b"c"] {
        t.push(&tok, d).await;
    }
    let f = frames(
        &t.call("GET", "/v1/pull?after=0", Some(&tok), Body::empty(), false)
            .await
            .body,
    );
    let upto = f[1].1;
    let r = t
        .call(
            "POST",
            &format!("/v1/snapshot?upto={upto}"),
            Some(&tok),
            Body::from("STATE-AB"),
            false,
        )
        .await;
    assert_eq!(r.status, StatusCode::NO_CONTENT);
    let f = frames(
        &t.call("GET", "/v1/pull?after=0", Some(&tok), Body::empty(), false)
            .await
            .body,
    );
    assert_eq!(
        f.iter().map(|x| (x.0, x.2.clone())).collect::<Vec<_>>(),
        vec![(1, b"STATE-AB".to_vec()), (2, b"c".to_vec())]
    );
    let f = frames(
        &t.call(
            "GET",
            &format!("/v1/pull?after={upto}"),
            Some(&tok),
            Body::empty(),
            false,
        )
        .await
        .body,
    );
    assert_eq!(
        f.len(),
        1,
        "a device that isn't behind doesn't get the snapshot"
    );
    let bad = t
        .call(
            "POST",
            "/v1/snapshot?upto=999999",
            Some(&tok),
            Body::from("x"),
            false,
        )
        .await;
    assert_eq!(bad.status, StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn file_chunks_are_stored_listed_and_resumable() {
    let t = T::new();
    let (_, tok) = t.join(None, "PC").await;
    t.call(
        "PUT",
        "/v1/files/f1/0",
        Some(&tok),
        Body::from("part0"),
        false,
    )
    .await;
    t.call(
        "PUT",
        "/v1/files/f1/2",
        Some(&tok),
        Body::from("part2"),
        false,
    )
    .await;
    let parts = t
        .call("GET", "/v1/files/f1", Some(&tok), Body::empty(), false)
        .await
        .json();
    assert_eq!(
        parts["parts"],
        json!([0, 2]),
        "shows which chunk is missing"
    );
    let r = t
        .call("GET", "/v1/files/f1/2", Some(&tok), Body::empty(), false)
        .await;
    assert_eq!(r.body, b"part2");
    assert_eq!(
        t.call("GET", "/v1/files/f1/1", Some(&tok), Body::empty(), false)
            .await
            .status,
        StatusCode::NOT_FOUND
    );
    assert_eq!(
        t.call(
            "PUT",
            "/v1/files/..%2Fx/0",
            Some(&tok),
            Body::from("x"),
            false
        )
        .await
        .status,
        StatusCode::BAD_REQUEST
    );
}

#[tokio::test]
async fn a_file_chunk_over_the_limit_is_refused_and_not_stored() {
    // The chunk limit protects server and PC node memory: the body is read up to MAX_CHUNK.
    let t = T::new();
    let (_, tok) = t.join(None, "PC").await;
    let r = t
        .call(
            "PUT",
            "/v1/files/f1/0",
            Some(&tok),
            Body::from(vec![0u8; crate::api::MAX_CHUNK + 1]),
            false,
        )
        .await;
    assert_eq!(r.status, StatusCode::PAYLOAD_TOO_LARGE);
    let parts = t
        .call("GET", "/v1/files/f1", Some(&tok), Body::empty(), false)
        .await
        .json();
    assert_eq!(parts["parts"], json!([]), "a truncated chunk isn't visible");
    let ok = t
        .call(
            "PUT",
            "/v1/files/f1/0",
            Some(&tok),
            Body::from(vec![0u8; crate::api::MAX_CHUNK]),
            false,
        )
        .await;
    assert_eq!(ok.status, StatusCode::NO_CONTENT);
}

#[tokio::test]
async fn quota_stops_writes_with_a_clear_answer() {
    let t = T::new();
    t.app.store.lock().unwrap().quota = 10;
    let (_, tok) = t.join(None, "PC").await;
    assert_eq!(t.push(&tok, b"12345").await.status, StatusCode::OK);
    let r = t.push(&tok, b"1234567890").await;
    assert_eq!(
        (r.status, r.json()["code"].as_str()),
        (StatusCode::INSUFFICIENT_STORAGE, Some("full"))
    );
}

#[tokio::test]
async fn a_snapshot_cannot_bypass_the_quota_but_one_that_frees_space_is_accepted() {
    let t = T::new();
    t.app.store.lock().unwrap().quota = 20;
    let (_, tok) = t.join(None, "PC").await;
    for d in [b"aaaaa".as_slice(), b"bbbbb"] {
        t.push(&tok, d).await;
    }
    let snap = |body: &'static [u8]| {
        t.call(
            "POST",
            "/v1/snapshot?upto=2",
            Some(&tok),
            Body::from(body),
            false,
        )
    };
    let r = snap(&[b'x'; 64]).await;
    assert_eq!(
        (r.status, r.json()["code"].as_str()),
        (StatusCode::INSUFFICIENT_STORAGE, Some("full"))
    );
    // The rejected snapshot changed nothing: the batches are in place.
    let f = frames(
        &t.call("GET", "/v1/pull?after=0", Some(&tok), Body::empty(), false)
            .await
            .body,
    );
    assert_eq!(f.len(), 2);
    assert_eq!(snap(b"AB").await.status, StatusCode::NO_CONTENT);
}

#[tokio::test]
async fn pull_names_the_log_epoch_and_a_new_epoch_replaces_it() {
    let t = T::new();
    let (_, tok) = t.join(None, "PC").await;
    let epoch = |r: &Resp| r.epoch.clone();
    let first = epoch(
        &t.call("GET", "/v1/pull?after=0", Some(&tok), Body::empty(), false)
            .await,
    )
    .expect("epoch exists");
    assert_eq!(
        epoch(
            &t.call("GET", "/v1/pull?after=0", Some(&tok), Body::empty(), false)
                .await
        )
        .as_deref(),
        Some(first.as_str())
    );
    t.app.store.lock().unwrap().new_epoch().unwrap();
    let second = epoch(
        &t.call("GET", "/v1/pull?after=0", Some(&tok), Body::empty(), false)
            .await,
    )
    .unwrap();
    assert_ne!(first, second);
}

#[tokio::test]
async fn wiping_the_vault_removes_data_and_devices() {
    let t = T::new();
    let (_, tok) = t.join(None, "PC").await;
    t.push(&tok, b"x").await;
    assert_eq!(
        t.call("DELETE", "/v1/vault", Some(&tok), Body::empty(), false)
            .await
            .status,
        StatusCode::NO_CONTENT
    );
    assert_eq!(
        t.call("GET", "/v1/pull", Some(&tok), Body::empty(), false)
            .await
            .status,
        StatusCode::UNAUTHORIZED
    );
    assert!(t.app.store.lock().unwrap().stats().unwrap().is_empty());
}

#[test]
fn the_code_throttle_forgets_old_addresses_instead_of_growing_forever() {
    let app = App::new(Store::memory());
    let ip6 = |i: u32| std::net::IpAddr::from(std::net::Ipv6Addr::from(u128::from(i)));
    for i in 0..5_000u32 {
        app.try_code(ip6(i));
    }
    app.age_tries();
    for i in 5_000..5_010u32 {
        app.try_code(ip6(i));
    }
    assert!(
        app.tracked_ips() <= 20,
        "old addresses purged: {}",
        app.tracked_ips()
    );
    // Limiting still works for a single address.
    let ip = std::net::IpAddr::from([10, 0, 0, 9]);
    let ok = (0..50).filter(|_| app.try_code(ip)).count();
    assert!(ok < 50, "brute force from one address is limited");
}

#[tokio::test]
async fn guessing_codes_is_throttled() {
    let t = T::new();
    let mut last = StatusCode::OK;
    for _ in 0..25 {
        last = t
            .post("/v1/claim", None, json!({ "code": "guess", "name": "x" }))
            .await
            .status;
    }
    assert_eq!(last, StatusCode::TOO_MANY_REQUESTS);
}

/// A code attempt from connection address `peer` with extra headers.
async fn guess_from(t: &T, peer: &str, headers: &[(&str, String)]) -> StatusCode {
    let mut b = Request::builder()
        .method("POST")
        .uri("/v1/claim")
        .header("content-type", "application/json");
    for (k, v) in headers {
        b = b.header(*k, v);
    }
    let mut req = b
        .body(Body::from(
            json!({ "code": "guess", "name": "x" }).to_string(),
        ))
        .unwrap();
    let addr: std::net::SocketAddr = peer.parse().unwrap();
    req.extensions_mut()
        .insert(axum::extract::ConnectInfo(addr));
    router(t.app.clone()).oneshot(req).await.unwrap().status()
}

#[tokio::test]
async fn without_a_gateway_forged_address_headers_do_not_reset_the_limit() {
    // The server listens directly (own CA): X-Real-IP / X-Forwarded-For are written by the client itself.
    let t = T::new();
    let mut last = StatusCode::OK;
    for i in 0..25 {
        let fake = format!("10.9.8.{i}");
        last = guess_from(
            &t,
            "192.168.1.77:50000",
            &[("x-real-ip", fake.clone()), ("x-forwarded-for", fake)],
        )
        .await;
    }
    assert_eq!(last, StatusCode::TOO_MANY_REQUESTS);
}

#[tokio::test]
async fn behind_the_gateway_the_limit_counts_the_address_the_gateway_saw() {
    let t = T {
        app: App::new(Store::memory()).with_trust(TrustProxy::parse("1")),
    };
    let gw = "172.18.0.2:41000";
    // The client forges the left part of X-Forwarded-For, but the proxy sets X-Real-IP itself.
    let mut last = StatusCode::OK;
    for i in 0..25 {
        last = guess_from(
            &t,
            gw,
            &[
                ("x-real-ip", "192.168.1.50".into()),
                ("x-forwarded-for", format!("10.9.8.{i}, 192.168.1.50")),
            ],
        )
        .await;
    }
    assert_eq!(last, StatusCode::TOO_MANY_REQUESTS);
    // Another client behind the same proxy doesn't share someone else's limit.
    let other = guess_from(&t, gw, &[("x-real-ip", "192.168.1.51".into())]).await;
    assert_eq!(
        other,
        StatusCode::UNAUTHORIZED,
        "unknown code, but not \"too many attempts\""
    );
}

#[tokio::test]
async fn without_x_real_ip_only_the_last_forwarded_address_counts() {
    let t = T {
        app: App::new(Store::memory()).with_trust(TrustProxy::parse("*")),
    };
    let mut last = StatusCode::OK;
    for i in 0..25 {
        last = guess_from(
            &t,
            "172.18.0.2:41000",
            &[("x-forwarded-for", format!("10.9.8.{i}, 192.168.1.50"))],
        )
        .await;
    }
    assert_eq!(last, StatusCode::TOO_MANY_REQUESTS);
}

#[tokio::test]
async fn headers_from_an_address_that_is_not_the_named_gateway_are_ignored() {
    let t = T {
        app: App::new(Store::memory()).with_trust(TrustProxy::parse("192.168.1.2")),
    };
    // Someone on the network hits the server port bypassing the proxy and forges the address.
    let mut last = StatusCode::OK;
    for i in 0..25 {
        last = guess_from(
            &t,
            "192.168.1.77:50000",
            &[("x-real-ip", format!("10.9.8.{i}"))],
        )
        .await;
    }
    assert_eq!(last, StatusCode::TOO_MANY_REQUESTS);
    // From the proxy itself, the client address is taken from the header.
    let via = guess_from(
        &t,
        "192.168.1.2:41000",
        &[("x-real-ip", "192.168.1.60".into())],
    )
    .await;
    assert_eq!(
        via,
        StatusCode::UNAUTHORIZED,
        "unknown code, but not \"too many attempts\""
    );
}

#[test]
fn trust_proxy_setting_is_read_safely() {
    assert_eq!(TrustProxy::parse(""), TrustProxy::Nobody);
    assert_eq!(TrustProxy::parse("0"), TrustProxy::Nobody);
    assert_eq!(TrustProxy::parse("1"), TrustProxy::Any);
    assert_eq!(TrustProxy::parse("*"), TrustProxy::Any);
    assert_eq!(TrustProxy::parse("not-an-address"), TrustProxy::Nobody);
    assert_eq!(
        TrustProxy::parse("192.168.1.2, fd00::1"),
        TrustProxy::Only(vec![
            "192.168.1.2".parse().unwrap(),
            "fd00::1".parse().unwrap()
        ])
    );
}

#[tokio::test]
async fn empty_push_is_rejected() {
    let t = T::new();
    let (_, tok) = t.join(None, "PC").await;
    assert_eq!(t.push(&tok, b"").await.status, StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn long_device_names_are_trimmed_and_control_chars_removed() {
    let t = T::new();
    let (_, tok) = t.join(None, &format!("Мій\u{7}{}", "я".repeat(200))).await;
    let devs = t
        .call("GET", "/v1/devices", Some(&tok), Body::empty(), false)
        .await
        .json();
    let name = devs["devices"][0]["name"].as_str().unwrap();
    assert!(!name.contains('\u{7}') && name.chars().count() == 80);
}

#[tokio::test]
async fn the_phone_app_update_is_given_only_to_connected_devices() {
    let dir = tempfile::tempdir().unwrap();
    let t = T {
        app: App::new(Store::memory()).with_apps(dir.path().to_path_buf()),
    };
    let (_, token) = t.join(None, "Phone").await;
    // Nothing published yet: 404.
    let r = t
        .call("GET", "/v1/app/android", Some(&token), Body::empty(), false)
        .await;
    assert_eq!(r.status, StatusCode::NOT_FOUND);

    std::fs::write(dir.path().join("android.apk"), b"APK-BYTES").unwrap();
    std::fs::write(
        dir.path().join("android.json"),
        r#"{"version":"0.44.0","code":44000,"size":9,"sha256":"ab"}"#,
    )
    .unwrap();
    let r = t
        .call("GET", "/v1/app/android", Some(&token), Body::empty(), false)
        .await;
    assert_eq!(r.status, StatusCode::OK);
    assert_eq!(r.json()["code"], 44000);
    let r = t
        .call(
            "GET",
            "/v1/app/android/apk",
            Some(&token),
            Body::empty(),
            false,
        )
        .await;
    assert_eq!(r.status, StatusCode::OK);
    assert_eq!(r.body, b"APK-BYTES");

    // Without a device token — neither descriptor nor file.
    for uri in ["/v1/app/android", "/v1/app/android/apk"] {
        let r = t.call("GET", uri, None, Body::empty(), false).await;
        assert_eq!(r.status, StatusCode::UNAUTHORIZED, "{uri}");
        let r = t
            .call("GET", uri, Some("foreign-token"), Body::empty(), false)
            .await;
        assert_eq!(r.status, StatusCode::UNAUTHORIZED, "{uri}");
    }
}

// ---------- desktop app updates via the server ----------

fn publish_desktop(dir: &std::path::Path, kind: &str, version: &str, bytes: &[u8]) {
    std::fs::write(dir.join(format!("desktop-{kind}.pkg")), bytes).unwrap();
    std::fs::write(
        dir.join(format!("desktop-{kind}.json")),
        serde_json::json!({
            "version": version, "file": "Workflowice_x.deb", "size": bytes.len(),
            "sha256": "ab", "signature": "U0lHTkFUVVJF"
        })
        .to_string(),
    )
    .unwrap();
}

#[tokio::test]
async fn the_desktop_update_is_described_in_the_tauri_format_and_given_only_to_connected_devices() {
    let dir = tempfile::tempdir().unwrap();
    let t = T {
        app: App::new(Store::memory()).with_apps(dir.path().to_path_buf()),
    };
    let (_, token) = t.join(None, "PC").await;
    let info = "/v1/app/desktop/linux-x86_64-deb";
    // Nothing published — 204: that's how the Tauri updater understands "no update".
    let r = t
        .call("GET", info, Some(&token), Body::empty(), false)
        .await;
    assert_eq!(r.status, StatusCode::NO_CONTENT);

    publish_desktop(dir.path(), "linux-x86_64-deb", "0.46.0", b"DEB-BYTES");
    let r = t
        .call("GET", info, Some(&token), Body::empty(), false)
        .await;
    assert_eq!(r.status, StatusCode::OK);
    let j = r.json();
    assert_eq!(j["version"], "0.46.0");
    assert_eq!(j["signature"], "U0lHTkFUVVJF");
    assert!(
        j["url"]
            .as_str()
            .unwrap()
            .ends_with("/v1/app/desktop/linux-x86_64-deb/file"),
        "{j}"
    );
    let r = t
        .call(
            "GET",
            &format!("{info}/file"),
            Some(&token),
            Body::empty(),
            false,
        )
        .await;
    assert_eq!(r.status, StatusCode::OK);
    assert_eq!(r.body, b"DEB-BYTES");

    // Another package kind isn't substituted by the published one: no AppImage yet.
    let r = t
        .call(
            "GET",
            "/v1/app/desktop/linux-x86_64-appimage",
            Some(&token),
            Body::empty(),
            false,
        )
        .await;
    assert_eq!(r.status, StatusCode::NO_CONTENT);
    // Unknown kind (and an attempt to escape the folder) — 404, not a file.
    for uri in [
        "/v1/app/desktop/..%2Fandroid",
        "/v1/app/desktop/linux-arm-deb/file",
        "/v1/app/desktop/windows-x86_64-zip",
    ] {
        let r = t.call("GET", uri, Some(&token), Body::empty(), false).await;
        assert_eq!(r.status, StatusCode::NOT_FOUND, "{uri}");
    }
    for uri in [info.to_string(), format!("{info}/file")] {
        let r = t.call("GET", &uri, None, Body::empty(), false).await;
        assert_eq!(r.status, StatusCode::UNAUTHORIZED, "{uri}");
    }
}

#[tokio::test]
async fn a_broken_package_download_continues_from_the_requested_byte() {
    let dir = tempfile::tempdir().unwrap();
    let t = T {
        app: App::new(Store::memory()).with_apps(dir.path().to_path_buf()),
    };
    let (_, token) = t.join(None, "PC").await;
    publish_desktop(dir.path(), "windows-x86_64-msi", "0.46.0", b"0123456789");
    for (range, status, body) in [
        ("bytes=4-", StatusCode::PARTIAL_CONTENT, &b"456789"[..]),
        ("bytes=10-", StatusCode::OK, b"0123456789"),
        ("bytes=2-5", StatusCode::OK, b"0123456789"),
        ("nonsense", StatusCode::OK, b"0123456789"),
    ] {
        let req = Request::builder()
            .method("GET")
            .uri("/v1/app/desktop/windows-x86_64-msi/file")
            .header("range", range)
            .header("authorization", format!("Bearer {token}"))
            .body(Body::empty())
            .unwrap();
        let r = t.send(req).await;
        assert_eq!((r.status, &r.body[..]), (status, body), "{range}");
    }
}

#[tokio::test]
async fn the_update_url_uses_the_name_the_device_called_the_server_by() {
    let dir = tempfile::tempdir().unwrap();
    let t = T {
        app: App::new(Store::memory()).with_apps(dir.path().to_path_buf()),
    };
    let (_, token) = t.join(None, "PC").await;
    publish_desktop(dir.path(), "windows-x86_64-msi", "0.46.0", b"MSI");
    let req = Request::builder()
        .method("GET")
        .uri("/v1/app/desktop/windows-x86_64-msi")
        .header("host", "sync.example.test")
        .header("authorization", format!("Bearer {token}"))
        .body(Body::empty())
        .unwrap();
    let r = t.send(req).await;
    assert_eq!(r.status, StatusCode::OK);
    assert_eq!(
        r.json()["url"],
        "https://sync.example.test/v1/app/desktop/windows-x86_64-msi/file"
    );
}

#[tokio::test]
async fn behind_a_gateway_the_update_url_uses_the_servers_own_name_not_the_proxied_host() {
    // The nginx proxy forwards the request to the container's internal address and puts it in Host — the PC can't reach
    // it.
    let dir = tempfile::tempdir().unwrap();
    let t = T {
        app: App::new(Store::memory())
            .with_apps(dir.path().to_path_buf())
            .with_domain(Some("workflowice.example.test".into())),
    };
    let (_, token) = t.join(None, "PC").await;
    publish_desktop(dir.path(), "linux-x86_64-deb", "0.47.1", b"DEB");
    let req = Request::builder()
        .method("GET")
        .uri("/v1/app/desktop/linux-x86_64-deb")
        .header("host", "192.168.0.2:8080")
        .header("authorization", format!("Bearer {token}"))
        .body(Body::empty())
        .unwrap();
    let r = t.send(req).await;
    assert_eq!(r.status, StatusCode::OK);
    assert_eq!(
        r.json()["url"],
        "https://workflowice.example.test/v1/app/desktop/linux-x86_64-deb/file"
    );
}

// ---------- the desktop app's embedded node ----------

fn hub_app() -> (App, std::sync::Arc<std::sync::RwLock<Vec<String>>>) {
    let addrs = std::sync::Arc::new(std::sync::RwLock::new(vec![
        "192.168.1.20:41000".to_string(),
    ]));
    (App::new(Store::memory()).with_hub(addrs.clone()), addrs)
}

/// A request to the node from connection address `peer` with extra headers.
async fn hub_call(
    app: &App,
    method: &str,
    uri: &str,
    peer: &str,
    headers: &[(&str, String)],
    body: Option<Value>,
) -> (StatusCode, Value) {
    let mut b = Request::builder().method(method).uri(uri);
    for (k, v) in headers {
        b = b.header(*k, v);
    }
    let body = match body {
        Some(v) => {
            b = b.header("content-type", "application/json");
            Body::from(v.to_string())
        }
        None => Body::empty(),
    };
    let mut req = b.body(body).unwrap();
    let addr: std::net::SocketAddr = peer.parse().unwrap();
    req.extensions_mut()
        .insert(axum::extract::ConnectInfo(addr));
    let r = router(app.clone()).oneshot(req).await.unwrap();
    let status = r.status();
    let bytes = r.into_body().collect().await.unwrap().to_bytes();
    (
        status,
        serde_json::from_slice(&bytes).unwrap_or(Value::Null),
    )
}

/// A node device: the PC registers directly via the store (without `/v1/claim`).
fn hub_device(app: &App) -> String {
    let mut s = app.store.lock().unwrap();
    let code = s.invite(None, 60_000).unwrap();
    s.claim(&code, "PC").unwrap().token
}

#[test]
fn only_private_networks_and_tunnels_count_as_private_peers() {
    for ip in [
        "127.0.0.1",
        "10.1.2.3",
        "172.16.0.1",
        "172.31.255.254",
        "192.168.0.10",
        "100.64.0.1",
        "100.127.255.254",
        "169.254.10.1",
        "::1",
        "fd12:3456::1",
        "fc00::1",
        "fe80::1",
        "::ffff:192.168.1.5",
    ] {
        assert!(crate::private_peer(ip.parse().unwrap()), "{ip}");
    }
    for ip in [
        "8.8.8.8",
        "172.32.0.1",
        "172.15.255.255",
        "100.128.0.1",
        "100.63.255.255",
        "192.169.0.1",
        "11.0.0.1",
        "0.0.0.0",
        "255.255.255.255",
        "2001:db8::1",
        "2a00:1450::1",
        "::ffff:8.8.8.8",
    ] {
        assert!(!crate::private_peer(ip.parse().unwrap()), "{ip}");
    }
}

#[tokio::test]
async fn the_hub_refuses_public_addresses_even_with_a_private_forwarded_header() {
    let (app, _) = hub_app();
    let forged = [
        ("x-forwarded-for", "192.168.1.5".to_string()),
        ("x-real-ip", "192.168.1.5".to_string()),
    ];
    let (status, _) = hub_call(&app, "GET", "/v1/health", "8.8.8.8:5000", &forged, None).await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    let (status, _) = hub_call(&app, "GET", "/v1/health", "192.168.1.5:5000", &[], None).await;
    assert_eq!(status, StatusCode::OK);
}

#[tokio::test]
async fn the_hub_refuses_a_request_without_a_known_connection_address() {
    let (app, _) = hub_app();
    let r = router(app)
        .oneshot(
            Request::builder()
                .uri("/v1/health")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(r.status(), StatusCode::FORBIDDEN);
}

#[tokio::test]
async fn the_hub_has_no_claim_and_no_phone_app_until_one_is_published() {
    let (app, _) = hub_app();
    let code = app.store.lock().unwrap().invite(None, 60_000).unwrap();
    let (status, _) = hub_call(
        &app,
        "POST",
        "/v1/claim",
        "127.0.0.1:5000",
        &[],
        Some(json!({ "code": code, "name": "stranger" })),
    )
    .await;
    assert_eq!(
        status,
        StatusCode::NOT_FOUND,
        "the node's first device is only the PC itself"
    );
    let token = hub_device(&app);
    let auth = [("authorization", format!("Bearer {token}"))];
    for uri in ["/v1/app/android", "/v1/app/android/apk"] {
        let (status, _) = hub_call(&app, "GET", uri, "127.0.0.1:5000", &auth, None).await;
        assert_eq!(status, StatusCode::NOT_FOUND, "{uri}");
    }
}

#[tokio::test]
async fn the_hub_gives_a_published_phone_app_only_to_connected_devices() {
    let dir = tempfile::tempdir().unwrap();
    let apps = dir.path().join("app");
    let (app, _) = hub_app();
    let app = app.with_apps(apps.clone());
    let src = dir.path().join("Workflowice.apk");
    std::fs::write(&src, b"APK-FROM-PC").unwrap();
    crate::apps::publish_android(&apps, &src, "0.45.0", 45_000).unwrap();
    let token = hub_device(&app);
    let auth = [("authorization", format!("Bearer {token}"))];

    let (status, meta) = hub_call(
        &app,
        "GET",
        "/v1/app/android",
        "192.168.1.5:5000",
        &auth,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(meta["version"], "0.45.0");
    assert_eq!(meta["code"], 45_000);
    assert_eq!(meta["size"], 11);
    let mut req = Request::builder()
        .uri("/v1/app/android/apk")
        .header("authorization", format!("Bearer {token}"))
        .body(Body::empty())
        .unwrap();
    req.extensions_mut().insert(axum::extract::ConnectInfo(
        "192.168.1.5:5000".parse::<std::net::SocketAddr>().unwrap(),
    ));
    let r = router(app.clone()).oneshot(req).await.unwrap();
    assert_eq!(r.status(), StatusCode::OK);
    assert_eq!(
        &r.into_body().collect().await.unwrap().to_bytes()[..],
        b"APK-FROM-PC"
    );

    for uri in ["/v1/app/android", "/v1/app/android/apk"] {
        let (status, _) = hub_call(&app, "GET", uri, "192.168.1.5:5000", &[], None).await;
        assert_eq!(status, StatusCode::UNAUTHORIZED, "no token: {uri}");
        let bad = [("authorization", "Bearer foreign-token".to_string())];
        let (status, _) = hub_call(&app, "GET", uri, "192.168.1.5:5000", &bad, None).await;
        assert_eq!(
            status,
            StatusCode::UNAUTHORIZED,
            "someone else's token: {uri}"
        );
        let (status, _) = hub_call(&app, "GET", uri, "8.8.8.8:5000", &auth, None).await;
        assert_eq!(status, StatusCode::FORBIDDEN, "from the internet: {uri}");
    }

    // Removed: phones get 404.
    crate::apps::remove_android(&apps).unwrap();
    let (status, _) = hub_call(
        &app,
        "GET",
        "/v1/app/android",
        "192.168.1.5:5000",
        &auth,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}

#[test]
fn publishing_the_phone_app_records_its_size_and_checksum_in_a_private_folder() {
    let dir = tempfile::tempdir().unwrap();
    let apps = dir.path().join("hub").join("app");
    let src = dir.path().join("in.apk");
    std::fs::write(&src, b"abc").unwrap();
    let rel = crate::apps::publish_android(&apps, &src, "1.2.3", 1_002_003).unwrap();
    assert_eq!(rel.size, 3);
    // SHA-256 of "abc".
    assert_eq!(
        rel.sha256,
        "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
    );
    assert_eq!(crate::apps::read_android(&apps), Some(rel));
    assert_eq!(std::fs::read(apps.join(crate::apps::APK)).unwrap(), b"abc");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = std::fs::metadata(&apps).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode, 0o700);
    }
    crate::apps::remove_android(&apps).unwrap();
    assert_eq!(crate::apps::read_android(&apps), None);
    assert!(!apps.join(crate::apps::APK).exists());
    // Removing a second time isn't an error.
    crate::apps::remove_android(&apps).unwrap();
}

#[tokio::test]
async fn the_hub_tells_its_addresses_only_to_connected_devices() {
    let (app, addrs) = hub_app();
    let (status, _) = hub_call(&app, "GET", "/v1/hub", "192.168.1.5:5000", &[], None).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    let token = hub_device(&app);
    let auth = [("authorization", format!("Bearer {token}"))];
    let (status, v) = hub_call(&app, "GET", "/v1/hub", "192.168.1.5:5000", &auth, None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(v["addrs"], json!(["192.168.1.20:41000"]));
    *addrs.write().unwrap() = vec!["192.168.1.21:41000".into()];
    let (_, v) = hub_call(&app, "GET", "/v1/hub", "192.168.1.5:5000", &auth, None).await;
    assert_eq!(
        v["addrs"],
        json!(["192.168.1.21:41000"]),
        "the new PC address — immediately"
    );
}

#[tokio::test]
async fn the_standalone_server_keeps_claim_and_has_no_hub_route() {
    let t = T::new();
    let (_, token) = t.join(None, "PC").await;
    let r = t
        .call("GET", "/v1/hub", Some(&token), Body::empty(), false)
        .await;
    assert_eq!(r.status, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn expired_codes_are_cleaned_up_by_the_shared_background_task() {
    let store = std::sync::Arc::new(std::sync::Mutex::new(Store::memory()));
    let code = store.lock().unwrap().invite(None, -2 * 86_400_000).unwrap();
    let task = crate::spawn_cleanup(store.clone(), std::time::Duration::from_millis(20));
    tokio::time::sleep(std::time::Duration::from_millis(120)).await;
    assert!(
        matches!(
            store.lock().unwrap().claim(&code, "x"),
            Err(crate::store::Error::Denied)
        ),
        "the expired code is purged, not just \"expired\""
    );
    task.abort();
}

/// Short terminal QR: it has only the root fingerprint, and the device fetches the root itself here, without a token
/// (it isn't linked yet), and checks it against the fingerprint. 404 if not published.
#[tokio::test]
async fn the_root_certificate_is_given_to_anyone_who_asks_so_a_short_qr_can_carry_only_its_fingerprint()
 {
    let dir = tempfile::tempdir().unwrap();
    let t = T {
        app: App::new(Store::memory()).with_apps(dir.path().to_path_buf()),
    };
    let r = t.call("GET", "/v1/ca", None, Body::empty(), false).await;
    assert_eq!(r.status, StatusCode::NOT_FOUND);
    std::fs::write(dir.path().join(crate::apps::CA), b"ROOT-DER").unwrap();
    let r = t.call("GET", "/v1/ca", None, Body::empty(), false).await;
    assert_eq!(r.status, StatusCode::OK);
    assert_eq!(r.body, b"ROOT-DER");
}

#[tokio::test]
async fn refusals_carry_a_stable_code_and_an_english_message() {
    use crate::api::ApiError;
    use axum::response::IntoResponse;
    for (e, code) in [
        (ApiError::Denied, "denied"),
        (ApiError::NotFound, "not_found"),
        (ApiError::Gone, "gone"),
        (ApiError::Invalid("invalid file id"), "invalid"),
        (ApiError::Full, "full"),
        (ApiError::TooMany, "too_many"),
        (ApiError::Internal, "internal"),
    ] {
        let body = axum::body::to_bytes(e.into_response().into_body(), 4096)
            .await
            .unwrap();
        let v: serde_json::Value = serde_json::from_slice(&body).unwrap();
        assert_eq!(v["code"], code);
        let msg = v["message"].as_str().unwrap();
        assert!(!msg.is_empty() && msg.is_ascii(), "{msg}");
    }
}

// ---------- request bodies: who may make the server take them into memory ----------

/// A body that records whether anyone read it; with `declared` the request also states its length.
fn watched_request(
    method: &str,
    uri: &str,
    token: Option<&str>,
    declared: Option<usize>,
) -> (Request<Body>, std::sync::Arc<std::sync::atomic::AtomicBool>) {
    let read = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let flag = read.clone();
    let body = Body::from_stream(futures_util::stream::poll_fn(move |_| {
        flag.store(true, std::sync::atomic::Ordering::SeqCst);
        std::task::Poll::Ready(None::<Result<axum::body::Bytes, std::io::Error>>)
    }));
    let mut b = Request::builder()
        .method(method)
        .uri(uri)
        .header("content-type", "application/json");
    if let Some(t) = token {
        b = b.header("authorization", format!("Bearer {t}"));
    }
    if let Some(n) = declared {
        b = b.header("content-length", n);
    }
    (b.body(body).unwrap(), read)
}

/// Every route that needs a linked device. A new one belongs here too.
const DEVICE_ROUTES: &[(&str, &str)] = &[
    ("POST", "/v1/pair"),
    ("GET", "/v1/devices"),
    ("DELETE", "/v1/devices/abc"),
    ("POST", "/v1/push"),
    ("GET", "/v1/pull"),
    ("POST", "/v1/snapshot?upto=1"),
    ("GET", "/v1/files/f1"),
    ("DELETE", "/v1/files/f1"),
    ("PUT", "/v1/files/f1/0"),
    ("GET", "/v1/files/f1/0"),
    ("DELETE", "/v1/vault"),
    ("GET", "/v1/events"),
    ("GET", "/v1/app/android"),
    ("GET", "/v1/app/android/apk"),
    ("GET", "/v1/app/desktop/linux-x86_64-deb"),
    ("GET", "/v1/app/desktop/linux-x86_64-deb/file"),
];

#[tokio::test]
async fn a_request_without_a_valid_token_is_refused_before_its_body_is_read() {
    let (hub, _) = hub_app();
    for (app, hub_only) in [(T::new().app, None), (hub, Some(("GET", "/v1/hub")))] {
        for (method, uri) in DEVICE_ROUTES.iter().copied().chain(hub_only) {
            for token in [None, Some("wrong")] {
                let (mut req, read) = watched_request(method, uri, token, None);
                let peer: std::net::SocketAddr = "192.168.1.30:5000".parse().unwrap();
                req.extensions_mut()
                    .insert(axum::extract::ConnectInfo(peer));
                let r = router(app.clone()).oneshot(req).await.unwrap();
                assert_eq!(r.status(), StatusCode::UNAUTHORIZED, "{method} {uri}");
                assert!(
                    !read.load(std::sync::atomic::Ordering::SeqCst),
                    "{method} {uri}: the body was read"
                );
            }
        }
    }
}

#[tokio::test]
async fn a_body_declared_over_the_limit_is_refused_unread_even_from_a_linked_device() {
    use crate::api::{MAX_CHUNK, MAX_PUSH, MAX_SNAPSHOT};
    let t = T::new();
    let (_, tok) = t.join(None, "PC").await;
    for (method, uri, max) in [
        ("POST", "/v1/push", MAX_PUSH),
        ("POST", "/v1/snapshot?upto=1", MAX_SNAPSHOT),
        ("PUT", "/v1/files/f1/0", MAX_CHUNK),
    ] {
        let (req, read) = watched_request(method, uri, Some(&tok), Some(max + 1));
        let r = t.send(req).await;
        assert_eq!(r.status, StatusCode::PAYLOAD_TOO_LARGE, "{method} {uri}");
        assert!(
            !read.load(std::sync::atomic::Ordering::SeqCst),
            "{method} {uri}: the body was read"
        );
    }
}

#[tokio::test]
async fn an_open_route_stops_reading_an_undeclared_long_body_at_the_small_limit() {
    let t = T::new();
    for uri in ["/v1/claim", "/v1/pair/claim"] {
        let sent = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let count = sent.clone();
        let chunk = axum::body::Bytes::from(vec![b' '; 4096]);
        let body = Body::from_stream(futures_util::stream::repeat_with(move || {
            count.fetch_add(4096, std::sync::atomic::Ordering::SeqCst);
            Ok::<_, std::io::Error>(chunk.clone())
        }));
        let r = t.call("POST", uri, None, body, true).await;
        assert_eq!(r.status, StatusCode::PAYLOAD_TOO_LARGE, "{uri}");
        assert!(
            sent.load(std::sync::atomic::Ordering::SeqCst) <= crate::api::MAX_SMALL + 4096,
            "{uri}"
        );
    }
}

#[tokio::test]
async fn parallel_uploads_share_a_fixed_amount_of_memory_and_get_it_back() {
    use std::time::Duration;
    let mut t = T::new();
    let (_, tok) = t.join(None, "PC").await;
    // Room for one 5 MiB chunk at a time.
    t.app = t.app.clone().with_upload_memory(
        crate::api::MAX_CHUNK,
        Duration::from_millis(50),
        Duration::from_secs(5),
    );
    let (tx, rx) = tokio::sync::oneshot::channel::<()>();
    let (started, on_start) = tokio::sync::oneshot::channel::<()>();
    // The first upload holds its share until the rest of its body arrives.
    let slow = Body::from_stream(futures_util::stream::once(async move {
        started.send(()).unwrap();
        rx.await.unwrap();
        Ok::<_, std::io::Error>(axum::body::Bytes::from_static(b"slow"))
    }));
    let first = t.call("PUT", "/v1/files/f1/0", Some(&tok), slow, false);
    let second = async {
        on_start.await.unwrap();
        let (req, read) = watched_request("PUT", "/v1/files/f2/0", Some(&tok), Some(1));
        let r = t.send(req).await;
        assert_eq!(r.status, StatusCode::SERVICE_UNAVAILABLE);
        assert_eq!(r.json()["code"], "busy");
        assert!(!read.load(std::sync::atomic::Ordering::SeqCst));
        tx.send(()).unwrap();
    };
    let (first, ()) = tokio::join!(first, second);
    assert_eq!(first.status, StatusCode::NO_CONTENT);
    // The share is free again.
    let again = t.call("PUT", "/v1/files/f2/0", Some(&tok), Body::from("x"), false);
    assert_eq!(again.await.status, StatusCode::NO_CONTENT);
}

#[tokio::test]
async fn an_upload_that_stops_arriving_is_abandoned_and_stores_nothing() {
    use std::time::Duration;
    let mut t = T::new();
    let (_, tok) = t.join(None, "PC").await;
    t.app = t.app.clone().with_upload_memory(
        crate::api::MAX_CHUNK,
        Duration::from_millis(50),
        Duration::from_millis(50),
    );
    let dead = Body::from_stream(futures_util::stream::pending::<
        Result<axum::body::Bytes, std::io::Error>,
    >());
    let r = t
        .call("PUT", "/v1/files/f1/0", Some(&tok), dead, false)
        .await;
    assert_eq!(r.status, StatusCode::REQUEST_TIMEOUT);
    let cut = Body::from_stream(futures_util::stream::iter([
        Ok(axum::body::Bytes::from_static(b"half")),
        Err(std::io::Error::other("connection lost")),
    ]));
    let r = t
        .call("PUT", "/v1/files/f1/0", Some(&tok), cut, false)
        .await;
    assert_eq!(r.status, StatusCode::BAD_REQUEST);
    let parts = t
        .call("GET", "/v1/files/f1", Some(&tok), Body::empty(), false)
        .await;
    assert_eq!(parts.json()["parts"], json!([]));
}

/// A node with the direct path on; the allow list is returned to look into.
fn direct_node() -> (T, workflowice_direct::Allow) {
    let allow = workflowice_direct::Allow::default();
    let t = T {
        app: App::new(Store::memory()).with_direct(crate::api::Direct {
            allow: allow.clone(),
            node: workflowice_direct::public_id(&workflowice_direct::new_secret()),
            relay: "public".into(),
            addrs: vec!["192.0.2.10:7000".into()],
        }),
    };
    (t, allow)
}

fn put_key(key: &str, proof: &str) -> Body {
    Body::from(serde_json::json!({ "key": key, "proof": proof }).to_string())
}

fn id_of(secret: &[u8; 32]) -> workflowice_direct::EndpointId {
    workflowice_direct::key_id(&workflowice_direct::public_id(secret)).unwrap()
}

impl T {
    async fn me(&self, tok: &str) -> String {
        self.call("GET", "/v1/devices", Some(tok), Body::empty(), false)
            .await
            .json()["me"]
            .as_str()
            .unwrap()
            .to_string()
    }

    /// The device registers the key of `secret`, signed as the device itself would.
    async fn register(&self, tok: &str, secret: &[u8; 32]) -> StatusCode {
        let proof = workflowice_direct::prove(secret, &self.me(tok).await);
        let key = workflowice_direct::public_id(secret);
        self.call("PUT", "/v1/direct", Some(tok), put_key(&key, &proof), true)
            .await
            .status
    }
}

#[tokio::test]
async fn without_the_direct_path_its_requests_are_not_found() {
    let t = T::new();
    let (_, pc) = t.join(None, "PC").await;
    assert_eq!(
        t.call("GET", "/v1/direct", Some(&pc), Body::empty(), false)
            .await
            .status,
        StatusCode::NOT_FOUND
    );
    assert_eq!(
        t.register(&pc, &workflowice_direct::new_secret()).await,
        StatusCode::NOT_FOUND
    );
}

#[tokio::test]
async fn a_device_learns_the_node_key_and_its_registered_key_is_let_through() {
    let (t, allow) = direct_node();
    let (_, pc) = t.join(None, "PC").await;
    let info = t
        .call("GET", "/v1/direct", Some(&pc), Body::empty(), false)
        .await
        .json();
    assert_eq!(info["relay"], "public");
    assert_eq!(info["addrs"][0], "192.0.2.10:7000");
    assert!(workflowice_direct::key_id(info["node"].as_str().unwrap()).is_ok());
    let secret = workflowice_direct::new_secret();
    assert!(!allow.contains(&id_of(&secret)));
    assert_eq!(t.register(&pc, &secret).await, StatusCode::NO_CONTENT);
    assert!(allow.contains(&id_of(&secret)));
}

#[tokio::test]
async fn the_direct_path_needs_a_device_token_and_a_valid_key() {
    let (t, _) = direct_node();
    let (_, pc) = t.join(None, "PC").await;
    let secret = workflowice_direct::new_secret();
    let key = workflowice_direct::public_id(&secret);
    let proof = workflowice_direct::prove(&secret, &t.me(&pc).await);
    assert_eq!(
        t.call("GET", "/v1/direct", None, Body::empty(), false)
            .await
            .status,
        StatusCode::UNAUTHORIZED
    );
    assert_eq!(
        t.call("PUT", "/v1/direct", None, put_key(&key, &proof), true)
            .await
            .status,
        StatusCode::UNAUTHORIZED
    );
    assert_eq!(
        t.call(
            "PUT",
            "/v1/direct",
            Some(&pc),
            put_key("not-a-key", &proof),
            true
        )
        .await
        .status,
        StatusCode::BAD_REQUEST
    );
}

#[tokio::test]
async fn a_key_without_a_proof_from_its_secret_is_refused() {
    let (t, allow) = direct_node();
    let (vault, pc) = t.join(None, "PC").await;
    let (_, phone) = t.join(Some(&vault), "Phone").await;
    let secret = workflowice_direct::new_secret();
    let key = workflowice_direct::public_id(&secret);
    // A proof made for another device (the phone) does not register the key for the PC.
    let for_phone = workflowice_direct::prove(&secret, &t.me(&phone).await);
    assert_eq!(
        t.call(
            "PUT",
            "/v1/direct",
            Some(&pc),
            put_key(&key, &for_phone),
            true
        )
        .await
        .status,
        StatusCode::BAD_REQUEST
    );
    assert_eq!(
        t.call("PUT", "/v1/direct", Some(&pc), put_key(&key, ""), true)
            .await
            .status,
        StatusCode::BAD_REQUEST
    );
    assert!(!allow.contains(&id_of(&secret)));
}

#[tokio::test]
async fn a_device_cannot_take_over_the_key_of_another_device() {
    let (t, allow) = direct_node();
    let (vault, pc) = t.join(None, "PC").await;
    let (_, phone) = t.join(Some(&vault), "Phone").await;
    let secret = workflowice_direct::new_secret();
    assert_eq!(t.register(&phone, &secret).await, StatusCode::NO_CONTENT);
    // Even holding the secret, the PC cannot move the phone's key to itself.
    assert_eq!(t.register(&pc, &secret).await, StatusCode::BAD_REQUEST);
    assert!(allow.contains(&id_of(&secret)));
}

#[tokio::test]
async fn a_new_key_replaces_the_old_one_of_the_same_device() {
    let (t, allow) = direct_node();
    let (_, pc) = t.join(None, "PC").await;
    let (old, new) = (
        workflowice_direct::new_secret(),
        workflowice_direct::new_secret(),
    );
    assert_eq!(t.register(&pc, &old).await, StatusCode::NO_CONTENT);
    assert_eq!(t.register(&pc, &new).await, StatusCode::NO_CONTENT);
    assert!(!allow.contains(&id_of(&old)));
    assert!(allow.contains(&id_of(&new)));
}

#[tokio::test]
async fn a_revoked_device_loses_the_direct_path_at_once() {
    let (t, allow) = direct_node();
    let (vault, pc) = t.join(None, "PC").await;
    let (_, phone) = t.join(Some(&vault), "Phone").await;
    let secret = workflowice_direct::new_secret();
    t.register(&phone, &secret).await;
    assert!(allow.contains(&id_of(&secret)));
    let phone_id = t.me(&phone).await;
    t.call(
        "DELETE",
        &format!("/v1/devices/{phone_id}"),
        Some(&pc),
        Body::empty(),
        false,
    )
    .await;
    assert!(!allow.contains(&id_of(&secret)));
}

#[tokio::test]
async fn erasing_the_vault_closes_the_direct_path_of_all_its_devices() {
    let (t, allow) = direct_node();
    let (vault, pc) = t.join(None, "PC").await;
    let (_, phone) = t.join(Some(&vault), "Phone").await;
    let secret = workflowice_direct::new_secret();
    t.register(&phone, &secret).await;
    t.call("DELETE", "/v1/vault", Some(&pc), Body::empty(), false)
        .await;
    assert!(!allow.contains(&id_of(&secret)));
}

#[tokio::test]
async fn a_revoke_made_outside_the_running_server_reaches_the_allow_list_on_refresh() {
    let (t, allow) = direct_node();
    let (vault, pc) = t.join(None, "PC").await;
    let (_, phone) = t.join(Some(&vault), "Phone").await;
    let secret = workflowice_direct::new_secret();
    t.register(&phone, &secret).await;
    let phone_id = t.me(&phone).await;
    // As `workflowice-sync revoke` does from another process: straight in the database.
    t.app.store.lock().unwrap().admin_revoke(&phone_id).unwrap();
    let _ = pc;
    assert!(allow.contains(&id_of(&secret)));
    t.app.refresh_direct();
    assert!(!allow.contains(&id_of(&secret)));
}
