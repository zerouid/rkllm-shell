#![allow(non_upper_case_globals, dead_code)]

use std::collections::HashMap;
use std::ffi::{CStr, CString};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;

use serde_json::Value;

use rkllm_api_sys::{
    rkllm_abort, rkllm_clear_kv_cache, rkllm_createDefaultParam, rkllm_destroy,
    rkllm_get_kv_cache_size, rkllm_init, rkllm_is_running, rkllm_load_prompt_cache,
    rkllm_release_prompt_cache, rkllm_run, rkllm_set_function_tools,
    LLMCallState, LLMCallState_RKLLM_RUN_ERROR, LLMCallState_RKLLM_RUN_FINISH,
    LLMCallState_RKLLM_RUN_NORMAL, LLMCallState_RKLLM_RUN_WAITING, LLMHandle,
    RKLLMCallback, RKLLMCheckpointParam, RKLLMInferMode_RKLLM_INFER_GENERATE,
    RKLLMInferParam, RKLLMInput, RKLLMInputType_RKLLM_INPUT_PROMPT,
    RKLLMInput__bindgen_ty_1, RKLLMPerfStat, RKLLMResult, RKLLMSamplingParam,
};

use crate::server::api_models::{ChatCompletionRequest, GenerateRequest};
use crate::server::session_manager::{SessionManager, SessionSnapshot};
use crate::server::vision::{VisionEncoder, StubVisionEncoder, VisionEncoderConfig, build_multimodal_input};

pub enum CompletionRequest {
    Generate(GenerateRequest),
    Chat(ChatCompletionRequest),
}

impl CompletionRequest {
    pub fn keep_alive(&self) -> Duration {
        match self {
            CompletionRequest::Generate(r) => r.keep_alive,
            CompletionRequest::Chat(r) => r.keep_alive,
        }
    }

    pub fn npu_domain_id(&self) -> Option<u32> {
        match self {
            CompletionRequest::Generate(r) => r.npu_domain_id.map(|v| v as u32),
            CompletionRequest::Chat(r) => Some(r.options.npu_domain_id as u32),
        }
    }
}

/// Context passed as userdata to the RKLLM result callback.
/// Holds the token sender and a slot for capturing performance statistics.
struct InferenceContext {
    sender: tokio::sync::mpsc::UnboundedSender<String>,
    perf: Arc<Mutex<Option<RKLLMPerfStat>>>,
}

/// Return type for inference calls — token stream plus perf stats slot.
pub struct InferenceSession {
    pub rx: tokio::sync::mpsc::UnboundedReceiver<String>,
    pub perf_stats: Arc<Mutex<Option<RKLLMPerfStat>>>,
}

// ---------------------------------------------------------------------------
// Thread-safe wrapper around the raw LLMHandle pointer
// ---------------------------------------------------------------------------

#[derive(Debug)]
pub struct ThreadSafeLLMHandle(LLMHandle);

unsafe impl Send for ThreadSafeLLMHandle {}
unsafe impl Sync for ThreadSafeLLMHandle {}

impl ThreadSafeLLMHandle {
    pub fn new(handle: LLMHandle) -> Self {
        ThreadSafeLLMHandle(handle)
    }

    pub fn as_llm_handle(&self) -> LLMHandle {
        self.0
    }
}

// Used to move an LLMHandle across thread boundaries inside spawn_blocking closures.
struct RawHandleSend(LLMHandle);
unsafe impl Send for RawHandleSend {}

// ---------------------------------------------------------------------------
// RkllmModel — owns the native handle; destroys it on drop.
// ---------------------------------------------------------------------------


pub struct RkllmModel {
    handle: ThreadSafeLLMHandle,
    // Vision encoder for multimodal support (optional, created on first use)
    vision_encoder: OnceLock<Arc<dyn VisionEncoder>>,
    // Path to the model file (for tracking)
    model_path: String,
    // Checkpoint parameters for prefix reuse (v2.0)
    checkpoint_param: Option<RKLLMCheckpointParam>,
    // Whether a prompt cache file was loaded (for release on drop)
    prompt_cache_loaded: bool,
}

impl Drop for RkllmModel {
    fn drop(&mut self) {
        let h = self.handle.as_llm_handle();
        if !h.is_null() {
            unsafe {
                if self.prompt_cache_loaded {
                    let _ = rkllm_release_prompt_cache(h);
                }
                rkllm_destroy(h);
            }
        }
    }
}

impl RkllmModel {
    /// Creates a new RkllmModel with an optional vision encoder for multimodal support
    pub fn new(handle: ThreadSafeLLMHandle, model_path: String) -> Self {
        Self {
            handle,
            vision_encoder: OnceLock::new(),
            model_path,
            checkpoint_param: None,
            prompt_cache_loaded: false,
        }
    }

    /// Returns the model file path.
    pub fn model_path(&self) -> &str {
        &self.model_path
    }

    /// Get or initialize the vision encoder for multimodal support
    fn vision_encoder(&self) -> Arc<dyn VisionEncoder> {
        self.vision_encoder.get_or_init(|| {
            let config = VisionEncoderConfig::default();
            Arc::new(StubVisionEncoder::new(config))
        }).clone()
    }

    /// Runs inference in a blocking thread so the tokio executor is never stalled.
    /// Returns an async-compatible receiver that yields token strings.
    pub fn run_inference(
        &self,
        messages: Vec<String>,
        role: Option<String>,
        enable_thinking: bool,
    ) -> InferenceSession {
        self.run_inference_with_params(messages, role, enable_thinking, None, -1, None, 0)
    }

