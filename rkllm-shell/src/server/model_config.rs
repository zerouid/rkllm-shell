//! Model-specific configuration, inspired by Hugging Face's
//! `chat_template.jinja` and generation config pattern.
//
//! Each `.rkllm` model file can have an optional sidecar `<model_name>.json`
//! config file (or `config.json` when the model lives in a subdirectory) that
//! declares:
//!   - `chat_template`: a Jinja2 template string (or path to a `.jinja` file)
//!   - `model_family`: qwen3, qwen2, qwen3-vl, qwen2-vl, generic, etc.
//!   - `tool_calling_format`: qwen3_xml, qwen2_xml, none
//!   - `stop_sequences`: model-specific stop tokens

use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::{Path, PathBuf};

/// The model family determines which chat template and tool calling format
/// to use. Qwen3-family and Qwen2-family use different templates and tool
/// calling XML formats.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "lowercase")]
pub enum ModelFamily {
    #[default]
    Generic,
    Qwen3,     // Qwen3, Qwen3.5, Qwen3-VL
    Qwen2,     // Qwen2, Qwen2.5, Qwen2-VL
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
    Qwen3XML,
    Qwen2XML,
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
            "<|System|>: {{ system }}\n<|User|>: {{ user }}\n<|Assistant|>: "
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
    fn test_family_from_filename_generic() {
        assert_eq!(
            ModelFamily::from_filename("llama-3.1-8b.rkllm"),
            ModelFamily::Generic
        );
    }
}
