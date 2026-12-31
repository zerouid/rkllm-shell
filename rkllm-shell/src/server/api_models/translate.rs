//! Translation layer between Ollama and OpenAI request/response types

use chrono::Utc;
use std::time::Duration;

use crate::server::api_models::{
    ollama::{ChatCompletionRequest as OllamaChatRequest, ChatCompletionRequestMessage as OllamaMessage, ChatCompletionResponse as OllamaChatResponse, GenerateRequest as OllamaGenerateRequest, EmbedResponse as OllamaEmbedResponse, Role, OllamaTool, OllamaToolFunction, OllamaToolCall, OllamaToolCallFunction},
    openai::{OpenAiChatRequest, OpenAiChatResponse, OpenAiChatChunk, OpenAiStreamChoice, OpenAiDelta, OpenAiChoice, OpenAiUsage, OpenAiMessage, OpenAiContent, OpenAiContentPart, OpenAiTool, OpenAiToolFunction, OpenAiToolCall, OpenAiToolCallFunction},
};

/// Convert OpenAI Tool to Ollama Tool
pub(crate) fn convert_openai_tool_to_ollama(tool: OpenAiTool) -> OllamaTool {
    OllamaTool {
        r#type: tool.r#type,
        function: OllamaToolFunction {
            name: tool.function.name,
            description: tool.function.description,
            parameters: tool.function.parameters,
        },
    }
}

/// Convert OpenAI Chat Request to Ollama Chat Request
impl From<OpenAiChatRequest> for OllamaChatRequest {
    fn from(req: OpenAiChatRequest) -> Self {
        let messages: Vec<OllamaMessage> = req
            .messages
            .into_iter()
            .map(|m| {
                let (content, images) = match m.content {
                    Some(c) => extract_content_and_images(c),
                    None => (String::new(), None),
                };
                OllamaMessage {
                    role: match m.role.as_str() {
                        "system" => Role::System,
                        "user" => Role::User,
                        "assistant" => Role::Assistant,
                        "tool" => Role::Tool,
                        _ => Role::User,
                    },
                    content,
                    thunking: None,
                    images,
                    audio: None,
                    tool_calls: m.tool_calls.map(|tc| {
                        tc.into_iter()
                            .map(|call| crate::server::api_models::ollama::OllamaToolCall {
                                id: call.id,
                                r#type: call.r#type,
                                function: crate::server::api_models::ollama::OllamaToolCallFunction {
                                    name: call.function.name,
                                    arguments: call.function.arguments,
                                },
                            })
                            .collect()
                    }),
                }
            })
            .collect();

        let tools = req.tools.map(|t| {
            t.into_iter()
                .map(convert_openai_tool_to_ollama)
                .collect()
        });

        let mut options = crate::server::defaults::default_model_options();
        // Pass NPU domain ID from OpenAI request if provided
        if let Some(domain_id) = req.npu_domain_id {
            options.npu_domain_id = domain_id;
        }

        OllamaChatRequest {
            model: req.model,
            messages,
            stream: req.stream,
            temperature: req.temperature,
            top_p: req.top_p,
            max_tokens: req.max_tokens,
            keep_alive: req.keep_alive,
            options,
            tools,
        }
    }
}

/// Extract text content and base64 images from OpenAI content
pub fn extract_content_and_images(content: OpenAiContent) -> (String, Option<Vec<String>>) {
    match content {
        OpenAiContent::Text(text) => (text, None),
        OpenAiContent::Array(parts) => {
            let mut text_parts = Vec::new();
            let mut images = Vec::new();
            for part in parts {
                match part {
                    OpenAiContentPart::Text { text } => text_parts.push(text),
                    OpenAiContentPart::ImageUrl { image_url } => {
                        // Extract base64 from data URL or use as-is if it's already base64
                        let base64 = if image_url.url.starts_with("data:") {
                            // data:image/png;base64,xxx
                            image_url.url.split(',').nth(1).unwrap_or("").to_string()
                        } else {
                            image_url.url
                        };
                        if !base64.is_empty() {
                            images.push(base64);
                        }
                    }
                    OpenAiContentPart::InputAudio { input_audio } => {
                        if let Some(data) = input_audio.data {
                            let base64 = if data.starts_with("data:") {
                                data.split(',').nth(1).unwrap_or("").to_string()
                            } else {
                                data
                            };
                            if !base64.is_empty() {
                                images.push(base64);
                            }
                        }
                    }
                }
            }
            let combined_text = text_parts.join("\n");
            if images.is_empty() {
                (combined_text, None)
            } else {
                (combined_text, Some(images))
            }
        }
    }
}