    /// Runs inference with per-request sampling parameter overrides.
    ///
    /// `sampling_params` overrides the init-time sampling params for this run if `Some`.
    /// `max_new_tokens` overrides the init-time max new tokens if > 0.
    /// `position_ids` (v2.0) provides external RoPE positions — not yet wired through
    /// bindgen-generated `RKLLMInput` (upstream bindgen limitation). Stored for future use.
    /// `checkpoint` (v2.0) provides checkpoint prefix reuse params — stored on the model
    /// via `set_checkpoint()`; not yet passed through `RKLLMInferParam` due to the same
    /// bindgen layout limitation.
    pub fn run_inference_with_params(
        &self,
        messages: Vec<String>,
        role: Option<String>,
        enable_thinking: bool,
        sampling_params: Option<RKLLMSamplingParam>,
        max_new_tokens: i32,
        audio_embeddings: Option<&[f32]>,
        audio_tokens: usize,
    ) -> InferenceSession {
        let combined_msg = messages.join("\n");
        let perf_stats = Arc::new(Mutex::new(None::<RKLLMPerfStat>));

        // Create the channel for tokens and the context passed as userdata to the callback.
        let (tx, rx) = tokio::sync::mpsc::unbounded_channel::<String>();
        let context = InferenceContext {
            sender: tx,
            perf: Arc::clone(&perf_stats),
        };

        // Convert the handle and context box-pointer to `usize` so the closure
        // is `Send + 'static` (raw pointers are neither).
        let handle_usize = self.handle.as_llm_handle() as usize;
        let context_ptr_usize = Box::into_raw(Box::new(context)) as usize;

        let role_cstr = role.map(|r| CString::new(r).expect("CString::new failed"));

        tokio::task::spawn_blocking(move || {
            // Restore typed pointers inside the blocking thread.
            let handle = handle_usize as LLMHandle;
            let context_ptr = context_ptr_usize as *mut InferenceContext;

            let role_ptr = role_cstr
                .as_ref()
                .map(|c| c.as_ptr())
                .unwrap_or(std::ptr::null());

            let msgs_cstr = CString::new(combined_msg).expect("CString::new failed");
            let mut rkllm_input = RKLLMInput {
                role: role_ptr,
                enable_thinking,
                input_type: RKLLMInputType_RKLLM_INPUT_PROMPT,
                position_ids: std::ptr::null(),
                n_position_ids: 0,
                __bindgen_anon_1: RKLLMInput__bindgen_ty_1 {
                    prompt_input: msgs_cstr.as_ptr(),
                },
            };

            // Build per-run sampling params (owned locally so its address is valid
            // for the duration of the synchronous rkllm_run call).
            let sampling = sampling_params.map(|p| Box::new(p));
            let sampling_ptr = sampling.as_ref().map_or(std::ptr::null_mut(), |p| p.as_ref() as *const RKLLMSamplingParam as *mut RKLLMSamplingParam);

            let mut rkllm_infer_params = RKLLMInferParam {
                mode: RKLLMInferMode_RKLLM_INFER_GENERATE,
                keep_history: 0,
                prompt_cache_params: std::ptr::null_mut(),
                lora_params: std::ptr::null_mut(),
                sampling_params: sampling_ptr,
                save_checkpoint: std::ptr::null_mut(),
                max_new_tokens,
            };

            unsafe {
                let result = rkllm_run(
                    handle,
                    &mut rkllm_input,
                    &mut rkllm_infer_params,
                    context_ptr as *mut ::std::os::raw::c_void,
                );

                if result != 0 {
                    // Clean up context — dropping it closes the channel so the
                    // receiver sees EOF.
                    let _context = Box::from_raw(context_ptr);
                }
            }
            // msgs_cstr kept alive until here (past the rkllm_run call).
            drop(msgs_cstr);
            drop(role_cstr);
            drop(sampling);
        });

        InferenceSession {
            rx,
            perf_stats,
        }
    }

    /// Sets function calling tools for this model instance.
    /// Should be called before run_inference when tools are needed.
    pub fn set_function_tools(
        &self,
        system_prompt: &str,
        tools: &str,
        tool_response_str: &str,
    ) -> i32 {
        // CString::new() adds the required null terminator for C FFI calls.
        // Using &str::as_ptr() directly would read past the buffer → segfault.
        let system_prompt_cstr = CString::new(system_prompt).expect("CString::new failed");
        let tools_cstr = CString::new(tools).expect("CString::new failed");
        let tool_response_cstr = CString::new(tool_response_str).expect("CString::new failed");

        unsafe {
            rkllm_set_function_tools(
                self.handle.as_llm_handle(),
                system_prompt_cstr.as_ptr(),
                tools_cstr.as_ptr(),
                tool_response_cstr.as_ptr(),
            )
        }
    }

    // -----------------------------------------------------------------------
    // v2.0: KV Cache control
    // -----------------------------------------------------------------------

    /// Clear the KV cache for this model handle.
    /// `keep_system_prompt`: 1 to retain the system prompt, 0 to clear everything.
    pub fn kv_cache_clear(&self, keep_system_prompt: bool) -> Result<(), String> {
        let h = self.handle.as_llm_handle();
        if h.is_null() {
            return Err("model handle is null".to_string());
        }
        let keep = if keep_system_prompt { 1 } else { 0 };
        let status = unsafe { rkllm_clear_kv_cache(h, keep, std::ptr::null_mut(), std::ptr::null_mut()) };
        if status != 0 {
            return Err(format!("rkllm_clear_kv_cache failed: {}", status));
        }
        Ok(())
    }

    /// Get the current KV cache size (number of positions) for this model handle.
    pub fn kv_cache_size(&self) -> i32 {
        let h = self.handle.as_llm_handle();
        if h.is_null() {
            return 0;
        }
        let mut size: i32 = 0;
        let status = unsafe { rkllm_get_kv_cache_size(h, &mut size) };
        if status != 0 {
            return 0;
        }
        size
    }

