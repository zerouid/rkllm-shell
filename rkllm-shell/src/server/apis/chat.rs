use axum::{
    extract::State,
    response::{
        sse::{Event, KeepAlive, Sse},
        IntoResponse, Response,
    },
    Json,
};
use chrono::Utc;
use futures::stream::{self, StreamExt};
use serde_json;
use tokio_stream::wrappers::UnboundedReceiverStream;

use crate::server::{
    api_models::{
        ChatCompletionRequest, ChatCompletionRequestMessage, ChatCompletionResponse,
        OpenAiChatChunk, OpenAiChatRequest, OpenAiChatResponse, OpenAiChoice, OpenAiDelta,
        OpenAiMessage, OpenAiStreamChoice, OpenAiUsage, OpenAiToolCall,
        OpenAiToolCallFunction, OpenAiToolChoice, OpenAiToolChoiceFunction, OllamaTool, OllamaToolFunction, Role,
    },
    api_models::openai::OpenAiContent,
    api_models::translate::extract_content_and_images,
    rkllm_runtime::CompletionRequest,
    AppState,
};

// ---------------------------------------------------------------------------
// Helper: extract images from messages and build prompt
// ---------------------------------------------------------------------------

/// Extract base64-encoded images from messages
fn extract_images(messages: &[ChatCompletionRequestMessage]) -> Vec<String> {
    let mut images = Vec::new();
    for msg in messages {
        if let Some(img_vec) = &msg.images {
            images.extend(img_vec.iter().cloned());
        }
    }
    images
}

/// Detect if a model name indicates a Qwen model that uses ChatML format
fn is_qwen_model(model: &str) -> bool {
    let model_lower = model.to_lowercase();
    model_lower.contains("qwen")
}

/// Build prompt string from messages using the appropriate chat template for the model
fn build_prompt_from_messages(messages: &[ChatCompletionRequestMessage], model: &str) -> String {
    if is_qwen_model(model) {
        // Qwen models use ChatML format: <|im_start|>role\ncontent<|im_end|>
        messages
            .iter()
            .map(|m| {
                let role = match m.role {
                    Role::System => "system",
                    Role::User => "user",
                    Role::Assistant => "assistant",
                    Role::Tool => "tool",
                };
                format!("\u{3000}{}\u{3001}\n{}\n", role,  m.content)
            })
            .collect::<Vec<_>>()
            .join("\n")
            // Add the assistant prefix to trigger generation
            + "<|im_start|>assistant\n"
    } else {
        // Default generic format for other models
        messages
            .iter()
            .map(|m| match m.role {
                Role::System => format!("<|System|>: {}", m.content),
                Role::User => format!("<|User|>: {}", m.content),
                Role::Assistant => format!("<|Assistant|>: {}", m.content),
                _ => m.content.clone(),
            })
            .collect::<Vec<_>>()
            .join("\n")
    }
}

// ---------------------------------------------------------------------------
// Ollama  POST /api/chat
// ---------------------------------------------------------------------------

