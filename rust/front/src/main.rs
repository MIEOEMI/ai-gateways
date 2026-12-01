mod db;
mod panel;

use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use axum::body::{to_bytes, Body, Bytes};
use axum::extract::{DefaultBodyLimit, Path, Request, State};
use axum::http::{header, HeaderMap, HeaderValue, StatusCode, Uri};
use axum::response::{Html, IntoResponse, Response};
use axum::routing::{any, delete, get, post};
use axum::{Form, Json, Router};
use futures_util::StreamExt;
use hmac::{Hmac, Mac};
use rand::distributions::Alphanumeric;
use rand::Rng;
use rusqlite::Connection;
use serde_json::{json, Value};

type HmacSha256 = Hmac<sha2::Sha256>;

struct Config {
    name: String,
    upstream_base: String,
    upstream_key: String,
    credits_path: String,
    admin_password: String,
    session_secret: String,
}

impl Config {
    fn from_env() -> Arc<Self> {
        let get = |k: &str| std::env::var(k).unwrap_or_default();
        let name = get("GATEWAY_NAME");
        Arc::new(Config {
            name: if name.is_empty() { "gateway".into() } else { name },
            upstream_base: get("UPSTREAM_BASE"),
            upstream_key: get("UPSTREAM_KEY"),
            credits_path: get("UPSTREAM_CREDITS_PATH"),
            admin_password: get("GATEWAY_ADMIN_PASSWORD"),
            session_secret: get("GATEWAY_SESSION_SECRET"),
        })
    }
}

struct AppState {
    cfg: Arc<Config>,
    conn: Mutex<Connection>,
    http: reqwest::Client,
}

impl AppState {
    fn db(&self) -> std::sync::MutexGuard<'_, Connection> {
        self.conn.lock().unwrap_or_else(|e| e.into_inner())
    }
}

fn now() -> f64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs_f64())
        .unwrap_or(0.0)
}

fn sign(secret: &str, value: &str) -> String {
    let mut mac = HmacSha256::new_from_slice(secret.as_bytes()).expect("hmac key");
    mac.update(value.as_bytes());
    hex::encode(mac.finalize().into_bytes())
}

fn cookie_value(headers: &HeaderMap) -> Option<String> {
    let raw = headers.get(header::COOKIE)?.to_str().ok()?;
    for part in raw.split(';') {
        if let Some(v) = part.trim().strip_prefix("portal_session=") {
            return Some(v.to_string());
        }
    }
    None
}

fn admin_ok(cfg: &Config, headers: &HeaderMap) -> bool {
    let Some(raw) = cookie_value(headers) else {
        return false;
    };
    let Some((issued, sig)) = raw.rsplit_once('.') else {
        return false;
    };
    if sign(&cfg.session_secret, issued) != sig {
        return false;
    }
    match issued.parse::<f64>() {
        Ok(ts) => now() - ts < 12.0 * 3600.0,
        Err(_) => false,
    }
}

fn bearer(headers: &HeaderMap) -> String {
    headers
        .get(header::AUTHORIZATION)
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.strip_prefix("Bearer ").or_else(|| v.strip_prefix("bearer ")))
        .unwrap_or("")
        .trim()
        .to_string()
}

// ---------------------------------------------------------------- panel
async fn health(State(st): State<Arc<AppState>>) -> Json<Value> {
    let g = st.db();
    Json(json!({
        "ok": true,
        "gateway": st.cfg.name,
        "keys": db::count(&g, "keys"),
        "requests": db::count(&g, "requests"),
    }))
}

