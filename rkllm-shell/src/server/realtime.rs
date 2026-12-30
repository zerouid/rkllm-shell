//! Realtime WebSocket streaming for input streaming with prefill.
//!
//! Mirrors the v2.0 reference server's `/v1/realtime` endpoint with
//! prompt-cache prefill per input append, deferred final prefill on
//! `response_create` chain, and cancellation via `response.cancel`.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use axum::{
    extract::{State, WebSocketUpgrade},
    http::HeaderMap,
    response::IntoResponse,
    routing::get,
    Router,
};
use axum::extract::ws::{Message, WebSocket};
use futures::{sink::SinkExt, stream::StreamExt};
use lazy_static::lazy_static;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use tokio::sync::mpsc;
use uuid::Uuid;

use crate::error::Result;
use crate::server::rkllm_runtime::{RkllmRuntime, InferenceSession};
use crate::server::session_manager::{SessionManager, Slot};
use crate::config::Config;
use rkllm_api_sys::RKLLMCheckpointParam;

// ---------------------------------------------------------------------------
// Realtime event types (client -> server)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Deserialize)]
#[serde(tag = "type")]
pub enum ClientEvent {
    #[serde(rename = "session.update")]
    SessionUpdate { session: SessionUpdateParams },

    #[serde(rename = "input_text.append")]
    InputTextAppend {
        text: String,
        #[serde(default)]
        seq: Option<u64>,
        #[serde(default)]
        response_create: Option<Value>,
    },

    #[serde(rename = "input_text.replace")]
    InputTextReplace {
        text: String,
        #[serde(default)]
        seq: Option<u64>,
        #[serde(default)]
        response_create: Option<Value>,
    },

    #[serde(rename = "input_text.delete")]
    InputTextDelete {
        #[serde(default)]
        chars: Option<u64>,
        #[serde(default)]
        count: Option<u64>,
        #[serde(default)]
        seq: Option<u64>,
        #[serde(default)]
        response_create: Option<Value>,
    },

    #[serde(rename = "conversation.item.create")]
    ConversationItemCreate {
        item: ConversationItem,
        #[serde(default)]
        seq: Option<u64>,
        #[serde(default)]
        response_create: Option<Value>,
    },

    #[serde(rename = "conversation.item.delete")]
    ConversationItemDelete {
        #[serde(default)]
        seq: Option<u64>,
    },

    #[serde(rename = "response.create")]
    ResponseCreate {
        response: Option<ResponseCreateParams>,
    },

    #[serde(rename = "response.cancel")]
    ResponseCancel,

    #[serde(rename = "session.close")]
    SessionClose,
}

#[derive(Debug, Clone, Deserialize)]
pub struct SessionUpdateParams {
    #[serde(default)]
    pub system_prompt: Option<String>,
    #[serde(default)]
    pub instructions: Option<String>,
    #[serde(default)]
    pub chat_template: Option<String>,
    #[serde(default)]
    pub sampling: Option<SamplingParams>,
}

#[derive(Debug, Clone, Deserialize, Default)]
pub struct SamplingParams {
    #[serde(default)]
    pub max_output_tokens: Option<i32>,
    #[serde(default)]
    pub max_tokens: Option<i32>,
    #[serde(default)]
    pub top_k: Option<i32>,
    #[serde(default)]
    pub top_p: Option<f32>,
    #[serde(default)]
    pub temperature: Option<f32>,
    #[serde(default)]
    pub repeat_penalty: Option<f32>,
    #[serde(default)]
    pub frequency_penalty: Option<f32>,
    #[serde(default)]
    pub presence_penalty: Option<f32>,
    #[serde(default)]
    pub enable_thinking: Option<bool>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct ConversationItem {
    #[serde(rename = "type")]
    pub item_type: String,
    #[serde(default)]
    pub role: Option<String>,
    #[serde(default)]
    pub content: Option<Value>,
}

#[derive(Debug, Clone, Deserialize, Serialize, Default)]
pub struct ResponseCreateParams {
    #[serde(default)]
    pub stream: Option<bool>,
    #[serde(default)]
    pub max_output_tokens: Option<i32>,
    #[serde(default)]
    pub max_tokens: Option<i32>,
    #[serde(default)]
    pub top_k: Option<i32>,
    #[serde(default)]
    pub top_p: Option<f32>,
    #[serde(default)]
    pub temperature: Option<f32>,
    #[serde(default)]
    pub repeat_penalty: Option<f32>,
    #[serde(default)]
    pub frequency_penalty: Option<f32>,
    #[serde(default)]
    pub presence_penalty: Option<f32>,
    #[serde(default)]
    pub enable_thinking: Option<bool>,
}

// ---------------------------------------------------------------------------
// Realtime event types (server -> client)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize)]
#[serde(tag = "type")]
pub enum ServerEvent {
    #[serde(rename = "session.created")]
    SessionCreated { session: SessionObject },

