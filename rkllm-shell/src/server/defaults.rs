use std::time::Duration;

use crate::server::ollama_models::ModelOptions;

pub fn default_context_window() -> i32 {
    2048
}

pub fn default_repeat_last_n() -> i32 {
    64
}

pub fn default_repeat_penalty() -> f32 {
    1.1
}

pub fn default_temperature() -> f32 {
    0.8
}

pub fn default_seed() -> i32 {
    0
}

pub fn default_num_predict() -> i32 {
    2048
}

pub fn default_top_k() -> i32 {
    1
}

pub fn default_top_p() -> f32 {
    0.9
}

pub fn default_stop() -> Vec<String> {
    vec![]
}

pub fn default_min_p() -> f32 {
    0.0
}

pub fn default_stream() -> bool {
    false
}

#[allow(dead_code)]
pub fn default_insecure() -> bool {
    false
}

pub fn default_keep_alive() -> Duration {
    Duration::from_secs(300)
}

#[allow(dead_code)]
pub fn default_raw() -> bool {
    false
}

#[allow(dead_code)]
pub fn default_think() -> bool {
    false
}

pub fn default_embed_truncation() -> bool {
    false
}

pub fn default_embed_flash() -> bool {
    true // Recommended for large-vocab models to save NPU memory
}

pub fn default_npu_domain_id() -> i32 {
    crate::server::ollama_models::default_npu_domain_id()
}

/// Number of CPU cores enabled for RK3588 NPU inference (matches Python rkllm_infer.py).
pub fn default_npu_cpu_num() -> i8 {
    4
}

/// CPU bitmask for NPU inference on RK3588. 0xF0 = big cores 4-7.
pub fn default_npu_cpu_mask() -> u32 {
    0xF0
}

/// Number of input samples processed concurrently in one forward pass.
pub fn default_npu_batch() -> u8 {
    1
}

pub fn default_model_options() -> ModelOptions {
    ModelOptions {
        num_ctx: default_context_window(),
        repeat_last_n: default_repeat_last_n(),
        repeat_penalty: default_repeat_penalty(),
        temperature: default_temperature(),
        seed: default_seed(),
        stop: default_stop(),
        num_predict: default_num_predict(),
        top_k: default_top_k(),
        top_p: default_top_p(),
        min_p: default_min_p(),
        npu_domain_id: crate::server::ollama_models::default_npu_domain_id(),
        embed_flash: default_embed_flash(),
        npu_cpu_num: default_npu_cpu_num(),
        npu_cpu_mask: default_npu_cpu_mask(),
        npu_batch: default_npu_batch(),
    }
}