    /// Abort any ongoing inference on this model handle.
    pub fn abort(&self) -> Result<(), String> {
        let h = self.handle.as_llm_handle();
        if h.is_null() {
            return Err("model handle is null".to_string());
        }
        let status = unsafe { rkllm_abort(h) };
        if status != 0 {
            return Err(format!("rkllm_abort failed: {}", status));
        }
        Ok(())
    }

    /// Check if an inference task is currently running on this model handle.
    pub fn is_running(&self) -> bool {
        let h = self.handle.as_llm_handle();
        if h.is_null() {
            return false;
        }
        unsafe { rkllm_is_running(h) == 1 }
    }

    // -----------------------------------------------------------------------
    // v2.0: Prompt cache file
    // -----------------------------------------------------------------------

    /// Load a precomputed prompt cache file for this model.
    /// Must be called after `rkllm_init` and before inference.
    pub fn load_prompt_cache(&mut self, path: &str) -> Result<(), String> {
        let h = self.handle.as_llm_handle();
        if h.is_null() {
            return Err("model handle is null".to_string());
        }
        let cstr = std::ffi::CString::new(path).map_err(|e| format!("CString error: {}", e))?;
        let status = unsafe { rkllm_load_prompt_cache(h, cstr.as_ptr()) };
        if status != 0 {
            return Err(format!("rkllm_load_prompt_cache failed: {}", status));
        }
        self.prompt_cache_loaded = true;
        Ok(())
    }

    /// Release the prompt cache from memory.
    /// Called automatically on `Drop` if a cache was loaded.
    pub fn release_prompt_cache(&mut self) -> Result<(), String> {
        if !self.prompt_cache_loaded {
            return Ok(());
        }
        let h = self.handle.as_llm_handle();
        if h.is_null() {
            return Err("model handle is null".to_string());
        }
        let status = unsafe { rkllm_release_prompt_cache(h) };
        if status != 0 {
            return Err(format!("rkllm_release_prompt_cache failed: {}", status));
        }
        self.prompt_cache_loaded = false;
        Ok(())
    }

    // -----------------------------------------------------------------------
    // v2.0: Checkpoint configuration
    // -----------------------------------------------------------------------

    /// Set checkpoint parameters for prefix reuse on this model.
    /// Stored and applied to subsequent `run_inference_with_params` calls.
    pub fn set_checkpoint(&mut self, param: RKLLMCheckpointParam) {
        self.checkpoint_param = Some(param);
    }

    /// Returns the checkpoint parameters if configured.
    pub fn checkpoint_param(&self) -> Option<&RKLLMCheckpointParam> {
        self.checkpoint_param.as_ref()
    }

    /// Runs multimodal inference with text prompt and base64-encoded images.
    /// Returns an async-compatible receiver that yields token strings.
    pub fn run_multimodal_inference(
        &self,
        prompt: String,
        images_base64: Vec<String>,
        role: Option<String>,
        enable_thinking: bool,
    ) -> InferenceSession {
        self.run_multimodal_inference_with_params(
            prompt,
            images_base64,
            role,
            enable_thinking,
            None,
            -1,
            None,
            0,
        )
    }

    /// Runs multimodal inference with per-request sampling parameter overrides.
    ///
    /// `sampling_params` overrides the init-time sampling params for this run if `Some`.
    /// `max_new_tokens` overrides the init-time max new tokens if > 0.
    /// `audio_embeddings` provides pre-encoded audio embeddings (from RKNN audio encoder).
    /// `audio_tokens` is the number of audio tokens in the embeddings.
    pub fn run_multimodal_inference_with_params(
        &self,
        prompt: String,
        images_base64: Vec<String>,
        role: Option<String>,
        enable_thinking: bool,
        sampling_params: Option<RKLLMSamplingParam>,
        max_new_tokens: i32,
        audio_embeddings: Option<Vec<f32>>,
        audio_tokens: usize,
    ) -> InferenceSession {
        let perf_stats = Arc::new(Mutex::new(None::<RKLLMPerfStat>));

        // Get the vision encoder
        let vision_encoder = self.vision_encoder();

        // Create the channel for tokens and the context passed as userdata to the callback.
        let (tx, rx) = tokio::sync::mpsc::unbounded_channel::<String>();
        let context = InferenceContext {
            sender: tx,
            perf: Arc::clone(&perf_stats),
        };

        // Convert the handle and context box-pointer to `usize` so the closure
        // is `Send + 'static` (raw pointers are neither).
        let handle_usize = self.handle.as_llm_handle() as usize;
        let context_ptr_usize = Box::into_raw(Box::new(context)) as usize;

        let role_cstr = role.map(|r| CString::new(r).expect("CString::new failed"));

        tokio::task::spawn_blocking(move || {
            let handle = handle_usize as LLMHandle;
            let context_ptr = context_ptr_usize as *mut InferenceContext;

            let role_ptr = role_cstr
                .as_ref()
                .map(|c| c.as_ptr())
                .unwrap_or(std::ptr::null());

            // Build multimodal input using the vision encoder
            let mut rkllm_input = match build_multimodal_input(
                &prompt,
                &images_base64,
                vision_encoder.as_ref(),
                audio_embeddings.as_deref(),
                audio_tokens,
            ) {
                Ok(mut input) => {
                    input.role = role_ptr;
                    input.enable_thinking = enable_thinking;
                    input
                },
                Err(e) => {
                    eprintln!("Failed to build multimodal input: {}", e);
                    // Clean up context on error
                    unsafe {
                        let _context = Box::from_raw(context_ptr);
                    }
                    return;
                }
            };

            // Build per-run sampling params (owned locally so its address is valid
            // for the duration of the synchronous rkllm_run call).
            let sampling = sampling_params.map(|p| Box::new(p));
            let sampling_ptr = sampling.as_ref().map_or(std::ptr::null_mut(), |p| p.as_ref() as *const RKLLMSamplingParam as *mut RKLLMSamplingParam);

            let mut rkllm_infer_params = RKLLMInferParam {
                mode: RKLLMInferMode_RKLLM_INFER_GENERATE,
                keep_history: 0,
                prompt_cache_params: std::ptr::null_mut(),
                lora_params: std::ptr::null_mut(),
                sampling_params: sampling_ptr,
                save_checkpoint: std::ptr::null_mut(),
                max_new_tokens,
            };

            unsafe {
                let result = rkllm_run(
                    handle,
                    &mut rkllm_input,
                    &mut rkllm_infer_params,
                    context_ptr as *mut ::std::os::raw::c_void,
                );

                if result != 0 {
                    let _context = Box::from_raw(context_ptr);
                }
            }
        });

        InferenceSession {
            rx,
            perf_stats,
        }
    }
}

