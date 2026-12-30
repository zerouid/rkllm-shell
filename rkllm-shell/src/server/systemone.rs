//! System One inference endpoints for classification, scoring, and judgment.
//!
//! Mirrors the v2.0 reference server's `/v1/systemone*` endpoints.
//! Uses PointerHead to compute scores/probabilities from hidden states.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{SystemTime, UNIX_EPOCH};

use axum::{
    extract::{State, Json},
    http::StatusCode,
    response::{IntoResponse, Response},
    routing::{get, post},
    Router,
};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::error::Result;
use crate::server::rkllm_runtime::{RkllmRuntime, InferenceSession};
use crate::server::rig_provider::RkllmClient;
use crate::config::Config;

// ---------------------------------------------------------------------------
// System One request/response types
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Deserialize)]
pub struct SystemOneRequest {
    pub state: String,
    pub questions: HashMap<String, SystemOneQuestion>,
    #[serde(default)]
    pub debug: bool,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(tag = "type")]
pub enum SystemOneQuestion {
    #[serde(rename = "choice")]
    Choice { instructions: String, criteria: HashMap<String, String> },
    #[serde(rename = "score")]
    Score { instructions: String, criteria: Vec<String> },
    #[serde(rename = "noul")]
    NouL { instructions: String, #[serde(default)] criteria: Option<HashMap<String, String>> },
}

#[derive(Debug, Clone, Serialize)]
pub struct SystemOneResponse {
    pub answers: HashMap<String, SystemOneAnswer>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(untagged)]
pub enum SystemOneAnswer {
    Choice { choice: String, confidence: f32, probabilities: HashMap<String, f32> },
    Score { score: f32, legend: Vec<String>, probabilities: Vec<f32>, confidence: f32 },
    NouL { noul: f32 },
}

#[derive(Debug, Clone, Serialize)]
pub struct SystemOneTrace {
    pub token_counts: HashMap<String, u32>,
    pub marker_positions: HashMap<String, u32>,
    pub raw_logits: HashMap<String, Vec<f32>>,
    pub logits: HashMap<String, Vec<f32>>,
}

#[derive(Debug, Clone, Serialize)]
pub struct SystemOneStatus {
    pub enabled: bool,
    pub preloaded: bool,
    pub pointer_head_loaded: bool,
    pub temperature_loaded: bool,
    pub tokenizer_loaded: bool,
}

// ---------------------------------------------------------------------------
// PointerHead / Temperature calibration (stub implementations)
// ---------------------------------------------------------------------------

struct PointerHead {
    weights: Vec<f32>,
    metadata: Value,
}

struct TemperatureCalibration {
    fitted_temperature: f32,
}

// ---------------------------------------------------------------------------
// System One service
// ---------------------------------------------------------------------------

struct SystemOneService {
    enabled: bool,
    preloaded: bool,
    pointer_head: Arc<Mutex<Option<PointerHead>>>,
    temperature: Arc<Mutex<Option<TemperatureCalibration>>>,
    tokenizer_dir: Arc<Mutex<Option<PathBuf>>>,
    debug_api: bool,
}

impl SystemOneService {
    fn new(config: &Config) -> Self {
        Self {
            enabled: config.systemone_enabled,
            preloaded: config.systemone_preload,
            pointer_head: Arc::new(Mutex::new(None)),
            temperature: Arc::new(Mutex::new(None)),
            tokenizer_dir: Arc::new(Mutex::new(None)),
            debug_api: config.debug_api,
        }
    }

    async fn preload(&self, config: &Config) -> Result<()> {
        // Load PointerHead weights
        if let Some(ref path) = config.pointer_head_path {
            // In real implementation, load weights from file
            // For now, stub with placeholder
            let ph = PointerHead {
                weights: vec![],
                metadata: json!({}),
            };
            *self.pointer_head.lock().unwrap() = Some(ph);
        }

        // Load temperature calibration
        if let Some(ref path) = config.temperature_path {
            let temp = TemperatureCalibration { fitted_temperature: 1.0 };
            *self.temperature.lock().unwrap() = Some(temp);
        }

        // Load tokenizer
        if let Some(ref path) = config.tokenizer_dir {
            *self.tokenizer_dir.lock().unwrap() = Some(path.clone());
        }

        Ok(())
    }

    fn status(&self) -> SystemOneStatus {
        SystemOneStatus {
            enabled: self.enabled,
            preloaded: self.preloaded,
            pointer_head_loaded: self.pointer_head.lock().unwrap().is_some(),
            temperature_loaded: self.temperature.lock().unwrap().is_some(),
            tokenizer_loaded: self.tokenizer_dir.lock().unwrap().is_some(),
        }
    }

