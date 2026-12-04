//! API Models - Re-exports from separated Ollama and OpenAI modules

pub mod ollama;
pub mod ollama_models;
pub mod openai;
pub mod translate;

// Re-export Ollama types
pub use ollama::{
    ChatCompletionRequest, ChatCompletionRequestMessage, ChatCompletionResponse,
    GenerateRequest, GenerateResponse,
    EmbedRequest, EmbedResponse,
    EmbedInput,
    Role,
    OllamaTool, OllamaToolCall, OllamaToolCallFunction, OllamaToolFunction,
};

// Re-export Ollama model management types
pub use ollama_models::{
    PullRequest, ProgressResponse, DeleteRequest, ShowRequest, ShowResponse,
    ListResponse, ListModelResponse, ModelDetails,
    ModelOptions,
};

// Re-export OpenAI types
pub use openai::{
    OpenAiMessage, OpenAiChatRequest, OpenAiChatResponse,
    OpenAiChoice, OpenAiUsage, OpenAiDelta, OpenAiStreamChoice, OpenAiChatChunk,
    OpenAiTool, OpenAiToolChoice, OpenAiToolCall, OpenAiToolCallFunction, OpenAiToolChoiceFunction,
    OpenAiToolFunction,
    ServiceTier,
};

// Re-export translation helpers