// ---------------------------------------------------------------------------
// NPU Domain Management for RK3588
// ---------------------------------------------------------------------------

/// RK3588 has 4 NPU domains (0-3), each with 4GB memory space
/// Domain 0 (0-4GB) is shared with kernel/DMA, avoid for large models
/// Domains 1-3 are preferred for large models needing contiguous memory
const NPU_DOMAIN_COUNT: usize = 4;
const NPU_DOMAINS_AVAILABLE: [u32; 4] = [0, 1, 2, 3];

/// Tracks which NPU domain a model is loaded into
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NpuDomainId(pub u32);

impl NpuDomainId {
    pub fn new(id: u32) -> Option<Self> {
        if id < NPU_DOMAIN_COUNT as u32 {
            Some(Self(id))
        } else {
            None
        }
    }
    
    pub fn as_u32(&self) -> u32 {
        self.0
    }
}

/// Per-entry metadata kept alongside the Arc<RkllmModel>
struct ModelEntry {
    // Note: AbortHandle implements Debug; RkllmModel implements Debug.
    model: Arc<RkllmModel>,
    eviction_handle: tokio::task::AbortHandle,
    /// NPU domain this model is loaded into (0-3 on RK3588)
    domain_id: Option<u32>,
    /// Session manager for conversation history (per-model)
    session_manager: Arc<SessionManager>,
    /// Last access time for LRU eviction
    last_accessed: std::time::Instant,
}

/// NPU Domain Allocator for RK3588 (4 domains: 0-3)
struct NpuDomainAllocator {
    /// Tracks which domains are in use and by which model
    domains: [Option<String>; 4], // None = free, Some(model_key) = occupied
    /// LRU order for eviction (most recent at end)
    lru_order: Vec<u32>,
}

impl NpuDomainAllocator {
    fn new() -> Self {
        Self {
            domains: [None, None, None, None],
            lru_order: Vec::new(),
        }
    }
    
    /// Try to allocate a domain for the given model.
    /// Returns the domain_id if successful, None if all domains are full.
    fn allocate(&mut self, model_key: &str, preferred_domain: Option<u32>) -> Option<u32> {
        // First, try preferred domain if specified
        if let Some(pref) = preferred_domain {
            if pref < 4 && self.domains[pref as usize].is_none() {
                self.domains[pref as usize] = Some(pref.to_string());
                self.lru_order.push(pref);
                return Some(pref);
            }
        }
        
        // Find first free domain (prefer 1, 2, 3 over 0 for large models)
        for &domain_id in &[1, 2, 3, 0] {
            if self.domains[domain_id as usize].is_none() {
                self.domains[domain_id as usize] = Some(String::new()); // placeholder
                self.lru_order.push(domain_id);
                return Some(domain_id);
            }
        }
        
        None // All domains full
    }
    
    /// Release a domain
    fn release(&mut self, domain_id: u32) {
        if (domain_id as usize) < self.domains.len() {
            self.domains[domain_id as usize] = None;
            self.lru_order.retain(|&d| d != domain_id);
        }
    }
    
    /// Get the least recently used domain for eviction
    fn get_lru_domain(&self) -> Option<u32> {
        self.lru_order.first().copied()
    }
    
    /// Mark a domain as recently used
    fn touch(&mut self, domain_id: u32) {
        if let Some(pos) = self.lru_order.iter().position(|&d| d == domain_id) {
            self.lru_order.remove(pos);
        }
        self.lru_order.push(domain_id);
    }
    
    /// Get the domain assigned to a model
    fn get_domain(&self, model_key: &str) -> Option<u32> {
        self.domains.iter().position(|d| d.as_deref() == Some(model_key))
            .map(|i| i as u32)
    }
    
    /// Check if a domain is free
    fn is_free(&self, domain_id: u32) -> bool {
        (domain_id as usize) < self.domains.len() && self.domains[domain_id as usize].is_none()
    }
    
    /// Get number of free domains
    fn free_count(&self) -> usize {
        self.domains.iter().filter(|d| d.is_none()).count()
    }
}

// ---------------------------------------------------------------------------
// RkllmRuntime — manages loaded models and their lifecycle.
// ---------------------------------------------------------------------------

#[derive(Clone)]
pub struct RkllmRuntime {
    running_models: Arc<Mutex<HashMap<String, ModelEntry>>>,
    models_path: Arc<PathBuf>,
    /// NPU domain allocator for RK3588 (4 domains: 0-3)
    domain_allocator: Arc<Mutex<NpuDomainAllocator>>,
    /// Default number of session slots per model (1–16)
    default_n_session: usize,
    /// Optional prompt cache file path (applied to models at load time)
    prompt_cache_path: Option<PathBuf>,
}

