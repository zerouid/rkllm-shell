//! OpenAI-compatible request/response types for /v1/chat/completions and /v1/models

use serde::{Deserialize, Serialize};
use std::time::Duration;
use utoipa::ToSchema;

// ---------------------------------------------------------------------------
// OpenAI Service Tier
// ---------------------------------------------------------------------------

/// Since this enum's variants do not hold data, we can easily define them as #[repr(C)]
/// which helps with FFI.
#[derive(Debug, Serialize, Deserialize, utoipa::ToSchema)]
pub enum ServiceTier {
    #[serde(rename = "auto")]
    Auto,
    #[serde(rename = "default")]
    Default,
    #[serde(rename = "flex")]
    Flex,
}

// ---------------------------------------------------------------------------
// OpenAI Chat Completion Types
// ---------------------------------------------------------------------------

#[derive(Debug, Serialize, Deserialize, Clone, ToSchema)]
#[serde(untagged)]
pub enum OpenAiContent {
    Text(String),
    Array(Vec<OpenAiContentPart>),
}

#[derive(Debug, Serialize, Deserialize, Clone, ToSchema)]
#[serde(tag = "type")]
pub enum OpenAiContentPart {
    #[serde(rename = "text")]
    Text { text: String },
    #[serde(rename = "image_url")]
    ImageUrl { image_url: OpenAiImageUrl },
    #[serde(rename = "input_audio")]
    InputAudio { input_audio: OpenAiInputAudio },
}

#[derive(Debug, Serialize, Deserialize, Clone, ToSchema)]
pub struct OpenAiImageUrl {
    pub url: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
}

/// Audio input for multimodal chat
#[derive(Debug, Serialize, Deserialize, Clone, ToSchema)]
pub struct OpenAiInputAudio {
    pub data: Option<String>,
    pub format: Option<String>,
}

#[derive(Debug, Serialize, Deserialize, Clone, ToSchema)]
pub struct OpenAiMessage {
    pub role: String,
    pub content: Option<OpenAiContent>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tool_calls: Option<Vec<OpenAiToolCall>>,
}

/// A single tool call emitted by the model
#[derive(Debug, Serialize, Deserialize, Clone, ToSchema)]
pub struct OpenAiToolCall {
    pub id: String,
    #[serde(rename = "type")]
    pub r#type: String,
    pub function: OpenAiToolCallFunction,
}

/// The function called within a tool call
#[derive(Debug, Serialize, Deserialize, Clone, ToSchema)]
pub struct OpenAiToolCallFunction {
    pub name: String,
    pub arguments: String,
}

/// A single tool definition (OpenAI function calling format)
#[derive(Debug, Serialize, Deserialize, Clone, ToSchema)]
pub struct OpenAiTool {
    pub r#type: String,
    pub function: OpenAiToolFunction,
}

/// The function definition within a tool
#[derive(Debug, Serialize, Deserialize, Clone, ToSchema)]
pub struct OpenAiToolFunction {
    pub name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub parameters: Option<serde_json::Value>,
}

/// Tool choice: either "none"/"auto"/"required" (string form) or a specific
/// function object ({"type": "function", "function": {"name": "..."}}).
#[derive(Debug, Serialize, Deserialize, Clone, ToSchema)]
#[serde(untagged)]
pub enum OpenAiToolChoice {
    String(String),
    Object(OpenAiToolChoiceObject),
}

/// Object form of tool_choice: {"type": "function", "function": {"name": "..."}}
#[derive(Debug, Serialize, Deserialize, Clone, ToSchema)]
pub struct OpenAiToolChoiceObject {
    #[serde(rename = "type")]
    pub r#type: String,
    pub function: OpenAiToolChoiceFunction,
}

/// A specific function choice for tool_choice
#[derive(Debug, Serialize, Deserialize, Clone, ToSchema)]
pub struct OpenAiToolChoiceFunction {
    pub name: String,
}