async fn credits(st: &Arc<AppState>) -> Vec<(String, String)> {
    if st.cfg.credits_path.is_empty() {
        return Vec::new();
    }
    let url = format!("{}{}", st.cfg.upstream_base, st.cfg.credits_path);
    let fut = st
        .http
        .get(&url)
        .header(header::AUTHORIZATION, format!("Bearer {}", st.cfg.upstream_key))
        .send();
    let Ok(Ok(resp)) = tokio::time::timeout(Duration::from_secs(3), fut).await else {
        return vec![("上游".into(), "超时/不可达".into())];
    };
    if !resp.status().is_success() {
        return vec![("上游".into(), format!("HTTP {}", resp.status().as_u16()))];
    }
    let Ok(v) = resp.json::<Value>().await else {
        return vec![("上游".into(), "无 JSON".into())];
    };
    let mut out = Vec::new();
    if let (Some(remain), Some(total)) = (
        v.get("remain").and_then(|x| x.as_f64()),
        v.get("total").and_then(|x| x.as_f64()),
    ) {
        out.push(("积分".into(), format!("{remain:.0} / {total:.0}")));
    }
    if let Some(a) = v.get("accounts").and_then(|x| x.as_u64()) {
        out.push(("账号".into(), a.to_string()));
    }
    if let Some(r) = v
        .get("requests")
        .or_else(|| v.get("total_requests"))
        .and_then(|x| x.as_u64())
    {
        out.push(("请求".into(), r.to_string()));
    }
    if let Some(e) = v.get("errors").and_then(|x| x.as_u64()) {
        out.push(("错误".into(), e.to_string()));
    }
    out
}

async fn panel_page(State(st): State<Arc<AppState>>, headers: HeaderMap, uri: Uri) -> Response {
    if !admin_ok(&st.cfg, &headers) {
        let bad = uri.query().unwrap_or("").contains("e=1");
        return Html(panel::login_page(&st.cfg.name, bad)).into_response();
    }
    let (keys, recent, nreq) = {
        let g = st.db();
        (
            db::keys_with_stats(&g, now()).unwrap_or_default(),
            db::recent(&g, 40).unwrap_or_default(),
            db::count(&g, "requests"),
        )
    };
    let cr = credits(&st).await;
    Html(panel::panel_page(
        &st.cfg.name,
        &st.cfg.upstream_base,
        &keys,
        &recent,
        nreq,
        &cr,
    ))
    .into_response()
}

async fn admin_login(
    State(st): State<Arc<AppState>>,
    Form(form): Form<HashMap<String, String>>,
) -> Response {
    let pw = form.get("password").cloned().unwrap_or_default();
    if st.cfg.admin_password.is_empty() || pw != st.cfg.admin_password {
        tokio::time::sleep(Duration::from_millis(400)).await;
        return (StatusCode::SEE_OTHER, [(header::LOCATION, "/?e=1")]).into_response();
    }
    let issued = now();
    let token = format!("{issued}.{}", sign(&st.cfg.session_secret, &issued.to_string()));
    let cookie = format!("portal_session={token}; Path=/; HttpOnly; SameSite=Lax; Max-Age=43200");
    let mut resp = (StatusCode::SEE_OTHER, [(header::LOCATION, "/")]).into_response();
    if let Ok(v) = HeaderValue::from_str(&cookie) {
        resp.headers_mut().insert(header::SET_COOKIE, v);
    }
    resp
}

async fn admin_logout() -> Response {
    let mut resp = (StatusCode::SEE_OTHER, [(header::LOCATION, "/")]).into_response();
    resp.headers_mut().insert(
        header::SET_COOKIE,
        HeaderValue::from_static("portal_session=; Path=/; Max-Age=0"),
    );
    resp
}

fn unauthorized() -> Response {
    (StatusCode::UNAUTHORIZED, Json(json!({"error": "login required"}))).into_response()
}

