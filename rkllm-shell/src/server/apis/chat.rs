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
use serde_json::Value;
use std::path::Path;
use tokio_stream::wrappers::UnboundedReceiverStream;

use crate::server::{
    api_models::{
        ChatCompletionRequest, ChatCompletionRequestMessage, ChatCompletionResponse,
        OpenAiChatChunk, OpenAiChatRequest, OpenAiChatResponse, OpenAiChoice, OpenAiContent,
        OpenAiDelta, OpenAiMessage, OpenAiStreamChoice, OpenAiToolChoice, OpenAiUsage, Role,
    },
    api_models::ollama::OllamaToolCall,
    api_models::ollama::OllamaToolCallFunction,
    api_models::translate::extract_content_and_images,
    api_models::translate::extract_content_and_images_audio,
    chat_template::ChatTemplate,
    model_config::{ModelConfig, ModelFamily, ToolCallingFormat},
    rkllm_runtime::CompletionRequest,
    AppState,
};
use crate::server::audio::AudioEncoder;
use rkllm_api_sys::RKLLMSamplingParam;

// ---------------------------------------------------------------------------
// Helper: extract images and audio from messages and build prompt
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

/// Extract base64-encoded audio from messages
fn extract_audio(messages: &[ChatCompletionRequestMessage]) -> Vec<String> {
    let mut audio = Vec::new();
    for msg in messages {
        if let Some(audio_vec) = &msg.audio {
            audio.extend(audio_vec.iter().cloned());
        }
    }
    audio
}

/// Load the model config and chat template for a given model name and path.
fn load_model_config_and_template(model_name: &str, model_path: &str) -> (ModelConfig, ChatTemplate) {
    let config = ModelConfig::load_for_model(Path::new(model_path)).unwrap_or_default();
    let template = ChatTemplate::from_config(&config, model_name);
    (config, template)
}

/// Detect if a model name indicates a Qwen model that uses ChatML format
pub(crate) fn is_qwen_model(model: &str) -> bool {
    let model_lower = model.to_lowercase();
    model_lower.contains("qwen")
}

pub(crate) fn build_qwen35_tools_system_prompt(tools_json: &str, user_system_prompt: &str) -> String {
    let mut result = String::new();
    result.push_str("# Tools\n\n");
    result.push_str("You have access to the following functions:\n\n");
    result.push_str("<tools>\n");
    result.push_str(tools_json);
    result.push_str("\n</tools>\n\n");
    result.push_str("To call a function, reply with XML:\n\n");
    result.push_str("<function=function_name>\n");
    result.push_str("<parameter=param_name>\n");
    result.push_str("value\n");
    result.push_str("</parameter>\n");
    result.push_str("</function>\n\n");
    if !user_system_prompt.is_empty() {
        result.push_str(user_system_prompt);
        result.push_str("\n");
    }
    result
}

/// Build a Qwen2-family system prompt that embeds tool definitions.
/// Matches Qwen2.5 chat template format:
/// langsystem\n{content}\n\n# Tools\n\n<tools>{json}</tools>\n\n... instructions ...
/// Tool calls use <tool_call></tool_call>
pub(crate) fn build_qwen2_tools_system_prompt(tools_json: &str, user_system_prompt: &str) -> String {
    let mut result = String::new();
    result.push_str(user_system_prompt);
    result.push_str("\n\n# Tools\n\n");
    result.push_str("You may call one or more functions to assist with the user query.\n\n");
    result.push_str("You are provided with function signatures within <tools></tools> XML tags:\n");
    result.push_str("<tools>\n");
    result.push_str(tools_json);
    result.push_str("\n</tools>\n\n");
    result.push_str("For each function call, return a json object with function name and arguments within ");
    result.push_str("<tool_call></tool_call> XML tags:\n");
    result.push_str("<tool_call>\n");
    result.push_str("{\"name\": \"function_name\", \"arguments\": {\"param_name\": \"value\"}}\n");
    result.push_str("</tool_call>\n");
    result
}

/// Build the appropriate tools system prompt based on the model's tool calling format.
pub(crate) fn build_tools_system_prompt(
    tools_json: &str,
    user_system_prompt: &str,
    tool_format: ToolCallingFormat,
) -> String {
    match tool_format {
        ToolCallingFormat::Qwen3XML => build_qwen35_tools_system_prompt(tools_json, user_system_prompt),
        ToolCallingFormat::Qwen2XML => build_qwen2_tools_system_prompt(tools_json, user_system_prompt),
        _ => user_system_prompt.to_string(),
    }
}