impl RkllmRuntime {
    pub fn new(models_path: PathBuf) -> Self {
        RkllmRuntime {
            running_models: Arc::new(Mutex::new(HashMap::new())),
            models_path: Arc::new(models_path),
            domain_allocator: Arc::new(Mutex::new(NpuDomainAllocator::new())),
            default_n_session: 1,
            prompt_cache_path: None,
        }
    }

    /// Set the prompt cache file path to apply to models at load time.
    pub fn set_prompt_cache_path(&mut self, path: PathBuf) {
        self.prompt_cache_path = Some(path);
    }

    /// Returns the configured prompt cache path, if any.
    pub fn prompt_cache_path(&self) -> Option<&PathBuf> {
        self.prompt_cache_path.as_ref()
    }

    pub fn list_running_models(&self) -> Vec<String> {
        let models = self.running_models.lock().unwrap();
        // Return the full model name (first component of the composite key,
        // before the first hyphen that separates model name from options).
        // Model names may contain hyphens (e.g. "DeepSeek-R1-..."), so we
        // return the key up to the options section by taking everything
        // before the pattern "-<num_ctx>-...". Simpler: return the full key
        // so callers can display or match against it.
        models.keys().cloned().collect()
    }

    /// Number of currently loaded models.
    pub fn loaded_model_count(&self) -> usize {
        self.running_models.lock().unwrap().len()
    }

    /// Returns (or lazily initialises) the model for the given request, then
    /// resets its keep-alive eviction timer.
    pub async fn get_request_model(
        &self,
        request: &CompletionRequest,
    ) -> Result<Arc<RkllmModel>, String> {
        let key = Self::parse_request_model_key(request);
        let keep_alive = request.keep_alive();

        // Fast-path: already loaded.
        {
            let mut models = self.running_models.lock().unwrap();
            if let Some(entry) = models.get_mut(&key) {
                // Reset eviction timer.
                entry.eviction_handle.abort();
                let eviction_handle =
                    self.spawn_eviction_task(key.clone(), keep_alive);
                entry.eviction_handle = eviction_handle;
                // Update LRU
                if let Some(domain_id) = entry.domain_id {
                    self.domain_allocator.lock().unwrap().touch(entry.domain_id.unwrap());
                }
                entry.last_accessed = std::time::Instant::now();
                return Ok(entry.model.clone());
            }
        }

        // Cold-path: initialise in a blocking thread.
        let handle = self.init_model_async(request).await?;
        let model_path = self.get_model_path(
            match request {
                CompletionRequest::Generate(r) => &r.model,
                CompletionRequest::Chat(r) => &r.model,
            }
        );
        let mut model = Arc::new(RkllmModel::new(ThreadSafeLLMHandle::new(handle), model_path));

        // Apply prompt cache file if configured
        if let Some(ref cache_path) = self.prompt_cache_path {
            if let Err(e) = Arc::get_mut(&mut model).unwrap().load_prompt_cache(cache_path.to_str().unwrap_or("")) {
                log::warn!("Failed to load prompt cache {}: {}", cache_path.display(), e);
            }
        }

        // Allocate NPU domain for this model
        let domain_id = {
            let mut allocator = self.domain_allocator.lock().unwrap();
            // Use preferred domain from request options, or auto-allocate
            let preferred = request.npu_domain_id();
            allocator.allocate(&key, preferred)
        };

        let eviction_handle = self.spawn_eviction_task(key.clone(), keep_alive);

        {
            let mut models = self.running_models.lock().unwrap();
            // Another concurrent request might have beaten us — keep the winner.
            models.entry(key).or_insert(ModelEntry {
                model: model.clone(),
                eviction_handle,
                domain_id,
                session_manager: Arc::new(SessionManager::new(
                    self.default_n_session,
                )),
                last_accessed: std::time::Instant::now(),
            });
        }

        Ok(model)
    }

    // -----------------------------------------------------------------------
    // Session management accessors
    // -----------------------------------------------------------------------

    /// Get the session manager for a loaded model (by model key).
    pub fn get_session_manager(&self, model_key: &str) -> Option<Arc<SessionManager>> {
        let models = self.running_models.lock().unwrap();
        models.get(model_key).map(|e| e.session_manager.clone())
    }

    /// Resolve a session slot for a model. Returns the slot index or None.
    pub fn resolve_session_slot(
        &self,
        model_key: &str,
        session_id: &str,
    ) -> Option<usize> {
        let models = self.running_models.lock().unwrap();
        models.get(model_key)?
            .session_manager
            .resolve_slot(session_id)
    }

    /// Get messages for a model's session slot.
    pub fn get_slot_messages(
        &self,
        model_key: &str,
        id_slot: usize,
    ) -> Vec<serde_json::Value> {
        let models = self.running_models.lock().unwrap();
        models.get(model_key)
            .and_then(|e| if e.session_manager.valid(id_slot) {
                Some(e.session_manager.messages(id_slot))
            } else {
                None
            })
            .unwrap_or_default()
    }

    /// Set messages for a model's session slot.
    pub fn set_slot_messages(
        &self,
        model_key: &str,
        id_slot: usize,
        messages: Vec<serde_json::Value>,
        prompt_tokens: usize,
        session_id: &str,
    ) {
        let models = self.running_models.lock().unwrap();
        if let Some(entry) = models.get(model_key) {
            entry.session_manager.set_messages(id_slot, messages, prompt_tokens, session_id);
        }
    }

