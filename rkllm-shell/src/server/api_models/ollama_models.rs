//! Ollama Model Management types (used by `/api/pull`, `/api/show`, `/api/tags`, etc.)

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

// ---------------------------------------------------------------------------
// Ollama Model Management types
// ---------------------------------------------------------------------------

#[derive(Debug, Serialize, Deserialize, Clone, ToSchema)]
pub struct PullRequest {
    pub name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub insecure: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub stream: Option<bool>,
}

#[derive(Debug, Serialize, Deserialize, Clone, ToSchema)]
pub struct ProgressResponse {
    pub status: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub digest: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub total: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub completed: Option<u64>,
}

#[derive(Debug, Serialize, Deserialize, Clone, ToSchema)]
pub struct DeleteRequest {
    pub model: String,
}

#[derive(Debug, Serialize, Deserialize, Clone, ToSchema)]
pub struct ShowRequest {
    pub model: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub system: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub verbose: Option<bool>,
    #[serde(default = "default_model_options")]
    pub options: ModelOptions,
}

#[derive(Debug, Serialize, Deserialize, Clone, ToSchema)]
pub struct ShowResponse {
    pub license: String,
    pub modelfile: String,
    pub parameters: String,
    pub template: String,
    pub system: String,
    pub details: String,
    #[serde(rename = "modified_at")]
    pub modified_at: DateTime<Utc>,
}

#[derive(Debug, Serialize, Deserialize, Clone, ToSchema)]
pub struct ListResponse {
    pub models: Vec<ListModelResponse>,
}

#[derive(Debug, Serialize, Deserialize, Clone, ToSchema)]
pub struct ListModelResponse {
    pub name: String,
    pub model: String,
    #[serde(rename = "modified_at")]
    pub modified_at: DateTime<Utc>,
    pub size: i64,
    pub digest: String,
    pub details: ModelDetails,
}

#[derive(Debug, Serialize, Deserialize, Clone, ToSchema)]
pub struct ModelDetails {
    pub parent_model: String,
    pub format: String,
    pub family: String,
    pub families: Vec<String>,
    pub parameter_size: String,
    pub quantization_level: String,
}

// ---------------------------------------------------------------------------
// Shared types
// ---------------------------------------------------------------------------

#[derive(Debug, Serialize, Deserialize, Clone, ToSchema)]
pub struct ModelOptions {
    pub num_ctx: i32,
    pub repeat_last_n: i32,
    pub repeat_penalty: f32,
    pub temperature: f32,
    pub seed: i32,
    pub stop: Vec<String>,
    pub num_predict: i32,
    pub top_k: i32,
    pub top_p: f32,
    pub min_p: f32,
    /// NPU memory domain ID (0-3 on RK3588). Domain 0 (0-4GB) is shared with kernel/DMA.
    /// Use domain 1-3 for large models needing contiguous memory.
    #[serde(default = "default_npu_domain_id")]
    pub npu_domain_id: i32,
    /// Keep embedding table on flash/mmap instead of pinning in NPU memory.
    /// Saves ~200-500MB IOVA on large-vocabulary models (Qwen2.5/Qwen3).
    #[serde(default = "default_embed_flash")]
    pub embed_flash: bool,
    /// Number of CPU cores enabled for RK3588 NPU inference.
    #[serde(default = "default_npu_cpu_num")]
    pub npu_cpu_num: i8,
    /// CPU bitmask for NPU inference on RK3588. 0xF0 = big cores 4-7.
    #[serde(default = "default_npu_cpu_mask")]
    pub npu_cpu_mask: u32,
    /// Number of input samples processed concurrently in one forward pass.
    #[serde(default = "default_npu_batch")]
    pub npu_batch: u8,
}

impl Default for ModelOptions {
    fn default() -> Self {
        Self {
            num_ctx: crate::server::defaults::default_context_window(),
            repeat_last_n: crate::server::defaults::default_repeat_last_n(),
            repeat_penalty: crate::server::defaults::default_repeat_penalty(),
            temperature: crate::server::defaults::default_temperature(),
            seed: crate::server::defaults::default_seed(),
            stop: crate::server::defaults::default_stop(),
            num_predict: crate::server::defaults::default_num_predict(),
            top_k: crate::server::defaults::default_top_k(),
            top_p: crate::server::defaults::default_top_p(),
            min_p: crate::server::defaults::default_min_p(),
            npu_domain_id: crate::server::ollama_models::default_npu_domain_id(),
            embed_flash: crate::server::defaults::default_embed_flash(),
            npu_cpu_num: crate::server::defaults::default_npu_cpu_num(),
            npu_cpu_mask: crate::server::defaults::default_npu_cpu_mask(),
            npu_batch: crate::server::defaults::default_npu_batch(),
        }
    }
}

// Re-export defaults for external use
pub use crate::server::defaults::*;

/// Default NPU domain ID for RK3588 (0-3). Domain 0 (0-4GB) is shared with kernel/DMA.
/// Use 1-3 for large models needing contiguous memory.
pub fn default_npu_domain_id() -> i32 {
    1
}