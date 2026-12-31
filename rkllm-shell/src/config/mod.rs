use std::{
    fs,
    path::{Path, PathBuf},
};

use config::{File, FileFormat};
use serde::Deserialize;

use crate::error::Result;

const CONFIG_FILE_NAME: &str = "config.yaml";

const DEFAULT_CONFIG_FILE_CONTENT: &str = include_str!("default.yaml");

#[derive(Deserialize, Clone)]
#[allow(dead_code)]
pub struct Config {
    pub models_path: Option<PathBuf>,
    pub base_url: String,
    pub static_dir: String,
    pub prompt_cache_path: Option<PathBuf>,
    pub max_context_len: Option<i32>,
    // System One configuration
    pub pointer_head_path: Option<PathBuf>,
    pub temperature_path: Option<PathBuf>,
    pub tokenizer_dir: Option<PathBuf>,
    pub systemone_enabled: bool,
    pub systemone_preload: bool,
    pub debug_api: bool,
    // Audio encoder configuration
    pub audio_model_path: Option<PathBuf>,
    pub audio_backend: String,
    pub audio_start: String,
    pub audio_end: String,
    pub audio_content: String,
    pub asr_embed_path: Option<PathBuf>,
    pub asr_mel_filter_path: Option<PathBuf>,

    #[serde(skip)]
    pub dir: PathBuf,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            models_path: Some(PathBuf::from("./data")),
            base_url: "0.0.0.0:3000".into(),
            static_dir: "/usr/share/rkllm-shell/hollama".into(),
            prompt_cache_path: None,
            max_context_len: Some(4096),
            pointer_head_path: None,
            temperature_path: None,
            tokenizer_dir: None,
            systemone_enabled: true,
            systemone_preload: false,
            debug_api: false,
            audio_model_path: None,
            audio_backend: "auto".to_string(),
            audio_start: "<|audio>".to_string(),
            audio_end: "<audio|>".to_string(),
            audio_content: "<|audio|>".to_string(),
            asr_embed_path: None,
            asr_mel_filter_path: None,
            dir: PathBuf::from("."),
        }
    }
}

impl Config {
    pub fn load(dir: &Path) -> Result<Config> {
        let file = dir.join(CONFIG_FILE_NAME);
        if !file.exists() {
            fs::create_dir_all(dir)?;
            fs::write(&file, DEFAULT_CONFIG_FILE_CONTENT)?;
        }
        let config = config::Config::builder()
            .add_source(File::from_str(
                DEFAULT_CONFIG_FILE_CONTENT,
                FileFormat::Yaml,
            ))
            .add_source(File::from(file).format(FileFormat::Yaml))
            .build()?;
        let mut config: Config = config.try_deserialize()?;
        config.dir = dir.into();
        Ok(config)
    }
}


/*

use std::fs::File;
use std::io::Read;

use serde::Deserialize;
use serde_yaml::from_str;

#[derive(Deserialize, Debug)]
pub struct Config;

impl Config {
    /// Load config using path specified in options
    pub fn load(opts: &crate::cli::Options) -> Result<Config, Box<dyn std::error::Error>> {
        // Read file to string
        let mut raw = String::new();
        let mut f = File::open(&opts.config_path)?;
        f.read_to_string(&mut raw)?;

        // Parse as yaml
        from_str(&raw).map_err(From::from)
    }
}


*/