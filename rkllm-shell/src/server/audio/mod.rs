//! Audio encoder module for multimodal support
//!
//! This module handles audio preprocessing and embedding generation
//! for multimodal models (e.g., Qwen3-ASR, Gemma4).
//!
//! Supports:
//! - Qwen3-ASR: Fixed transcription prompt, one audio per request,
//!   uses Mel filter + token embedding table
//! - Gemma4: Configurable audio start/end/content tags

#![allow(dead_code)]

use anyhow::{Context, Result};
use base64::{engine::general_purpose, Engine as _};
use rknn_api_sys::*;
use std::os::raw::c_void;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

// ---------------------------------------------------------------------------
// Audio backend types
// ---------------------------------------------------------------------------

/// Audio backend type for multimodal input
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum AudioBackend {
    #[default]
    Auto,
    Gemma4,
    Qwen3Asr,
}

impl AudioBackend {
    pub fn from_str(s: &str) -> Result<Self> {
        match s {
            "auto" => Ok(AudioBackend::Auto),
            "gemma4" => Ok(AudioBackend::Gemma4),
            "qwen3-asr" => Ok(AudioBackend::Qwen3Asr),
            _ => Err(anyhow::anyhow!(
                "invalid audio backend: {}. Expected auto, gemma4, or qwen3-asr",
                s
            )),
        }
    }

    pub fn as_str(&self) -> &'static str {
        match self {
            AudioBackend::Auto => "auto",
            AudioBackend::Gemma4 => "gemma4",
            AudioBackend::Qwen3Asr => "qwen3-asr",
        }
    }
}

impl std::str::FromStr for AudioBackend {
    type Err = anyhow::Error;
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        AudioBackend::from_str(s)
    }
}

// ---------------------------------------------------------------------------
// Audio Encoder Config
// ---------------------------------------------------------------------------

#[derive(Debug, Clone)]
pub struct AudioEncoderConfig {
    pub model_path: String,
    pub backend: AudioBackend,
    pub embed_dim: usize,
    pub num_audio_tokens: usize,
    pub sample_rate: u32,
    pub core_mask: u32,
    // Gemma4 configurable tags
    pub audio_start: String,
    pub audio_end: String,
    pub audio_content: String,
    // Qwen3-ASR assets
    pub asr_embed_path: Option<PathBuf>,
    pub asr_mel_filter_path: Option<PathBuf>,
}

impl Default for AudioEncoderConfig {
    fn default() -> Self {
        Self {
            model_path: "models/audio_encoder.rknn".to_string(),
            backend: AudioBackend::Auto,
            embed_dim: 1024,
            num_audio_tokens: 256,
            sample_rate: 16000,
            core_mask: 0,
            audio_start: "<|audio>".to_string(),
            audio_end: "<audio|>".to_string(),
            audio_content: "<|audio|>".to_string(),
            asr_embed_path: None,
            asr_mel_filter_path: None,
        }
    }
}

// ---------------------------------------------------------------------------
// Audio Encoder Trait
// ---------------------------------------------------------------------------

pub trait AudioEncoder: Send + Sync {
    fn embed_dim(&self) -> usize;
    fn num_audio_tokens(&self) -> usize;
    fn sample_rate(&self) -> u32;
    fn backend(&self) -> AudioBackend;
    fn encode(&self, pcm_samples: &[f32]) -> Result<Vec<f32>>;
}

// ---------------------------------------------------------------------------
// Stub Audio Encoder
// ---------------------------------------------------------------------------

pub struct StubAudioEncoder {
    config: AudioEncoderConfig,
}

impl StubAudioEncoder {
    pub fn new(config: AudioEncoderConfig) -> Self {
        Self { config }
    }
}

impl AudioEncoder for StubAudioEncoder {
    fn embed_dim(&self) -> usize {
        self.config.embed_dim
    }

    fn num_audio_tokens(&self) -> usize {
        self.config.num_audio_tokens
    }

    fn sample_rate(&self) -> u32 {
        self.config.sample_rate
    }

    fn backend(&self) -> AudioBackend {
        self.config.backend
    }

    fn encode(&self, _pcm_samples: &[f32]) -> Result<Vec<f32>> {
        // Stub: generate deterministic pseudo-embeddings
        let total_size = self.config.num_audio_tokens * self.config.embed_dim;
        let mut embeddings = vec![0.0f32; total_size];
        for i in 0..total_size {
            embeddings[i] = (i as f32 * 0.01).sin() * 0.5;
        }
        Ok(embeddings)
    }
}

// ---------------------------------------------------------------------------
// RKNN Audio Encoder
// ---------------------------------------------------------------------------

