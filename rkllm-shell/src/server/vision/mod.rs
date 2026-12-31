//! Vision encoder module for multimodal support
//!
//! This module handles image preprocessing and embedding generation
//! for multimodal models (e.g., LLaVA, Qwen-VL).

#![allow(dead_code)]

use anyhow::{Context, Result};
use base64::{engine::general_purpose, Engine as _};
use image::DynamicImage;
use rknn_api_sys::*;
use std::os::raw::c_void;

// ---------------------------------------------------------------------------
// Image Processing Utilities
// ---------------------------------------------------------------------------

/// Supported image formats for multimodal input
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VisionVisionImageFormat {
    Png,
    Jpeg,
    WebP,
    Bmp,
}

impl VisionVisionImageFormat {
    pub fn from_mime(mime: &str) -> Option<Self> {
        match mime {
            "image/png" => Some(Self::Png),
            "image/jpeg" | "image/jpg" => Some(Self::Jpeg),
            "image/webp" => Some(Self::WebP),
            "image/bmp" => Some(Self::Bmp),
            _ => None,
        }
    }

    pub fn from_extension(ext: &str) -> Option<Self> {
        match ext.to_lowercase().as_str() {
            "png" => Some(Self::Png),
            "jpg" | "jpeg" => Some(Self::Jpeg),
            "webp" => Some(Self::WebP),
            "bmp" => Some(Self::Bmp),
            _ => None,
        }
    }
}

/// Decode a base64-encoded image string
/// 
/// Supports data URLs (e.g., "data:image/png;base64,...") and raw base64.
pub fn decode_base64_image(data: &str) -> Result<(DynamicImage, VisionVisionImageFormat)> {
    let base64_data = if data.starts_with("data:") {
        data.split(',').nth(1).ok_or_else(|| anyhow::anyhow!("Invalid data URL format"))?
    } else {
        data
    };

    let bytes = general_purpose::STANDARD
        .decode(base64_data)
        .context("Failed to decode base64 image")?;

    let format = detect_image_format(&bytes)
        .context("Unknown image format")?;

    let img = image::load_from_memory(&bytes)
        .context("Failed to load image from memory")?;

    Ok((img, format))
}

fn detect_image_format(bytes: &[u8]) -> Option<VisionVisionImageFormat> {
    if bytes.len() < 12 {
        return None;
    }
    if bytes[0..8] == [0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A] {
        return Some(VisionVisionImageFormat::Png);
    }
    if bytes[0..3] == [0xFF, 0xD8, 0xFF] {
        return Some(VisionVisionImageFormat::Jpeg);
    }
    if bytes[0..4] == [0x52, 0x49, 0x46, 0x46] && bytes[8..12] == [0x57, 0x45, 0x42, 0x50] {
        return Some(VisionVisionImageFormat::WebP);
    }
    if bytes[0..2] == [0x42, 0x4D] {
        return Some(VisionVisionImageFormat::Bmp);
    }
    None
}

pub fn preprocess_image(
    img: DynamicImage,
    target_size: (u32, u32),
) -> Result<Vec<f32>> {
    let resized = img.resize_exact(
        target_size.0,
        target_size.1,
        image::imageops::FilterType::Triangle,
    );

    let rgb = resized.to_rgb8();

    let mean = [0.48145466_f32, 0.4578275, 0.40821073];
    let std = [0.26862954_f32, 0.261_302_6, 0.275_777_1];

    let mut output = Vec::with_capacity((target_size.0 * target_size.1 * 3) as usize);

    for y in 0..target_size.1 {
        for x in 0..target_size.0 {
            let pixel = rgb.get_pixel(x, y);
            for c in 0..3 {
                let val = pixel[c] as f32 / 255.0;
                let normalized = (val - mean[c]) / std[c];
                output.push(normalized);
            }
        }
    }

    Ok(output)
}

// ---------------------------------------------------------------------------
// Vision Encoder Trait
// ---------------------------------------------------------------------------

pub trait VisionEncoder: Send + Sync {
    fn input_size(&self) -> (u32, u32);
    fn embed_dim(&self) -> usize;
    fn num_image_tokens(&self) -> usize;
    fn encode(&self, images: &[Vec<f32>]) -> Result<Vec<f32>>;
}