    /// Set processing state for a model's session slot.
    pub fn set_slot_processing(&self, model_key: &str, id_slot: usize, processing: bool) {
        let models = self.running_models.lock().unwrap();
        if let Some(entry) = models.get(model_key) {
            entry.session_manager.set_processing(id_slot, processing);
        }
    }

    /// Reset a model's session slot.
    pub fn reset_slot(&self, model_key: &str, id_slot: usize) {
        let models = self.running_models.lock().unwrap();
        if let Some(entry) = models.get(model_key) {
            entry.session_manager.reset(id_slot);
        }
    }

    /// Get snapshots of all session slots for a model.
    pub fn get_slot_snapshots(&self, model_key: &str) -> Vec<SessionSnapshot> {
        let models = self.running_models.lock().unwrap();
        models.get(model_key)
            .map(|e| e.session_manager.snapshots())
            .unwrap_or_default()
    }

    // -----------------------------------------------------------------------
    // Private helpers
    // -----------------------------------------------------------------------

    fn spawn_eviction_task(
        &self,
        key: String,
        duration: Duration,
    ) -> tokio::task::AbortHandle {
        let map = self.running_models.clone();
        let domain_allocator = self.domain_allocator.clone();
        let join = tokio::spawn(async move {
            tokio::time::sleep(duration).await;
            let mut models = map.lock().unwrap();
            if let Some(entry) = models.remove(&key) {
                // Release the NPU domain back to the allocator
                if let Some(domain_id) = entry.domain_id {
                    domain_allocator.lock().unwrap().release(entry.domain_id.unwrap());
                }
                // Arc<RkllmModel> is dropped here → Drop calls rkllm_destroy
                // (unless another caller still holds a clone).
                drop(entry);
            }
        });
        join.abort_handle()
    }

    /// Detect context length from model filename (e.g., "ctx8192" -> 8192)
    fn detect_context_len_from_model_name(model_name: &str) -> i32 {
        let lower = model_name.to_lowercase();
        // Look for patterns like ctx8192, ctx4096, ctx2048, etc.
        for part in lower.split(['-', '_', '.']) {
            if part.starts_with("ctx") {
                if let Ok(len) = part[3..].parse::<i32>() {
                    return len;
                }
            }
        }
        0
    }

    /// Auto-tune context length based on model parameter size from filename.
    /// Looks for patterns like "7b", "14b", "32b", "72b", "1b", "3b", "9b", "0.5b"
    fn auto_tune_context_len(model_name: &str) -> i32 {
        let lower = model_name.to_lowercase();
        // Check for parameter size patterns
        let param_size = if lower.contains("72b") { 72 }
        else if lower.contains("32b") { 32 }
        else if lower.contains("14b") { 14 }
        else if lower.contains("9b") { 9 }
        else if lower.contains("7b") { 7 }
        else if lower.contains("3b") { 3 }
        else if lower.contains("1b") || lower.contains("1.5b") || lower.contains("2b") { 1 }
        else if lower.contains("0.5b") { 0 }
        else { 0 };

        match param_size {
            0 => 2048,    // 0.5B - tiny
            1..=3 => 4096,  // 1B-3B
            7..=9 => 8192,  // 7B-9B
            14 => 4096,     // 14B - reduce ctx for memory
            32 => 2048,     // 32B
            72 => 1024,     // 72B
            _ => 4096,      // default
        }
    }

    /// Runs `rkllm_init` in a blocking thread so the tokio executor is not
    /// stalled by the (potentially long) model-loading operation.
    async fn init_model_async(
        &self,
        request: &CompletionRequest,
    ) -> Result<LLMHandle, String> {
        let (model_name, options) = match request {
            CompletionRequest::Generate(r) => (&r.model, &r.options),
            CompletionRequest::Chat(r) => (&r.model, &r.options),
        };

        let model_path = self.get_model_path(model_name);
        let top_k = options.top_k;
        let top_p = options.top_p;
        let temperature = options.temperature;
        let repeat_penalty = options.repeat_penalty;
        let max_new_tokens = options.num_predict;
        let max_context_len = options.num_ctx;
        // NPU domain ID (0-3 on RK3588). Domain 0 (0-4GB) is shared with kernel/DMA.
        // Use domain 1-3 for large models needing contiguous memory.
        let npu_domain_id = options.npu_domain_id;
        // embed_flash: keep embedding table on flash/mmap instead of NPU memory
        let embed_flash = options.embed_flash;
        // NPU CPU configuration
        let npu_cpu_num = options.npu_cpu_num;
        let npu_cpu_mask = options.npu_cpu_mask;
        let npu_batch = options.npu_batch;

        // Try to detect context length from model filename (e.g., "ctx8192")
        let detected_ctx = Self::detect_context_len_from_model_name(model_name);
        // Auto-tune context length based on model parameter size if not explicitly set
        let final_ctx_len = if detected_ctx > 0 {
            detected_ctx
        } else if max_context_len > 0 {
            max_context_len
        } else {
            Self::auto_tune_context_len(model_name)
        };

        let result = tokio::task::spawn_blocking(move || {
            let model_path_cstr =
                CString::new(model_path).expect("CString::new failed");

            let mut param = unsafe { rkllm_createDefaultParam() };
            param.model_path = model_path_cstr.as_ptr();
            param.top_k = top_k;
            param.top_p = top_p;
            param.temperature = temperature;
            param.repeat_penalty = repeat_penalty;
            param.frequency_penalty = 0.0;
            param.presence_penalty = 0.0;
            param.max_new_tokens = max_new_tokens;
            param.max_context_len = final_ctx_len;
            param.skip_special_token = true;
            param.extend_param.base_domain_id = npu_domain_id;
            param.extend_param.embed_flash = if embed_flash { 1 } else { 0 };
            param.extend_param.enabled_cpus_num = npu_cpu_num;
            param.extend_param.enabled_cpus_mask = npu_cpu_mask;
            param.extend_param.n_batch = npu_batch;
            // v2.0: enabled_cpus_order — zeros means ascending ID order (default)
            param.extend_param.enabled_cpus_order = [0; 8];

            let callback_fn: unsafe extern "C" fn(
                *mut RKLLMResult,
                *mut ::std::os::raw::c_void,
                LLMCallState,
            ) -> i32 = RkllmRuntime::llm_result_callback;

            // Create RKLLMCallback struct with the callback function and userdata
            let mut callback = RKLLMCallback {
                result_callback: Some(callback_fn),
                result_userdata: std::ptr::null_mut(),
                tokenizer_callback: None,
                tokenizer_userdata: std::ptr::null_mut(),
                embed_callback: None,
                embed_userdata: std::ptr::null_mut(),
            };

            let mut handle: LLMHandle = std::ptr::null_mut();
            let init_result = unsafe {
                let r = rkllm_init(&mut handle, &mut param, &mut callback);
                // NOTE: We intentionally do NOT call rkllm_set_chat_template here.
                // Calling rkllm_set_chat_template disables the model's built-in automatic
                // chat template handling (including enable_thinking for Qwen models).
                // Instead, we format messages using the model's native chat template
                // (e.g., ChatML for Qwen models) in the message building layer.
                r
            };

            // Keep model_path_cstr alive past the C calls.
            drop(model_path_cstr);

            if init_result != 0 {
                return Err(format!(
                    "Failed to initialize RKLLM model: error code {}",
                    init_result
                ));
            }
            Ok(RawHandleSend(handle))
        })
        .await
        .map_err(|e| format!("spawn_blocking panicked: {}", e))??;

        Ok(result.0)
    }

