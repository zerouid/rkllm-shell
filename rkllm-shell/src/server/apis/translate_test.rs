//! Unit tests for the OpenAI <-> Ollama translation layer,
//! focused on tool/function calling support.

use crate::server::api_models::ollama::{
    ChatCompletionRequest as OllamaChatRequest, OllamaTool, OllamaToolFunction, Role,
};
use crate::server::api_models::openai::{
    OpenAiChatRequest, OpenAiContent, OpenAiMessage, OpenAiTool, OpenAiToolChoice,
    OpenAiToolChoiceObject, OpenAiToolChoiceFunction, OpenAiToolFunction,
};
use crate::server::api_models::translate::{
    convert_openai_tool_to_ollama, openai_role_to_ollama,
};
use serde_json::json;
use std::time::Duration;

#[cfg(test)]
mod tests {
    use super::*;

    // -----------------------------------------------------------------------
    // convert_openai_tool_to_ollama
    // -----------------------------------------------------------------------

    #[test]
    fn test_convert_openai_tool_to_ollama_basic() {
        let openai_tool = OpenAiTool {
            r#type: "function".to_string(),
            function: OpenAiToolFunction {
                name: "get_weather".to_string(),
                description: Some("Get the current weather".to_string()),
                parameters: Some(json!({
                    "type": "object",
                    "properties": {
                        "location": { "type": "string", "description": "City name" }
                    },
                    "required": ["location"]
                })),
            },
        };

        let ollama_tool = convert_openai_tool_to_ollama(openai_tool);

        assert_eq!(ollama_tool.r#type, "function");
        assert_eq!(ollama_tool.function.name, "get_weather");
        assert_eq!(
            ollama_tool.function.description,
            Some("Get the current weather".to_string())
        );
        assert!(ollama_tool.function.parameters.is_some());
        let params = ollama_tool.function.parameters.unwrap();
        assert_eq!(params["type"], "object");
    }

    #[test]
    fn test_convert_openai_tool_to_ollama_without_optional_fields() {
        let openai_tool = OpenAiTool {
            r#type: "function".to_string(),
            function: OpenAiToolFunction {
                name: "my_tool".to_string(),
                description: None,
                parameters: None,
            },
        };

        let ollama_tool = convert_openai_tool_to_ollama(openai_tool);

        assert_eq!(ollama_tool.r#type, "function");
        assert_eq!(ollama_tool.function.name, "my_tool");
        assert_eq!(ollama_tool.function.description, None);
        assert_eq!(ollama_tool.function.parameters, None);
    }

    // -----------------------------------------------------------------------
    // OpenAI -> Ollama request translation with tools
    // -----------------------------------------------------------------------

    #[test]
    fn test_openai_to_ollama_request_with_tools() {
        let openai_req = OpenAiChatRequest {
            model: "qwen3.5-9b.rkllm".to_string(),
            messages: vec![
                OpenAiMessage {
                    role: "system".to_string(),
                    content: Some(OpenAiContent::Text("You are a helpful assistant".to_string())),
                    tool_calls: None,
                },
                OpenAiMessage {
                    role: "user".to_string(),
                    content: Some(OpenAiContent::Text("What's the weather?".to_string())),
                    tool_calls: None,
                },
            ],
            stream: false,
            temperature: 0.7,
            top_p: 0.9,
            max_tokens: Some(100),
            keep_alive: Duration::from_secs(300),
            tools: Some(vec![OpenAiTool {
                r#type: "function".to_string(),
                function: OpenAiToolFunction {
                    name: "get_weather".to_string(),
                    description: Some("Get weather".to_string()),
                    parameters: Some(json!({"type": "object"})),
                },
            }]),
            tool_choice: Some(OpenAiToolChoice::String("auto".to_string())),
            npu_domain_id: None,
            npu_cpu_num: None,
            npu_cpu_mask: None,
            npu_batch: None,
            response_format: None,
            json_schema: None,
            parallel_tool_calls: None,
        };

        let ollama_req: OllamaChatRequest = openai_req.into();

        assert_eq!(ollama_req.model, "qwen3.5-9b.rkllm");
        assert_eq!(ollama_req.messages.len(), 2);
        assert_eq!(ollama_req.messages[0].role, Role::System);
        assert_eq!(ollama_req.messages[0].content, "You are a helpful assistant");
        assert_eq!(ollama_req.messages[1].role, Role::User);
        assert_eq!(ollama_req.messages[1].content, "What's the weather?");
        assert!(!ollama_req.stream);
        assert_eq!(ollama_req.temperature, 0.7);
        assert_eq!(ollama_req.top_p, 0.9);
        assert_eq!(ollama_req.max_tokens, Some(100));

        // Tools should be translated
        assert!(ollama_req.tools.is_some());
        let tools = ollama_req.tools.unwrap();
        assert_eq!(tools.len(), 1);
        assert_eq!(tools[0].r#type, "function");
        assert_eq!(tools[0].function.name, "get_weather");
    }

    #[test]
    fn test_openai_to_ollama_request_without_tools() {
        let openai_req = OpenAiChatRequest {
            model: "deepseek-coder.rkllm".to_string(),
            messages: vec![OpenAiMessage {
                role: "user".to_string(),
                content: Some(OpenAiContent::Text("Hello".to_string())),
                tool_calls: None,
            }],
            stream: true,
            temperature: 0.8,
            top_p: 0.9,
            max_tokens: None,
            keep_alive: Duration::from_secs(300),
            tools: None,
            tool_choice: None,
            npu_domain_id: None,
            npu_cpu_num: None,
            npu_cpu_mask: None,
            npu_batch: None,
            response_format: None,
            json_schema: None,
            parallel_tool_calls: None,
        };

        let ollama_req: OllamaChatRequest = openai_req.into();

        assert!(ollama_req.tools.is_none());
        assert!(ollama_req.stream);
    }

    // -----------------------------------------------------------------------
    // OpenAiToolChoice serialization
    // -----------------------------------------------------------------------

    #[test]
    fn test_openai_tool_choice_string_serialization() {
        // "none"
        let choice = OpenAiToolChoice::String("none".to_string());
        let json = serde_json::to_string(&choice).unwrap();
        assert_eq!(json, "\"none\"");

        // "auto"
        let choice = OpenAiToolChoice::String("auto".to_string());
        let json = serde_json::to_string(&choice).unwrap();
        assert_eq!(json, "\"auto\"");

        // "required"
        let choice = OpenAiToolChoice::String("required".to_string());
        let json = serde_json::to_string(&choice).unwrap();
        assert_eq!(json, "\"required\"");
    }

    #[test]
    fn test_openai_tool_choice_object_serialization() {
        let choice = OpenAiToolChoice::Object(OpenAiToolChoiceObject {
            r#type: "function".to_string(),
            function: OpenAiToolChoiceFunction {
                name: "get_weather".to_string(),
            },
        });

        let json = serde_json::to_string(&choice).unwrap();
        let value: serde_json::Value = serde_json::from_str(&json).unwrap();

        assert_eq!(value["type"], "function");
        assert_eq!(value["function"]["name"], "get_weather");
    }

    #[test]
    fn test_openai_tool_choice_deserialization() {
        // String form
        let json = r#""required""#;
        let choice: OpenAiToolChoice = serde_json::from_str(json).unwrap();
        assert!(matches!(choice, OpenAiToolChoice::String(ref s) if s == "required"));

        // Object form
        let json = r#"{"type": "function", "function": {"name": "get_weather"}}"#;
        let choice: OpenAiToolChoice = serde_json::from_str(json).unwrap();
        assert!(matches!(choice, OpenAiToolChoice::Object(_)));
        if let OpenAiToolChoice::Object(obj) = choice {
            assert_eq!(obj.function.name, "get_weather");
        }
    }

    // -----------------------------------------------------------------------
    // openai_role_to_ollama
    // -----------------------------------------------------------------------

    #[test]
    fn test_openai_role_to_ollama_mapping() {
        assert_eq!(openai_role_to_ollama("system"), Role::System);
        assert_eq!(openai_role_to_ollama("user"), Role::User);
        assert_eq!(openai_role_to_ollama("assistant"), Role::Assistant);
        assert_eq!(openai_role_to_ollama("tool"), Role::User); // unknown -> User
        assert_eq!(openai_role_to_ollama(""), Role::User); // empty -> User
    }

    // -----------------------------------------------------------------------
    // OpenAiTool serialization
    // -----------------------------------------------------------------------

    #[test]
    fn test_openai_tool_serialization() {
        let tool = OpenAiTool {
            r#type: "function".to_string(),
            function: OpenAiToolFunction {
                name: "my_function".to_string(),
                description: Some("Does something useful".to_string()),
                parameters: Some(json!({
                    "type": "object",
                    "properties": {
                        "input": { "type": "string" }
                    },
                    "required": ["input"]
                })),
            },
        };

        let json = serde_json::to_string(&tool).unwrap();
        let value: serde_json::Value = serde_json::from_str(&json).unwrap();

        assert_eq!(value["type"], "function");
        assert_eq!(value["function"]["name"], "my_function");
        assert_eq!(value["function"]["description"], "Does something useful");
        assert_eq!(value["function"]["parameters"]["type"], "object");
    }
}