async fn api_keys(State(st): State<Arc<AppState>>, headers: HeaderMap) -> Response {
    if !admin_ok(&st.cfg, &headers) {
        return unauthorized();
    }
    let g = st.db();
    let keys: Vec<Value> = db::keys_with_stats(&g, now())
        .unwrap_or_default()
        .into_iter()
        .map(|k| {
            json!({
                "id": k.id, "name": k.name, "prefix": k.prefix,
                "created_at": k.created_at, "last_used": k.last_used, "disabled": k.disabled,
                "requests_24h": k.requests_24h, "tokens_24h": k.tokens_24h,
                "tokens_7d": k.tokens_7d, "requests_total": k.requests_total,
                "tokens_total": k.tokens_total,
            })
        })
        .collect();
    let recent: Vec<Value> = db::recent(&g, 40)
        .unwrap_or_default()
        .into_iter()
        .map(|r| {
            json!({
                "ts": r.ts, "key": r.name, "model": r.model,
                "status": r.status, "streamed": r.streamed,
                "prompt_tokens": r.prompt, "completion_tokens": r.completion,
                "latency_ms": r.latency_ms,
            })
        })
        .collect();
    Json(json!({"gateway": st.cfg.name, "keys": keys, "recent": recent})).into_response()
}

async fn api_create(State(st): State<Arc<AppState>>, headers: HeaderMap, body: Bytes) -> Response {
    if !admin_ok(&st.cfg, &headers) {
        return unauthorized();
    }
    let name = serde_json::from_slice::<Value>(&body)
        .ok()
        .and_then(|v| v.get("name").and_then(|n| n.as_str()).map(str::to_string))
        .unwrap_or_default();
    let name = if name.trim().is_empty() {
        "unnamed".to_string()
    } else {
        name.trim().chars().take(60).collect()
    };
    let suffix: String = rand::thread_rng()
        .sample_iter(&Alphanumeric)
        .take(32)
        .map(char::from)
        .collect();
    let token = format!("aigw-{suffix}");
    let g = st.db();
    match db::create_key(&g, &name, &token, now()) {
        Ok(_) => Json(json!({"ok": true, "name": name, "token": token, "hint": "仅显示这一次"}))
            .into_response(),
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({"error": e.to_string()})),
        )
            .into_response(),
    }
}

async fn api_toggle(
    State(st): State<Arc<AppState>>,
    headers: HeaderMap,
    Path(id): Path<i64>,
) -> Response {
    if !admin_ok(&st.cfg, &headers) {
        return unauthorized();
    }
    let g = st.db();
    match db::toggle(&g, id) {
        Ok(disabled) => Json(json!({"ok": true, "disabled": disabled})).into_response(),
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({"error": e.to_string()})),
        )
            .into_response(),
    }
}

async fn api_delete(
    State(st): State<Arc<AppState>>,
    headers: HeaderMap,
    Path(id): Path<i64>,
) -> Response {
    if !admin_ok(&st.cfg, &headers) {
        return unauthorized();
    }
    let g = st.db();
    let _ = db::delete(&g, id);
    Json(json!({"ok": true})).into_response()
}

// ---------------------------------------------------------------- proxy
fn usage_of(v: &Value) -> (Option<i64>, Option<i64>) {
    let u = v.get("usage");
    let get = |k: &str| u.and_then(|x| x.get(k)).and_then(|x| x.as_i64());
    (get("prompt_tokens"), get("completion_tokens"))
}

fn usage_from_sse(tail: &str) -> (Option<i64>, Option<i64>) {
    let mut last = (None, None);
    for line in tail.lines() {
        let Some(rest) = line.trim_start().strip_prefix("data:") else {
            continue;
        };
        let rest = rest.trim();
        if rest.is_empty() || rest == "[DONE]" {
            continue;
        }
        if let Ok(v) = serde_json::from_str::<Value>(rest) {
            let (p, c) = usage_of(&v);
            if p.is_some() || c.is_some() {
                last = (p, c);
            }
        }
    }
    last
}

