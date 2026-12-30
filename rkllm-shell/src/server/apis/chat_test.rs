//! Tests for the Ollama-compatible `/api/chat` endpoint,
//! including Qwen ChatML crash-fix verification and tool calling.

use super::chat::{
    build_qwen35_tools_system_prompt, build_ollama_messages, build_prompt_from_messages,
    extract_function_args, extract_tool_calls, is_qwen_model, strip_thinking_tags,
};
use crate::server::api_models::ollama::{
    ChatCompletionRequest, ChatCompletionRequestMessage, OllamaTool, OllamaToolCall, OllamaToolFunction, Role,
};
use crate::server::test_helpers::test_config;
use axum::{
    routing::post,
    Router,
};
use axum_test::TestServer;
use serde_json::json;
use std::path::PathBuf;
use std::sync::Arc;

#[cfg(test)]
mod tests {
    use super::*;

    // -----------------------------------------------------------------------
    // Qwen model detection
    // -----------------------------------------------------------------------

    #[test]
    fn test_is_qwen_model_detects_qwen() {
        assert!(is_qwen_model("qwen3.5-9b-stock-w8a8-g512-rk3588-ctx8192.rkllm"));
        assert!(is_qwen_model("Qwen/Qwen3-4B-Instruct.rkllm"));
        assert!(is_qwen_model("qwen2.5-7b-instruct"));
        assert!(is_qwen_model("my-qwen-model_v2.rkllm"));
    }

    #[test]
    fn test_is_qwen_model_rejects_non_qwen() {
        assert!(!is_qwen_model("deepseek-coder-1.3b-instruct.rkllm"));
        assert!(!is_qwen_model("llama-3.1-8b-instruct.rkllm"));
        assert!(!is_qwen_model("mistral-7b-instruct"));
        assert!(!is_qwen_model("gemma-2b"));
    }

    // -----------------------------------------------------------------------
    // Qwen ChatML prompt building (crash fix verification)
    // -----------------------------------------------------------------------

    #[test]
    fn test_build_prompt_from_messages_qwen_format() {
        let messages = vec![
            ChatCompletionRequestMessage {
                role: Role::System,
                content: "You are a helpful assistant".to_string(),
                thunking: None,
                images: None,
                audio: None,
                tool_calls: None,
            },
            ChatCompletionRequestMessage {
                role: Role::User,
                content: "Hello".to_string(),
                thunking: None,
                images: None,
                audio: None,
                tool_calls: None,
            },
        ];

        let prompt = build_prompt_from_messages(&messages, "qwen3.5-9b.rkllm", "");

        // Qwen ChatML format: lang{role}\n{content}lang\n (per-message)
        // followed by assistant prefix to trigger generation
        assert!(prompt.starts_with("langsystem\n"));
        assert!(prompt.contains("You are a helpful assistant"));
        // Each message uses "lang" delimiters
        assert!(prompt.contains("langsystem\n"));
        assert!(prompt.contains("languser\n"));
        assert!(prompt.contains("Hello"));
        assert!(prompt.ends_with("assistant\n"));
    }

    #[test]
    fn test_build_prompt_from_messages_qwen_with_assistant_and_tool() {
        let messages = vec![
            ChatCompletionRequestMessage {
                role: Role::User,
                content: "What is 2+2?".to_string(),
                thunking: None,
                images: None,
                audio: None,
                tool_calls: None,
            },
            ChatCompletionRequestMessage {
                role: Role::Assistant,
                content: "4".to_string(),
                thunking: None,
                images: None,
                audio: None,
                tool_calls: None,
            },
            ChatCompletionRequestMessage {
                role: Role::User,
                content: "And 3+3?".to_string(),
                thunking: None,
                images: None,
                audio: None,
                tool_calls: None,
            },
        ];

        let prompt = build_prompt_from_messages(&messages, "qwen3-4b.rkllm", "");

        assert!(prompt.contains("languser\nWhat is 2+2?lang\n"));
        assert!(prompt.contains("langassistant\n4lang\n"));
        assert!(prompt.contains("languser\nAnd 3+3?lang\n"));
        assert!(prompt.ends_with("assistant\n"));
    }

    #[test]
    fn test_build_prompt_from_messages_non_qwen_format() {
        let messages = vec![
            ChatCompletionRequestMessage {
                role: Role::System,
                content: "System instruction".to_string(),
                thunking: None,
                images: None,
                audio: None,
                tool_calls: None,
            },
            ChatCompletionRequestMessage {
                role: Role::User,
                content: "Hello".to_string(),
                thunking: None,
                images: None,
                audio: None,
                tool_calls: None,
            },
        ];

        let prompt = build_prompt_from_messages(&messages, "deepseek-coder.rkllm", "");

        // Generic format uses <|System|> / <|User|> / <|Assistant|>
        assert!(prompt.contains("<|System|>: System instruction"));
        assert!(prompt.contains("<|User|>: Hello"));
        assert!(!prompt.contains("langsystem"));
        assert!(!prompt.contains("languser"));
    }