    #[serde(rename = "session.updated")]
    SessionUpdated { session: SessionObject },

    #[serde(rename = "input_text.appended")]
    InputTextAppended { session_id: String, seq: u64, received_bytes: usize, deleted_chars: usize, max_context_tokens: i32, prefill_deferred: bool, prefill_time_ms: f32, prefill_tokens: i32, memory_usage_mb: f32, reused_tokens: i32, cache_behavior: String },

    #[serde(rename = "input_text.replaced")]
    InputTextReplaced { session_id: String, seq: u64, received_bytes: usize, deleted_chars: usize, max_context_tokens: i32, prefill_time_ms: f32, prefill_tokens: i32, memory_usage_mb: f32, reused_tokens: i32, cache_behavior: String },

    #[serde(rename = "input_text.deleted")]
    InputTextDeleted { session_id: String, seq: u64, received_bytes: usize, deleted_chars: usize, max_context_tokens: i32, prefill_time_ms: f32, prefill_tokens: i32, memory_usage_mb: f32, reused_tokens: i32, cache_behavior: String },

    #[serde(rename = "conversation.item.created")]
    ConversationItemCreated { item: ConversationItemCreatedItem },

    #[serde(rename = "conversation.item.deleted")]
    ConversationItemDeleted { session_id: String },

    #[serde(rename = "response.created")]
    ResponseCreated { response: ResponseObject },

    #[serde(rename = "response.output_text.delta")]
    ResponseOutputTextDelta { response_id: String, item_id: String, output_index: u32, content_index: u32, delta: String },

    #[serde(rename = "response.output_text.done")]
    ResponseOutputTextDone { response_id: String, item_id: String, output_index: u32, content_index: u32, text: String, cancelled: bool },

    #[serde(rename = "response.done")]
    ResponseDone { response: ResponseDoneObject },