/// Extract text content, base64 images, and base64 audio from OpenAI content
pub fn extract_content_and_images_audio(
    content: OpenAiContent,
) -> (String, Option<Vec<String>>, Option<Vec<String>>) {
    match content {
        OpenAiContent::Text(text) => (text, None, None),
        OpenAiContent::Array(parts) => {
            let mut text_parts = Vec::new();
            let mut images = Vec::new();
            let mut audio = Vec::new();
            for part in parts {
                match part {
                    OpenAiContentPart::Text { text } => text_parts.push(text),
                    OpenAiContentPart::ImageUrl { image_url } => {
                        // Extract base64 from data URL or use as-is if it's already base64
                        let base64 = if image_url.url.starts_with("data:") {
                            // data:image/png;base64,xxx
                            image_url.url.split(',').nth(1).unwrap_or("").to_string()
                        } else {
                            image_url.url
                        };
                        if !base64.is_empty() {
                            images.push(base64);
                        }
                    }
                    OpenAiContentPart::InputAudio { input_audio } => {
                        if let Some(data) = input_audio.data {
                            // Extract base64 from data URL or use as-is if it's already base64
                            let base64 = if data.starts_with("data:") {
                                data.split(',').nth(1).unwrap_or("").to_string()
                            } else {
                                data
                            };
                            if !base64.is_empty() {
                                audio.push(base64);
                            }
                        }
                    }
                }
            }
            let combined_text = text_parts.join("\n");
            let images = if images.is_empty() { None } else { Some(images) };
            let audio = if audio.is_empty() { None } else { Some(audio) };
            (combined_text, images, audio)
        }
    }
}

/// Convert Ollama Chat Response to OpenAI Chat Response
impl From<OllamaChatResponse> for OpenAiChatResponse {
    fn from(resp: OllamaChatResponse) -> Self {
        let completion_id = format!("chatcmpl-{}", Utc::now().timestamp_nanos_opt().unwrap_or(0).abs());

        // If the Ollama response contains tool calls, convert them to OpenAI format
        // and set content to null per OpenAI spec
        let (content, tool_calls, finish_reason) = if let Some(tc) = &resp.message.tool_calls {
            if !tc.is_empty() {
                let openai_calls: Vec<OpenAiToolCall> = tc
                    .iter()
                    .map(|call| OpenAiToolCall {
                        id: call.id.clone(),
                        r#type: call.r#type.clone(),
                        function: OpenAiToolCallFunction {
                            name: call.function.name.clone(),
                            arguments: call.function.arguments.clone(),
                        },
                    })
                    .collect();
                (
                    None,
                    Some(openai_calls),
                    "tool_calls".to_string(),
                )
            } else {
                (
                    Some(OpenAiContent::Text(resp.message.content.clone())),
                    None,
                    if resp.done { "stop" } else { "length" }.to_string(),
                )
            }
        } else {
            (
                Some(OpenAiContent::Text(resp.message.content.clone())),
                None,
                if resp.done { "stop" } else { "length" }.to_string(),
            )
        };

        OpenAiChatResponse {
            id: completion_id,
            object: "chat.completion".to_string(),
            created: Utc::now().timestamp(),
            model: resp.model,
            choices: vec![OpenAiChoice {
                index: 0,
                message: OpenAiMessage {
                    role: format!("{:?}", resp.message.role).to_lowercase(),
                    content,
                    tool_calls,
                },
                finish_reason,
            }],
            usage: OpenAiUsage {
                prompt_tokens: 0,
                completion_tokens: 0,
                total_tokens: 0,
            },
        }
    }
}