async fn proxy(State(st): State<Arc<AppState>>, req: Request) -> Response {
    let (parts, body) = req.into_parts();
    let path_q = parts
        .uri
        .path_and_query()
        .map(|p| p.as_str().to_string())
        .unwrap_or_else(|| parts.uri.path().to_string());
    let body = match to_bytes(body, 80 * 1024 * 1024).await {
        Ok(b) => b,
        Err(_) => {
            return (
                StatusCode::PAYLOAD_TOO_LARGE,
                Json(json!({"error": "body too large"})),
            )
                .into_response()
        }
    };
    let key_row = {
        let g = st.db();
        db::lookup_key(&g, &bearer(&parts.headers))
    };
    let Some((key_id, _name)) = key_row else {
        return (
            StatusCode::UNAUTHORIZED,
            Json(json!({"error": {"message": "invalid api key", "type": "invalid_request_error"}})),
        )
            .into_response();
    };

    let parsed: Option<Value> = serde_json::from_slice(&body).ok();
    let model = parsed
        .as_ref()
        .and_then(|v| v.get("model"))
        .and_then(|m| m.as_str())
        .map(str::to_string);
    let stream_requested = parsed
        .as_ref()
        .and_then(|v| v.get("stream"))
        .and_then(|s| s.as_bool())
        .unwrap_or(false)
        || parts
            .headers
            .get(header::ACCEPT)
            .and_then(|v| v.to_str().ok())
            .map(|a| a.contains("text/event-stream"))
            .unwrap_or(false);

    let mut req_headers = HeaderMap::new();
    for (k, v) in parts.headers.iter() {
        let name = k.as_str().to_ascii_lowercase();
        if matches!(
            name.as_str(),
            "host" | "authorization" | "content-length" | "accept-encoding" | "connection"
        ) {
            continue;
        }
        req_headers.insert(k.clone(), v.clone());
    }
    if let Ok(v) = HeaderValue::from_str(&format!("Bearer {}", st.cfg.upstream_key)) {
        req_headers.insert(header::AUTHORIZATION, v);
    }

    let ip = parts
        .headers
        .get("x-forwarded-for")
        .and_then(|v| v.to_str().ok())
        .map(|s| s.split(',').next().unwrap_or("").trim().to_string())
        .unwrap_or_default();
    let started = Instant::now();
    let url = format!("{}{}", st.cfg.upstream_base, path_q);

    let mut builder = st.http.request(parts.method.clone(), &url).headers(req_headers);
    if !body.is_empty() {
        builder = builder.body(body.to_vec());
    }
    let resp = match builder.send().await {
        Ok(r) => r,
        Err(e) => {
            {
                let g = st.db();
                let _ = db::record(
                    &g, key_id, now(), &st.cfg.name, model.as_deref(), parts.uri.path(),
                    Some(599), false, None, None, started.elapsed().as_millis() as i64, &ip,
                );
            }
            return (
                StatusCode::BAD_GATEWAY,
                Json(json!({"error": {"message": format!("upstream unreachable: {e}"), "type": "upstream_error"}})),
            )
                .into_response();
        }
    };

    let status = resp.status();
    let mut out_headers = HeaderMap::new();
    for (k, v) in resp.headers().iter() {
        if matches!(
            k.as_str(),
            "content-length" | "transfer-encoding" | "content-encoding" | "connection"
        ) {
            continue;
        }
        out_headers.insert(k.clone(), v.clone());
    }

    if !stream_requested {
        let bytes = match resp.bytes().await {
            Ok(b) => b,
            Err(e) => {
                return (StatusCode::BAD_GATEWAY, Json(json!({"error": e.to_string()}))).into_response()
            }
        };
        let payload: Option<Value> = serde_json::from_slice(&bytes).ok();
        let (p, c) = payload.as_ref().map(usage_of).unwrap_or((None, None));
        let model_used = payload
            .as_ref()
            .and_then(|v| v.get("model"))
            .and_then(|m| m.as_str())
            .map(str::to_string)
            .or(model.clone());
        {
            let g = st.db();
            let _ = db::record(
                &g, key_id, now(), &st.cfg.name, model_used.as_deref(), parts.uri.path(),
                Some(status.as_u16()), false, p, c, started.elapsed().as_millis() as i64, &ip,
            );
        }
        let mut out = Response::new(Body::from(bytes));
        *out.status_mut() = status;
        for (k, v) in out_headers.iter() {
            out.headers_mut().insert(k.clone(), v.clone());
        }
        return out;
    }

    let state = Arc::clone(&st);
    let path_only = parts.uri.path().to_string();
    let name = st.cfg.name.clone();
    let model_clone = model.clone();
    let stream = async_stream::stream! {
        let mut tail = String::new();
        let mut upstream = resp.bytes_stream();
        while let Some(chunk) = upstream.next().await {
            match chunk {
                Ok(bytes) => {
                    if !bytes.is_empty() {
                        tail.push_str(&String::from_utf8_lossy(&bytes));
                        if tail.len() > 6000 {
                            let cut = tail.len() - 4000;
                            let cut = (cut..tail.len())
                                .find(|i| tail.is_char_boundary(*i))
                                .unwrap_or(tail.len());
                            tail = tail[cut..].to_string();
                        }
                    }
                    yield Ok::<Bytes, std::io::Error>(bytes);
                }
                Err(e) => {
                    yield Err(std::io::Error::other(e));
                    break;
                }
            }
        }
        let (p, c) = usage_from_sse(&tail);
        {
            let g = state.db();
            let _ = db::record(
                &g, key_id, now(), &name, model_clone.as_deref(), &path_only,
                Some(status.as_u16()), true, p, c, started.elapsed().as_millis() as i64, &ip,
            );
        }
    };

    let mut out = Response::new(Body::from_stream(stream));
    *out.status_mut() = status;
    for (k, v) in out_headers.iter() {
        out.headers_mut().insert(k.clone(), v.clone());
    }
    out.headers_mut()
        .insert(header::CACHE_CONTROL, HeaderValue::from_static("no-cache"));
    out
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let cfg = Config::from_env();
    if cfg.admin_password.is_empty() || cfg.session_secret.is_empty() || cfg.upstream_base.is_empty() {
        eprintln!("GATEWAY_ADMIN_PASSWORD / GATEWAY_SESSION_SECRET / UPSTREAM_BASE required");
        std::process::exit(1);
    }
    let db_path = std::env::var("GATEWAY_DB").unwrap_or_else(|_| "/srv/ai-gateways/gateway.db".into());
    let conn = Connection::open(&db_path)?;
    db::init(&conn)?;

    let http = reqwest::Client::builder()
        .no_proxy()
        .connect_timeout(Duration::from_secs(10))
        .timeout(Duration::from_secs(1800))
        .build()?;

    let state = Arc::new(AppState {
        cfg,
        conn: Mutex::new(conn),
        http,
    });

    let app = Router::new()
        .route("/health", get(health))
        .route("/", get(panel_page))
        .route("/admin/login", post(admin_login))
        .route("/admin/logout", post(admin_logout))
        .route("/admin/api/keys", get(api_keys).post(api_create))
        .route("/admin/api/keys/{id}/toggle", post(api_toggle))
        .route("/admin/api/keys/{id}", delete(api_delete))
        .route("/v1/{*path}", any(proxy))
        .layer(DefaultBodyLimit::max(80 * 1024 * 1024))
        .with_state(state);

    let host = std::env::var("GATEWAY_HOST").unwrap_or_else(|_| "10.1.1.5".into());
    let port: u16 = std::env::var("GATEWAY_PORT")
        .unwrap_or_else(|_| "8787".into())
        .parse()
        .unwrap_or(8787);
    let addr = format!("{host}:{port}");
    let listener = tokio::net::TcpListener::bind(&addr).await?;
    println!("gateway front listening on {addr}");
    axum::serve(listener, app).await?;
    Ok(())
}