#[utoipa::path(
    post,
    path = "/api/chat",
    request_body = ChatCompletionRequest,
    responses(
        (status = 200, description = "Chat completion response", body = ChatCompletionResponse)
    ),
    tag = "rkllm"
)]
pub async fn generate_chat_completion(
    State(state): State<AppState>,
    Json(request): Json<ChatCompletionRequest>,
) -> axum::response::Result<Response> {
    let model = state
        .runtime
        .get_request_model(&CompletionRequest::Chat(request.clone()))
        .await
        .map_err(axum::response::ErrorResponse::from)?;

    // Extract images from messages
    let images = extract_images(&request.messages);
    // Build prompt from messages using model-appropriate chat template
    let prompt = build_prompt_from_messages(&request.messages, &request.model);
    let model_name = request.model.clone();
    let stream_mode = request.stream;

    // Use multimodal inference if images are present
    let rx = if images.is_empty() {
        model.run_inference(vec![prompt])
    } else {
        model.run_multimodal_inference(prompt, images)
    };

    if stream_mode {
        // Stream one JSON object per token.
        let token_stream = UnboundedReceiverStream::new(rx);
        let event_stream = token_stream.map(move |token| {
            let chunk = ChatCompletionResponse {
                model: model_name.clone(),
                created_at: Utc::now(),
                message: ChatCompletionRequestMessage {
                    role: Role::Assistant,
                    content: token,
                    thunking: None,
                    images: None,
                    tool_calls: None,
                },
                done_reason: String::new(),
                done: false,
            };
            let data = serde_json::to_string(&chunk).unwrap_or_default();
            Ok::<Event, std::convert::Infallible>(Event::default().data(data))
        });

        // Append a final "done" event.
        let done_model = request.model.clone();
        let done_event = stream::once(async move {
            let final_chunk = ChatCompletionResponse {
                model: done_model,
                created_at: Utc::now(),
                message: ChatCompletionRequestMessage {
                    role: Role::Assistant,
                    content: String::new(),
                    thunking: None,
                    images: None,
                    tool_calls: None,
                },
                done_reason: "stop".to_string(),
                done: true,
            };
            let data = serde_json::to_string(&final_chunk).unwrap_or_default();
            Ok::<Event, std::convert::Infallible>(Event::default().data(data))
        });

        let combined = event_stream.chain(done_event);
        Ok(Sse::new(combined).keep_alive(KeepAlive::default()).into_response())
    } else {
        // Buffer all tokens.
        let mut response_text = String::new();
        let mut rx = rx;
        while let Some(token) = rx.recv().await {
            response_text.push_str(&token);
        }
        let response = ChatCompletionResponse {
            model: request.model.clone(),
            created_at: Utc::now(),
            message: ChatCompletionRequestMessage {
                role: Role::Assistant,
                content: response_text,
                thunking: None,
                images: None,
                tool_calls: None,
            },
            done_reason: "stop".to_string(),
            done: true,
        };
        Ok(Json(response).into_response())
    }
}

// ---------------------------------------------------------------------------
// OpenAI  POST /v1/chat/completions
// ---------------------------------------------------------------------------

