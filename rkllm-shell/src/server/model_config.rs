//! Model-specific configuration, inspired by Hugging Face's
//! `chat_template.jinja` and generation config pattern.
//!
//! Each `.rkllm` model file can have an optional sidecar `<model_name>.json`
//! config file (or `config.json` when the model lives in a subdirectory) that
//! declares:
//!   - `chat_template`: a Jinja2 template string (or path to a `.jinja` file)
//!   - `model_family`: qwen3, qwen2, llama31, deepseek, gemma3, mistral, hermes, generic, etc.
//!   - `tool_calling_format`: qwen3_xml, qwen2_xml, llama_json, llama_pythonic, deepseek_xml, gemma_pythonic, mistral_xml, hermes_xml, none
//!   - `stop_sequences`: model-specific stop tokens

use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::{Path, PathBuf};

/// The model family determines which chat template and tool calling format
/// to use. Different model families use different tool calling XML/JSON
/// formats and system prompt structures.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "lowercase")]
pub enum ModelFamily {
    #[default]
    Generic,
    Qwen3,     // Qwen3, Qwen3.5, Qwen3-VL
    Qwen2,     // Qwen2, Qwen2.5, Qwen2-VL
    Llama31,   // Llama 3.1, 3.2, 4
    DeepSeek,  // DeepSeek-R1, V3, Coder
    Gemma3,    // Gemma 3, FunctionGemma
    Mistral,   // Mistral Nemo, etc.
    Hermes,    // Hermes 2/3
    Other(String),
}

impl ModelFamily {
    /// Detect the model family from its filename.
    pub fn from_filename(filename: &str) -> Self {
        let lower = filename.to_lowercase();

        // Qwen3 family (includes Qwen3.5 and Qwen3-VL)
        if lower.contains("qwen3") || lower.contains("qwen_3") {
            return ModelFamily::Qwen3;
        }

        // Qwen2 family (includes Qwen2.5 and Qwen2-VL)
        if lower.contains("qwen2") || lower.contains("qwen_2") {
            return ModelFamily::Qwen2;
        }

        // DeepSeek family (R1, V3, Coder)
        if lower.contains("deepseek") {
            return ModelFamily::DeepSeek;
        }

        // Gemma family (3, FunctionGemma)
        if lower.contains("gemma") {
            return ModelFamily::Gemma3;
        }

        // Hermes family (check before Llama since "hermes-3-llama-3" contains "llama-3")
        if lower.contains("hermes") {
            return ModelFamily::Hermes;
        }

        // Mistral family
        if lower.contains("mistral") || lower.contains("mixtral") {
            return ModelFamily::Mistral;
        }

        // Llama family (3.1, 3.2, 4)
        if lower.contains("llama3") || lower.contains("llama-3") || lower.contains("llama_3") {
            return ModelFamily::Llama31;
        }

        ModelFamily::Generic
    }
}

/// The tool calling format determines how tool definitions are injected into
/// the system prompt and how model output is parsed.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "lowercase")]
pub enum ToolCallingFormat {
    #[default]
    None,
    Qwen3XML, // <function=function_name>\nvalue\n
    Qwen2XML,
    /// Llama JSON format: <|python_tag|>{"name": "...", "arguments": {...}}
    LlamaJSON,
    /// Llama Pythonic format: [func(param=value, ...)]
    LlamaPythonic,
    /// DeepSeek XML format:
    DeepSeekXML,
    /// Gemma Pythonic format: [func_name(param=value, ...)]
    GemmaPythonic,
    /// Mistral XML format:
    MistralXML,
    /// Hermes XML format:
    HermesXML,
}

impl ToolCallingFormat {
    /// Returns the XML wrapper tag name used for tool calls (if any).
    #[allow(dead_code)]
    pub fn tool_call_tag(&self) -> Option<&str> {
        match self {
            ToolCallingFormat::Qwen3XML => Some("function"),
            ToolCallingFormat::Qwen2XML => Some("tool_call"),
            ToolCallingFormat::LlamaJSON => None,
            ToolCallingFormat::LlamaPythonic => None,
            ToolCallingFormat::DeepSeekXML => Some("tool_call"),
            ToolCallingFormat::GemmaPythonic => None,
            ToolCallingFormat::MistralXML => Some("tool_call"),
            ToolCallingFormat::HermesXML => Some("tool_call"),
            ToolCallingFormat::None => None,
        }
    }

    /// Returns the argument tag name used inside tool calls (if any).
    #[allow(dead_code)]
    pub fn arg_tag(&self) -> Option<&str> {
        match self {
            ToolCallingFormat::Qwen3XML => Some("parameter"),
            ToolCallingFormat::Qwen2XML => None,
            ToolCallingFormat::LlamaJSON => None,
            ToolCallingFormat::LlamaPythonic => None,
            ToolCallingFormat::DeepSeekXML => Some("parameter"),
            ToolCallingFormat::GemmaPythonic => None,
            ToolCallingFormat::MistralXML => Some("parameter"),
            ToolCallingFormat::HermesXML => Some("parameter"),
            ToolCallingFormat::None => None,
        }
    }
}

/// Per-model configuration loaded from a sidecar JSON file.
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct ModelConfig {
    /// Optional Jinja2 chat template string.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub chat_template: Option<String>,
    /// Model family for template/tool-calling selection.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub model_family: Option<ModelFamily>,
    /// Tool calling format.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tool_calling_format: Option<ToolCallingFormat>,
    /// Model-specific stop sequences.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub stop_sequences: Option<Vec<String>>,
    /// Additional arbitrary settings for extensibility.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub extra: Option<HashMap<String, serde_json::Value>>,
}

