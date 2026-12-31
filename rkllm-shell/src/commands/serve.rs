use clap::Parser;
use std::path::PathBuf;
use tokio::sync::oneshot;

use crate::{
    config::Config,
    error::Result,
    terminal::{color::Colorize, message::write},
};

/// Start the rkllm server
#[derive(Default, Parser)]
pub struct Args {
    /// Static files directory for the web UI (hollama)
    #[arg(long, default_value = "/usr/share/rkllm-shell/hollama")]
    pub static_dir: Option<String>,

    /// Path to a precomputed prompt cache file for the model
    #[arg(long)]
    pub prompt_cache: Option<PathBuf>,

    /// Path to RKNN audio encoder model file
    #[arg(long)]
    pub audio_model: Option<PathBuf>,

    /// Audio backend type: auto, gemma4, qwen3-asr
    #[arg(long, default_value = "auto")]
    pub audio_backend: String,

    /// Audio start tag (Gemma4)
    #[arg(long, default_value = "<|audio>")]
    pub audio_start: String,

    /// Audio end tag (Gemma4)
    #[arg(long, default_value = "<audio|>")]
    pub audio_end: String,

    /// Audio content tag (Gemma4)
    #[arg(long, default_value = "<|audio|>")]
    pub audio_content: String,

    /// Qwen3-ASR token embedding table path
    #[arg(long)]
    pub asr_embed: Option<PathBuf>,

    /// Qwen3-ASR Mel filter path
    #[arg(long)]
    pub asr_mel_filter: Option<PathBuf>,
}

async fn is_server_running(base_url: &str) -> bool {
    let client = reqwest::Client::new();
    if let Ok(response) = client
        .get(format!("http://{}/healthz", base_url))
        .timeout(std::time::Duration::from_millis(500))
        .send()
        .await
    {
        response.status().is_success()
    } else {
        false
    }
}

pub async fn run(config: &Config, options: &Args) -> Result<()> {
    let mut config = config.clone();

    // Apply CLI overrides for audio
    if let Some(ref path) = options.audio_model {
        config.audio_model_path = Some(path.clone());
    }
    if !options.audio_backend.is_empty() {
        config.audio_backend = options.audio_backend.clone();
    }
    config.audio_start = options.audio_start.clone();
    config.audio_end = options.audio_end.clone();
    config.audio_content = options.audio_content.clone();
    if let Some(ref path) = options.asr_embed {
        config.asr_embed_path = Some(path.clone());
    }
    if let Some(ref path) = options.asr_mel_filter {
        config.asr_mel_filter_path = Some(path.clone());
    }

    let base_url = config.base_url.clone();

    // Check if server is already running
    if is_server_running(&base_url).await {
        write::info(format!(
            "Server is already running on http://{}",
            base_url
        ).green())?;
        write::info("Use 'rkllm-shell stop' to stop the server, or connect to the existing instance.".yellow())?;
        return Ok(());
    }

    write::info(format!(
        "Starting server with models path '{:?}'...",
        config.models_path
    ).yellow())?;

    // Keep the shutdown sender alive to prevent immediate shutdown.
    let (shutdown_tx, shutdown_rx) = oneshot::channel();

    // Wait for Ctrl+C or SIGTERM to trigger shutdown.
    tokio::spawn(async move {
        tokio::signal::ctrl_c().await.ok();
        let _ = shutdown_tx.send(());
    });

    let static_dir = options.static_dir.as_deref().unwrap_or(&config.static_dir).to_string();
    crate::server::run_server(&base_url, &static_dir, std::sync::Arc::new(config), options.prompt_cache.clone(), shutdown_rx).await?;
    write::info("server shut down".green())?;
    Ok(())
}
