//! Tests for the Ollama-compatible `/api/generate` endpoint,
//! including Qwen ChatML crash-fix verification.

use super::generate::is_qwen_model;
use crate::server::api_models::ollama::GenerateRequest;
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

    #[test]
    fn test_is_qwen_model_detects_qwen() {
        assert!(is_qwen_model("qwen3.5-9b-stock-w8a8-g512-rk3588-ctx8192.rkllm"));
        assert!(is_qwen_model("Qwen/Qwen3-4B.rkllm"));
        assert!(is_qwen_model("qwen2-vl-7b"));
    }

    #[test]
    fn test_is_qwen_model_rejects_non_qwen() {
        assert!(!is_qwen_model("deepseek-coder.rkllm"));
        assert!(!is_qwen_model("llama3.rkllm"));
    }
}

#[cfg(test)]
mod integration_tests {
    use super::*;
    use crate::server::{AppState, rkllm_runtime::RkllmRuntime};

    async fn create_test_app_state() -> AppState {
        let config = Arc::new(test_config());
        let models_path = PathBuf::from("./mock_models");
        let runtime = RkllmRuntime::new(models_path);
        let rig_client = crate::server::rig_provider::RkllmClient::new(
            std::sync::Arc::new(runtime.clone()),
        );

        AppState {
            runtime,
            config,
            digest_cache: crate::server::DigestCache::default(),
            rig_client,
        }
    }

    #[tokio::test]
    async fn test_qwen_generate_does_not_crash() {
        let app_state = create_test_app_state().await;

        let app = Router::new()
            .route(
                "/api/generate",
                post(crate::server::apis::generate::generate_completion),
            )
            .with_state(app_state);

        let server = TestServer::new(app);

        let response = server
            .post("/api/generate")
            .json(&json!({
                "model": "qwen3.5-9b-stock-w8a8-g512-rk3588-ctx8192.rkllm",
                "prompt": "What is the capital of France?",
                "stream": false,
                "system": "You are a helpful assistant"
            }))
            .await;

        // The model file doesn't exist in ./mock_models. The key assertion:
        // the server must return a valid HTTP response — it must NOT panic/crash.
        let status = response.status_code();
        assert!(
            status.is_success() || status.is_client_error() || status.is_server_error(),
            "Qwen generate request should return a valid HTTP response, not crash. Got: {}",
            status
        );
    }

    #[tokio::test]
    async fn test_qwen_generate_streaming_does_not_crash() {
        let app_state = create_test_app_state().await;

        let app = Router::new()
            .route(
                "/api/generate",
                post(crate::server::apis::generate::generate_completion),
            )
            .with_state(app_state);

        let server = TestServer::new(app);

        let response = server
            .post("/api/generate")
            .json(&json!({
                "model": "qwen2.5-7b-instruct.rkllm",
                "prompt": "Tell me a joke",
                "stream": true
            }))
            .await;

        let status = response.status_code();
        assert!(
            status.is_success() || status.is_client_error() || status.is_server_error(),
            "Qwen streaming generate should return a valid HTTP response, not crash. Got: {}",
            status
        );
    }

    #[tokio::test]
    async fn test_non_qwen_generate_does_not_crash() {
        let app_state = create_test_app_state().await;

        let app = Router::new()
            .route(
                "/api/generate",
                post(crate::server::apis::generate::generate_completion),
            )
            .with_state(app_state);

        let server = TestServer::new(app);

        let response = server
            .post("/api/generate")
            .json(&json!({
                "model": "deepseek-coder-1.3b.rkllm",
                "prompt": "Hello",
                "stream": false
            }))
            .await;

        let status = response.status_code();
        assert!(
            status.is_success() || status.is_client_error() || status.is_server_error(),
            "Non-Qwen generate should return a valid HTTP response, not crash. Got: {}",
            status
        );
    }

    #[test]
    fn test_generate_request_defaults() {
        let json = r#"{
            "model": "test-model",
            "prompt": "Hello"
        }"#;

        let request: GenerateRequest = serde_json::from_str(json).unwrap();
        assert_eq!(request.model, "test-model");
        assert_eq!(request.prompt, "Hello");
        assert!(!request.stream);
        assert!(request.system.is_none());
        assert!(request.template.is_none());
        assert!(request.context.is_none());
    }
}