/// Build prompt string from messages using the appropriate chat template for the model
pub(crate) fn build_prompt_from_messages(messages: &[ChatCompletionRequestMessage], model: &str, model_path: &str) -> String {
    if is_qwen_model(model) {
        // Qwen models use ChatML format: lang{role}\n{content}lang\n
        messages
            .iter()
            .map(|m| {
                let role = match m.role {
                    Role::System => "system",
                    Role::User => "user",
                    Role::Assistant => "assistant",
                    Role::Tool => "tool",
                };
                format!("lang{}\n{}lang\n", role, m.content)
            })
            .collect::<Vec<_>>()
            .join("")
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

    // Load model config for tool calling format
    let model_path = model.model_path();
    let (config, _template) = load_model_config_and_template(&request.model, model_path);
    let tool_format = config.tool_format();

    // Extract images from messages
    let images = extract_images(&request.messages);

    // Extract audio from messages
    let audio_base64 = extract_audio(&request.messages);

    // Extract system prompt from messages for function calling tools
    let system_prompt: String = request
        .messages
        .iter()
        .filter_map(|m| match m.role {
            Role::System => Some(m.content.clone()),
            _ => None,
        })
        .next()
        .unwrap_or_default();

    // Serialize tools to JSON for function calling
    let tools_json = match &request.tools {
        Some(tools) => serde_json::to_string(tools).unwrap_or_default(),
        None => String::new(),
    };

    // Build enhanced system prompt with tools definition based on model family
    let enhanced_system_prompt = if !tools_json.is_empty() {
        build_tools_system_prompt(&tools_json, &system_prompt, tool_format)
    } else {
        system_prompt.clone()
    };

    // Clone messages and update system message content with tools-enhanced prompt
    let mut modified_messages = request.messages.clone();
    if !tools_json.is_empty() {
        if let Some(sys_msg) = modified_messages.iter_mut().find(|m| m.role == Role::System) {
            sys_msg.content = enhanced_system_prompt.clone();
        } else {
            modified_messages.insert(0, ChatCompletionRequestMessage {
                role: Role::System,
                content: enhanced_system_prompt.clone(),
                thunking: None,
                images: None,
                audio: None,
                tool_calls: None,
            });
        }
    }

    // Build prompt from messages using model-appropriate chat template
    let prompt = build_prompt_from_messages(&modified_messages, &request.model, model_path);
    log::debug!("Ollama chat prompt for model {}:\n{}", request.model, prompt);
    let model_name = request.model.clone();
    let stream_mode = request.stream;
    let enable_thinking = false;
    let role = Some("user".to_string());

    // Build per-run sampling params from request options
    let sampling = RKLLMSamplingParam {
        top_k: request.options.top_k,
        top_p: request.options.top_p,
        temperature: request.options.temperature,
        repeat_penalty: request.options.repeat_penalty,
        frequency_penalty: 0.0,
        presence_penalty: 0.0,
        mirostat: 0,
        mirostat_tau: 5.0,
        mirostat_eta: 0.1,
    };
    let max_new_tokens = if request.options.num_predict > 0 {
        request.options.num_predict
    } else {
        -1
    };

    // Use multimodal inference if images or audio are present
    let has_media = !images.is_empty() || !audio_base64.is_empty();

    // Encode audio if present
    let audio_embeddings = if !audio_base64.is_empty() {
        if let Some(encoder) = &state.audio_encoder {
            let encoder = encoder.as_ref();
            // Decode and preprocess audio - take the first audio file
            let audio_data = &audio_base64[0];
            let pcm_samples = crate::server::audio::decode_base64_audio(audio_data)
                .unwrap_or_else(|_| Vec::new());
            if pcm_samples.is_empty() {
                None
            } else {
                // Resample to 16kHz if needed
                let pcm_16k = crate::server::audio::resample_audio(&pcm_samples, encoder.sample_rate(), 16000);
                match encoder.encode(&pcm_16k) {
                    Ok(embeddings) => Some(embeddings),
                    Err(e) => {
                        eprintln!("Failed to encode audio: {}", e);
                        None
                    }
                }
            }
        } else {
            None
        }
    } else {
        None
    };

    let audio_tokens = audio_embeddings.as_ref().map(|e| e.len()).unwrap_or(0);

    let session = if !has_media {
        model.run_inference_with_params(
            vec![prompt],
            role.clone(),
            enable_thinking,
            Some(sampling),
            max_new_tokens,
            None,
            0,
        )
    } else {
        model.run_multimodal_inference_with_params(
            prompt,
            images,
            role.clone(),
            enable_thinking,
            Some(sampling),
            max_new_tokens,
            audio_embeddings,
            audio_tokens,
        )
    };
    let rx = session.rx;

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
                    audio: None,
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
                    audio: None,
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

        // Extract tool calls from the generated text (if any).
        let (content, tool_calls) = if let Some(calls) = extract_tool_calls(&response_text) {
            (String::new(), Some(calls))
        } else {
            (response_text, None)
        };

        let response = ChatCompletionResponse {
            model: request.model.clone(),
            created_at: Utc::now(),
            message: ChatCompletionRequestMessage {
                role: Role::Assistant,
                content,
                thunking: None,
                images: None,
                audio: None,
                tool_calls: tool_calls.clone(),
            },
            done_reason: if tool_calls.is_some() { "tool_calls".to_string() } else { "stop".to_string() },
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
            let (content, images, audio) = match m.content.clone() {
                Some(c) => extract_content_and_images_audio(c),
                None => (String::new(), None, None),
            };
            Msg {
                role: match m.role.as_str() {
                    "system" => Role::System,
                    "assistant" => Role::Assistant,
                    _ => Role::User,
                },
                content,
                thunking: None,
                images,
                audio,
                tool_calls: None,
            }
        })
        .collect();

    let num_predict = request.max_tokens.unwrap_or(default_num_predict());
    let internal = ChatCompletionRequest {
        model: request.model.clone(),
        messages,
        stream: request.stream,
        temperature: request.temperature,
        top_p: request.top_p,
        max_tokens: request.max_tokens,
        keep_alive: request.keep_alive,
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
            npu_domain_id: request.npu_domain_id.unwrap_or(default_npu_domain_id()),
            embed_flash: default_embed_flash(),
            npu_cpu_num: request.npu_cpu_num.unwrap_or(default_npu_cpu_num()),
            npu_cpu_mask: request.npu_cpu_mask.unwrap_or(default_npu_cpu_mask()),
            npu_batch: request.npu_batch.unwrap_or(default_npu_batch()),
        },
        tools: request.tools.map(|t| {
            t.into_iter()
                .map(|tool| crate::server::api_models::ollama::OllamaTool {
                    r#type: tool.r#type,
                    function: crate::server::api_models::ollama::OllamaToolFunction {
                        name: tool.function.name,
                        description: tool.function.description,
                        parameters: tool.function.parameters,
                    },
                })
                .collect()
        }),
    };

    let model = state
        .runtime
        .get_request_model(&CompletionRequest::Chat(internal.clone()))
        .await
        .map_err(axum::response::ErrorResponse::from)?;

    // Load model config for tool calling format
    let model_path = model.model_path();
    let (config, _template) = load_model_config_and_template(&internal.model, model_path);
    let tool_format = config.tool_format();

    // Extract system prompt from messages for function calling tools
    let system_prompt: String = internal
        .messages
        .iter()
        .filter_map(|m| match m.role {
            Role::System => Some(m.content.clone()),
            _ => None,
        })
        .next()
        .unwrap_or_default();

    // Serialize tools to JSON for function calling
    let tools_json = match &internal.tools {
        Some(tools) => serde_json::to_string(tools).unwrap_or_default(),
        None => String::new(),
    };

    // Parse tool_choice from OpenAI request
    let tool_choice = request.tool_choice.as_ref();
    let mut tool_choice_required = false;
    let mut required_tool_name = String::new();
    let mut tools_enabled = !tools_json.is_empty();

    if let Some(choice) = tool_choice {
        match choice {
            OpenAiToolChoice::String(s) => {
                match s.as_str() {
                    "none" => tools_enabled = false,
                    "required" => {
                        if tools_json.is_empty() {
                            return Ok(crate::error::Error::Server(
                                "tool_choice=required needs at least one tool".to_string(),
                            )
                            .into_response());
                        }
                        tool_choice_required = true;
                    }
                    "auto" => {}
                    _ => {}
                }
            }
            OpenAiToolChoice::Object(obj) => {
                if tools_json.is_empty() {
                    return Ok(crate::error::Error::Server(
                        "tool_choice function object needs at least one tool".to_string(),
                    )
                    .into_response());
                }
                tool_choice_required = true;
                required_tool_name = obj.function.name.clone();
                // Verify the named tool exists
                let tool_exists = internal.tools.as_ref().map_or(false, |t| {
                    t.iter().any(|tool| tool.function.name == obj.function.name)
                });
                if !tool_exists {
                    return Ok(crate::error::Error::Server(
                        "tool_choice names an undefined function".to_string(),
                    )
                    .into_response());
                }
            }
        }
    }

    // parallel_tool_calls
    let parallel_tool_calls = request.parallel_tool_calls.unwrap_or(true);

    // Build enhanced system prompt with tools definition based on model family
    let mut enhanced_system_prompt = if !tools_json.is_empty() && tools_enabled {
        build_tools_system_prompt(&tools_json, &system_prompt, tool_format)
    } else {
        system_prompt.clone()
    };

    // Add tool_choice instructions
    if tools_enabled && tool_choice_required {
        if required_tool_name.is_empty() {
            enhanced_system_prompt.push_str("\nYou must call one of the supplied tools now.");
        } else {
            enhanced_system_prompt.push_str(&format!(
                "\nYou must call the supplied tool '{}' now.",
                required_tool_name
            ));
        }
    }
    if tools_enabled && !parallel_tool_calls {
        enhanced_system_prompt.push_str("\nCall at most one tool.");
    }

    // Clone messages and update system message content with tools-enhanced prompt
    let mut modified_messages = internal.messages.clone();
    if tools_enabled && !tools_json.is_empty() {
        if let Some(sys_msg) = modified_messages.iter_mut().find(|m| m.role == Role::System) {
            sys_msg.content = enhanced_system_prompt.clone();
        } else {
            modified_messages.insert(0, ChatCompletionRequestMessage {
                role: Role::System,
                content: enhanced_system_prompt.clone(),
                thunking: None,
                images: None,
                audio: None,
                tool_calls: None,
            });
        }
    }

    let ollama_msgs = build_ollama_messages(&modified_messages, &internal.model, model.model_path());

    // Build per-run sampling params from request options
    let sampling = RKLLMSamplingParam {
        top_k: internal.options.top_k,
        top_p: internal.options.top_p,
        temperature: internal.options.temperature,
        repeat_penalty: internal.options.repeat_penalty,
        frequency_penalty: 0.0,
        presence_penalty: 0.0,
        mirostat: 0,
        mirostat_tau: 5.0,
        mirostat_eta: 0.1,
    };
    let max_new_tokens = if internal.options.num_predict > 0 {
        internal.options.num_predict
    } else {
        -1
    };

    let session = model.run_inference_with_params(
        ollama_msgs,
        None,
        false,
        Some(sampling),
        max_new_tokens,
        None,
        0,
    );
    let rx = session.rx;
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

        // Handle structured output (response_format / json_schema)
        let schema_requested = request.response_format.is_some() || request.json_schema.is_some();
        let schema = request
            .json_schema
            .clone()
            .or_else(|| {
                request.response_format.as_ref().and_then(|rf| match rf {
                    crate::server::api_models::openai::OpenAiResponseFormat::JsonSchema { json_schema, .. } => {
                        Some(json_schema.schema.clone())
                    }
                    _ => None,
                })
            });

        let (content, tool_calls, finish_reason, schema_error) =
            if schema_requested && schema.is_some() {
                let schema = schema.unwrap();
                let mut output_text = response_text.clone();
                let mut validation = crate::server::structured::validate_json_schema(&output_text, &schema);

                // One regeneration retry on validation failure
                if !validation.valid {
                    let retry_system_prompt = format!(
                        "The previous output was invalid: {}\nRegenerate and return only valid JSON.",
                        validation.error.as_deref().unwrap_or("unknown error")
                    );
                    // Re-run inference with updated system prompt
                    let retry_messages = {
                        let mut msgs = internal.messages.clone();
                        // Insert or update system message
                        if let Some(sys_msg) = msgs.iter_mut().find(|m| m.role == Role::System) {
                            sys_msg.content = format!("{}\n{}", sys_msg.content, retry_system_prompt);
                        } else {
                            msgs.insert(0, ChatCompletionRequestMessage {
                                role: Role::System,
                                content: retry_system_prompt,
                                thunking: None,
                                images: None,
                                audio: None,
                                tool_calls: None,
                            });
                        }
                        msgs
                    };
                    let ollama_msgs = build_ollama_messages(&retry_messages, &internal.model, model.model_path());
                    let retry_session = model.run_inference_with_params(
                        ollama_msgs,
                        None,
                        false,
                        Some(sampling),
                        max_new_tokens,
                        None,
                        0,
                    );
                    let mut retry_rx = retry_session.rx;
                    let mut retry_text = String::new();
                    while let Some(token) = retry_rx.recv().await {
                        retry_text.push_str(&token);
                    }
                    output_text = retry_text;
                    validation = crate::server::structured::validate_json_schema(&output_text, &schema);
                }

                if validation.valid {
                    (
                        validation.cleaned.unwrap_or_default(),
                        None,
                        "stop".to_string(),
                        None,
                    )
                } else {
                    (
                        String::new(),
                        None,
                        "stop".to_string(),
                        Some(validation.error.unwrap_or_else(|| "schema validation failed".to_string())),
                    )
                }
            } else {
                // Extract tool calls from the generated text (if any).
                let (content, tool_calls) = if let Some(calls) = extract_tool_calls(&response_text) {
                    let openai_calls: Vec<crate::server::api_models::openai::OpenAiToolCall> = calls
                        .into_iter()
                        .map(|call| crate::server::api_models::openai::OpenAiToolCall {
                            id: call.id,
                            r#type: call.r#type,
                            function: crate::server::api_models::openai::OpenAiToolCallFunction {
                                name: call.function.name,
                                arguments: call.function.arguments,
                            },
                        })
                        .collect();
                    (String::new(), Some(openai_calls))
                } else {
                    (response_text, None)
                };
                (content, tool_calls, "stop".to_string(), None)
            };

        let has_tool_calls = tool_calls.is_some();

        if let Some(_err) = schema_error {
            return Ok(crate::error::Error::Server(
                "schema validation failed".to_string(),
            )
            .into_response());
        }

        let response = OpenAiChatResponse {
            id: completion_id,
            object: "chat.completion".to_string(),
            created: Utc::now().timestamp(),
            model: request.model.clone(),
            choices: vec![OpenAiChoice {
                index: 0,
                message: OpenAiMessage {
                    role: "assistant".to_string(),
                    content: if has_tool_calls {
                        None
                    } else {
                        Some(OpenAiContent::Text(content))
                    },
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

pub(crate) fn build_ollama_messages(messages: &[ChatCompletionRequestMessage], model: &str, model_path: &str) -> Vec<String> {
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
                format!("lang{}\n{}lang\n", role, m.content)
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

/// Extract tool calls from generated model text.
///
/// The model may emit tool calls in various formats depending on the chat
/// template. This handles:
///   - Qwen3.5 XML format: function call blocks with open/close tags
///   - Generic: pipe-delimited tool call blocks or raw JSON array
///   - OpenAI: raw JSON array of name/arguments objects
///   - Qwen thinking tags: strips think/answer reasoning wrappers
pub(crate) fn extract_tool_calls(text: &str) -> Option<Vec<OllamaToolCall>> {
    let trimmed = text.trim();

    // Strip Qwen thinking wrappers (think/answer) if present
    let content = strip_thinking_tags(trimmed);

    // Look for Qwen3.5 XML tool call blocks
    if content.contains("<function=") {
        let mut calls = Vec::new();
        let mut remaining = content;
        while let Some(start) = remaining.find("<function=") {
            let after_open = &remaining[start + "<function=".len()..];
            if let Some(gt) = after_open.find('>') {
                let name = after_open[..gt].trim();
                let after_tag = &after_open[gt + 1..];
                let close_tag = "</function>";
                if let Some(end) = after_tag.find(&close_tag) {
                    let args_str = &after_tag[..end];
                    let args = extract_function_args(args_str);
                    calls.push(OllamaToolCall {
                        id: format!("call_{}", uuid_simple()),
                        r#type: "function".to_string(),
                        function: OllamaToolCallFunction {
                            name: name.to_string(),
                            arguments: args,
                        },
                    });
                    remaining = &after_tag[end + close_tag.len()..];
                } else {
                    break;
                }
            } else {
                break;
            }
        }
        if !calls.is_empty() {
            return Some(calls);
        }
    }

    // Look for pipe-delimited tool call blocks
    if trimmed.contains("<|tool_call|>") {
        let mut calls = Vec::new();
        let mut remaining = trimmed;
        while let Some(start) = remaining.find("<|tool_call|>") {
            let after_start = &remaining[start + "<|tool_call|>".len()..];
            if let Some(end) = after_start.find("</|tool_call|>") {
                let payload = &after_start[..end];
                if let Ok(value) = serde_json::from_str::<Value>(payload) {
                    if let Some(call) = parse_single_tool_call(&value) {
                        calls.push(call);
                    }
                }
                remaining = &after_start[end + "</|tool_call|>".len()..];
            } else {
                break;
            }
        }
        if !calls.is_empty() {
            return Some(calls);
        }
    }

    // Try parsing the entire trimmed text as a JSON array of tool calls
    if let Ok(array) = serde_json::from_str::<Vec<Value>>(trimmed) {
        let mut calls = Vec::new();
        for value in array {
            if let Some(call) = parse_single_tool_call(&value) {
                calls.push(call);
            }
        }
        if !calls.is_empty() {
            return Some(calls);
        }
    }

    // Try parsing as a single JSON object tool call
    if let Ok(value) = serde_json::from_str::<Value>(trimmed) {
        if let Some(call) = parse_single_tool_call(&value) {
            return Some(vec![call]);
        }
    }

    None
}

/// Extract function arguments from Qwen3.5 XML format.
pub(crate) fn extract_function_args(args_str: &str) -> String {
    use serde_json::Value;
    let mut result = serde_json::Map::new();
    let mut remaining = args_str;

    let open_tag_bytes: [u8; 12] = [60, 112, 97, 114, 97, 109, 101, 116, 101, 114, 61, 34];
    let open_tag: &str = std::str::from_utf8(&open_tag_bytes).unwrap();
    while !remaining.is_empty() {
        if let Some(param_start) = remaining.find(open_tag) {
            let after_open = &remaining[param_start + open_tag.len()..];
            if let Some(gt) = after_open.find('>') {
                let param_name = std::str::from_utf8(&after_open.as_bytes()[..gt]).unwrap().trim();
                let after_tag = &after_open[gt + 1..];
                let close_tag = "</parameter>";
                if let Some(end) = after_tag.find(&close_tag) {
                    let value_str = after_tag[..end].trim();
                    let parsed: Value = if value_str.starts_with('{') || value_str.starts_with('[') {
                        serde_json::from_str(value_str).unwrap_or(Value::String(value_str.to_string()))
                    } else {
                        Value::String(value_str.to_string())
                    };
                    result.insert(param_name.to_string(), parsed);
                    remaining = &after_tag[end + close_tag.len()..];
                } else {
                    break;
                }
            } else {
                break;
            }
        } else {
            break;
        }
    }
    serde_json::to_string(&Value::Object(result)).unwrap_or_else(|_| "{}".to_string())
}

/// Strip Qwen thinking wrappers from generated text.
/// Qwen3 models may wrap reasoning in think/answer tags.
/// Qwen3.5 uses "答\n" (Chinese) as the answer marker.
pub(crate) fn strip_thinking_tags(text: &str) -> &str {
    // Try Chinese answer marker first (Qwen3.5)
    if let Some(answer_idx) = text.find("答\n") {
        let after_answer = &text[answer_idx + "答\n".len()..];
        return after_answer;
    }
    // Try English answer marker (some Qwen variants)
    if let Some(answer_idx) = text.find("answer
") {
        let after_answer = &text[answer_idx + "answer
".len()..];
        return after_answer;
    }
    text
}

/// Parse a single JSON value into an OllamaToolCall if it has the expected shape.
fn parse_single_tool_call(value: &Value) -> Option<OllamaToolCall> {
    let name = value.get("name")?.as_str()?.to_string();
    let arguments = value
        .get("arguments")
        .and_then(|v| serde_json::to_string(v).ok())
        .unwrap_or_else(|| "{}".to_string());
    let id = value
        .get("id")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();

    Some(OllamaToolCall {
        id: if id.is_empty() {
            format!("call_{}", uuid_simple())
        } else {
            id
        },
        r#type: "function".to_string(),
        function: OllamaToolCallFunction { name, arguments },
    })
}