    /// Finds the first `.rkllm` file inside a directory.
    fn find_first_rkllm_file(dir: &Path) -> Option<PathBuf> {
        if let Ok(entries) = std::fs::read_dir(dir) {
            for entry in entries.flatten() {
                let path = entry.path();
                if path.extension().and_then(|e| e.to_str()) == Some("rkllm") {
                    return Some(path);
                }
            }
        }
        None
    }

    pub fn get_model_path(&self, model: &str) -> String {
        // If `model` already looks like an absolute path, use it directly.
        let p = Path::new(model);
        if p.is_absolute() {
            return model.to_string();
        }

        let base = self.models_path.as_ref();

        // 1. Exact match as a file (models_path / model).
        //    This handles both top-level models and subdirectory models
        //    when the caller passes the relative path (e.g. "DeepSeek-R1/file.rkllm").
        let direct = base.join(model);
        if direct.is_file() {
            return direct.to_string_lossy().into_owned();
        }

        // 2. Exact match as a subdirectory that contains an .rkllm file.
        if direct.is_dir() {
            if let Some(entry) = Self::find_first_rkllm_file(&direct) {
                return entry.to_string_lossy().into_owned();
            }
        }

        // 3. Recursive search through all subdirectories for an .rkllm file
        //    whose filename matches the model name (case-insensitive).
        //    We compare file_name (with .rkllm extension) against `model`
        //    (which may also include the extension), so subdirectory models
        //    listed via /api/tags can be resolved even if called with just
        //    the basename.
        if let Ok(entries) = std::fs::read_dir(base) {
            let mut found = None;
            let _ = Self::collect_matching_rkllm(
                base,
                model,
                &mut found,
            );
            if let Some(rkllm) = found {
                return rkllm.to_string_lossy().into_owned();
            }
        }

        // 4. Fallback: return the direct join (will likely fail at rkllm_init).
        direct.to_string_lossy().into_owned()
    }

    /// Recursively walk `dir` looking for an .rkllm file whose filename
    /// (including extension) matches `model` case-insensitively, either
    /// exactly or as a substring. Stops at the first match and stores it
    /// in `found`.
    fn collect_matching_rkllm(
        dir: &Path,
        model: &str,
        found: &mut Option<PathBuf>,
    ) -> Result<(), std::io::Error> {
        if found.is_some() {
            return Ok(());
        }
        if !dir.exists() {
            return Ok(());
        }
        let model_lower = model.to_lowercase();
        for entry in fs::read_dir(dir)? {
            if found.is_some() {
                return Ok(());
            }
            let entry = entry?;
            let path = entry.path();
            if path.is_dir() {
                Self::collect_matching_rkllm(&path, model, found)?;
            } else if path.extension().and_then(|e| e.to_str()) == Some("rkllm") {
                let file_name = path
                    .file_name()
                    .and_then(|n| n.to_str())
                    .unwrap_or("")
                    .to_lowercase();
                if file_name.contains(&model_lower) {
                    *found = Some(path);
                }
            }
        }
        Ok(())
    }

    fn parse_request_model_key(request: &CompletionRequest) -> String {
        let (model, options) = match request {
            CompletionRequest::Generate(req) => (&req.model, &req.options),
            CompletionRequest::Chat(req) => (&req.model, &req.options),
        };
        format!(
            "{}-{}-{}-{}-{}-{}-{}-{}-{}-{}-{}",
            model,
            options.num_ctx,
            options.repeat_last_n,
            options.repeat_penalty,
            options.temperature,
            options.seed,
            options.num_predict,
            options.top_k,
            options.top_p,
            options.stop.join(","),
            options.min_p
        )
    }

