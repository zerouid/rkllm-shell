//! Chat template rendering using minijinja (Jinja2-compatible), inspired by
//! Hugging Face's `chat_template.jinja` pattern.
//!
//! Each model can specify a custom `chat_template` in its sidecar config.
//! If none is provided, a family-specific default is used.

use minijinja::Environment;
use std::sync::Arc;

use crate::server::model_config::{ModelConfig, ModelFamily};

/// A compiled chat template for a specific model.
#[derive(Clone, Debug)]
#[allow(dead_code)]
pub struct ChatTemplate {
    env: Arc<Environment<'static>>,
    template_name: String,
    family: ModelFamily,
}

impl ChatTemplate {
    /// Create a template from a config, falling back to family defaults.
    pub fn from_config(config: &ModelConfig, filename: &str) -> Self {
        let family = config.family(filename);

        let template_str = config.chat_template(&family).unwrap_or_else(|| {
            default_template_for_family(&family)
        });

        let mut env = Environment::new();
        // Leak the template string so it lives for 'static (required by minijinja)
        let template_str: &'static str = Box::leak(template_str.into_boxed_str());
        env.add_template("chat", template_str)
            .expect("Invalid chat template");

        Self {
            env: Arc::new(env),
            template_name: "chat".to_string(),
            family,
        }
    }

    /// Render the template with the given variables.
    #[allow(dead_code)]
    pub fn render(&self, system: &str, user: &str) -> String {
        let tmpl = self.env.get_template(&self.template_name).unwrap();
        let rendered = tmpl.render(minijinja::context! {
            system => system,
            user => user,
        })
        .unwrap_or_else(|e| {
            // Fallback: simple concatenation if rendering fails
            format!("system: {}\nuser: {}\n", system, user)
        });
        // Ensure trailing newline so the model knows to start generating
        if rendered.ends_with('\n') {
            rendered
        } else {
            format!("{}\n", rendered)
        }
    }

    /// Get the model family.
    #[allow(dead_code)]
    pub fn family(&self) -> ModelFamily {
        self.family.clone()
    }
}

/// Return the default chat template for a given model family.
fn default_template_for_family(family: &ModelFamily) -> String {
    match family {
        ModelFamily::Qwen3 => {
            "langsystem\n{{ system }}lang\nlanguser\n{{ user }}lang\nlangassistant\n"
                .to_string()
        }
        ModelFamily::Qwen2 => {
            "langsystem\n{{ system }}lang\nlanguser\n{{ user }}lang\nlangassistant\n"
                .to_string()
        }
        ModelFamily::Llama31 => {
            "<|begin_of_text|><|start_header_id|>system<|end_header_id|>\n\n{{ system }}<|eot_id|><|start_header_id|>user<|end_header_id|>\n\n{{ user }}<|eot_id|><|start_header_id|>assistant<|end_header_id|>\n\n"
                .to_string()
        }
        ModelFamily::DeepSeek => {
            "<|begin_of_text|><|start_header_id|>system<|end_header_id|>\n\n{{ system }}<|eot_id|><|start_header_id|>user<|end_header_id|>\n\n{{ user }}<|eot_id|><|start_header_id|>assistant<|end_header_id|>\n\n"
                .to_string()
        }
        ModelFamily::Gemma3 => {
            "<bos><start_of_turn>user\n{{ system }}\n{{ user }}<end_of_turn>\n<start_of_turn>model\n"
                .to_string()
        }
        ModelFamily::Mistral => {
            "<<SYS>>\n{{ system }}\n<</SYS>>\n\n{{ user }}\n"
                .to_string()
        }
        ModelFamily::Hermes => {
            "langsystem\n{{ system }}lang\nlanguser\n{{ user }}lang\nlangassistant\n"
                .to_string()
        }
        ModelFamily::Generic | ModelFamily::Other(_) => {
            "{{ system }}\n{{ user }}\n".to_string()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::server::model_config::ToolCallingFormat;

    #[test]
    fn test_qwen3_template_render() {
        let config = ModelConfig::default();
        let tmpl = ChatTemplate::from_config(&config, "qwen3.5-9b.rkllm");
        let rendered = tmpl.render("You are a helpful assistant", "Hello");

        assert!(rendered.contains("langsystem\n"));
        assert!(rendered.contains("You are a helpful assistant"));
        assert!(rendered.contains("languser\n"));
        assert!(rendered.contains("Hello"));
        assert!(rendered.contains("langassistant"));
    }

    #[test]
    fn test_qwen2_template_render() {
        let config = ModelConfig::default();
        let tmpl = ChatTemplate::from_config(&config, "qwen2.5-7b.rkllm");
        let rendered = tmpl.render("You are a helpful assistant", "Hello");

        assert!(rendered.contains("langsystem\n"));
        assert!(rendered.contains("You are a helpful assistant"));
        assert!(rendered.contains("languser\n"));
        assert!(rendered.contains("Hello"));
        assert!(rendered.contains("langassistant\n"));
    }

    #[test]
    fn test_custom_template() {
        let mut config = ModelConfig::default();
        config.chat_template = Some("CUSTOM: {{ system }} | {{ user }}".to_string());
        let tmpl = ChatTemplate::from_config(&config, "custom-model.rkllm");
        let rendered = tmpl.render("sys", "usr");

        assert_eq!(rendered, "CUSTOM: sys | usr\n");
    }

    #[test]
    fn test_family_detection() {
        let config = ModelConfig::default();
        assert_eq!(
            ChatTemplate::from_config(&config, "Qwen3-VL-8B.rkllm").family(),
            ModelFamily::Qwen3
        );
        assert_eq!(
            ChatTemplate::from_config(&config, "qwen2.5-coder.rkllm").family(),
            ModelFamily::Qwen2
        );
        assert_eq!(
            ChatTemplate::from_config(&config, "llama-3.rkllm").family(),
            ModelFamily::Llama31
        );
    }

    #[test]
    fn test_tool_format_default() {
        let config = ModelConfig::default();
        assert_eq!(config.tool_format(), ToolCallingFormat::None);
    }
}