/// Real RKNN-based audio encoder using Rockchip NPU
pub struct RknnAudioEncoder {
    ctx: Arc<Mutex<rknn_context>>,
    config: AudioEncoderConfig,
    input_attrs: Vec<rknn_tensor_attr>,
    output_attrs: Vec<rknn_tensor_attr>,
    input_mem: Vec<*mut rknn_tensor_mem>,
    output_mem: Vec<*mut rknn_tensor_mem>,
}

// We need to implement Send and Sync for RknnAudioEncoder
// The rknn_context is u64 (Send + Sync), and the mutex protects access
// The raw pointers are only accessed through the mutex, so it's safe
unsafe impl Send for RknnAudioEncoder {}
unsafe impl Sync for RknnAudioEncoder {}

impl RknnAudioEncoder {
    /// Create a new RKNN audio encoder from a model file
    pub fn new(config: AudioEncoderConfig) -> Result<Self> {
        // Read model file
        let model_data = std::fs::read(&config.model_path)
            .with_context(|| format!("Failed to read audio model file: {}", config.model_path))?;

        let mut ctx: rknn_context = 0;
        let mut extend: rknn_init_extend = unsafe { std::mem::zeroed() };

        let ret = unsafe {
            rknn_init(
                &mut ctx,
                model_data.as_ptr() as *mut c_void,
                model_data.len() as u32,
                0,
                &mut extend,
            )
        };
        if ret != 0 {
            return Err(anyhow::anyhow!(
                "Failed to init RKNN audio context: {}",
                ret
            ));
        }

        // Set core mask if specified
        if config.core_mask != 0 {
            let ret = unsafe { rknn_set_core_mask(ctx, config.core_mask) };
            if ret != 0 {
                return Err(anyhow::anyhow!("Failed to set core mask: {}", ret));
            }
        }

        // Query input/output attributes
        let mut io_num: rknn_input_output_num = unsafe { std::mem::zeroed() };
        let ret = unsafe {
            rknn_query(
                ctx,
                _rknn_query_cmd_RKNN_QUERY_IN_OUT_NUM,
                &mut io_num as *mut _ as *mut c_void,
                std::mem::size_of::<rknn_input_output_num>() as u32,
            )
        };
        if ret != 0 {
            return Err(anyhow::anyhow!("Failed to query IO num: {}", ret));
        }

        let mut input_attrs = Vec::with_capacity(io_num.n_input as usize);
        let mut output_attrs = Vec::with_capacity(io_num.n_output as usize);

        for i in 0..io_num.n_input as usize {
            let mut attr: rknn_tensor_attr = unsafe { std::mem::zeroed() };
            attr.index = i as u32;
            let ret = unsafe {
                rknn_query(
                    ctx,
                    _rknn_query_cmd_RKNN_QUERY_INPUT_ATTR,
                    &mut attr as *mut _ as *mut c_void,
                    std::mem::size_of::<rknn_tensor_attr>() as u32,
                )
            };
            if ret != 0 {
                return Err(anyhow::anyhow!(
                    "Failed to query input attr {}: {}",
                    i, ret
                ));
            }
            input_attrs.push(attr);
        }

        for i in 0..io_num.n_output as usize {
            let mut attr: rknn_tensor_attr = unsafe { std::mem::zeroed() };
            attr.index = i as u32;
            let ret = unsafe {
                rknn_query(
                    ctx,
                    _rknn_query_cmd_RKNN_QUERY_OUTPUT_ATTR,
                    &mut attr as *mut _ as *mut c_void,
                    std::mem::size_of::<rknn_tensor_attr>() as u32,
                )
            };
            if ret != 0 {
                return Err(anyhow::anyhow!(
                    "Failed to query output attr {}: {}",
                    i, ret
                ));
            }
            output_attrs.push(attr);
        }

        // Allocate input/output memory
        let mut input_mem = Vec::new();
        let mut output_mem = Vec::new();

        for attr in &input_attrs {
            let size: u32 = attr
                .dims
                .iter()
                .take(attr.n_dims as usize)
                .map(|&d| d as u32)
                .product::<u32>()
                * size_of_type(attr.type_) as u32;
            let mem = unsafe { rknn_create_mem(ctx, size) };
            if mem.is_null() {
                return Err(anyhow::anyhow!("Failed to create input mem"));
            }
            input_mem.push(mem);
        }

        for attr in &output_attrs {
            let size: u32 = attr
                .dims
                .iter()
                .take(attr.n_dims as usize)
                .map(|&d| d as u32)
                .product::<u32>()
                * size_of_type(attr.type_) as u32;
            let mem = unsafe { rknn_create_mem(ctx, size) };
            if mem.is_null() {
                return Err(anyhow::anyhow!("Failed to create output mem"));
            }
            output_mem.push(mem);
        }

        Ok(Self {
            ctx: Arc::new(Mutex::new(ctx)),
            config,
            input_attrs,
            output_attrs,
            input_mem,
            output_mem,
        })
    }

