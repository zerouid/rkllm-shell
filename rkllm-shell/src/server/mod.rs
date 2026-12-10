#![allow(unused_variables)]
pub mod apis;
pub mod api_models;
pub mod model_config;
pub mod chat_template;
pub mod rkllm_runtime;
mod defaults;
mod vision;
pub mod runtime_trait;
mod mock_runtime;
mod test_helpers;
mod test_fixtures;
pub mod rig_provider;

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::{net::SocketAddr, time::Duration};

use axum::{
    body::Bytes,
    http::{header, HeaderValue, StatusCode},
    routing::{delete, get, post},
    response::IntoResponse,
    Router,
};
use apis::{
    chat::generate_chat_completion,
    embed::generate_embeddings,
    generate::generate_completion,
    models::{
        delete_model, list_local_models, list_running_models, pull_model, retrieve_model,
        show_model_info,
    },
};
use mime_guess::mime;
use owo_colors::OwoColorize;
use rkllm_runtime::RkllmRuntime;
use tokio::{sync::oneshot, time::sleep};

use crate::config::Config;
use crate::error::Result;
use crate::server::api_models::*;
use crate::server::rig_provider::RkllmClient;
use utoipa::OpenApi;



// ---------------------------------------------------------------------------
// Shared application state — accessible by all axum handlers via State<…>
// ---------------------------------------------------------------------------

/// Simple in-memory cache for model file digests
#[derive(Clone, Default)]
struct DigestCache(Arc<Mutex<HashMap<PathBuf, String>>>);

impl DigestCache {
    async fn get_or_compute(&self, path: &PathBuf) -> String {
        // Check cache first
        {
            let cache = self.0.lock().unwrap();
            if let Some(digest) = cache.get(path) {
                return digest.clone();
            }
        }
        
        // Compute digest (this is slow for large files, but we only do it once per file)
        let result = crate::server::apis::models::sha256_file_async(path.clone()).await.unwrap_or_default();
        
        // Store in cache
        {
            let mut cache = self.0.lock().unwrap();
            cache.insert(path.clone(), result.clone());
        }
        
        result
    }
    
    /// Pre-compute digests for multiple files concurrently (available for future use)
    async fn precompute_all(&self, paths: &[PathBuf]) {
        let mut futures = Vec::new();
        for path in paths {
            // Check if already cached
            let needs_compute = {
                let cache = self.0.lock().unwrap();
                !cache.contains_key(path)
            };
            
            if needs_compute {
                let path_clone = path.clone();
                let cache_clone = self.clone();
                futures.push(async move {
                    let result = crate::server::apis::models::sha256_file_async(path_clone.clone()).await.unwrap_or_default();
                    let mut cache = cache_clone.0.lock().unwrap();
                    cache.insert(path_clone, result);
                });
            }
        }
        
        // Run all digest computations concurrently
        futures::future::join_all(futures).await;
    }
}

#[derive(Clone)]
pub struct AppState {
    pub runtime: RkllmRuntime,
    pub config: Arc<Config>,
    pub digest_cache: DigestCache,
    pub rig_client: RkllmClient,
}

// ---------------------------------------------------------------------------
// Generic static UI serving
// ---------------------------------------------------------------------------

/// Serve a file from the static UI directory.
/// Falls back to index.html for SPA routing (extensionless paths) when the file
/// is not found. Asset requests (with file extensions) return 404 if missing.
async fn serve_ui(uri: axum::http::Uri, static_dir: std::path::PathBuf) -> impl axum::response::IntoResponse {
    let path = uri.path();
    let path = path.strip_prefix('/').unwrap_or(path);

    // Try to find the file in the static directory
    let file_path = static_dir.join(path);
    if file_path.is_file() {
        if let Ok(content) = std::fs::read(&file_path) {
            let mime_type = mime_guess::from_path(path)
                .first()
                .unwrap_or(mime::TEXT_PLAIN_UTF_8);
            return (
                [(header::CONTENT_TYPE, mime_type.to_string())],
                content.to_vec(),
            )
                .into_response();
        }
    }

    // Only fall back to index.html for SPA routes (paths without a file extension).
    // Asset requests (.png, .ico, .css, .js, etc.) that are missing should return 404.
    let has_extension = Path::new(path)
        .extension()
        .map(|e| !e.is_empty())
        .unwrap_or(false);

    if !has_extension {
        let index_path = static_dir.join("index.html");
        if let Ok(content) = std::fs::read(&index_path) {
            return (
                [(header::CONTENT_TYPE, mime::TEXT_HTML_UTF_8.to_string())],
                content.to_vec(),
            )
                .into_response();
        }
    }

    // Last resort: empty response
    (StatusCode::NOT_FOUND, "Not found").into_response()
}

/// Find the static UI directory: first try OUT_DIR (build time),
/// then relative to the binary (runtime).

// ---------------------------------------------------------------------------
// OpenAPI spec
// ---------------------------------------------------------------------------

