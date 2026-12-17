use axum::{
    Json, Router,
    body::to_bytes,
    extract::{Request, State},
    http::{HeaderValue, Method, StatusCode, header},
    response::{IntoResponse, Response},
};
use noesis_core::{
    Diagnostic, Result, ensure,
    json::parse,
    ledger::Ledger,
    runtime::{compare, plan, run, source, verify},
};
use serde_json::{Value, json};
use std::{
    path::PathBuf,
    sync::{Arc, Mutex},
    time::Duration,
};
use tokio::{net::TcpListener, sync::Semaphore, time::timeout};
use uuid::Uuid;

#[derive(Clone)]
struct Studio {
    host: String,
    token: String,
    db: Arc<Mutex<Ledger>>,
    assets: PathBuf,
    large: Arc<Semaphore>,
}
/// A parsed project can need many times the memory of its JSON text.
const LARGE: usize = 1024 * 1024;
#[tokio::main(worker_threads = 2)]
pub async fn serve(db: Ledger, port: u16) -> super::Result<()> {
    let assets = std::env::var_os("NOESIS_ASSETS")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../apps/workbench/dist")
        });
    for name in ["index.html", "app.js", "style.css"] {
        if !assets.join(name).is_file() {
            return Err("Missing workbench assets. Run npm run web.".into());
        }
    }
    let listener = TcpListener::bind(("127.0.0.1", port)).await?;
    let host = listener.local_addr()?.to_string();
    let state = Studio {
        host: host.clone(),
        token: format!(
            "{}{}",
            Uuid::new_v4().simple(),
            &Uuid::new_v4().simple().to_string()[..16]
        ),
        db: Arc::new(Mutex::new(db)),
        assets,
        large: Arc::new(Semaphore::new(2)),
    };
    let app = Router::new().fallback(route).with_state(state);
    println!("Noesis workbench  http://{host}");
    axum::serve(listener, app)
        .with_graceful_shutdown(async {
            let mut term =
                tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate()).unwrap();
            tokio::select! {_=tokio::signal::ctrl_c()=>{},_=term.recv()=>{}}
        })
        .await?;
    Ok(())
}
fn error(code: StatusCode, message: &str) -> Response {
    (code, Json(json!({"error":message}))).into_response()
}
fn internal() -> Response {
    error(
        StatusCode::INTERNAL_SERVER_ERROR,
        "Could not complete this request. Consult history before retrying.",
    )
}
async fn route(State(state): State<Studio>, req: Request) -> Response {
    let mut res = handle(state, req).await;
    let h = res.headers_mut();
    for (key, value) in [
        (
            "content-security-policy",
            "default-src 'self'; base-uri 'none'; object-src 'none'; frame-ancestors 'none'; form-action 'none'",
        ),
        ("x-content-type-options", "nosniff"),
        ("cache-control", "no-store"),
        ("referrer-policy", "no-referrer"),
    ] {
        h.insert(key, HeaderValue::from_static(value));
    }
    res
}
async fn handle(state: Studio, req: Request) -> Response {
    let h = req.headers();
    let origin = format!("http://{}", state.host);
    if h.get(header::HOST).is_none_or(|s| s != state.host.as_str())
        || h.get(header::ORIGIN).is_some_and(|s| s != origin.as_str())
        || h.get("sec-fetch-site")
            .is_some_and(|s| s != "same-origin" && s != "none")
    {
        return error(StatusCode::FORBIDDEN, "Use the printed loopback URL");
    }
    let path = req.uri().to_string();
    let get = req.method() == Method::GET;
    if get
        && let Some((name, mime)) = match path.as_str() {
            "/" => Some(("index.html", "text/html; charset=utf-8")),
            "/app.js" => Some(("app.js", "text/javascript; charset=utf-8")),
            "/style.css" => Some(("style.css", "text/css; charset=utf-8")),
            _ => None,
        }
    {
        return match std::fs::read_to_string(state.assets.join(name)) {
            Ok(body) => (
                [(header::CONTENT_TYPE, mime)],
                body.replacen("__LOCAL_TOKEN__", &state.token, 1),
            )
                .into_response(),
            Err(_) => internal(),
        };
    }
    if h.get("x-noesis").is_none_or(|s| s != state.token.as_str()) {
        return error(StatusCode::FORBIDDEN, "Reload the local workbench");
    }
    let authoring = path
        .strip_prefix("/api/")
        .is_some_and(|op| noesis_core::authoring::supports(op) && op != "projectExample");
    let mut permit = None;
    let body = if req.method() == Method::POST
        && (authoring || matches!(path.as_str(), "/api/preview" | "/api/run" | "/api/analyze"))
    {
        if !h.contains_key(header::ORIGIN) {
            return error(StatusCode::FORBIDDEN, "Expected same-origin request");
        }
        if h.get(header::CONTENT_TYPE)
            .is_none_or(|s| s != "application/json")
        {
            return error(StatusCode::BAD_REQUEST, "Expected JSON");
        }
        // Analysis may include two sources, 32 predicates and JSON escaping.
        let kib = if path.starts_with("/api/reference") {
            265 * 1024
        } else if path.starts_with("/api/bundle") {
            // An embedded JSON string may double in size when escaped.
            193 * 1024
        } else if matches!(
            path.as_str(),
            "/api/historicalReview" | "/api/historicalCapture"
        ) {
            73728
        } else if authoring {
            40960
        } else if path == "/api/analyze" {
            1024
        } else {
            96
        };
        // Large projects wait for a turn before their body is buffered. A body
        // of unknown length counts as large.
        let size = h
            .get(header::CONTENT_LENGTH)
            .and_then(|v| v.to_str().ok()?.parse().ok());
        if size.is_none_or(|n: usize| n > LARGE) {
            permit = state.large.clone().acquire_owned().await.ok();
        }
        let bytes = match timeout(
            Duration::from_secs(10),
            to_bytes(req.into_body(), kib * 1024),
        )
        .await
        {
            Ok(Ok(bytes)) => bytes,
            Ok(Err(_)) => {
                return error(
                    StatusCode::BAD_REQUEST,
                    &format!("Request exceeds {kib} KiB"),
                );
            }
            Err(_) => return error(StatusCode::REQUEST_TIMEOUT, "Request timed out"),
        };
        Some(bytes)
    } else if get
        && (matches!(
            path.as_str(),
            "/api/examples" | "/api/history" | "/api/projectExample"
        ) || path.starts_with("/api/runs/"))
    {
        None
    } else {
        return error(StatusCode::NOT_FOUND, "Unknown request");
    };
    struct Cancel(Arc<std::sync::atomic::AtomicBool>);
    impl Drop for Cancel {
        fn drop(&mut self) {
            self.0.store(true, std::sync::atomic::Ordering::Relaxed);
        }
    }
    let guard = Cancel(Arc::default());
    let cancel = guard.0.clone();
    tokio::task::spawn_blocking(move || {
        // Held until the work ends, even if the client has gone.
        let _permit = permit;
        let body = match body {
            None => Value::Null,
            // Run and preview keep the parser that 0.1 clients rely on.
            Some(bytes) if authoring || path == "/api/analyze" => match parse(&bytes) {
                Ok(v) if v.is_object() => v,
                Err(e) if e.message.starts_with("Duplicate") => {
                    return error(StatusCode::BAD_REQUEST, &e.message);
                }
                _ => return error(StatusCode::BAD_REQUEST, "Invalid request body"),
            },
            Some(bytes) => match serde_json::from_slice::<Value>(&bytes) {
                Ok(v) if v.is_object() => v,
                _ => return error(StatusCode::BAD_REQUEST, "Invalid request body"),
            },
        };
        match api(&state, &path, body, &cancel) {
            Ok(Some(value)) => Json(value).into_response(),
            Ok(None) => error(StatusCode::NOT_FOUND, "Unknown request"),
            Err(e) if e.phase != "storage" => {
                let mut detail = json!(e);
                detail["error"] = json!(e.message);
                (StatusCode::BAD_REQUEST, Json(detail)).into_response()
            }
            _ => internal(),
        }
    })
    .await
    .unwrap_or_else(|_| internal())
}
fn api(
    state: &Studio,
    path: &str,
    body: Value,
    cancel: &std::sync::atomic::AtomicBool,
) -> Result<Option<Value>> {
    if let Some(op) = path
        .strip_prefix("/api/")
        .filter(|op| noesis_core::authoring::supports(op))
    {
        if op.starts_with("reference") {
            return noesis_core::reference::dispatch(op, &body, cancel).map(Some);
        }
        if op.starts_with("bundle") {
            return noesis_core::bundle::dispatch(op, &body, cancel).map(Some);
        }
        if matches!(op, "historicalReview" | "historicalCapture") {
            return noesis_core::historical::dispatch(op, &body, cancel).map(Some);
        }
        if op == "projectReview" || op == "projectTest" {
            return noesis_core::project::dispatch_with_cancel(op, &body, cancel).map(Some);
        }
        return noesis_core::authoring::dispatch(op, &body).map(Some);
    }
    if path == "/api/examples" {
        return Ok(Some(super::examples()));
    }
    if path == "/api/analyze" {
        return noesis_core::analysis::analyze(&body).map(Some);
    }
    if path == "/api/preview" {
        let mut preview = plan(source(&body)?, &body["evidence"])?.snapshot;
        if body["includeProposal"] == true {
            preview["proposal"] = noesis_core::runtime::proposal(&preview, &Value::Null)?;
        }
        return Ok(Some(preview));
    }
    let db = state
        .db
        .lock()
        .map_err(|_| Diagnostic::new("storage", "Unavailable"))?;
    let r = match path {
        "/api/history" => return Ok(Some(json!(db.list(50)?))),
        "/api/run" => {
            ensure(
                body["id"].is_string() && body["granted"].is_boolean(),
                "Provide an attempt ID and grant decision",
            )?;
            run(
                &db,
                &json!({"id":body["id"],"source":body["source"],"evidence":body["evidence"],"parent":body["parent"],"granted":body["granted"]}),
            )?
        }
        _ => match db.get(&path["/api/runs/".len()..])? {
            Some(r) => r,
            None => return Ok(None),
        },
    };
    let diff = if let Some(id) = r["parent"].as_str() {
        compare(&db.require(id)?, &r)?
    } else {
        Value::Null
    };
    Ok(Some(
        json!({"record":r,"diff":diff,"validation":verify(&r)?}),
    ))
}