    /// Get the RKNN context (for advanced usage)
    pub fn context(&self) -> Arc<Mutex<rknn_context>> {
        self.ctx.clone()
    }
}

impl Drop for RknnAudioEncoder {
    fn drop(&mut self) {
        // Release memory
        let ctx = self.ctx.lock().unwrap();
        for mem in &self.input_mem {
            unsafe { rknn_destroy_mem(*ctx, *mem) };
        }
        for mem in &self.output_mem {
            unsafe { rknn_destroy_mem(*ctx, *mem) };
        }
        // Destroy context
        unsafe { rknn_destroy(*ctx) };
    }
}

impl AudioEncoder for RknnAudioEncoder {
    fn embed_dim(&self) -> usize {
        self.config.embed_dim
    }

    fn num_audio_tokens(&self) -> usize {
        self.config.num_audio_tokens
    }

    fn sample_rate(&self) -> u32 {
        self.config.sample_rate
    }

    fn backend(&self) -> AudioBackend {
        self.config.backend
    }

    fn encode(&self, pcm_samples: &[f32]) -> Result<Vec<f32>> {
        // Prepare inputs - flatten PCM samples into input tensor
        let total_input_size = pcm_samples.len();

        // Lock the context for the entire inference
        let ctx = self.ctx.lock().unwrap();

        // Copy input data to RKNN memory
        unsafe {
            let input_mem = self.input_mem[0];
            let input_ptr = (*input_mem).virt_addr as *mut f32;
            if input_ptr.is_null() {
                return Err(anyhow::anyhow!(
                    "Failed to get input memory pointer"
                ));
            }
            std::ptr::copy_nonoverlapping(pcm_samples.as_ptr(), input_ptr, total_input_size);
        }

        // Sync input memory to device
        let ret = unsafe {
            rknn_mem_sync(
                *ctx,
                self.input_mem[0],
                _rknn_mem_sync_mode_RKNN_MEMORY_SYNC_TO_DEVICE,
            )
        };
        if ret != 0 {
            return Err(anyhow::anyhow!(
                "Failed to sync input memory: {}",
                ret
            ));
        }

        // Set inputs
        let mut inputs = vec![unsafe { std::mem::zeroed::<rknn_input>() }; 1];
        inputs[0].index = 0;
        inputs[0].buf = unsafe { (*self.input_mem[0]).virt_addr };
        inputs[0].size = (total_input_size * std::mem::size_of::<f32>()) as u32;
        inputs[0].pass_through = 0;
        inputs[0].type_ = _rknn_tensor_type_RKNN_TENSOR_FLOAT32;
        inputs[0].fmt = _rknn_tensor_format_RKNN_TENSOR_NCHW;

        let ret = unsafe { rknn_inputs_set(*ctx, 1, inputs.as_mut_ptr()) };
        if ret != 0 {
            return Err(anyhow::anyhow!("Failed to set inputs: {}", ret));
        }

        // Run inference
        let mut run_extend = unsafe { std::mem::zeroed::<rknn_run_extend>() };
        let ret = unsafe { rknn_run(*ctx, &mut run_extend) };
        if ret != 0 {
            return Err(anyhow::anyhow!("Failed to run inference: {}", ret));
        }

        // Get outputs
        let mut outputs = vec![unsafe { std::mem::zeroed::<rknn_output>() }; 1];
        outputs[0].want_float = 1;
        outputs[0].index = 0;
        outputs[0].buf = unsafe { (*self.output_mem[0]).virt_addr };
        outputs[0].size =
            (self.config.num_audio_tokens * self.config.embed_dim * std::mem::size_of::<f32>())
                as u32;
        outputs[0].is_prealloc = 1;

        let mut output_extend = unsafe { std::mem::zeroed::<rknn_output_extend>() };
        let ret = unsafe {
            rknn_outputs_get(
                *ctx,
                1,
                outputs.as_mut_ptr(),
                &mut output_extend,
            )
        };
        if ret != 0 {
            return Err(anyhow::anyhow!("Failed to get outputs: {}", ret));
        }

        // Copy output data
        let output_ptr = outputs[0].buf as *const f32;
        let output_size = self.config.num_audio_tokens * self.config.embed_dim;
        let mut output = Vec::with_capacity(output_size);
        unsafe {
            output.extend_from_slice(std::slice::from_raw_parts(output_ptr, output_size));
        }

        // Release outputs
        unsafe { rknn_outputs_release(*ctx, 1, outputs.as_mut_ptr()) };

        Ok(output)
    }
}