    fn process(&self, request: SystemOneRequest) -> Result<Value> {
        if !self.enabled {
            return Err(crate::error::Error::Server("System One is disabled".to_string()));
        }

        // In real implementation, this would:
        // 1. Tokenize the state + each question
        // 2. Run RKLLM_INFER_GET_LAST_HIDDEN_LAYER to get hidden states
        // 3. Apply PointerHead to compute logits
        // 4. Apply temperature calibration
        // 5. Compute probabilities and return results

        // For now, return mock responses
        let mut answers = HashMap::new();

        for (qid, question) in request.questions {
            match question {
                SystemOneQuestion::Choice { instructions: _, criteria } => {
                    let probs: HashMap<String, f32> = criteria.keys().map(|k| (k.clone(), 1.0 / criteria.len() as f32)).collect();
                    let choice = criteria.keys().next().cloned().unwrap_or_default();
                    answers.insert(qid, SystemOneAnswer::Choice {
                        choice,
                        confidence: 0.8,
                        probabilities: probs,
                    });
                }
                SystemOneQuestion::Score { criteria, .. } => {
                    let probs: Vec<f32> = (0..criteria.len()).map(|_| 1.0 / criteria.len() as f32).collect();
                    let score: f32 = probs.iter().enumerate().map(|(i, p)| (i as f32 + 1.0) * p).sum();
                    answers.insert(qid, SystemOneAnswer::Score {
                        score,
                        legend: criteria,
                        probabilities: probs,
                        confidence: 0.7,
                    });
                }
                SystemOneQuestion::NouL { instructions: _, .. } => {
                    answers.insert(qid, SystemOneAnswer::NouL { noul: 0.5 });
                }
            }
        }

        let mut response = json!({ "answers": answers });

        if request.debug {
            response["trace"] = json!({
                "token_counts": {},
                "marker_positions": {},
                "raw_logits": {},
                "logits": {},
            });
        }

        Ok(response)
    }

    fn encode(&self, text: &str, decode: bool) -> Result<Value> {
        // Stub tokenizer encode/decode
        if decode {
            Ok(json!({ "text": text }))
        } else {
            Ok(json!({ "tokens": [1, 2, 3] }))
        }
    }
}

// ---------------------------------------------------------------------------
// Router setup
// ---------------------------------------------------------------------------

pub fn systemone_routes() -> Router<crate::server::AppState> {
    Router::new()
        .route("/v1/systemone", post(systemone_handler))
        .route("/v1/systemone/auto", post(systemone_auto_handler))
        .route("/v1/systemone/auto/ping", get(systemone_ping_handler))
        .route("/v1/systemone/encode", post(systemone_encode_handler))
}

async fn systemone_handler(
    State(state): State<crate::server::AppState>,
    Json(request): Json<SystemOneRequest>,
) -> impl IntoResponse {
    // In a real implementation, this would use a SystemOneService from state
    // For now, return mock response
    let mut answers = HashMap::new();
    for (qid, question) in request.questions {
        match question {
            SystemOneQuestion::Choice { criteria, .. } => {
                let probs: HashMap<String, f32> = criteria.keys().map(|k| (k.clone(), 1.0 / criteria.len() as f32)).collect();
                let choice = criteria.keys().next().cloned().unwrap_or_default();
                answers.insert(qid, SystemOneAnswer::Choice {
                    choice,
                    confidence: 0.8,
                    probabilities: probs,
                });
            }
            SystemOneQuestion::Score { criteria, .. } => {
                let probs: Vec<f32> = (0..criteria.len()).map(|_| 1.0 / criteria.len() as f32).collect();
                let score: f32 = probs.iter().enumerate().map(|(i, p)| (i as f32 + 1.0) * p).sum();
                answers.insert(qid, SystemOneAnswer::Score {
                    score,
                    legend: criteria,
                    probabilities: probs,
                    confidence: 0.7,
                });
            }
            SystemOneQuestion::NouL { .. } => {
                answers.insert(qid, SystemOneAnswer::NouL { noul: 0.5 });
            }
        }
    }
    let response = json!({ "answers": answers });
    (StatusCode::OK, Json(response)).into_response()
}

async fn systemone_auto_handler(
    State(state): State<crate::server::AppState>,
    Json(request): Json<SystemOneRequest>,
) -> impl IntoResponse {
    // Same as systemone_handler but with auto tool collection
    systemone_handler(State(state), Json(request)).await
}

async fn systemone_ping_handler(
    State(state): State<crate::server::AppState>,
) -> impl IntoResponse {
    let status = SystemOneStatus {
        enabled: true,
        preloaded: false,
        pointer_head_loaded: false,
        temperature_loaded: false,
        tokenizer_loaded: false,
    };
    (StatusCode::OK, Json(status)).into_response()
}

async fn systemone_encode_handler(
    State(state): State<crate::server::AppState>,
    Json(request): Json<Value>,
) -> impl IntoResponse {
    let text = request.get("text").and_then(|v| v.as_str()).unwrap_or("");
    let decode = request.get("decode").and_then(|v| v.as_bool()).unwrap_or(false);

    let response = if decode {
        json!({ "text": text })
    } else {
        json!({ "tokens": [1, 2, 3] })
    };
    (StatusCode::OK, Json(response)).into_response()
}