impl ModelConfig {
    /// Load config from a sidecar file next to the model.
    ///
    /// Looks for:
    ///   1. `<model_stem>.json` next to the model file
    ///   2. `config.json` next to the model file
    pub fn load_for_model(model_path: &Path) -> Option<Self> {
        let candidates = Self::candidate_paths(model_path);
        for path in &candidates {
            if path.is_file() {
                let content = std::fs::read_to_string(path).ok()?;
                let config: ModelConfig = serde_json::from_str(&content).ok()?;
                return Some(config);
            }
        }
        None
    }

    fn candidate_paths(model_path: &Path) -> Vec<PathBuf> {
        let mut paths = Vec::new();

        // Same directory as the model file
        if let Some(parent) = model_path.parent() {
            if let Some(stem) = model_path.file_stem() {
                paths.push(parent.join(format!("{}.json", stem.to_string_lossy())));
            }
            paths.push(parent.join("config.json"));
        }

        paths
    }

    /// Resolve the model family, falling back to filename-based detection.
    pub fn family(&self, filename: &str) -> ModelFamily {
        self.model_family
            .clone()
            .unwrap_or_else(|| ModelFamily::from_filename(filename))
    }

    /// Resolve the tool calling format.
    pub fn tool_format(&self) -> ToolCallingFormat {
        self.tool_calling_format.clone().unwrap_or_default()
    }

    /// Get the chat template, falling back to a family default if none set.
    pub fn chat_template(&self, family: &ModelFamily) -> Option<String> {
        self.chat_template.clone().or_else(|| family_default_template(family))
    }
}

/// Return a built-in default template for a given model family.
fn family_default_template(family: &ModelFamily) -> Option<String> {
    match family {
        ModelFamily::Qwen3 => Some(
            "langsystem\n{{ system }}lang\nlanguser\n{{ user }}lang\nlangassistant\n"
                .to_string(),
        ),
        ModelFamily::Qwen2 => Some(
            "langsystem\n{{ system }}lang\nlanguser\n{{ user }}lang\nlangassistant\n"
                .to_string(),
        ),
        ModelFamily::Llama31 => Some(
            "<|begin_of_text|><|start_header_id|>system<|end_header_id|>\n\n{{ system }}<|eot_id|><|start_header_id|>user<|end_header_id|>\n\n{{ user }}<|eot_id|><|start_header_id|>assistant<|end_header_id|>\n\n"
                .to_string(),
        ),
        ModelFamily::DeepSeek => Some(
            "<|begin_of_text|><|start_header_id|>system<|end_header_id|>\n\n{{ system }}<|eot_id|><|start_header_id|>user<|end_header_id|>\n\n{{ user }}<|eot_id|><|start_header_id|>assistant<|end_header_id|>\n\n"
                .to_string(),
        ),
        ModelFamily::Gemma3 => Some(
            "<bos><start_of_turn>user\n{{ system }}\n{{ user }}<end_of_turn>\n<start_of_turn>model\n"
                .to_string(),
        ),
        ModelFamily::Mistral => Some(
            "<<SYS>>\n{{ system }}\n<</SYS>>\n\n{{ user }}  \n".to_string(),
        ),
        ModelFamily::Hermes => Some(
            "langsystem\n{{ system }}lang\nlanguser\n{{ user }}lang\nlangassistant\n"
                .to_string(),
        ),
        ModelFamily::Generic | ModelFamily::Other(_) => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_family_from_filename_qwen3() {
        assert_eq!(
            ModelFamily::from_filename("qwen3.5-9b.rkllm"),
            ModelFamily::Qwen3
        );
        assert_eq!(
            ModelFamily::from_filename("Qwen3-VL-8B.rkllm"),
            ModelFamily::Qwen3
        );
    }

    #[test]
    fn test_family_from_filename_qwen2() {
        assert_eq!(
            ModelFamily::from_filename("qwen2.5-7b.rkllm"),
            ModelFamily::Qwen2
        );
    }

    #[test]
    fn test_family_from_filename_llama31() {
        assert_eq!(
            ModelFamily::from_filename("llama-3.1-8b-instruct.rkllm"),
            ModelFamily::Llama31
        );
    }

    #[test]
    fn test_family_from_filename_deepseek() {
        assert_eq!(
            ModelFamily::from_filename("deepseek-r1-distill.qwen-1.5b.rkllm"),
            ModelFamily::DeepSeek
        );
    }

    #[test]
    fn test_family_from_filename_gemma() {
        assert_eq!(
            ModelFamily::from_filename("gemma-3-27b-it.rkllm"),
            ModelFamily::Gemma3
        );
    }

    #[test]
    fn test_family_from_filename_mistral() {
        assert_eq!(
            ModelFamily::from_filename("mistral-nemo-instruct.rkllm"),
            ModelFamily::Mistral
        );
    }

    #[test]
    fn test_family_from_filename_hermes() {
        assert_eq!(
            ModelFamily::from_filename("hermes-3-llama-3.1-8b.rkllm"),
            ModelFamily::Hermes
        );
    }

    #[test]
    fn test_family_from_filename_generic() {
        assert_eq!(
            ModelFamily::from_filename("llama-3.1-8b.rkllm"),
            ModelFamily::Llama31
        );
    }
}
