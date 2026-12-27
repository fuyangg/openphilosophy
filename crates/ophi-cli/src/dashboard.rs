use super::*;
use axum::{
    Json, Router,
    extract::{Path, Query, Request, State},
    http::{StatusCode, header},
    middleware::{self, Next},
    response::{Html, Response},
    routing::get,
};

#[derive(Default, Deserialize)]
struct Filters {
    case_id: Option<String>,
    kind: Option<String>,
    q: Option<String>,
    before: Option<String>,
}

type ApiResult = Result<Json<Value>, StatusCode>;

async fn read(
    db: PathBuf,
    f: impl FnOnce(SqliteRepository) -> Result<Value, Error> + Send + 'static,
) -> ApiResult {
    tokio::task::spawn_blocking(move || SqliteRepository::open_read_only(db).and_then(f))
        .await
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?
        .map(Json)
        .map_err(|e| match e {
            Error::Validation(_) => StatusCode::BAD_REQUEST,
            Error::NotFound { .. } => StatusCode::NOT_FOUND,
            _ => StatusCode::INTERNAL_SERVER_ERROR,
        })
}

async fn overview(State(db): State<PathBuf>, Query(filter): Query<Filters>) -> ApiResult {
    let name = db
        .file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .into_owned();
    read(db, move |repo| {
        let id = filter.case_id.as_deref();
        let status = id
            .map(|id| repo.get_case_with_status(id))
            .transpose()?
            .flatten();
        Ok(json!({"name":name,"overview":repo.overview(id)?,"selected":status}))
    })
    .await
}

#[derive(Deserialize)]
struct TaskFilters {
    case_id: Option<String>,
    section: String,
    #[serde(default)]
    q: String,
    #[serde(default)]
    offset: usize,
}

async fn tasks(State(db): State<PathBuf>, Query(filter): Query<TaskFilters>) -> ApiResult {
    read(db, move |repo| {
        Ok(serde_json::to_value(repo.tasks(
            filter.case_id.as_deref(),
            &filter.section,
            &filter.q,
            filter.offset,
        )?)?)
    })
    .await
}

async fn entries(State(db): State<PathBuf>, Query(filter): Query<Filters>) -> ApiResult {
    read(db, move |repo| {
        Ok(serde_json::to_value(repo.previews(
            filter.case_id.as_deref(),
            filter.kind.as_deref(),
            filter.q.as_deref(),
            filter.before.as_deref(),
            20,
        )?)?)
    })
    .await
}

async fn entry(State(db): State<PathBuf>, Path(id): Path<String>) -> ApiResult {
    read(db, move |repo| {
        Ok(serde_json::to_value(repo.entry_graph(&id)?)?)
    })
    .await
}

// Only local browser origins. A custom header forces cross-origin scripts through
// a CORS preflight, which this server never grants.
async fn local_only(req: Request, next: Next) -> Result<Response, StatusCode> {
    let headers = req.headers();
    let host = headers
        .get(header::HOST)
        .and_then(|h| h.to_str().ok())
        .and_then(|h| h.parse::<axum::http::uri::Authority>().ok())
        .ok_or(StatusCode::FORBIDDEN)?;
    if !matches!(host.host(), "localhost" | "127.0.0.1" | "[::1]")
        || headers
            .get("sec-fetch-site")
            .is_some_and(|v| v != "same-origin" && v != "none")
        || (req.uri().path().starts_with("/api/")
            && !headers.get("x-ophi").is_some_and(|v| v == "1"))
    {
        return Err(StatusCode::FORBIDDEN);
    }
    let mut res = next.run(req).await;
    let h = res.headers_mut();
    h.insert(header::CACHE_CONTROL, "no-store".parse().unwrap());
    h.insert(header::X_CONTENT_TYPE_OPTIONS, "nosniff".parse().unwrap());
    h.insert(header::CONTENT_SECURITY_POLICY, "default-src 'self'; style-src 'self' 'unsafe-inline'; base-uri 'none'; frame-ancestors 'none'; object-src 'none'".parse().unwrap());
    Ok(res)
}

pub fn serve(db: PathBuf, port: u16, container: bool) -> Result<Value, Error> {
    SqliteRepository::open_read_only(&db)?;
    let app = Router::new()
        .route(
            "/",
            get(async || Html(include_str!("../../../packages/dashboard/dist/index.html"))),
        )
        .route(
            "/app.js",
            get(async || {
                (
                    [(header::CONTENT_TYPE, "text/javascript")],
                    include_str!("../../../packages/dashboard/dist/app.js"),
                )
            }),
        )
        .route(
            "/app.css",
            get(async || {
                (
                    [(header::CONTENT_TYPE, "text/css")],
                    include_str!("../../../packages/dashboard/dist/app.css"),
                )
            }),
        )
        .route("/api/overview", get(overview))
        .route("/api/tasks", get(tasks))
        .route("/api/entries", get(entries))
        .route("/api/entries/{id}", get(entry))
        .layer(middleware::from_fn(local_only))
        .with_state(db);
    tokio::runtime::Builder::new_current_thread().enable_all().build()?.block_on(async {
        let ip = if container { "0.0.0.0" } else { "127.0.0.1" };
        let listener = tokio::net::TcpListener::bind((ip,port)).await?;
        if container { eprintln!("Listening on all container interfaces without authentication. Publish to loopback only."); }
        eprintln!("OpenPhilosophy · http://127.0.0.1:{} (read-only)",listener.local_addr()?.port());
        axum::serve(listener, app).await?;
        Ok(Value::Null)
    })
}