#[utoipa::path(
    post,
    path = "/v1/chat/completions",
    request_body = OpenAiChatRequest,
    responses(
        (status = 200, description = "OpenAI chat completion response", body = OpenAiChatResponse)
    ),
    tag = "rkllm"
)]
pub async fn openai_chat_completions(
    State(state): State<AppState>,
    Json(request): Json<OpenAiChatRequest>,
) -> axum::response::Result<Response> {
    // Translate OpenAI request → internal ChatCompletionRequest
    use crate::server::api_models::{ChatCompletionRequestMessage as Msg, ModelOptions};
    use crate::server::defaults::*;

    let messages: Vec<Msg> = request
        .messages
        .iter()
        .map(|m| {
            let (content, images) = extract_content_and_images(m.content.clone());
            let role = match m.role.as_str() {
                "system" => Role::System,
                "assistant" => Role::Assistant,
                "tool" => Role::Tool,
                _ => Role::User,
            };
            Msg {
                role,
                content,
                thunking: None,
                images,
                tool_calls: m.tool_calls.clone().map(|tc| {
                    tc.into_iter()
                        .map(|call| crate::server::api_models::OllamaToolCall {
                            id: call.id,
                            r#type: call.r#type,
                            function: crate::server::api_models::OllamaToolCallFunction {
                                name: call.function.name,
                                arguments: call.function.arguments,
                            },
                        })
                        .collect()
                }),
            }
        })
        .collect();

    let num_predict = request.max_tokens.unwrap_or(default_num_predict());
    let tools: Option<Vec<OllamaTool>> = request.tools.as_ref().map(|t| {
        t.iter()
            .map(|tool| OllamaTool {
                r#type: tool.r#type.clone(),
                function: OllamaToolFunction {
                    name: tool.function.name.clone(),
                    description: tool.function.description.clone(),
                    parameters: tool.function.parameters.clone(),
                },
            })
            .collect()
    });
    let internal = ChatCompletionRequest {
        model: request.model.clone(),
        messages,
        stream: request.stream,
        temperature: request.temperature,
        top_p: request.top_p,
        max_tokens: request.max_tokens,
        keep_alive: request.keep_alive,
        tools,
        options: ModelOptions {
            temperature: request.temperature,
            top_p: request.top_p,
            num_predict,
            num_ctx: default_context_window(),
            repeat_last_n: default_repeat_last_n(),
            repeat_penalty: default_repeat_penalty(),
            seed: default_seed(),
            stop: default_stop(),
            top_k: default_top_k(),
            min_p: default_min_p(),
        },
    };

    let model = state
        .runtime
        .get_request_model(&CompletionRequest::Chat(internal.clone()))
        .await
        .map_err(axum::response::ErrorResponse::from)?;

    // Build the messages, injecting a tools system prompt when tools are provided.
    let mut messages_with_tools = internal.messages.clone();
    if let Some(ref tools) = internal.tools {
        if !tools.is_empty() {
            let tool_choice = request.tool_choice.as_ref();
            let tools_prompt = build_tools_system_prompt(tools, tool_choice);
            // Merge into an existing system message, or prepend a new one.
            if let Some(pos) = messages_with_tools.iter().position(|m| m.role == Role::System) {
                messages_with_tools[pos].content =
                    format!("{}\n\n{}", messages_with_tools[pos].content, tools_prompt);
            } else {
                messages_with_tools.insert(
                    0,
                    Msg {
                        role: Role::System,
                        content: tools_prompt,
                        thunking: None,
                        images: None,
                        tool_calls: None,
                    },
                );
            }
        }
    }

    let ollama_msgs = build_ollama_messages(&messages_with_tools, &internal.model);
    let rx = model.run_inference(ollama_msgs);
    let model_name = request.model.clone();
    let stream_mode = request.stream;
    let completion_id = format!("chatcmpl-{}", uuid_simple());

    if stream_mode {
        let id = completion_id.clone();
        let token_stream = UnboundedReceiverStream::new(rx);
        let event_stream = token_stream.map(move |token| {
            let chunk = OpenAiChatChunk {
                id: id.clone(),
                object: "chat.completion.chunk".to_string(),
                created: Utc::now().timestamp(),
                model: model_name.clone(),
                choices: vec![OpenAiStreamChoice {
                    index: 0,
                    delta: OpenAiDelta {
                        role: None,
                        content: Some(token),
                    },
                    finish_reason: None,
                }],
            };
            let data = serde_json::to_string(&chunk).unwrap_or_default();
            Ok::<Event, std::convert::Infallible>(Event::default().data(data))
        });

        let done_id = completion_id.clone();
        let done_model = request.model.clone();
        let done_event = stream::once(async move {
            let chunk = OpenAiChatChunk {
                id: done_id,
                object: "chat.completion.chunk".to_string(),
                created: Utc::now().timestamp(),
                model: done_model,
                choices: vec![OpenAiStreamChoice {
                    index: 0,
                    delta: OpenAiDelta {
                        role: None,
                        content: None,
                    },
                    finish_reason: Some("stop".to_string()),
                }],
            };
            let data = serde_json::to_string(&chunk).unwrap_or_default();
            Ok::<Event, std::convert::Infallible>(Event::default().data(data))
        });

        // OpenAI SSE terminates with "data: [DONE]"
        let sentinel = stream::once(async {
            Ok::<Event, std::convert::Infallible>(Event::default().data("[DONE]"))
        });

        let combined = event_stream.chain(done_event).chain(sentinel);
        Ok(Sse::new(combined).keep_alive(KeepAlive::default()).into_response())
    } else {
        let mut response_text = String::new();
        let mut rx = rx;
        while let Some(token) = rx.recv().await {
            response_text.push_str(&token);
        }

        // If tools were offered, attempt to parse tool calls from the model output.
        let (tool_calls, finish_reason, content) =
            if internal.tools.as_ref().map(|t| !t.is_empty()).unwrap_or(false) {
                match parse_tool_calls(&response_text) {
                    Some(calls) if !calls.is_empty() => {
                        let tool_calls: Vec<OpenAiToolCall> = calls
                            .into_iter()
                            .map(|call| OpenAiToolCall {
                                id: call.id,
                                r#type: "function".to_string(),
                                function: OpenAiToolCallFunction {
                                    name: call.name,
                                    arguments: call.arguments,
                                },
                            })
                            .collect();
                        (Some(tool_calls), "tool_calls".to_string(), OpenAiContent::Text(String::new()))
                    }
                    _ => (
                        None,
                        "stop".to_string(),
                        OpenAiContent::Text(response_text),
                    ),
                }
            } else {
                (
                    None,
                    "stop".to_string(),
                    OpenAiContent::Text(response_text),
                )
            };

        let response = OpenAiChatResponse {
            id: completion_id,
            object: "chat.completion".to_string(),
            created: Utc::now().timestamp(),
            model: request.model.clone(),
            choices: vec![OpenAiChoice {
                index: 0,
                message: OpenAiMessage {
                    role: "assistant".to_string(),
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
        };
        Ok(Json(response).into_response())
    }
}

// ---------------------------------------------------------------------------
// Helpers
// ---------------------------------------------------------------------------

fn build_ollama_messages(messages: &[ChatCompletionRequestMessage], model: &str) -> Vec<String> {
    if is_qwen_model(model) {
        // Qwen models use ChatML format
        messages
            .iter()
            .map(|m| {
                let role = match m.role {
                    Role::System => "system",
                    Role::User => "user",
                    Role::Assistant => "assistant",
                    Role::Tool => "tool",
                };
                format!("\u{3000}{}\u{3001}\n{}\n", role,  m.content)
            })
            .collect()
    } else {
        // Default generic format for other models
        messages
            .iter()
            .map(|m| match m.role {
                Role::System => format!("<|System|>: {}", m.content),
                Role::User => format!("<|User|>: {}", m.content),
                Role::Assistant => format!("<|Assistant|>: {}", m.content),
                _ => m.content.clone(),
            })
            .collect()
    }
}

/// Tiny pseudo-UUID using the current timestamp nanos (no uuid crate needed).
fn uuid_simple() -> String {
    format!("{:x}", Utc::now().timestamp_nanos_opt().unwrap_or(0))
}

// ---------------------------------------------------------------------------
// Tool-calling helpers (prompt-based, since RKLLM runtime only generates text)
// ---------------------------------------------------------------------------

/// A parsed tool call from the model's raw text output
struct PendingToolCall {
    id: String,
    name: String,
    arguments: String,
}

/// Build a system-prompt instruction that lists the available tools and tells
/// the model how to request a tool call. The model is expected to emit a JSON
/// object of the form `{"name": "...", "arguments": {...}}` (optionally wrapped
/// in a fenced code block) when it wants to invoke a tool.
fn build_tools_system_prompt(tools: &[OllamaTool], tool_choice: Option<&OpenAiToolChoice>) -> String {
    let mut lines = Vec::new();
    lines.push("You have access to the following tools. To call a tool, output a JSON object with keys \"name\" and \"arguments\" (arguments is an object of parameters). Wrap the JSON in a ```json ... ``` fenced block or output it plainly. Only call tools that are relevant to the user's request.".to_string());
    lines.push(String::new());
    lines.push("Available tools:".to_string());
    for tool in tools {
        let params = match &tool.function.parameters {
            Some(p) => format!("{}", p),
            None => "{}".to_string(),
        };
        lines.push(format!(
            "- {}: {}\n  parameters: {}",
            tool.function.name,
            tool.function.description.as_deref().unwrap_or(""),
            params
        ));
    }
    lines.push(String::new());
    match tool_choice {
        Some(OpenAiToolChoice::None) => lines.push("Do not call any tools. Answer directly.".to_string()),
        Some(OpenAiToolChoice::Required | OpenAiToolChoice::RequiredAlias) => {
            lines.push("You MUST call exactly one of the available tools in your next message.".to_string());
        }
        Some(OpenAiToolChoice::Specific { function }) => {
            lines.push(format!("You MUST call the tool named \"{}\" in your next message.", function.name));
        }
        Some(OpenAiToolChoice::Auto) | None => {
            lines.push("Call a tool only when it helps answer the user; otherwise answer directly.".to_string());
        }
    }
    lines.join("\n")
}

/// Attempt to parse tool calls from the model's raw text output.
///
/// Looks for fenced ```json blocks, or falls back to scanning for the first
/// `{...}` JSON object, then extracts `name` and `arguments`.
fn parse_tool_calls(text: &str) -> Option<Vec<PendingToolCall>> {
    // Try to extract fenced ```json ... ``` blocks first.
    let fenced_blocks = extract_fenced_json(text);
    let candidates: Vec<String> = if !fenced_blocks.is_empty() {
        fenced_blocks
    } else {
        // Fallback: scan for the first balanced brace object.
        extract_first_json_object(text)
            .into_iter()
            .map(|s| s.to_string())
            .collect()
    };

    let mut calls = Vec::new();
    let mut counter = 1u32;
    for candidate in candidates {
        let value: serde_json::Value = match serde_json::from_str(&candidate) {
            Ok(v) => v,
            Err(_) => continue,
        };
        let name = value.get("name").and_then(|n| n.as_str()).unwrap_or("");
        if name.is_empty() {
            continue;
        }
        let arguments = value
            .get("arguments")
            .map(|a| a.to_string())
            .unwrap_or_else(|| "{}".to_string());
        calls.push(PendingToolCall {
            id: format!("call_{}", counter),
            name: name.to_string(),
            arguments,
        });
        counter += 1;
    }
    if calls.is_empty() {
        None
    } else {
        Some(calls)
    }
}

/// Extract the contents of all ```json ... ``` fenced blocks from the text.
fn extract_fenced_json(text: &str) -> Vec<String> {
    let fence = "```";
    let mut blocks = Vec::new();
    let mut start = None;
    for (i, line) in text.split('\n').enumerate() {
        if line.trim_start().starts_with(fence) {
            if start.is_none() {
                start = Some(i);
            } else {
                let block: String = text
                    .split('\n')
                    .skip(start.unwrap() + 1)
                    .take(i - start.unwrap() - 1)
                    .collect::<Vec<_>>()
                    .join("\n");
                let trimmed = block.trim();
                if !trimmed.is_empty() {
                    blocks.push(trimmed.to_string());
                }
                start = None;
            }
        }
    }
    blocks
}

/// Scan for the first balanced `{...}` JSON object in the text.
fn extract_first_json_object(text: &str) -> Vec<&str> {
    let mut results = Vec::new();
    let bytes = text.as_bytes();
    let mut depth: i32 = 0;
    let mut start: Option<usize> = None;
    let mut in_string = false;
    let mut escaped = false;

    for (i, &b) in bytes.iter().enumerate() {
        if in_string {
            if escaped {
                escaped = false;
            } else if b == b'\\' {
                escaped = true;
            } else if b == b'"' {
                in_string = false;
            }
            continue;
        }
        match b {
            b'"' => in_string = true,
            b'{' => {
                if depth == 0 {
                    start = Some(i);
                }
                depth += 1;
            }
            b'}' => {
                depth -= 1;
                if depth == 0 {
                    if let Some(s) = start {
                        results.push(&text[s..=i]);
                        start = None;
                    }
                }
            }
            _ => {}
        }
    }
    results
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_parse_tool_calls_fenced_json() {
        let text = "Here is the result:\n```json\n{\"name\": \"check_disk_and_ram\", \"arguments\": {}}\n```";
        let calls = parse_tool_calls(text).expect("should parse tool calls");
        assert_eq!(calls.len(), 1);
        assert_eq!(calls[0].name, "check_disk_and_ram");
        assert_eq!(calls[0].arguments, "{}");
        assert_eq!(calls[0].id, "call_1");
    }

    #[test]
    fn test_parse_tool_calls_plain_json() {
        let text = "I will check memory.\n{\"name\": \"check_disk_and_ram\", \"arguments\": {\"path\": \"/\"}}";
        let calls = parse_tool_calls(text).expect("should parse tool calls");
        assert_eq!(calls.len(), 1);
        assert_eq!(calls[0].name, "check_disk_and_ram");
        assert_eq!(calls[0].arguments, "{\"path\":\"/\"}");
    }

    #[test]
    fn test_parse_tool_calls_none() {
        let text = "I cannot determine memory usage without a tool.";
        assert!(parse_tool_calls(text).is_none());
    }

    #[test]
    fn test_parse_tool_calls_multiple() {
        let text = "```json\n{\"name\": \"tool_a\", \"arguments\": {}}\n```\n```json\n{\"name\": \"tool_b\", \"arguments\": {}}\n```";
        let calls = parse_tool_calls(text).expect("should parse tool calls");
        assert_eq!(calls.len(), 2);
        assert_eq!(calls[0].name, "tool_a");
        assert_eq!(calls[1].name, "tool_b");
    }

    #[test]
    fn test_build_tools_system_prompt_auto() {
        let tools = vec![OllamaTool {
            r#type: "function".to_string(),
            function: OllamaToolFunction {
                name: "check_disk_and_ram".to_string(),
                description: Some("Check memory usage".to_string()),
                parameters: Some(serde_json::json!({"type": "object"})),
            },
        }];
        let prompt = build_tools_system_prompt(&tools, None);
        assert!(prompt.contains("check_disk_and_ram"));
        assert!(prompt.contains("Check memory usage"));
        assert!(prompt.contains("Available tools:"));
        assert!(prompt.contains("Call a tool only when it helps answer the user"));
    }

    #[test]
    fn test_build_tools_system_prompt_required() {
        let tools = vec![OllamaTool {
            r#type: "function".to_string(),
            function: OllamaToolFunction {
                name: "check_disk_and_ram".to_string(),
                description: None,
                parameters: None,
            },
        }];
        let choice = OpenAiToolChoice::Required;
        let prompt = build_tools_system_prompt(&tools, Some(&choice));
        assert!(prompt.contains("You MUST call exactly one of the available tools"));
    }

    #[test]
    fn test_build_tools_system_prompt_none() {
        let tools = vec![OllamaTool {
            r#type: "function".to_string(),
            function: OllamaToolFunction {
                name: "check_disk_and_ram".to_string(),
                description: None,
                parameters: None,
            },
        }];
        let choice = OpenAiToolChoice::None;
        let prompt = build_tools_system_prompt(&tools, Some(&choice));
        assert!(prompt.contains("Do not call any tools. Answer directly."));
    }

    #[test]
    fn test_build_tools_system_prompt_specific() {
        let tools = vec![OllamaTool {
            r#type: "function".to_string(),
            function: OllamaToolFunction {
                name: "check_disk_and_ram".to_string(),
                description: None,
                parameters: None,
            },
        }];
        let choice = OpenAiToolChoice::Specific {
            function: OpenAiToolChoiceFunction {
                name: "check_disk_and_ram".to_string(),
            },
        };
        let prompt = build_tools_system_prompt(&tools, Some(&choice));
        assert!(prompt.contains("You MUST call the tool named \"check_disk_and_ram\""));
    }
}