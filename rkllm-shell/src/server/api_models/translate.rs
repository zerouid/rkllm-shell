//! Translation layer between Ollama and OpenAI request/response types

use chrono::Utc;
use std::time::Duration;

use crate::server::api_models::{
    ollama::{
        ChatCompletionRequest as OllamaChatRequest, ChatCompletionRequestMessage as OllamaMessage,
        ChatCompletionResponse as OllamaChatResponse, GenerateRequest as OllamaGenerateRequest,
        EmbedResponse as OllamaEmbedResponse, OllamaTool, OllamaToolCall, OllamaToolCallFunction,
        OllamaToolFunction, Role,
    },
    openai::{
        OpenAiChatRequest, OpenAiChatResponse, OpenAiChatChunk, OpenAiStreamChoice, OpenAiDelta,
        OpenAiChoice, OpenAiUsage, OpenAiMessage, OpenAiContent, OpenAiContentPart,
        OpenAiToolCall, OpenAiToolCallFunction,
    },
};

/// Convert OpenAI Chat Request to Ollama Chat Request
impl From<OpenAiChatRequest> for OllamaChatRequest {
    fn from(req: OpenAiChatRequest) -> Self {
        let messages: Vec<OllamaMessage> = req
            .messages
            .into_iter()
            .map(|m| {
                let (content, images) = extract_content_and_images(m.content);
                OllamaMessage {
                    role: match m.role.as_str() {
                        "system" => Role::System,
                        "user" => Role::User,
                        "assistant" => Role::Assistant,
                        _ => Role::User,
                    },
                    content,
                    thunking: None,
                    images,
                    tool_calls: m.tool_calls.map(|tc| {
                        tc.into_iter()
                            .map(|call| OllamaToolCall {
                                id: call.id,
                                r#type: call.r#type,
                                function: OllamaToolCallFunction {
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
                .map(|tool| OllamaTool {
                    r#type: tool.r#type,
                    function: OllamaToolFunction {
                        name: tool.function.name,
                        description: tool.function.description,
                        parameters: tool.function.parameters,
                    },
                })
                .collect()
        });

        OllamaChatRequest {
            model: req.model,
            messages,
            stream: req.stream,
            temperature: req.temperature,
            top_p: req.top_p,
            max_tokens: req.max_tokens,
            keep_alive: req.keep_alive,
            options: crate::server::defaults::default_model_options(),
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

/// Convert Ollama Chat Response to OpenAI Chat Response
impl From<OllamaChatResponse> for OpenAiChatResponse {
    fn from(resp: OllamaChatResponse) -> Self {
        let completion_id = format!("chatcmpl-{}", Utc::now().timestamp_nanos_opt().unwrap_or(0).abs());
        let message = resp.message;
        let tool_calls = message.tool_calls.map(|tc| {
            tc.into_iter()
                .map(|call| OpenAiToolCall {
                    id: call.id,
                    r#type: call.r#type,
                    function: OpenAiToolCallFunction {
                        name: call.function.name,
                        arguments: call.function.arguments,
                    },
                })
                .collect()
        });
        let content = if tool_calls.is_some() {
            OpenAiContent::Text(String::new())
        } else {
            OpenAiContent::Text(message.content)
        };
        OpenAiChatResponse {
            id: completion_id,
            object: "chat.completion".to_string(),
            created: Utc::now().timestamp(),
            model: resp.model,
            choices: vec![OpenAiChoice {
                index: 0,
                message: OpenAiMessage {
                    role: format!("{:?}", message.role).to_lowercase(),
                    content,
                    tool_calls,
                },
                finish_reason: if resp.done { "stop" } else { "length" }.to_string(),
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
                content: OpenAiContent::Text(req.prompt),
                tool_calls: None,
            }],
            stream: req.stream,
            temperature: req.temperature,
            top_p: req.top_p,
            max_tokens: req.max_tokens,
            keep_alive: req.keep_alive,
            tool_choice: None,
            tools: None,
        }
    }
}

/// Convert Ollama Embed Response to OpenAI Embed Response format
/// Note: OpenAI embeddings use a different format; this converts to a compatible structure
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
pub fn openai_role_to_ollama(role: &str) -> Role {
    match role {
        "system" => Role::System,
        "user" => Role::User,
        "assistant" => Role::Assistant,
        _ => Role::User,
    }
}

/// Shared duration default
pub fn default_keep_alive() -> Duration {
    std::time::Duration::from_secs(300)
}