#[derive(Debug, Serialize, Deserialize, Clone, ToSchema)]
pub struct OpenAiChatRequest {
    pub model: String,
    pub messages: Vec<OpenAiMessage>,
    #[serde(default = "default_stream")]
    pub stream: bool,
    #[serde(default = "default_temperature")]
    pub temperature: f32,
    #[serde(default = "default_top_p")]
    pub top_p: f32,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub max_tokens: Option<i32>,
    #[serde(default = "default_keep_alive")]
    pub keep_alive: Duration,
    /// Tools available for the model to call (OpenAI function calling format)
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tools: Option<Vec<OpenAiTool>>,
    /// Controls which tool (if any) the model must call: "none", "auto", "required", or a specific function name
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tool_choice: Option<OpenAiToolChoice>,
    /// NPU domain ID for RK3588 (0-3). Domain 0 (0-4GB) is shared with kernel/DMA.
    /// Use domain 1-3 for large models needing contiguous memory.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub npu_domain_id: Option<i32>,
    /// Number of CPU cores enabled for RK3588 NPU inference.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub npu_cpu_num: Option<i8>,
    /// CPU bitmask for NPU inference on RK3588. 0xF0 = big cores 4-7.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub npu_cpu_mask: Option<u32>,
    /// Number of input samples processed concurrently in one forward pass.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub npu_batch: Option<u8>,
    /// Request structured output via JSON Schema.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub response_format: Option<OpenAiResponseFormat>,
    /// Shorthand for response_format JSON schema.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub json_schema: Option<serde_json::Value>,
    /// Limit to at most one tool call per turn.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parallel_tool_calls: Option<bool>,
}

/// Response format for structured output.
#[derive(Debug, Serialize, Deserialize, Clone, ToSchema)]
#[serde(untagged)]
pub enum OpenAiResponseFormat {
    Text { #[serde(rename = "type")] r#type: String },
    JsonObject { #[serde(rename = "type")] r#type: String },
    JsonSchema {
        #[serde(rename = "type")]
        r#type: String,
        json_schema: OpenAiJsonSchema,
    },
}

#[derive(Debug, Serialize, Deserialize, Clone, ToSchema)]
pub struct OpenAiJsonSchema {
    pub name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    pub schema: serde_json::Value,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub strict: Option<bool>,
}

#[derive(Debug, Serialize, Deserialize, Clone, ToSchema)]
pub struct OpenAiChoice {
    pub index: u32,
    pub message: OpenAiMessage,
    pub finish_reason: String,
}

#[derive(Debug, Serialize, Deserialize, Clone, ToSchema)]
pub struct OpenAiUsage {
    pub prompt_tokens: u32,
    pub completion_tokens: u32,
    pub total_tokens: u32,
}

#[derive(Debug, Serialize, Deserialize, Clone, ToSchema)]
pub struct OpenAiChatResponse {
    pub id: String,
    pub object: String,
    pub created: i64,
    pub model: String,
    pub choices: Vec<OpenAiChoice>,
    pub usage: OpenAiUsage,
}

// Streaming types

#[derive(Debug, Serialize, Deserialize, Clone, ToSchema)]
pub struct OpenAiDelta {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub role: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub content: Option<String>,
}

#[derive(Debug, Serialize, Deserialize, Clone, ToSchema)]
pub struct OpenAiStreamChoice {
    pub index: u32,
    pub delta: OpenAiDelta,
    pub finish_reason: Option<String>,
}

#[derive(Debug, Serialize, Deserialize, Clone, ToSchema)]
pub struct OpenAiChatChunk {
    pub id: String,
    pub object: String,
    pub created: i64,
    pub model: String,
    pub choices: Vec<OpenAiStreamChoice>,
}

// ---------------------------------------------------------------------------
// OpenAI Models API Types
// ---------------------------------------------------------------------------

#[derive(Debug, Serialize, Deserialize, Clone, ToSchema)]
pub struct OpenAiModel {
    pub id: String,
    pub object: String,
    pub created: i64,
    pub owned_by: String,
}

#[derive(Debug, Serialize, Deserialize, Clone, ToSchema)]
pub struct OpenAiModelList {
    pub object: String,
    pub data: Vec<OpenAiModel>,
}

impl OpenAiModelList {
    #[allow(dead_code)]
    pub fn from_ollama_models(models: &crate::server::api_models::ollama_models::ListResponse) -> Self {
        let data = models
            .models
            .iter()
            .map(|m| OpenAiModel {
                id: m.name.clone(),
                object: "model".to_string(),
                created: m.modified_at.timestamp(),
                owned_by: "rkllm".to_string(),
            })
            .collect();
        Self {
            object: "list".to_string(),
            data,
        }
    }
}

// ---------------------------------------------------------------------------
// Defaults (shared with Ollama types)
// ---------------------------------------------------------------------------

fn default_stream() -> bool {
    false
}

fn default_temperature() -> f32 {
    0.8
}

fn default_top_p() -> f32 {
    0.9
}

fn default_keep_alive() -> Duration {
    std::time::Duration::from_secs(300) // 5 minutes default
}