// ---------------------------------------------------------------------------
// Audio Utility Functions
// ---------------------------------------------------------------------------

/// Helper function to get size of RKNN tensor type
#[allow(non_upper_case_globals)]
fn size_of_type(t: rknn_tensor_type) -> usize {
    match t {
        _rknn_tensor_type_RKNN_TENSOR_FLOAT32 => 4,
        _rknn_tensor_type_RKNN_TENSOR_FLOAT16 => 2,
        _rknn_tensor_type_RKNN_TENSOR_INT8 => 1,
        _rknn_tensor_type_RKNN_TENSOR_UINT8 => 1,
        _rknn_tensor_type_RKNN_TENSOR_INT16 => 2,
        _rknn_tensor_type_RKNN_TENSOR_INT32 => 4,
        _ => 4,
    }
}

/// Decode base64-encoded WAV audio data into PCM f32 samples
/// Supports data URLs (e.g., "data:audio/wav;base64,...") and raw base64.
pub fn decode_base64_audio(data: &str) -> Result<Vec<f32>> {
    let base64_data = if data.starts_with("data:") {
        // Extract base64 part after the comma
        data.split(',')
            .nth(1)
            .ok_or_else(|| anyhow::anyhow!("Invalid data URL format"))?
    } else {
        data
    };

    let bytes = general_purpose::STANDARD
        .decode(base64_data)
        .context("Failed to decode base64 audio")?;

    // Parse WAV header to extract PCM data
    // WAV format: RIFF chunk (12 bytes) + fmt subchunk (24+ bytes) + data subchunk
    if bytes.len() < 44 {
        return Err(anyhow::anyhow!("WAV file too small"));
    }

    // Check RIFF header
    if &bytes[0..4] != b"RIFF" {
        return Err(anyhow::anyhow!("Not a RIFF/WAV file"));
    }
    if &bytes[8..12] != b"WAVE" {
        return Err(anyhow::anyhow!("Not a WAVE file"));
    }

    // Find data chunk
    let mut offset = 12;
    let mut data_offset = None;
    let mut data_size = 0;

    while offset + 8 <= bytes.len() {
        let chunk_id = &bytes[offset..offset + 4];
        let chunk_size = u32::from_le_bytes(bytes[offset + 4..offset + 8].try_into().unwrap());
        if chunk_id == b"data" {
            data_offset = Some(offset + 8);
            data_size = chunk_size as usize;
            break;
        }
        offset += 8 + chunk_size as usize;
        // Pad to even
        if chunk_size % 2 != 0 {
            offset += 1;
        }
    }

    let data_offset = data_offset.ok_or_else(|| {
        anyhow::anyhow!("No data chunk found in WAV file")
    })?;

    if data_offset + data_size > bytes.len() {
        return Err(anyhow::anyhow!("WAV data chunk extends beyond file"));
    }

    // Parse fmt subchunk to get sample format
    // Assume 16-bit PCM (most common)
    let pcm_bytes = &bytes[data_offset..data_offset + data_size];

    // Convert 16-bit PCM to f32 samples (-1.0 to 1.0)
    let mut samples = Vec::with_capacity(pcm_bytes.len() / 2);
    for i in (0..pcm_bytes.len()).step_by(2) {
        if i + 2 > pcm_bytes.len() {
            break;
        }
        let sample = i16::from_le_bytes([pcm_bytes[i], pcm_bytes[i + 1]]);
        samples.push(sample as f32 / 32768.0);
    }

    Ok(samples)
}

/// Resample audio to target sample rate (simple linear interpolation)
/// For Qwen3-ASR and Gemma4, we expect 16kHz mono
pub fn resample_audio(samples: &[f32], from_rate: u32, to_rate: u32) -> Vec<f32> {
    if from_rate == to_rate || samples.is_empty() {
        return samples.to_vec();
    }

    let ratio = from_rate as f64 / to_rate as f64;
    let output_len = (samples.len() as f64 / ratio) as usize;
    let mut output = Vec::with_capacity(output_len);

    for i in 0..output_len {
        let src_idx = i as f64 * ratio;
        let idx = src_idx as usize;
        let frac = (src_idx - idx as f64) as f32;

        if idx + 1 < samples.len() {
            let sample = samples[idx] * (1.0_f32 - frac) + samples[idx + 1] * frac;
            output.push(sample);
        } else {
            output.push(samples[idx]);
        }
    }

    output
}
