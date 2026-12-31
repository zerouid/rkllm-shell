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
use tokio_stream::wrappers::UnboundedReceiverStream;

use crate::server::{
    api_models::{GenerateRequest, GenerateResponse},
    rkllm_runtime::CompletionRequest,
    AppState,
};
use rkllm_api_sys::RKLLMSamplingParam;

/// Detect if a model name indicates a Qwen model that uses ChatML format
pub(crate) fn is_qwen_model(model: &str) -> bool {
    let model_lower = model.to_lowercase();
    model_lower.contains("qwen")
}

#[utoipa::path(
    post,
    path = "/api/generate",
    request_body = GenerateRequest,
    responses(
        (status = 200, description = "Completion response", body = GenerateResponse)
    ),
    tag = "rkllm"
)]
pub async fn generate_completion(
    State(state): State<AppState>,
    Json(request): Json<GenerateRequest>,
) -> axum::response::Result<Response> {
    let model = state
        .runtime
        .get_request_model(&CompletionRequest::Generate(request.clone()))
        .await
        .map_err(axum::response::ErrorResponse::from)?;

    // Build the prompt string using model-appropriate chat template.
    // Qwen models use ChatML format: lang{role}\n{content}lang\n
    let prompt = if is_qwen_model(&request.model) {
        let mut prompt = String::new();
        if let Some(ref sys) = request.system {
            prompt.push_str("langsystem\n");
            prompt.push_str(sys);
            prompt.push_str("lang\n");
        }
        prompt.push_str("languser\n");
        prompt.push_str(&request.prompt);
        prompt.push_str("\n");
        prompt.push_str("langassistant\n");
        prompt
    } else {
        let mut messages = Vec::new();
        if let Some(ref sys) = request.system {
            messages.push(format!("<|System|>: {}", sys));
        }
        messages.push(request.prompt.clone());
        messages.join("\n")
    };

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

    let session = model.run_inference_with_params(
        vec![prompt.clone()],
        Some("user".to_string()),
        false,
        Some(sampling),
        max_new_tokens,
        None,
        0,
    );
    let rx = session.rx;
    log::debug!("Generate prompt for model {}:\n{}", request.model, prompt);
    let model_name = request.model.clone();
    let stream_mode = request.stream;

    if stream_mode {
        let token_stream = UnboundedReceiverStream::new(rx);
        let event_stream = token_stream.map(move |token| {
            let chunk = GenerateResponse {
                model: model_name.clone(),
                created_at: Utc::now(),
                response: token,
                done: false,
                context: None,
                total_duration: None,
                load_duration: None,
                prompt_eval_count: None,
                prompt_eval_duration: None,
                eval_count: None,
                eval_duration: None,
            };
            let data = serde_json::to_string(&chunk).unwrap_or_default();
            Ok::<Event, std::convert::Infallible>(Event::default().data(data))
        });

        let done_model = request.model.clone();
        let done_event = stream::once(async move {
            let final_chunk = GenerateResponse {
                model: done_model,
                created_at: Utc::now(),
                response: String::new(),
                done: true,
                context: None,
                total_duration: Some(0),
                load_duration: Some(0),
                prompt_eval_count: Some(0),
                prompt_eval_duration: Some(0),
                eval_count: Some(0),
                eval_duration: Some(0),
            };
            let data = serde_json::to_string(&final_chunk).unwrap_or_default();
            Ok::<Event, std::convert::Infallible>(Event::default().data(data))
        });

        let combined = event_stream.chain(done_event);
        Ok(Sse::new(combined).keep_alive(KeepAlive::default()).into_response())
    } else {
        let mut response_text = String::new();
        let mut rx = rx;
        while let Some(token) = rx.recv().await {
            response_text.push_str(&token);
        }
        let response = GenerateResponse {
            model: request.model.clone(),
            created_at: Utc::now(),
            response: response_text,
            done: true,
            context: None,
            total_duration: Some(0),
            load_duration: Some(0),
            prompt_eval_count: Some(0),
            prompt_eval_duration: Some(0),
            eval_count: Some(0),
            eval_duration: Some(0),
        };
        Ok(Json(response).into_response())
    }
}