#[derive(Debug, Clone)]
pub struct VisionEncoderConfig {
    pub model_path: String,
    pub input_size: (u32, u32),
    pub embed_dim: usize,
    pub num_image_tokens: usize,
    pub core_mask: u32,
}

impl Default for VisionEncoderConfig {
    fn default() -> Self {
        Self {
            model_path: "models/clip_vit_l14.rknn".to_string(),
            input_size: (224, 224),
            embed_dim: 1024,
            num_image_tokens: 256,
            core_mask: 0, // Auto
        }
    }
}

// ---------------------------------------------------------------------------
// Stub Vision Encoder
// ---------------------------------------------------------------------------

pub struct StubVisionEncoder {
    config: VisionEncoderConfig,
}

impl StubVisionEncoder {
    pub fn new(config: VisionEncoderConfig) -> Self {
        Self { config }
    }
}

impl VisionEncoder for StubVisionEncoder {
    fn input_size(&self) -> (u32, u32) {
        self.config.input_size
    }

    fn embed_dim(&self) -> usize {
        self.config.embed_dim
    }

    fn num_image_tokens(&self) -> usize {
        self.config.num_image_tokens
    }

    fn encode(&self, images: &[Vec<f32>]) -> Result<Vec<f32>> {
        let n_images = images.len();
        let total_size = n_images * self.config.num_image_tokens * self.config.embed_dim;
        let mut embeddings = vec![0.0f32; total_size];

        for (i, img) in images.iter().enumerate() {
            let sum: f32 = img.iter().sum();
            for j in 0..self.config.num_image_tokens {
                for k in 0..self.config.embed_dim {
                    let idx = i * self.config.num_image_tokens * self.config.embed_dim 
                        + j * self.config.embed_dim + k;
                    embeddings[idx] = (sum + j as f32 * 0.01 + k as f32 * 0.001).sin();
                }
            }
        }

        Ok(embeddings)
    }
}

// ---------------------------------------------------------------------------
// RKNN Vision Encoder
// ---------------------------------------------------------------------------

// ---------------------------------------------------------------------------
// RKNN Vision Encoder
// ---------------------------------------------------------------------------

use std::sync::{Arc, Mutex};

/// Real RKNN-based vision encoder using Rockchip NPU
pub struct RknnVisionEncoder {
    ctx: Arc<Mutex<rknn_context>>,
    config: VisionEncoderConfig,
    input_attrs: Vec<rknn_tensor_attr>,
    output_attrs: Vec<rknn_tensor_attr>,
    input_mem: Vec<*mut rknn_tensor_mem>,
    output_mem: Vec<*mut rknn_tensor_mem>,
}

// We need to implement Send and Sync for RknnVisionEncoder
// The rknn_context is u64 (Send + Sync), and the mutex protects access
// The raw pointers are only accessed through the mutex, so it's safe
unsafe impl Send for RknnVisionEncoder {}
unsafe impl Sync for RknnVisionEncoder {}