#[derive(utoipa::OpenApi)]
#[openapi(
    paths(
        apis::chat::generate_chat_completion,
        apis::embed::generate_embeddings,
        apis::generate::generate_completion,
        apis::models::list_local_models,
        apis::models::show_model_info,
        apis::models::delete_model,
        apis::models::list_running_models,
        apis::models::pull_model,
        apis::models::retrieve_model,
        apis::chat::openai_chat_completions,
    ),
    components(
        schemas(
            ChatCompletionRequestMessage,
            ModelOptions,
            ChatCompletionRequest,
            GenerateRequest,
            ChatCompletionResponse,
            GenerateResponse,
            PullRequest,
            ProgressResponse,
            EmbedInput,
            EmbedRequest,
            EmbedResponse,
            DeleteRequest,
            ShowRequest,
            ShowResponse,
            ListResponse,
            ListModelResponse,
            ModelDetails,
            Role,
            ServiceTier,
            OpenAiChatRequest,
            OpenAiChatResponse,
            OpenAiMessage,
            OpenAiChoice,
            OpenAiUsage,
        )
    ),
    tags(
        (name = "rkllm", description = "rkllm API")
    )
)]
pub struct ApiDoc;

// ---------------------------------------------------------------------------
// Server entry-point
// ---------------------------------------------------------------------------

pub async fn run_server(
    base_url: &str,
    static_dir: &str,
    config: Arc<Config>,
    shutdown_rx: oneshot::Receiver<()>,
) -> Result<()> {
    let models_path = config
        .models_path
        .clone()
        .unwrap_or_else(|| PathBuf::from("./data"));

    // Ensure the models directory exists.
    if !models_path.exists() {
        std::fs::create_dir_all(&models_path).ok();
    }

    let runtime = RkllmRuntime::new(models_path);
    let runtime_arc = Arc::new(runtime);
    let rig_client = RkllmClient::new(runtime_arc.clone());
    let state = AppState { 
        runtime: (*runtime_arc).clone(), 
        config,
        digest_cache: DigestCache::default(),
        rig_client,
    };

    let openapi = ApiDoc::openapi();
    let static_dir = std::path::PathBuf::from(static_dir);
    let static_dir_for_routes = static_dir.clone();
    let app = Router::new()
        .route("/", get(move |uri| serve_ui(uri, static_dir.clone())))
        .route("/{*path}", get(move |uri| serve_ui(uri, static_dir_for_routes.clone())))
        .route("/api/generate", post(generate_completion))
        .route("/api/chat", post(generate_chat_completion))
        .route("/api/embed", post(generate_embeddings))
        .route("/api/tags", get(list_local_models))
        .route("/api/show", post(show_model_info))
        .route("/api/delete", delete(delete_model))
        .route("/api/ps", get(list_running_models))
        .route("/api/pull", post(pull_model))
        // Agent API endpoints
        .route("/api/agent/chat", post(apis::agent::agent_chat))
        .route("/api/agent/stream", post(apis::agent::agent_stream))
        // OpenAI-compatible endpoints
        .route("/v1/models", get(list_local_models))
        .route("/v1/models/{model}", get(retrieve_model))
        .route(
            "/v1/chat/completions",
            post(apis::chat::openai_chat_completions),
        )
        .with_state(state)
        .route("/healthz", get(|| async { "OK" }))
        .merge(
            utoipa_swagger_ui::SwaggerUi::new("/docs")
                .url("/openapi.json", openapi),
        );

    let addr = base_url.parse::<SocketAddr>().map_err(|e| {
        crate::error::Error::Server(format!(
            "Invalid address '{}': {}",
            base_url, e
        ))
    })?;
    let listener = tokio::net::TcpListener::bind(&addr).await.map_err(|e| {
        crate::error::Error::Server(format!(
            "Failed to bind to address {}: {}. The port may already be in use.",
            addr, e
        ))
    })?;

    use crate::terminal::message::write;
    write::info(format!("Listening on http://{}", addr).green()).ok();

    axum::serve(listener, app)
        .with_graceful_shutdown(async {
            shutdown_rx.await.ok();
        })
        .await
        .map_err(|e| crate::error::Error::Server(format!("Server error: {}", e)))?;

    write::info("Server has been shut down.".green()).ok();
    Ok(())
}

async fn wait_for_server(base_url: &str) -> crate::error::Result<()> {
    let client = reqwest::Client::new();
    for _ in 0..50 {
        if let Ok(response) = client
            .get(format!("http://{}/healthz", base_url))
            .send()
            .await
        {
            if response.status().is_success() || response.status().is_client_error() {
                return Ok(());
            }
        }
        sleep(Duration::from_millis(100)).await;
    }
    Err(crate::error::Error::Server(
        "Server failed to start within timeout".to_owned(),
    ))
}

pub async fn start_background_server(
    config: &Config,
    static_dir: &str,
) -> Result<(tokio::task::JoinHandle<()>, oneshot::Sender<()>)> {
    let (shutdown_tx, shutdown_rx) = oneshot::channel();
    let base_url = config.base_url.clone();
    let base_url_for_server = base_url.clone();
    let config_arc = Arc::new(config.clone());

    use crate::terminal::message::write;
    let static_dir_owned = static_dir.to_string();
    let server_handle = tokio::spawn(async move {
        if let Err(e) = run_server(&base_url_for_server, &static_dir_owned, config_arc, shutdown_rx).await {
            write::error(format!("Server error: {}", e)).ok();
        }
    });

    wait_for_server(&base_url).await?;
    write::info("Background server started".green()).ok();

    Ok((server_handle, shutdown_tx))
}