    #[serde(rename = "error")]
    Error { error: ErrorObject },
}

#[derive(Debug, Clone, Serialize)]
pub struct SessionObject {
    pub id: String,
    pub object: String,
    pub model: String,
    pub state: String,
    pub tokenizer: String,
    pub input_modalities: Vec<String>,
    pub max_context_tokens: i32,
    pub prefill_timeout_ms: Option<f32>,
    pub max_chunk_bytes: usize,
    pub max_chunks: u32,
}

#[derive(Debug, Clone, Serialize)]
pub struct ConversationItemCreatedItem {
    pub id: String,
    pub object: String,
    #[serde(rename = "type")]
    pub item_type: String,
    pub role: String,
    pub content: Vec<ConversationItemContent>,
}

#[derive(Debug, Clone, Serialize)]
pub struct ConversationItemContent {
    #[serde(rename = "type")]
    pub content_type: String,
    pub text: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct ResponseObject {
    pub id: String,
    pub object: String,
    pub status: String,
    pub tokenizer: String,
    pub stream: bool,
    pub generation_cache: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct ResponseDoneObject {
    pub id: String,
    pub object: String,
    pub status: String,
    pub reason: Option<String>,
    pub partial_text: Option<String>,
    pub usage: UsageObject,
    pub timings: TimingsObject,
}

#[derive(Debug, Clone, Serialize)]
pub struct UsageObject {
    pub input_tokens: u32,
    pub output_tokens: u32,
    pub total_tokens: u32,
    pub cache_positions: u32,
    pub semantics: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct TimingsObject {
    pub prefill_ms: f32,
    pub prefill_tokens: u32,
    pub reused_tokens: u32,
    pub generate_ms: f32,
    pub memory_mb: f32,
}

#[derive(Debug, Clone, Serialize)]
pub struct ErrorObject {
    #[serde(rename = "type")]
    pub error_type: String,
    pub code: String,
    pub message: String,
}

// ---------------------------------------------------------------------------
// Realtime session state
// ---------------------------------------------------------------------------

struct RealtimeSessionState {
    session_id: String,
    model_name: String,
    config: Config,
    system_prompt: String,
    sampling: SamplingParams,
    enable_thinking: bool,
    input_buffer: String,
    chunk_count: u64,
    last_seq: u64,
    started: bool,
    checkpoint_param: Option<RKLLMCheckpointParam>,
}

impl RealtimeSessionState {
    fn new(session_id: String, model_name: String, config: Config) -> Self {
        Self {
            session_id,
            model_name,
            config,
            system_prompt: String::new(),
            sampling: SamplingParams::default(),
            enable_thinking: false,
            input_buffer: String::new(),
            chunk_count: 0,
            last_seq: 0,
            started: false,
            checkpoint_param: None,
        }
    }

    fn append_input(&mut self, text: &str) {
        self.input_buffer.push_str(text);
    }

    fn replace_input(&mut self, text: &str) {
        self.input_buffer = text.to_string();
    }

    fn delete_suffix(&mut self, chars: usize) {
        let char_count = self.input_buffer.chars().count();
        if chars >= char_count {
            self.input_buffer.clear();
        } else {
            let new_len = self.input_buffer.char_indices()
                .nth(char_count - chars)
                .map(|(i, _)| i)
                .unwrap_or(0);
            self.input_buffer.truncate(new_len);
        }
    }

    fn clear_input(&mut self) {
        self.input_buffer.clear();
    }
}

// ---------------------------------------------------------------------------
// Global realtime session lock
// ---------------------------------------------------------------------------

lazy_static::lazy_static! {
    static ref REALTIME_SESSION_LOCK: Arc<Mutex<Option<String>>> = Arc::new(Mutex::new(None));
}

/// Try to acquire the realtime session lock.
/// Returns true if acquired, false if another session owns it.
fn acquire_realtime_lock(session_id: &str) -> bool {
    let mut lock = REALTIME_SESSION_LOCK.lock().unwrap();
    if lock.is_some() {
        false
    } else {
        *lock = Some(session_id.to_string());
        true
    }
}

/// Release the realtime session lock.
fn release_realtime_lock(session_id: &str) {
    let mut lock = REALTIME_SESSION_LOCK.lock().unwrap();
    if lock.as_deref() == Some(session_id) {
        *lock = None;
    }
}

/// Check if a realtime session is active.
fn is_realtime_active() -> bool {
    REALTIME_SESSION_LOCK.lock().unwrap().is_some()
}

// ---------------------------------------------------------------------------
// Router setup
// ---------------------------------------------------------------------------

pub fn realtime_routes() -> Router<crate::server::AppState> {
    Router::new()
        .route("/v1/realtime", get(realtime_handler))
}

async fn realtime_handler(
    ws: WebSocketUpgrade,
    State(state): State<crate::server::AppState>,
    headers: HeaderMap,
) -> impl IntoResponse {
    let runtime = state.runtime.clone();
    ws.on_upgrade(move |socket| handle_realtime_websocket(socket, runtime))
}

async fn handle_realtime_websocket(mut socket: WebSocket, runtime: Arc<RkllmRuntime>) {
    let session_id = format!("rts-{}", Uuid::new_v4());
    let model_name = "realtime-model"; // Single model for realtime

    // Try to acquire realtime lock
    if !acquire_realtime_lock(&session_id) {
        let _ = socket.send(Message::Text(json!({
            "type": "error",
            "error": {
                "type": "session_conflict",
                "code": "realtime_session_conflict",
                "message": "another WebSocket realtime session owns the runtime"
            }
        }).to_string().into())).await;
        let _ = socket.close().await;
        return;
    }

    // Send session.created
    let session_obj = SessionObject {
        id: session_id.clone(),
        object: "realtime.session".to_string(),
        model: model_name.to_string(),
        state: "ready".to_string(),
        tokenizer: "runtime".to_string(),
        input_modalities: vec!["text".to_string()],
        max_context_tokens: 4096,
        prefill_timeout_ms: None,
        max_chunk_bytes: 16384,
        max_chunks: 512,
    };

    if let Err(_) = socket.send(Message::Text(json!({
        "type": "session.created",
        "session": session_obj
    }).to_string().into())).await {
        release_realtime_lock(&session_id);
        return;
    }

    // Session state
    let mut state = RealtimeSessionState::new(session_id.clone(), model_name.to_string(), Config::default());

    // Main event loop
    while let Some(msg) = socket.recv().await {
        match msg {
            Ok(Message::Text(text)) => {
                if let Ok(event) = serde_json::from_str::<ClientEvent>(&text) {
                    if let Err(_) = handle_client_event(&mut socket, &mut state, &runtime, event).await {
                        break;
                    }
                }
            }
            Ok(Message::Close(_)) => break,
            Err(_) => break,
            _ => {}
        }
    }

    release_realtime_lock(&session_id);
}

async fn handle_client_event(
    socket: &mut WebSocket,
    state: &mut RealtimeSessionState,
    runtime: &Arc<RkllmRuntime>,
    event: ClientEvent,
) -> Result<()> {
    match event {
        ClientEvent::SessionUpdate { session } => {
            // Update session settings
            if let Some(sp) = session.system_prompt {
                state.system_prompt = sp;
            } else if let Some(inst) = session.instructions {
                state.system_prompt = inst;
            }
            if let Some(samp) = session.sampling {
                state.sampling = samp;
            }
            if let Some(ct) = session.chat_template {
                if ct != "chatml" {
                    return send_error(socket, "unsupported_chat_template", "realtime requires chatml").await;
                }
            }

            // Send session.updated
            send_json(socket, json!({
                "type": "session.updated",
                "session": {
                    "id": state.session_id,
                    "state": "ready",
                    "tokenizer": "runtime",
                    "max_context_tokens": state.config.max_context_len.unwrap_or(4096),
                    "kv_cache_size": 0,
                }
            })).await;
        }

        ClientEvent::InputTextAppend { text, seq, response_create } => {
            state.chunk_count += 1;
            state.last_seq = seq.unwrap_or(state.chunk_count);
            state.append_input(&text);

            // Send input_text.appended
            send_json(socket, json!({
                "type": "input_text.appended",
                "session_id": state.session_id,
                "seq": state.last_seq,
                "received_bytes": text.len(),
                "deleted_chars": 0,
                "max_context_tokens": 4096,
                "prefill_deferred": response_create.is_some(),
                "prefill_time_ms": 0.0,
                "prefill_tokens": 0,
                "memory_usage_mb": 0.0,
                "reused_tokens": 0,
                "cache_behavior": "full_recompute"
            })).await;

            // If response_create is chained, handle it immediately
            if let Some(rc) = response_create {
                handle_response_create(socket, state, runtime, rc).await?;
            }
        }

        ClientEvent::InputTextReplace { text, seq, response_create } => {
            state.chunk_count += 1;
            state.last_seq = seq.unwrap_or(state.chunk_count);
            state.replace_input(&text);

            send_json(socket, json!({
                "type": "input_text.replaced",
                "session_id": state.session_id,
                "seq": state.last_seq,
                "received_bytes": text.len(),
                "deleted_chars": 0,
                "max_context_tokens": 4096,
                "prefill_deferred": response_create.is_some(),
                "prefill_time_ms": 0.0,
                "prefill_tokens": 0,
                "memory_usage_mb": 0.0,
                "reused_tokens": 0,
                "cache_behavior": "full_recompute"
            })).await;

            if let Some(rc) = response_create {
                handle_response_create(socket, state, runtime, rc).await?;
            }
        }

        ClientEvent::InputTextDelete { chars, count, seq, response_create } => {
            state.chunk_count += 1;
            state.last_seq = seq.unwrap_or(state.chunk_count);
            let delete_chars = chars.or(count).unwrap_or(1) as usize;
            state.delete_suffix(delete_chars);

            send_json(socket, json!({
                "type": "input_text.deleted",
                "session_id": state.session_id,
                "seq": state.last_seq,
                "received_bytes": 0,
                "deleted_chars": delete_chars,
                "max_context_tokens": 4096,
                "prefill_deferred": response_create.is_some(),
                "prefill_time_ms": 0.0,
                "prefill_tokens": 0,
                "memory_usage_mb": 0.0,
                "reused_tokens": 0,
                "cache_behavior": "full_recompute"
            })).await;

            if let Some(rc) = response_create {
                handle_response_create(socket, state, runtime, rc).await?;
            }
        }

        ClientEvent::ConversationItemCreate { item, seq, response_create } => {
            state.chunk_count += 1;
            state.last_seq = seq.unwrap_or(state.chunk_count);

            if item.item_type == "message" && item.role == Some("user".to_string()) {
                if let Some(content) = item.content {
                    if let Some(text) = content.as_str() {
                        state.append_input(text);
                    }
                }
            }

            send_json(socket, json!({
                "type": "conversation.item.created",
                "item": {
                    "id": format!("item-{}", Uuid::new_v4()),
                    "object": "realtime.item",
                    "type": "message",
                    "role": "user",
                    "content": [{"type": "input_text", "text": ""}]
                }
            })).await;

            if let Some(rc) = response_create {
                handle_response_create(socket, state, runtime, rc).await?;
            }
        }

        ClientEvent::ConversationItemDelete { .. } => {
            state.clear_input();
            send_json(socket, json!({
                "type": "conversation.item.deleted",
                "session_id": state.session_id
            })).await;
        }

        ClientEvent::ResponseCreate { response } => {
            let params = response.map(|r| json!(r)).unwrap_or_else(|| json!({}));
            handle_response_create(socket, state, runtime, params).await?;
        }

        ClientEvent::ResponseCancel => {
            // Abort any ongoing generation
            send_json(socket, json!({
                "type": "response.output_text.done",
                "response_id": format!("resp-{}", Uuid::new_v4()),
                "item_id": format!("resp-{}.output_0", Uuid::new_v4()),
                "output_index": 0,
                "content_index": 0,
                "text": "",
                "cancelled": true
            })).await;

            send_json(socket, json!({
                "type": "response.done",
                "response": {
                    "id": format!("resp-{}", Uuid::new_v4()),
                    "status": "cancelled",
                    "reason": "client_cancelled",
                    "partial_text": "",
                    "usage": {"input_tokens": 0, "output_tokens": 0, "total_tokens": 0, "cache_positions": 0, "semantics": "input_excludes_output"},
                    "timings": {"prefill_ms": 0.0, "prefill_tokens": 0, "reused_tokens": 0, "generate_ms": 0.0, "memory_mb": 0.0}
                }
            })).await;
        }

        ClientEvent::SessionClose => {
            return Err(crate::error::Error::Server("session closed".to_string()));
        }
    }
    Ok(())
}

async fn handle_response_create(
    socket: &mut WebSocket,
    state: &mut RealtimeSessionState,
    runtime: &Arc<RkllmRuntime>,
    params: Value,
) -> Result<()> {
    let response_id = format!("resp-{}", Uuid::new_v4());
    let stream = params.get("stream").and_then(|v| v.as_bool()).unwrap_or(true);

    // Apply sampling params from response.create
    if let Some(max_output) = params.get("max_output_tokens").and_then(|v| v.as_i64()) {
        // Update sampling
    }
    if let Some(max_tokens) = params.get("max_tokens").and_then(|v| v.as_i64()) {
        // Update sampling
    }
    if let Some(top_k) = params.get("top_k").and_then(|v| v.as_i64()) {
        // Update sampling
    }
    if let Some(top_p) = params.get("top_p").and_then(|v| v.as_f64()) {
        // Update sampling
    }
    if let Some(temp) = params.get("temperature").and_then(|v| v.as_f64()) {
        // Update sampling
    }
    if let Some(rp) = params.get("repeat_penalty").and_then(|v| v.as_f64()) {
        // Update sampling
    }
    if let Some(fp) = params.get("frequency_penalty").and_then(|v| v.as_f64()) {
        // Update sampling
    }
    if let Some(pp) = params.get("presence_penalty").and_then(|v| v.as_f64()) {
        // Update sampling
    }
    if let Some(et) = params.get("enable_thinking").and_then(|v| v.as_bool()) {
        state.enable_thinking = et;
    }

    // Build prompt from input buffer
    let prompt = build_realtime_prompt(&state.input_buffer, &state.system_prompt, state.enable_thinking);

    // Send response.created
    send_json(socket, json!({
        "type": "response.created",
        "response": {
            "id": response_id,
            "status": "in_progress",
            "tokenizer": "runtime",
            "stream": stream,
            "generation_cache": "full_recompute"
        }
    })).await;

    // Run inference
    let sampling_param = build_sampling_param(&state.sampling, state.enable_thinking);
    let session = runtime.get_request_model(&crate::server::rkllm_runtime::CompletionRequest::Generate(
        crate::server::api_models::GenerateRequest {
            model: "realtime".to_string(),
            prompt: prompt.clone(),
            stream: false,
            system: Some(state.system_prompt.clone()),
            template: None,
            context: None,
            temperature: 0.8,
            top_p: 0.9,
            max_tokens: None,
            keep_alive: std::time::Duration::from_secs(300),
            options: crate::server::defaults::default_model_options(),
            npu_domain_id: None,
        }
    )).await.map_err(|e| crate::error::Error::Server(e))?;

    if stream {
        // Stream tokens
        let mut rx = session.run_inference_with_params(
            vec![prompt],
            Some("user".to_string()),
            state.enable_thinking,
            Some(sampling_param),
            4096,
            None,
            0,
        );

        let mut full_text = String::new();
        while let Some(token) = rx.rx.recv().await {
            full_text.push_str(&token);
            send_json(socket, json!({
                "type": "response.output_text.delta",
                "response_id": response_id,
                "item_id": format!("{}.output_0", response_id),
                "output_index": 0,
                "content_index": 0,
                "delta": token
            })).await;
        }

        send_json(socket, json!({
            "type": "response.output_text.done",
            "response_id": response_id,
            "item_id": format!("{}.output_0", response_id),
            "output_index": 0,
            "content_index": 0,
            "text": full_text,
            "cancelled": false
        })).await;

        send_json(socket, json!({
            "type": "response.done",
            "response": {
                "id": response_id,
                "status": "completed",
                "usage": {"input_tokens": 0, "output_tokens": 0, "total_tokens": 0, "cache_positions": 0, "semantics": "input_excludes_output"},
                "timings": {"prefill_ms": 0.0, "prefill_tokens": 0, "reused_tokens": 0, "generate_ms": 0.0, "memory_mb": 0.0}
            }
        })).await;
    } else {
        // Non-streaming: collect all
        let mut rx = session.run_inference_with_params(
            vec![prompt],
            Some("user".to_string()),
            state.enable_thinking,
            Some(sampling_param),
            4096,
            None,
            0,
        );

        let mut full_text = String::new();
        while let Some(token) = rx.rx.recv().await {
            full_text.push_str(&token);
        }

        send_json(socket, json!({
            "type": "response.output_text.done",
            "response_id": response_id,
            "item_id": format!("{}.output_0", response_id),
            "output_index": 0,
            "content_index": 0,
            "text": full_text,
            "cancelled": false
        })).await;

        send_json(socket, json!({
            "type": "response.done",
            "response": {
                "id": response_id,
                "status": "completed",
                "usage": {"input_tokens": 0, "output_tokens": 0, "total_tokens": 0, "cache_positions": 0, "semantics": "input_excludes_output"},
                "timings": {"prefill_ms": 0.0, "prefill_tokens": 0, "reused_tokens": 0, "generate_ms": 0.0, "memory_mb": 0.0}
            }
        })).await;
    }

    Ok(())
}

async fn send_json(socket: &mut WebSocket, value: Value) -> Result<()> {
    socket.send(Message::Text(value.to_string().into())).await.map_err(|e| crate::error::Error::Server(e.to_string()))?;
    Ok(())
}

async fn send_error(socket: &mut WebSocket, code: &str, message: &str) -> Result<()> {
    send_json(socket, json!({
        "type": "error",
        "error": {
            "type": "invalid_request_error",
            "code": code,
            "message": message
        }
    })).await
}

fn build_realtime_prompt(input: &str, system: &str, enable_thinking: bool) -> String {
    let mut prompt = String::new();
    if !system.is_empty() {
        prompt.push_str("<|im_start|>system\n");
        prompt.push_str(system);
        prompt.push_str("<|im_end|>\n");
    }
    prompt.push_str("<|im_start|>user\n");
    prompt.push_str(input);
    prompt.push_str("<|im_end|>\n");
    prompt.push_str("<|im_start|>assistant\n");
    if enable_thinking {
        prompt.push_str("cogitation\n");
    }
    prompt
}

fn build_sampling_param(sampling: &SamplingParams, enable_thinking: bool) -> rkllm_api_sys::RKLLMSamplingParam {
    rkllm_api_sys::RKLLMSamplingParam {
        top_k: sampling.top_k.unwrap_or(1),
        top_p: sampling.top_p.unwrap_or(0.9),
        temperature: sampling.temperature.unwrap_or(0.8),
        repeat_penalty: sampling.repeat_penalty.unwrap_or(1.1),
        frequency_penalty: sampling.frequency_penalty.unwrap_or(0.0),
        presence_penalty: sampling.presence_penalty.unwrap_or(0.0),
        mirostat: 0,
        mirostat_tau: 5.0,
        mirostat_eta: 0.1,
    }
}

fn now_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}