impl RknnVisionEncoder {
    /// Create a new RKNN vision encoder from a model file
    pub fn new(config: VisionEncoderConfig) -> Result<Self> {
        // Read model file
        let model_data = std::fs::read(&config.model_path)
            .with_context(|| format!("Failed to read model file: {}", config.model_path))?;

        let mut ctx: rknn_context = 0;
        let mut extend: rknn_init_extend = unsafe { std::mem::zeroed() };

        let ret = unsafe {
            rknn_init(&mut ctx, model_data.as_ptr() as *mut c_void, model_data.len() as u32, 0, &mut extend)
        };
        if ret != 0 {
            return Err(anyhow::anyhow!("Failed to init RKNN context: {}", ret));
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
        let ret = unsafe { rknn_query(ctx, _rknn_query_cmd_RKNN_QUERY_IN_OUT_NUM, &mut io_num as *mut _ as *mut c_void, std::mem::size_of::<rknn_input_output_num>() as u32) };
        if ret != 0 {
            return Err(anyhow::anyhow!("Failed to query IO num: {}", ret));
        }

        let mut input_attrs = Vec::with_capacity(io_num.n_input as usize);
        let mut output_attrs = Vec::with_capacity(io_num.n_output as usize);

        for i in 0..io_num.n_input as usize {
            let mut attr: rknn_tensor_attr = unsafe { std::mem::zeroed() };
            attr.index = i as u32;
            let ret = unsafe { rknn_query(ctx, _rknn_query_cmd_RKNN_QUERY_INPUT_ATTR, &mut attr as *mut _ as *mut c_void, std::mem::size_of::<rknn_tensor_attr>() as u32) };
            if ret != 0 {
                return Err(anyhow::anyhow!("Failed to query input attr {}: {}", i, ret));
            }
            input_attrs.push(attr);
        }

        for i in 0..io_num.n_output as usize {
            let mut attr: rknn_tensor_attr = unsafe { std::mem::zeroed() };
            attr.index = i as u32;
            let ret = unsafe { rknn_query(ctx, _rknn_query_cmd_RKNN_QUERY_OUTPUT_ATTR, &mut attr as *mut _ as *mut c_void, std::mem::size_of::<rknn_tensor_attr>() as u32) };
            if ret != 0 {
                return Err(anyhow::anyhow!("Failed to query output attr {}: {}", i, ret));
            }
            output_attrs.push(attr);
        }

        // Allocate input/output memory
        let mut input_mem = Vec::new();
        let mut output_mem = Vec::new();

        for attr in &input_attrs {
            let size: u32 = attr.dims.iter().take(attr.n_dims as usize).map(|&d| d as u32).product::<u32>() * size_of_type(attr.type_) as u32;
            let mem = unsafe { rknn_create_mem(ctx, size) };
            if mem.is_null() {
                return Err(anyhow::anyhow!("Failed to create input mem"));
            }
            input_mem.push(mem);
        }

        for attr in &output_attrs {
            let size: u32 = attr.dims.iter().take(attr.n_dims as usize).map(|&d| d as u32).product::<u32>() * size_of_type(attr.type_) as u32;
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

impl Drop for RknnVisionEncoder {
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

impl VisionEncoder for RknnVisionEncoder {
    fn input_size(&self) -> (u32, u32) {
        self.config.input_size
    }

    fn embed_dim(&self) -> usize {
        self.config.embed_dim
    }

    fn num_image_tokens(&self) -> usize {
        self.config.num_image_tokens
    }

    fn encode(&self, images: &[Vec<f32>]) -> Result<Vec<f32>> {
        // Prepare inputs
        let n_images = images.len();
        let total_input_size = n_images * self.config.num_image_tokens * self.config.embed_dim;
        
        // Flatten all images into a single input tensor
        let mut flat_input = Vec::with_capacity(total_input_size);
        for img in images {
            flat_input.extend_from_slice(img);
        }

        // Lock the context for the entire inference
        let ctx = self.ctx.lock().unwrap();

        // Copy input data to RKNN memory
        unsafe {
            let input_mem = self.input_mem[0];
            let input_ptr = (*input_mem).virt_addr as *mut f32;
            if input_ptr.is_null() {
                return Err(anyhow::anyhow!("Failed to get input memory pointer"));
            }
            std::ptr::copy_nonoverlapping(flat_input.as_ptr(), input_ptr, total_input_size);
        }

        // Sync input memory to device
        let ret = unsafe { rknn_mem_sync(*ctx, self.input_mem[0], _rknn_mem_sync_mode_RKNN_MEMORY_SYNC_TO_DEVICE) };
        if ret != 0 {
            return Err(anyhow::anyhow!("Failed to sync input memory: {}", ret));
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
        outputs[0].size = (self.config.num_image_tokens * self.config.embed_dim * std::mem::size_of::<f32>()) as u32;
        outputs[0].is_prealloc = 1;

        let mut output_extend = unsafe { std::mem::zeroed::<rknn_output_extend>() };
        let ret = unsafe { rknn_outputs_get(*ctx, 1, outputs.as_mut_ptr(), &mut output_extend) };
        if ret != 0 {
            return Err(anyhow::anyhow!("Failed to get outputs: {}", ret));
        }

        // Copy output data
        let output_ptr = outputs[0].buf as *const f32;
        let output_size = self.config.num_image_tokens * self.config.embed_dim;
        let mut output = Vec::with_capacity(output_size);
        unsafe {
            output.extend_from_slice(std::slice::from_raw_parts(output_ptr, output_size));
        }

        // Release outputs
        unsafe { rknn_outputs_release(*ctx, 1, outputs.as_mut_ptr()) };

        Ok(output)
    }
}

// Helper function to get size of RKNN tensor type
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

// ---------------------------------------------------------------------------
// High-level Multimodal Input Builder
// ---------------------------------------------------------------------------

use rkllm_api_sys::{
    RKLLMInput, RKLLMInputType_RKLLM_INPUT_MULTIMODAL, RKLLMMultiModalInput,
};

pub fn build_multimodal_input(
    prompt: &str,
    images_base64: &[String],
    vision_encoder: &dyn VisionEncoder,
    audio_embeddings: Option<&[f32]>,
    audio_tokens: usize,
) -> Result<RKLLMInput> {
    if images_base64.is_empty() && audio_embeddings.is_none() {
        let c_prompt = std::ffi::CString::new(prompt)?;
        return Ok(RKLLMInput {
            role: std::ptr::null(),
            enable_thinking: false,
            input_type: rkllm_api_sys::RKLLMInputType_RKLLM_INPUT_PROMPT,
            position_ids: std::ptr::null(),
            n_position_ids: 0,
            __bindgen_anon_1: rkllm_api_sys::RKLLMInput__bindgen_ty_1 {
                prompt_input: c_prompt.into_raw(),
            },
        });
    }

    let mut preprocessed_images = Vec::new();
    for img_b64 in images_base64 {
        let (img, _format) = decode_base64_image(img_b64)?;
        let preprocessed = preprocess_image(img, vision_encoder.input_size())?;
        preprocessed_images.push(preprocessed);
    }

    let embeddings = vision_encoder.encode(&preprocessed_images)?;

    let c_prompt = std::ffi::CString::new(prompt)?;
    let n_images = images_base64.len();
    let n_tokens = vision_encoder.num_image_tokens();

    let input = RKLLMInput {
        role: std::ptr::null(),
        enable_thinking: false,
        input_type: RKLLMInputType_RKLLM_INPUT_MULTIMODAL,
        position_ids: std::ptr::null(),
        n_position_ids: 0,
        __bindgen_anon_1: rkllm_api_sys::RKLLMInput__bindgen_ty_1 {
            multimodal_input: RKLLMMultiModalInput {
                prompt: c_prompt.into_raw(),
                image: rkllm_api_sys::RKLLMMultiModalInput__bindgen_ty_1 {
                    image_embed: embeddings.as_ptr() as *mut f32,
                    n_image_tokens: n_tokens,
                    n_image: n_images,
                    image_start: std::ptr::null(),
                    image_end: std::ptr::null(),
                    image_content: std::ptr::null(),
                    image_width: vision_encoder.input_size().0 as usize,
                    image_height: vision_encoder.input_size().1 as usize,
                },
                video: rkllm_api_sys::RKLLMMultiModalInput__bindgen_ty_2 {
                    video_embed: std::ptr::null_mut(),
                    n_frame_tokens: 0,
                    n_frame_per_video: 0,
                    n_video: 0,
                    video_start: std::ptr::null(),
                    video_end: std::ptr::null(),
                    video_content: std::ptr::null(),
                    frame_width: 0,
                    frame_height: 0,
                },
                audio: rkllm_api_sys::RKLLMMultiModalInput__bindgen_ty_3 {
                    audio_embed: audio_embeddings.unwrap_or(&[]).as_ptr() as *mut f32,
                    n_audio_tokens: audio_tokens,
                    n_audio: if audio_embeddings.is_some() { 1 } else { 0 },
                    audio_start: std::ptr::null(),
                    audio_end: std::ptr::null(),
                    audio_content: std::ptr::null(),
                },
            },
        },
    };

    // Keep embeddings alive for the duration of the FFI call
    std::mem::forget(embeddings);
    std::mem::forget(preprocessed_images);

    Ok(input)
}