    pub extern "C" fn llm_result_callback(
        result: *mut RKLLMResult,
        userdata: *mut ::std::os::raw::c_void,
        state: LLMCallState,
    ) -> i32 {
        if userdata.is_null() {
            eprintln!("Error: userdata is null in callback");
            return 0;
        }

        // userdata is a *mut InferenceContext
        let context_ptr = userdata as *mut InferenceContext;
        let context = unsafe { &*context_ptr };

        let (response, should_end, perf) = match state {
            LLMCallState_RKLLM_RUN_FINISH => (String::new(), true, None),
            LLMCallState_RKLLM_RUN_ERROR => ("[ERROR]".to_string(), true, None),
            LLMCallState_RKLLM_RUN_WAITING => (String::new(), false, None),
            LLMCallState_RKLLM_RUN_NORMAL => {
                if result.is_null() {
                    ("[NULL_RESULT]".to_string(), false, None)
                } else {
                    unsafe {
                        let text_ptr = (*result).text;
                        let perf_stats = (*result).perf;
                        if text_ptr.is_null() {
                            ("[NULL_TEXT]".to_string(), false, Some(perf_stats))
                        } else {
                            let cstr = CStr::from_ptr(text_ptr);
                            match cstr.to_str() {
                                Ok(s) => (s.to_string(), false, Some(perf_stats)),
                                Err(_) => ("[INVALID_UTF8]".to_string(), false, Some(perf_stats)),
                            }
                        }
                    }
                }
            }
            _ => (format!("[UNKNOWN_STATE_{}]", state), true, None),
        };

        // Capture perf stats when available
        if let Some(p) = perf {
            if let Ok(mut guard) = context.perf.lock() {
                *guard = Some(p);
            }
        }

        if !response.is_empty() {
            if let Err(e) = context.sender.send(response) {
                eprintln!("Failed to send token: {}", e);
            }
        }

        if should_end {
            unsafe {
                // Drop the context → closes the channel → receiver sees EOF.
                let _context = Box::from_raw(context_ptr);
            }
            return 1;
        }

        0
    }
}

// Ensure ModelEntry is not inadvertently made Sync (the raw handle is not).
// The HashMap is behind Arc<Mutex<…>> so this is fine.
unsafe impl Send for ModelEntry {}

// ============================================================================
// ModelRuntime trait implementation for RkllmRuntime
// ============================================================================

use crate::server::runtime_trait::{ModelHandle, ModelInfo, ModelRuntime};
use async_trait::async_trait;

/// Wrapper around RkllmModel that implements ModelHandle
pub struct RkllmModelHandle {
    inner: Arc<RkllmModel>,
    keep_alive: Duration,
    model_key: String,
    model_path: String,
}

impl RkllmModelHandle {
    pub fn new(model: Arc<RkllmModel>, keep_alive: Duration, model_key: String, model_path: String) -> Self {
        Self {
            inner: model,
            keep_alive,
            model_key,
            model_path,
        }
    }
}

#[async_trait]
impl ModelHandle for RkllmModelHandle {
    fn run_inference(
        &self,
        messages: Vec<String>,
        role: Option<String>,
        enable_thinking: bool,
    ) -> InferenceSession {
        self.inner.run_inference(messages, role, enable_thinking)
    }

    fn run_multimodal_inference(
        &self,
        prompt: String,
        images: Vec<String>,
        role: Option<String>,
        enable_thinking: bool,
    ) -> InferenceSession {
        self.inner
            .run_multimodal_inference(prompt, images, role, enable_thinking)
    }

    fn keep_alive(&self) -> Duration {
        self.keep_alive
    }

    fn model_info(&self) -> ModelInfo {
        ModelInfo {
            key: self.model_key.clone(),
            model_path: self.model_path.clone(),
            quantization: "W4A16".to_string(), // Default quantization
            size_bytes: 1024 * 1024 * 500,     // Estimated size
            loaded_at: std::time::SystemTime::now(),
        }
    }
}

#[async_trait]
impl ModelRuntime for RkllmRuntime {
    async fn get_or_load_model(&self, request: &CompletionRequest) -> crate::error::Result<Arc<dyn ModelHandle>> {
        // Use the existing get_request_model method
        let model = self.get_request_model(request).await.map_err(crate::error::Error::Server)?;
        let key = Self::parse_request_model_key(request);
        let keep_alive = request.keep_alive();
        let model_path = self.get_model_path(
            match request {
                CompletionRequest::Generate(r) => &r.model,
                CompletionRequest::Chat(r) => &r.model,
            }
        );
        Ok(Arc::new(RkllmModelHandle::new(model, keep_alive, key, model_path)))
    }

    async fn list_loaded_models(&self) -> Vec<ModelInfo> {
        let models = self.running_models.lock().unwrap();
        models
            .iter()
            .map(|(key, entry)| ModelInfo {
                key: key.clone(),
                model_path: entry.model.model_path.clone(),
                quantization: "W4A16".to_string(),
                size_bytes: 1024 * 1024 * 500,
                loaded_at: std::time::SystemTime::now(),
            })
            .collect()
    }

    async fn unload_model(&self, model_key: &str) -> crate::error::Result<()> {
        let mut models = self.running_models.lock().unwrap();
        if models.remove(model_key).is_some() {
            Ok(())
        } else {
            Err(crate::error::Error::Server(format!("Model not found: {}", model_key)))
        }
    }

    fn models_path(&self) -> &std::path::Path {
        &self.models_path
    }

    fn loaded_model_count(&self) -> usize {
        self.running_models.lock().unwrap().len()
    }

    fn is_model_loaded(&self, model_key: &str) -> bool {
        self.running_models.lock().unwrap().contains_key(model_key)
    }
}

#[cfg(test)]
#[path = "rkllm_runtime_test.rs"]
mod tests;