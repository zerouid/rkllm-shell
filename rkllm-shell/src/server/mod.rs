#![allow(unused_variables)]
pub mod apis;
pub mod api_models;
pub mod model_config;
pub mod chat_template;
pub mod rkllm_runtime;
pub mod session_manager;
pub mod structured;
pub mod realtime;
pub mod systemone;
mod defaults;
mod vision;
pub mod audio;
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
    extract::State,
    http::{header, StatusCode},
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
use crate::server::realtime::realtime_routes;
use crate::server::rig_provider::RkllmClient;
use crate::server::systemone::systemone_routes;
use utoipa::OpenApi;


// ---------------------------------------------------------------------------
// Shared application state — accessible by all axum handlers via State<…>
// ---------------------------------------------------------------------------

/// Simple in-memory cache for model file digests
#[derive(Clone, Default)]
#[allow(dead_code)]
pub(crate) struct DigestCache(Arc<Mutex<HashMap<PathBuf, String>>>);

impl DigestCache {
    #[allow(dead_code)]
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
    #[allow(dead_code)]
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
    pub runtime: Arc<RkllmRuntime>,
    pub config: Arc<Config>,
    pub digest_cache: DigestCache,
    pub rig_client: RkllmClient,
    pub audio_encoder: Option<Arc<crate::server::audio::RknnAudioEncoder>>,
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
// Session/slot management handlers
// ---------------------------------------------------------------------------

/// Query parameters for slot endpoints.
#[derive(Debug, Clone, Default, serde::Deserialize)]
struct SlotsQuery {
    model: Option<String>,
}

/// GET /slots — list session slot states for a model.
async fn list_slots(
    State(state): State<AppState>,
    query: axum::extract::Query<SlotsQuery>,
) -> impl axum::response::IntoResponse {
    let model_key = query.0.model.clone().unwrap_or_else(|| {
        state
            .runtime
            .list_running_models()
            .into_iter()
            .next()
            .unwrap_or_default()
    });
    let snapshots = state.runtime.get_slot_snapshots(&model_key);
    (
        axum::http::StatusCode::OK,
        axum::Json(serde_json::json!({
            "model": model_key,
            "slots": snapshots
                .iter()
                .map(|s| serde_json::json!({
                    "id_slot": s.id_slot,
                    "state": s.state,
                    "is_processing": s.is_processing,
                    "session_bound": s.session_bound,
                    "prompt_tokens": s.prompt_tokens,
                    "updated_at": s.updated_at,
                }))
                .collect::<Vec<_>>()
        })),
    )
}

/// POST /slots/{id}/reset — reset a session slot.
async fn reset_slot(
    State(state): State<AppState>,
    axum::extract::Path(id_slot): axum::extract::Path<usize>,
    query: axum::extract::Query<SlotsQuery>,
) -> impl axum::response::IntoResponse {
    let model_key = query.0.model.clone().unwrap_or_default();
    state.runtime.reset_slot(&model_key, id_slot);
    (
        axum::http::StatusCode::OK,
        axum::Json(serde_json::json!({
            "id_slot": id_slot,
            "action": "reset",
            "success": true,
            "state": "idle",
        })),
    )
}

/// POST /slots/{id}/kvcache/clear — clear KV cache for a slot.
async fn clear_slot_kvcache(
    State(_state): State<AppState>,
    axum::extract::Path(_id_slot): axum::extract::Path<usize>,
    _query: axum::extract::Query<SlotsQuery>,
) -> impl axum::response::IntoResponse {
    (
        axum::http::StatusCode::OK,
        axum::Json(serde_json::json!({
            "action": "kvcache_clear",
            "success": true,
            "note": "KV cache is cleared between turns during inference",
        })),
    )
}

/// POST /slots/{id}/interrupt — interrupt inference for a slot.
async fn interrupt_slot(
    State(state): State<AppState>,
    axum::extract::Path(id_slot): axum::extract::Path<usize>,
    query: axum::extract::Query<SlotsQuery>,
) -> impl axum::response::IntoResponse {
    let model_key = query.0.model.clone().unwrap_or_default();
    state.runtime.set_slot_processing(&model_key, id_slot, false);
    (
        axum::http::StatusCode::OK,
        axum::Json(serde_json::json!({
            "id_slot": id_slot,
            "action": "interrupt",
            "success": true,
            "state": "idle",
        })),
    )
}

/// POST /slots/{id}/kvcache/save, /load, /pause, /resume — not yet implemented (501).
async fn slot_not_implemented() -> impl axum::response::IntoResponse {
    (
        axum::http::StatusCode::NOT_IMPLEMENTED,
        axum::Json(serde_json::json!({
            "error": "not implemented",
        })),
    )
}

/// GET /metrics — Prometheus text-format metrics.
async fn metrics_handler(
    State(state): State<AppState>,
) -> impl axum::response::IntoResponse {
    let running = state.runtime.loaded_model_count();
    let models = state.runtime.list_running_models();
    let mut output = String::new();
    output.push_str("# HELP rkllm_loaded_models Number of loaded RKLLM models\n");
    output.push_str("# TYPE rkllm_loaded_models gauge\n");
    output.push_str(&format!("rkllm_loaded_models {}\n", running));
    output.push_str("# HELP rkllm_model_info Information about loaded RKLLM model\n");
    output.push_str("# TYPE rkllm_model_info gauge\n");
    for model in &models {
        output.push_str(&format!(
            r#"rkllm_model_info{{model="{}"}}"#,
            model
        ));
        output.push_str(" 1\n");
    }
    (
        axum::http::StatusCode::OK,
        [(
            axum::http::header::CONTENT_TYPE,
            "text/plain; version=0.0.4; charset=utf-8",
        )],
        output,
    )
        .into_response()
}

/// GET /props — v2.0-aligned model and runtime properties.
async fn props_handler(
    State(state): State<AppState>,
) -> impl axum::response::IntoResponse {
    let models = state.runtime.list_running_models();
    let model_name = models.first().cloned().unwrap_or_default();
    let model_path = state.runtime.get_model_path(&model_name);
    let running = state.runtime.loaded_model_count();
    let config = state.config.as_ref();

    (
        axum::http::StatusCode::OK,
        axum::Json(serde_json::json!({
            "model": model_name,
            "alias": model_name,
            "model_path": model_path,
            "target_platform": "rk3588",
            "build_type": "Release",
            "n_ctx": config.models_path.as_ref().and_then(|_| Some(4096)).unwrap_or(4096),
            "n_predict": 4096,
            "threads": 4,
            "cpu_mask": 0xF0u32,
            "prompt_cache": state.runtime.prompt_cache_path().is_some(),
            "n_session": 1,
            "queue_size": 8,
            "n_batch": 1,
            "temp": 0.8,
            "top_k": 1,
            "top_p": 0.9,
            "repeat_penalty": 1.1,
            "presence_penalty": 0.0,
            "frequency_penalty": 0.0,
            "id_slot": 0,
            "kv_cache_size": 0,
            "chat_template": "auto",
            "capabilities": {
                "function_calling": true,
                "json_schema": true,
                "json_schema_native_grammar": false,
                "image": false,
                "audio": false,
                "input_streaming": false,
                "linear_attention_checkpoint": false,
                "checkpoint_compiled": false
            },
            "realtime": {
                "enabled": false,
                "path": "/v1/realtime",
                "protocol": "realtime",
                "max_active": 1,
                "chat_template": "chatml"
            },
            "checkpoint": {
                "enabled": false,
                "start_pos": 0,
                "interval": 128,
                "max_count": 0,
                "tail_overwrite": false
            }
        })),
    )
}

/// GET /v1/health — service health status.
async fn health_handler(
    State(state): State<AppState>,
) -> impl axum::response::IntoResponse {
    let ready = state.runtime.loaded_model_count() > 0;
    let status = if ready { "ok" } else { "loading" };
    (
        axum::http::StatusCode::OK,
        axum::Json(serde_json::json!({
            "status": status,
            "model_loaded": ready,
            "runtime_tokenizer": "internal"
        })),
    )
}

// ---------------------------------------------------------------------------
// Server entry-point
// ---------------------------------------------------------------------------

pub async fn run_server(
    base_url: &str,
    static_dir: &str,
    config: Arc<Config>,
    prompt_cache_path: Option<PathBuf>,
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

    let mut runtime = RkllmRuntime::new(models_path);
    if let Some(ref cache_path) = prompt_cache_path {
        runtime.set_prompt_cache_path(cache_path.clone());
    }
    let runtime_arc = Arc::new(runtime);
    let rig_client = RkllmClient::new(runtime_arc.clone());

    // Create audio encoder if model path is configured
    let audio_encoder = config.audio_model_path.as_ref().and_then(|path| {
        let config = crate::server::audio::AudioEncoderConfig {
            model_path: path.to_string_lossy().to_string(),
            backend: config.audio_backend.parse().unwrap_or(crate::server::audio::AudioBackend::Auto),
            embed_dim: 1024,
            num_audio_tokens: 256,
            sample_rate: 16000,
            core_mask: 0,
            audio_start: config.audio_start.clone(),
            audio_end: config.audio_end.clone(),
            audio_content: config.audio_content.clone(),
            asr_embed_path: config.asr_embed_path.clone(),
            asr_mel_filter_path: config.asr_mel_filter_path.clone(),
        };
        crate::server::audio::RknnAudioEncoder::new(config).ok().map(Arc::new)
    });

    let state = AppState { 
        runtime: runtime_arc, 
        config,
        digest_cache: DigestCache::default(),
        rig_client,
        audio_encoder,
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
        // Session/slot management endpoints
        .route("/slots", get(list_slots))
        .route("/slots/{id}/reset", post(reset_slot))
        .route("/slots/{id}/kvcache/clear", post(clear_slot_kvcache))
        .route("/slots/{id}/interrupt", post(interrupt_slot))
        .route("/slots/{id}/kvcache/save", post(slot_not_implemented))
        .route("/slots/{id}/kvcache/load", post(slot_not_implemented))
        .route("/slots/{id}/pause", post(slot_not_implemented))
        .route("/slots/{id}/resume", post(slot_not_implemented))
        // Prometheus metrics endpoint
        .route("/metrics", get(metrics_handler))
        // v2.0-aligned endpoints
        .route("/props", get(props_handler))
        .route("/v1/health", get(health_handler))
        // Realtime WebSocket
        .merge(realtime_routes())
        // System One endpoints
        .merge(systemone_routes())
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
    let prompt_cache_path = config.prompt_cache_path.clone();
    let server_handle = tokio::spawn(async move {
        if let Err(e) = run_server(&base_url_for_server, &static_dir_owned, config_arc, prompt_cache_path, shutdown_rx).await {
            write::error(format!("Server error: {}", e)).ok();
        }
    });

    wait_for_server(&base_url).await?;
    write::info("Background server started".green()).ok();

    Ok((server_handle, shutdown_tx))
}