/// Convert Ollama Chat Response to OpenAI Streaming Chunk
impl From<OllamaChatResponse> for OpenAiChatChunk {
    fn from(resp: OllamaChatResponse) -> Self {
        let chunk_id = format!("chatcmpl-{}", Utc::now().timestamp_nanos_opt().unwrap_or(0).abs());
        OpenAiChatChunk {
            id: chunk_id,
            object: "chat.completion.chunk".to_string(),
            created: Utc::now().timestamp(),
            model: resp.model,
            choices: vec![OpenAiStreamChoice {
                index: 0,
                delta: OpenAiDelta {
                    role: if resp.done { None } else { Some("assistant".to_string()) },
                    content: if resp.done { None } else { Some(resp.message.content) },
                },
                finish_reason: if resp.done { Some("stop".to_string()) } else { None },
            }],
        }
    }
}

/// Create the final [DONE] sentinel chunk for OpenAI streaming
#[allow(dead_code)]
pub fn openai_done_chunk(model: String, id: String) -> OpenAiChatChunk {
    OpenAiChatChunk {
        id,
        object: "chat.completion.chunk".to_string(),
        created: Utc::now().timestamp(),
        model,
        choices: vec![OpenAiStreamChoice {
            index: 0,
            delta: OpenAiDelta {
                role: None,
                content: None,
            },
            finish_reason: Some("stop".to_string()),
        }],
    }
}

/// Convert Ollama Generate Request to OpenAI-like internal format (for reuse)
impl From<OllamaGenerateRequest> for OpenAiChatRequest {
    fn from(req: OllamaGenerateRequest) -> Self {
        OpenAiChatRequest {
            model: req.model,
            messages: vec![OpenAiMessage {
                role: "user".to_string(),
                content: Some(OpenAiContent::Text(req.prompt)),
                tool_calls: None,
            }],
            stream: req.stream,
            temperature: req.temperature,
            top_p: req.top_p,
            max_tokens: req.max_tokens,
            keep_alive: req.keep_alive,
            tools: None,
            tool_choice: None,
            npu_domain_id: req.npu_domain_id,
            npu_cpu_num: Some(req.options.npu_cpu_num),
            npu_cpu_mask: Some(req.options.npu_cpu_mask),
            npu_batch: Some(req.options.npu_batch),
            response_format: None,
            json_schema: None,
            parallel_tool_calls: None,
        }
    }
}

/// Convert Ollama Embed Response to OpenAI Embed Response format
/// Note: OpenAI embeddings use a different format; this converts to a compatible structure
#[allow(dead_code)]
pub fn ollama_embed_to_openai(resp: OllamaEmbedResponse) -> serde_json::Value {
    serde_json::json!({
        "object": "list",
        "data": resp.embeddings.into_iter().enumerate().map(|(i, emb)| {
            serde_json::json!({
                "object": "embedding",
                "index": i,
                "embedding": emb,
            })
        }).collect::<Vec<_>>(),
        "model": resp.model,
        "usage": {
            "prompt_tokens": resp.prompt_eval_count,
            "total_tokens": resp.prompt_eval_count,
        }
    })
}

/// Shared role mapping helper
#[allow(dead_code)]
pub(crate) fn openai_role_to_ollama(role: &str) -> Role {
    match role {
        "system" => Role::System,
        "user" => Role::User,
        "assistant" => Role::Assistant,
        _ => Role::User,
    }
}

/// Shared duration default
#[allow(dead_code)]
pub fn default_keep_alive() -> Duration {
    std::time::Duration::from_secs(300)
}