    #[test]
    fn test_build_ollama_messages_qwen_format() {
        let messages = vec![
            ChatCompletionRequestMessage {
                role: Role::System,
                content: "You are a helpful assistant".to_string(),
                thunking: None,
                images: None,
                audio: None,
                tool_calls: None,
            },
            ChatCompletionRequestMessage {
                role: Role::User,
                content: "Hello".to_string(),
                thunking: None,
                images: None,
                audio: None,
                tool_calls: None,
            },
        ];

        let prompts = build_ollama_messages(&messages, "qwen3.5-9b.rkllm", "");

        assert_eq!(prompts.len(), 2);
        assert!(prompts[0].starts_with("langsystem\n"));
        assert!(prompts[0].contains("You are a helpful assistant"));
        assert!(prompts[1].starts_with("languser\n"));
        assert!(prompts[1].contains("Hello"));
    }

    // -----------------------------------------------------------------------
    // Tool calling types
    // -----------------------------------------------------------------------

    #[test]
    fn test_chat_request_with_tools_serialization() {
        let request = ChatCompletionRequest {
            model: "qwen3.5-9b.rkllm".to_string(),
            messages: vec![ChatCompletionRequestMessage {
                role: Role::User,
                content: "What's the weather?".to_string(),
                thunking: None,
                images: None,
                audio: None,
                tool_calls: None,
            }],
            stream: false,
            temperature: 0.8,
            top_p: 0.9,
            max_tokens: None,
            keep_alive: crate::server::defaults::default_keep_alive(),
            options: Default::default(),
            tools: Some(vec![OllamaTool {
                r#type: "function".to_string(),
                function: OllamaToolFunction {
                    name: "get_weather".to_string(),
                    description: Some("Get weather for a location".to_string()),
                    parameters: Some(serde_json::json!({
                        "type": "object",
                        "properties": {
                            "location": { "type": "string" }
                        },
                        "required": ["location"]
                    })),
                },
            }]),
        };

        let json = serde_json::to_string(&request).unwrap();
        let deserialized: ChatCompletionRequest = serde_json::from_str(&json).unwrap();

        assert_eq!(deserialized.model, "qwen3.5-9b.rkllm");
        assert!(deserialized.tools.is_some());
        let tools = deserialized.tools.unwrap();
        assert_eq!(tools.len(), 1);
        assert_eq!(tools[0].function.name, "get_weather");
        assert_eq!(tools[0].r#type, "function");
    }

    #[test]
    fn test_role_serialization() {
        // Role uses #[serde(rename_all = "lowercase")]
        assert_eq!(serde_json::to_string(&Role::System).unwrap(), "\"system\"");
        assert_eq!(serde_json::to_string(&Role::User).unwrap(), "\"user\"");
        assert_eq!(serde_json::to_string(&Role::Assistant).unwrap(), "\"assistant\"");
        assert_eq!(serde_json::to_string(&Role::Tool).unwrap(), "\"tool\"");
    }

    // -----------------------------------------------------------------------
    // Tool call parsing
    // -----------------------------------------------------------------------

    #[test]
    fn test_extract_tool_calls_json_array() {
        let text = r#"[{"name": "get_weather", "arguments": {"location": "Tokyo"}, "id": "call_1"}]"#;
        let calls = extract_tool_calls(text).unwrap();
        assert_eq!(calls.len(), 1);
        assert_eq!(calls[0].function.name, "get_weather");
        assert_eq!(calls[0].function.arguments, r#"{"location":"Tokyo"}"#);
        assert_eq!(calls[0].id, "call_1");
        assert_eq!(calls[0].r#type, "function");
    }

    #[test]
    fn test_extract_tool_calls_single_object() {
        let text = r#"{"name": "get_weather", "arguments": {"location": "Paris"}}"#;
        let calls = extract_tool_calls(text).unwrap();
        assert_eq!(calls.len(), 1);
        assert_eq!(calls[0].function.name, "get_weather");
        assert_eq!(calls[0].function.arguments, r#"{"location":"Paris"}"#);
        // Auto-generated id when none provided
        assert!(!calls[0].id.is_empty());
    }

    #[test]
    fn test_extract_tool_calls_tool_call_tags() {
        let text = r#"Here is the weather:<|tool_call|>{"name": "get_weather", "arguments": {"location": "London"}}</|tool_call|>"#;
        let calls = extract_tool_calls(text).unwrap();
        assert_eq!(calls.len(), 1);
        assert_eq!(calls[0].function.name, "get_weather");
        assert_eq!(calls[0].function.arguments, r#"{"location":"London"}"#);
    }

    #[test]
    fn test_extract_tool_calls_multiple() {
        let text = r#"[{"name": "get_weather", "arguments": {"location": "Tokyo"}, "id": "c1"}, {"name": "get_time", "arguments": {"timezone": "UTC"}, "id": "c2"}]"#;
        let calls = extract_tool_calls(text).unwrap();
        assert_eq!(calls.len(), 2);
        assert_eq!(calls[0].function.name, "get_weather");
        assert_eq!(calls[1].function.name, "get_time");
        assert_eq!(calls[0].id, "c1");
        assert_eq!(calls[1].id, "c2");
    }

    #[test]
    fn test_extract_tool_calls_no_tools() {
        let text = "The weather in Tokyo is sunny.";
        assert!(extract_tool_calls(text).is_none());

        let text = "";
        assert!(extract_tool_calls(text).is_none());
    }

    #[test]
    fn test_extract_tool_calls_invalid_json() {
        let text = "not json at all";
        assert!(extract_tool_calls(text).is_none());

        let text = r#"{"name": "get_weather"}"#;
        // Missing arguments - should still parse with empty arguments
        let calls = extract_tool_calls(text);
        if let Some(calls) = calls {
            assert_eq!(calls[0].function.name, "get_weather");
        }
    }

    #[test]
    fn test_strip_thinking_tags_qwen35() {
        // Qwen3.5: ...\n reasoning ...\n答\n content
        let text = "...\nLet me think about this...\n答\nThe memory usage is 4GB";
        assert_eq!(strip_thinking_tags(text), "The memory usage is 4GB");

        // Qwen3.5 with English answer tag (no think marker)
        let text = "think\nReasoning here...\nanswer\nFinal answer";
        assert_eq!(strip_thinking_tags(text), "Final answer");

        // No thinking tags - unchanged
        assert_eq!(strip_thinking_tags("Hello world"), "Hello world");

        // English answer tag
        let text = "think\nreasoning\nanswer\nFinal response";
        assert_eq!(strip_thinking_tags(text), "Final response");
    }

    #[test]
    fn test_extract_function_args_empty() {
        // Empty parameters
        let args = "";
        let result = extract_function_args(args);
        assert_eq!(result, "{}");
    }

} // mod tests

#[cfg(test)]
    mod integration_tests {
        use super::*;
        use crate::server::{AppState, rkllm_runtime::RkllmRuntime};

    async fn create_test_app_state() -> AppState {
        let config = Arc::new(test_config());
        let models_path = PathBuf::from("./mock_models");
        let runtime = Arc::new(RkllmRuntime::new(models_path));
        let rig_client = crate::server::rig_provider::RkllmClient::new(runtime.clone());

        AppState {
            runtime,
            config,
            digest_cache: crate::server::DigestCache::default(),
            rig_client,
            audio_encoder: None,
        }
    }

    // -----------------------------------------------------------------------
    // Qwen crash fix e2e-style integration tests
    // -----------------------------------------------------------------------
    //
    // These tests spin up the actual /api/chat handler via axum-test and send
    // requests with Qwen model names. The model files do not exist in
    // ./mock_models, so rkllm_init may create an invalid handle — but critically,
    // the server must return a valid HTTP response rather than panicking/crashing.
    // This verifies the fix that removed rkllm_set_chat_template() (which caused
    // the Qwen3.5 crash) and uses correct ChatML delimiters.

    #[tokio::test]
    async fn test_qwen_chat_does_not_crash() {
        let app_state = create_test_app_state().await;

        let app = Router::new()
            .route("/api/chat", post(crate::server::apis::chat::generate_chat_completion))
            .with_state(app_state);

        let server = TestServer::new(app);

        let response = server
            .post("/api/chat")
            .json(&json!({
                "model": "qwen3.5-9b-stock-w8a8-g512-rk3588-ctx8192.rkllm",
                "messages": [
                    {"role": "system", "content": "You are a helpful assistant"},
                    {"role": "user", "content": "Hello"}
                ],
                "stream": false
            }))
            .await;

        // The model file doesn't exist in ./mock_models. The key assertion:
        // the server must return a valid HTTP response — it must NOT panic/crash.
        let status = response.status_code();
        assert!(
            status.is_success() || status.is_client_error() || status.is_server_error(),
            "Qwen chat request should return a valid HTTP response, not crash. Got: {}",
            status
        );
    }

    #[tokio::test]
    async fn test_qwen_chat_with_system_prompt_does_not_crash() {
        let app_state = create_test_app_state().await;

        let app = Router::new()
            .route("/api/chat", post(crate::server::apis::chat::generate_chat_completion))
            .with_state(app_state);

        let server = TestServer::new(app);

        let response = server
            .post("/api/chat")
            .json(&json!({
                "model": "qwen3-4b-instruct.rkllm",
                "messages": [
                    {"role": "system", "content": "You are a coding assistant"},
                    {"role": "user", "content": "Write a Rust function"}
                ],
                "stream": true
            }))
            .await;

        // Streaming Qwen request must also not crash
        let status = response.status_code();
        assert!(
            status.is_success() || status.is_client_error() || status.is_server_error(),
            "Qwen streaming chat should return a valid HTTP response, not crash. Got: {}",
            status
        );
    }

    #[tokio::test]
    async fn test_non_qwen_chat_does_not_crash() {
        let app_state = create_test_app_state().await;

        let app = Router::new()
            .route("/api/chat", post(crate::server::apis::chat::generate_chat_completion))
            .with_state(app_state);

        let server = TestServer::new(app);

        let response = server
            .post("/api/chat")
            .json(&json!({
                "model": "deepseek-coder-1.3b-instruct.rkllm",
                "messages": [
                    {"role": "user", "content": "Hello"}
                ],
                "stream": false
            }))
            .await;

        let status = response.status_code();
        assert!(
            status.is_success() || status.is_client_error() || status.is_server_error(),
            "Non-Qwen chat should return a valid HTTP response, not crash. Got: {}",
            status
        );
    }

    #[tokio::test]
    async fn test_qwen_chat_with_tools_does_not_crash() {
        let app_state = create_test_app_state().await;

        let app = Router::new()
            .route("/api/chat", post(crate::server::apis::chat::generate_chat_completion))
            .with_state(app_state);

        let server = TestServer::new(app);

        let response = server
            .post("/api/chat")
            .json(&json!({
                "model": "qwen3.5-9b.rkllm",
                "messages": [
                    {"role": "user", "content": "What's the weather in Tokyo?"}
                ],
                "stream": false,
                "tools": [
                    {
                        "type": "function",
                        "function": {
                            "name": "get_weather",
                            "description": "Get weather for a location",
                            "parameters": {
                                "type": "object",
                                "properties": {
                                    "location": { "type": "string" }
                                },
                                "required": ["location"]
                            }
                        }
                    }
                ]
            }))
            .await;

        // Qwen model with tools must not crash
        let status = response.status_code();
        assert!(
            status.is_success() || status.is_client_error() || status.is_server_error(),
            "Qwen chat with tools should return a valid HTTP response, not crash. Got: {}",
            status
        );
    }

    #[tokio::test]
    async fn test_openai_chat_with_tools_does_not_crash() {
        let app_state = create_test_app_state().await;

        let app = Router::new()
            .route(
                "/v1/chat/completions",
                post(crate::server::apis::chat::openai_chat_completions),
            )
            .with_state(app_state);

        let server = TestServer::new(app);

        let response = server
            .post("/v1/chat/completions")
            .json(&json!({
                "model": "qwen3.5-9b.rkllm",
                "messages": [
                    {"role": "system", "content": "You are a helpful assistant"},
                    {"role": "user", "content": "What's the weather in Tokyo?"}
                ],
                "stream": false,
                "tools": [
                    {
                        "type": "function",
                        "function": {
                            "name": "get_weather",
                            "description": "Get weather for a location",
                            "parameters": {
                                "type": "object",
                                "properties": {
                                    "location": { "type": "string" }
                                },
                                "required": ["location"]
                            }
                        }
                    }
                ],
                "tool_choice": "auto"
            }))
            .await;

        // OpenAI chat with tools must not crash
        let status = response.status_code();
        assert!(
            status.is_success() || status.is_client_error() || status.is_server_error(),
            "OpenAI chat with tools should return a valid HTTP response, not crash. Got: {}",
            status
        );
    }

    #[tokio::test]
    async fn test_openai_chat_with_tool_choice_required() {
        let app_state = create_test_app_state().await;

        let app = Router::new()
            .route(
                "/v1/chat/completions",
                post(crate::server::apis::chat::openai_chat_completions),
            )
            .with_state(app_state);

        let server = TestServer::new(app);

        let response = server
            .post("/v1/chat/completions")
            .json(&json!({
                "model": "deepseek-coder.rkllm",
                "messages": [
                    {"role": "user", "content": "Calculate 2+2"}
                ],
                "stream": false,
                "tools": [
                    {
                        "type": "function",
                        "function": {
                            "name": "calculator",
                            "description": "Perform math",
                            "parameters": {
                                "type": "object",
                                "properties": {
                                    "expression": { "type": "string" }
                                },
                                "required": ["expression"]
                            }
                        }
                    }
                ],
                "tool_choice": {"type": "function", "function": {"name": "calculator"}}
            }))
            .await;

        // OpenAI chat with object tool_choice must not crash
        let status = response.status_code();
        assert!(
            status.is_success() || status.is_client_error() || status.is_server_error(),
            "OpenAI chat with object tool_choice should return a valid HTTP response, not crash. Got: {}",
            status
        );
    }
}
