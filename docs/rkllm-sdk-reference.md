# RKLLM SDK Technical Reference

**Source:** Rockchip RKLLM SDK User Guide v1.3.1 (Completed 2026-09-28, Version 1.3.1)
**Source file:** `~/projects/rknn-llm/doc/Rockchip_RKLLM_SDK_EN_1.3.1.pdf` (70 pages, extracted to text)
**Repository:** rkllm-shell

This document is a technical reference for the Rockchip RKLLM SDK. It is intended to support future development, bug fixes, and performance improvements of the rkllm-shell project.

---

## 1. Overview

The RKLLM SDK consists of two main components:

| Component | Purpose | Runs On |
|-----------|---------|---------|
| **RKLLM-Toolkit** | Model conversion and quantization (Hugging Face / GGUF → `.rkllm`) | PC |
| **RKLLM Runtime** | Load converted `.rkllm` models and execute inference on the NPU | Board (Rockchip NPU) |

**Development process:**
1. **PC side:** Acquire model → load with `rkllm.load_huggingface()` / `rkllm.load_gguf()` → build/quantize with `rkllm.build()` → export with `rkllm.export_rkllm()` → `.rkllm` file
2. **Board side:** Initialize model with `rkllm_init()` → run inference with `rkllm_run()` → process results via callback → release with `rkllm_destroy()`

---

## 2. Supported Hardware Platforms

RK3576, RK3588, RK3562, RV1126B

---

## 3. Supported Models

The RKLLM-Toolkit supports conversion of: LLaMA, Qwen, Qwen2, Qwen3, Qwen3.5, Qwen2-VL, Qwen3-VL, Phi-2, Phi-3, ChatGLM3, Gemma, Gemma2, Gemma3, Gemma3n, Gemma4, InternLM2, TeleChat2, MiniCPM-S, MiniCPM, MiniCPM3, MiniCPM4, DeepSeekOCR, InternVL3, SmolLM3, LFM2.5-VL-450M, Spark-X2.5, RWKV7.

**V1.3.1 additions:** LFM2.5-VL and Spark-X2.5 models, multimodal audio input interface, Gemma4 audio inference demo.

---

## 4. Quantization Types

| Type | Description |
|------|-------------|
| w4a16 | 4-bit weights, 16-bit activations |
| w4a16 grouped | Grouped quantization, group sizes: 32, 64, 128 |
| w8a8 | 8-bit weights, 8-bit activations |
| w8a8 grouped | Grouped quantization, group sizes: 128, 256, 512 |
| GRQ Int4 | Grouped residual quantization, Int4 |
| GDQ | Grouped density quantization |
| Mixed quantization | Combination of grouped and non-grouped quantization based on specified ratios |

GPTQ model conversion is also supported (V1.1.4+). GPTQ-Int8 supported (V1.2.0+).

---

## 5. Core API Functions

### 5.1 `rkllm_init` — Initialize Model

```c
int rkllm_init(LLMHandle* handle, RKLLMParam* param, RKLLMCallback* callback);
```

- `handle`: Registers the model to a handle for subsequent inference and release calls. The same `LLMHandle` must be used across initialization, inference, and resource release.
- `param`: Pointer to `RKLLMParam` structure defining model parameters.
- `callback`: Pointer to `RKLLMCallback` structure containing callback functions.
- Returns: `0` on success, `-1` on failure.

**Usage:** Call `rkllm_createDefaultParam()` to initialize `RKLLMParam` before setting custom values.

### 5.2 `rkllm_run` — Run Inference

```c
int rkllm_run(LLMHandle handle, RKLLMInput* rkllm_input, RKLLMInferParam* rkllm_infer_params, void* userdata);
```

- `handle`: Target handle from initialization.
- `rkllm_input`: Input data (`RKLLMInput*`).
- `rkllm_infer_params`: Inference parameters (`RKLLMInferParam*`).
- `userdata`: User-defined pointer passed to callback. If `NULL`, `result_userdata` is used.
- Returns: `0` on success, `-1` on failure.

Real-time results are delivered via the callback function registered during `rkllm_init`.

### 5.3 `rkllm_destroy` — Release Model

```c
int rkllm_destroy(LLMHandle handle);
```

Releases CPU, GPU, and NPU computing resources. Call after all inference is complete.
- Returns: `0` on success, `-1` on failure.

### 5.4 `rkllm_abort` — Interrupt Inference

```c
int rkllm_abort(LLMHandle handle);
```

Interrupts an ongoing inference process.
- Returns: `0` on success, `-1` on failure.

### 5.5 `rkllm_update_rkllm` — Update Old Model

Updates a model from version 1.0.2 to the latest version without reloading/rebuilding.
- Returns: `0` on success, `-1` on failure.

### 5.6 `rkllm_get_logits` — Simulation Accuracy (PC side)

Used on PC for simulation accuracy evaluation and PPL testing. Takes the same input format as Hugging Face inference (e.g., `{"input_ids": ..., "top_k": 1, ...}`) and returns logits values.

---

## 6. Data Structures

### 6.1 `RKLLMParam`

Core model configuration structure. Initialize with `rkllm_createDefaultParam()`.

| Field | Type | Description | Default |
|-------|------|-------------|---------|
| `model_path` | `const char*` | Path to the `.rkllm` model file | — |
| `max_context_len` | `int32_t` | Maximum context length during inference | — |
| `max_new_tokens` | `int32_t` | Maximum generated tokens per inference | — |
| `top_k` | `int32_t` | Top-k sampling (higher = more diverse). Default 40 | 40 |
| `top_p` | `float` | Top-p / nucleus sampling (higher = more diverse). Default 0.9 | 0.9 |
| `temperature` | `float` | Controls randomness. 0 = deterministic. Default 0.8 | 0.8 |
| `repeat_penalty` | `float` | Penalty for token repetitions. Default 1.1 | 1.1 |
| `frequency_penalty` | `float` | Range [-2.0, 2.0]. Default 0 | 0 |
| `presence_penalty` | `float` | Reduces likelihood of repeated tokens. Default 0 | 0 |
| `mirostat` | `int32_t` | {0=off, 1=mirostat, 2=mirostat 2.0} | 0 |
| `mirostat_tau` | `float` | Target entropy for mirostat. Default 5.0 | 5.0 |
| `mirostat_eta` | `float` | Learning rate for mirostat. Default 0.1 | 0.1 |
| `skip_special_token` | `bool` | Skip special tokens (e.g., `<EOS>`) | — |
| `ignore_eos_token` | `bool` | Ignore EOS token | — |
| `is_async` | `bool` | Use asynchronous mode | — |
| `n_keep` | — | KV cache entries to retain at start when clearing cache. Must be ≥ system_prompt length in multi-turn | — |
| `extend_param` | `RKLLMExtendParam` | Special inference control parameters | — |

### 6.2 `RKLLMExtendParam`

| Field | Type | Description |
|-------|------|-------------|
| `base_domain_id` | `int32_t` | Domain ID for model initialization start. Default 0. |
| `embed_flash` | `int8_t` | Store model vocabulary in flash to save memory. 0=disable, 1=enable. |
| `enabled_cpus_num` | `int8_t` | Number of CPUs for inference. RK3588/3576: 1-8; RK3562: 1-4 (default 4). |
| `enabled_cpus_mask` | `uint32_t` | Binary mask for specific CPU cores. Macros: `CPU4 | CPU5 | CPU6 | CPU7`. |
| `n_batch` | `uint8_t` | Parallel inference level. Default 1. Max recommended 8. |
| `use_cross_attn` | `int8_t` | Enable cross-attention. |

### 6.3 `RKLLMCallback`

```c
typedef int (*RKLLMResultCallback)(RKLLMResult* result, void* userdata, LLMCallState state);
```

Contains `result_callback` (and optionally `tokenizer_callback`, `embed_callback`, and associated `userdata` fields).

### 6.4 `LLMCallState` — Callback Status Flags

| Value | Meaning |
|-------|---------|
| `LLM_RUN_NORMAL` | Model is currently inferencing (returns one token at a time) |
| `LLM_RUN_FINISH` | Inference completed |
| `LLM_RUN_WAITING` | Decoded character is not complete UTF-8; needs concatenation with next result |
| `LLM_RUN_ERROR` | Error occurred during inference |

### 6.5 `RKLLMResult` — Callback Return Structure

| Field | Type | Description |
|-------|------|-------------|
| `text` | `const char*` | Generated text content (one token per callback in normal mode) |
| `token_id` | `int32_t` | Generated token ID |
| `logits` | `RKLLMResultLogits` | Logits info, only when mode is `RKLLM_INFER_GET_LOGITS` |
| `perf` | `RKLLMPerfStat` | Performance statistics, only in `LLM_RUN_FINISH` state |

### 6.6 `RKLLMResultLogits`

| Field | Type | Description |
|-------|------|-------------|
| `logits` | `const float*` | Generated logits |
| `vocab_size` | `int` | Vocabulary size |
| `num_tokens` | `int` | Number of tokens; logits size = vocab_size × num_tokens |

### 6.7 `RKLLMPerfStat` — Performance Statistics

Returned at end of inference (in `RKLLMResult.perf` when state is `LLM_RUN_FINISH`).

| Field | Type | Description |
|-------|------|-------------|
| `prefill_time_ms` | `float` | Total prefill stage time (ms) |
| `prefill_tokens` | `int` | Total prefill tokens |
| `generate_time_ms` | `float` | Total generate/decode stage time (ms) |
| `generate_tokens` | `int` | Total generate tokens |
| `memory_usage_mb` | `float` | Memory usage (VmHWM) in MB |

### 6.8 `RKLLMInput` — Input Structure

| Field | Type | Description |
|-------|------|-------------|
| `input_type` | `RKLLMInputType` | Input mode |
| `role` | `const char*` | Input role: `"user"` or `"tool"` |
| `enable_thinking` | `bool` | Enable Qwen3 thinking mode |
| `union` | — | One of: `prompt_input`, `embed_input`, `token_input`, `multimodal_input` |

**Union members:**
- `prompt_input` (`const char*`) — plain text prompt
- `embed_input` (`RKLLMEmbedInput`) — embedding vectors
- `token_input` (`RKLLMTokenInput`) — token IDs
- `multimodal_input` (`RKLLMMultiModalInput`) — images/audio/text

### 6.9 `RKLLMInputType`

| Value | Meaning |
|-------|---------|
| `RKLLM_INPUT_PROMPT` | Plain text input |
| `RKLLM_INPUT_TOKEN` | Token ID input |
| `RKLLM_INPUT_EMBED` | Encoded vector input |
| `RKLLM_INPUT_MULTIMODAL` | Images, audios, and text |

### 6.10 `RKLLMTokenInput`

| Field | Type | Description |
|-------|------|-------------|
| `input_ids` | `int32_t*` | Memory pointer for input token IDs |
| `n_tokens` | `size_t` | Number of tokens |

### 6.11 `RKLLMEmbedInput`

| Field | Type | Description |
|-------|------|-------------|
| `embed` | `float*` | Memory pointer for input token embeddings |
| `n_tokens` | `size_t` | Number of tokens |

### 6.12 `RKLLMMultiModalInput`

| Field | Type | Description |
|-------|------|-------------|
| `prompt` | `char*` | Input text |
| `image_embed` | `float*` | Image embedding memory pointer |
| `n_image_tokens` | `size_t` | Number of image tokens |
| `n_image` | `size_t` | Number of input images (multiple consecutive frames supported) |
| `img_start` / `img_end` / `img_content` | `const char*` | Image encoding markers |
| `image_width` / `image_height` | `size_t` | Image dimensions for MRoPE calculation |
| `video_embed` | `float*` | Video embedding memory pointer |
| `n_frame_tokens` | `size_t` | Tokens per video frame |
| `n_frame_per_video` | `size_t` | Frames per video |
| `n_video` | `size_t` | Number of videos (corresponds to `<video>` tags in prompt) |
| `video_start` / `video_end` / `video_content` | `const char*` | Video encoding tags |
| `frame_width` / `frame_height` | `size_t` | Video frame dimensions for MRoPE |
| `audio_embed` | `float*` | Audio embedding memory pointer |
| `n_audio_tokens` | `size_t` | Number of audio embedding tokens |
| `n_audio` | `size_t` | Number of audio inputs (corresponds to `<audio>` tags) |
| `audio_start` / `audio_end` / `audio_content` | `const char*` | Audio encoding tags |

### 6.13 `RKLLMInferParam` — Per-Inference Parameters

| Field | Type | Description |
|-------|------|-------------|
| `mode` | `RKLLMInferMode` | `RKLLM_INFER_GENERATE` (normal) or `RKLLM_INFER_GET_LOGITS` |
| `lora_params` | `RKLLMLoraParam*` | LoRA selection during inference (NULL if not used) |
| `prompt_cache_params` | `RKLLMPromptCacheParam*` | Prompt Cache config (NULL if not used) |
| `sampling_params` | `RKLLMSamplingParam*` | Override sampling params (NULL = use init-time defaults) |
| `keep_history` | — | Retain historical context. Set to 1 for multi-turn conversations. |
| `max_new_tokens` | — | Override max new tokens for this request |

### 6.14 `RKLLMSamplingParam` — Per-Request Sampling Override

| Field | Type | Description |
|-------|------|-------------|
| `top_k` | `int32_t` | Top-k sampling |
| `top_p` | `float` | Top-p sampling |
| `temperature` | `float` | Randomness control |
| `repeat_penalty` | `float` | Repetition penalty |
| `frequency_penalty` | `float` | Frequency-based repetition penalty |
| `mirostat` | `int32_t` | Mirostat algorithm mode |
| `mirostat_tau` | `float` | Mirostat target entropy |
| `mirostat_eta` | `float` | Mirostat learning rate |

### 6.15 `RKLLMLoraParam`

| Field | Type | Description |
|-------|------|-------------|
| `lora_adapter_name` | `const char*` | Name of the LoRA adapter to use during inference |

### 6.16 `RKLLMPromptCacheParam`

| Field | Type | Description |
|-------|------|-------------|
| `save_prompt_cache` | `int` | 1 = save cache, 0 = do not save |
| `prompt_cache_path` | `const char*` | Path to cache file. Default: `"./prompt_cache.bin"` |

### 6.17 `RKLLMLoraAdapter` — LoRA Loading

| Field | Type | Description |
|-------|------|-------------|
| `lora_adapter_path` | `const char*` | Path to LoRA model file |
| `lora_adapter_name` | `const char*` | User-defined name for selection during inference |
| `scale` | `float` | Degree LoRA adjusts base model parameters |

---

## 7. Inference Workflow

```
1. rkllm_createDefaultParam() → set RKLLMParam fields
2. Define RKLLMCallback with result_callback
3. rkllm_init(&handle, &param, &callback)
4. [Optional] rkllm_set_chat_template(handle, system, prefix, postfix)
5. [Optional] rkllm_set_function_tools(handle, system, tools_json, tool_response_str)
6. [Optional] rkllm_load_lora(handle, &lora_adapter)
7. [Optional] rkllm_load_prompt_cache(handle, path)
8. Loop per turn:
   a. Build RKLLMInput (role="user" or "tool", prompt_input, etc.)
   b. Build RKLLMInferParam (mode, keep_history, sampling_params, etc.)
   c. rkllm_run(handle, &input, &infer_params, NULL)
   d. Callback receives RKLLMResult tokens one at a time
   e. On LLM_RUN_FINISH, check perf stats if needed
9. [Optional] rkllm_clear_kv_cache(handle, keep_system_prompt, start_pos, end_pos)
10. rkllm_destroy(handle)
```

**Multi-turn conversation:** Set `keep_history = 1` in `RKLLMInferParam`. The `n_keep` field in `RKLLMParam` must be at least as long as the system prompt length when clearing KV cache.

---

## 8. Chat Template Settings

**Function:** `rkllm_set_chat_template(handle, system_prompt, prompt_prefix, prompt_postfix)`

- `system_prompt`: Guides model behavior.
- `prompt_prefix`: Prefix added before user input.
- `prompt_postfix`: Suffix added after user input.
- Returns: `0` success, `-1` failure.

**Important:** RKLLM automatically parses the `chat_template` field from the model's `tokenizer_config.json`. After calling `rkllm_set_chat_template`, the `enable_thinking` option becomes ineffective — thinking mode must be configured within the custom prompt instead.

---

## 9. Function Calling / Tool Use

**Function:** `rkllm_set_function_tools(handle, system_prompt, tools_json, tool_response_str)`

| Parameter | Type | Description |
|-----------|------|-------------|
| `handle` | `LLMHandle` | Model handle |
| `system_prompt` | `const char*` | System prompt guiding model behavior |
| `tools` | `const char*` | JSON-formatted function definitions (names, purposes, parameter formats) |
| `tool_response_str` | `const char*` | Identifier tag for tool call results, distinguishes them from regular content |
| Returns | `int` | `0` success, `-1` failure |

**Function calling chain (from SDK documentation, page 49-51):**

1. Call `rkllm_run` with `role = "user"` → model returns tool call JSON, e.g.:
   ```json
   {"name": "get_current_temperature", "arguments": {"location": "San Francisco"}}
   ```
2. Application executes the function.
3. Call `rkllm_run` again with `role = "tool"` and results as JSON array input:
   ```json
   [{"temperature": 26.1, "location": "San Francisco", "unit": "celsius"}]
   ```
4. Model returns final text response.

**Tool result format:** JSON array where each element corresponds to a tool call result.

**Important note regarding Qwen3.5:** The AGENTS.md file documents that `rkllm_set_function_tools()` does NOT cause Qwen3.5-family models to emit tool calls on RK3588 NPU — the FFI call returns success but the model ignores it and returns plain text. The workaround is to inject tool definitions into the system message content using Qwen3's XML format (wrapped in `<tools>...</tools>` tags), with tool calls emitted as function-name XML blocks. This SDK documentation does not mention this limitation; it presents `rkllm_set_function_tools` as a supported feature with Qwen examples.

---

## 10. LoRA Model Loading

**Function:** `rkllm_load_lora(handle, &lora_adapter)`

- Loads a LoRA model alongside the base model.
- Multiple LoRA models can be loaded (one per call).
- Select which LoRA to use during inference via `RKLLMLoraParam.lora_adapter_name` in `RKLLMInferParam`.

Example:
```c
RKLLMLoraAdapter lora_adapter;
memset(&lora_adapter, 0, sizeof(RKLLMLoraAdapter));
lora_adapter.lora_adapter_path = "lora.rkllm";
lora_adapter.lora_adapter_name = "lora_name";
lora_adapter.scale = 1.0;
rkllm_load_lora(llmHandle, &lora_adapter);
```

---

## 11. Prompt Cache

Prompt Cache stores prefill-stage intermediate results to accelerate subsequent inferences with shared prefixes.

### 11.1 Generate Prompt Cache

Set `RKLLMPromptCacheParam.save_prompt_cache = 1` and `prompt_cache_path`, then run inference once. The cache file is generated automatically.

### 11.2 Load Prompt Cache

**Function:** `rkllm_load_prompt_cache(handle, prompt_cache_path)`
- Returns: `0` success, `-1` failure.

### 11.3 Release Prompt Cache

**Function:** `rkllm_release_prompt_cache(handle)`
- Returns: `0` success, `-1` failure.

**Usage pattern:** RKLLM detects input portions matching the prompt cache from the beginning. If input format is `PROMPT_PREFIX + text + PROMPT_POSTFIX`, generate cache for just `PROMPT_PREFIX` and reuse it. Multiple cache files can be managed; explicitly call `rkllm_release_prompt_cache` when switching or done.

---

## 12. KV Cache Management

**Function:** `rkllm_clear_kv_cache(handle, keep_system_prompt, start_pos, end_pos)`

| Parameter | Type | Description |
|-----------|------|-------------|
| `handle` | `LLMHandle` | Model handle |
| `keep_system_prompt` | — | 1 = retain system prompt, 0 = clear all |
| `start_pos` | `int*` | Start position ID (inclusive). Set to `NULL` if unused. |
| `end_pos` | `int*` | End position ID (exclusive). Set to `NULL` if unused. |
| Returns | `int` | `0` success, `-1` failure |

**Notes:**
- Range-based deletion (`[start_pos, end_pos)`) is only supported with the pause inference feature in single-turn mode.
- If a range is provided, `keep_system_prompt` is ignored and only that range is cleared.
- In multi-turn, `n_keep` (in `RKLLMParam`) must be ≥ system prompt length.

---

## 13. Model Inference Pause

RKLLM supports pausing inference in single-turn mode by returning `1` from the result callback. When paused:
- The KV cache is **not** cleared.
- The user can modify input and call `rkllm_run` again to resume.

---

## 14. Multi-Batch Parallel Inference

RKLLM supports simultaneous inference of multiple batches (recommended ≤ 8).

**Configuration:**
- Set `RKLLMExtendParam.n_batch` to the desired number during initialization.
- `RKLLMInput` and `RKLLMResult` in the callback are arrays of size `n_batch`.
- Results for all batches are returned synchronously in the callback.
- A batch is complete when its token ID is negative. Inference stops only when **all** batches finish.
- Check for null pointer on `batch.text` before assignment.

**Example configuration:**
```c
param.extend_param.n_batch = 2;
RKLLMInput rkllm_input[2];
memset(&rkllm_input, 0, sizeof(RKLLMInput) * 2);
// ... fill each input ...
rkllm_run(llmHandle, &rkllm_input[0], &rkllm_infer_params, NULL);
// Note: the SDK example appears to pass &rkllm_input[0] for the array
```

---

## 15. Performance Data Callback

Performance statistics are available via `RKLLMResult.perf` (`RKLLMPerfStat`) in the `LLM_RUN_FINISH` callback state. Fields: `prefill_time_ms`, `prefill_tokens`, `generate_time_ms`, `generate_tokens`, `memory_usage_mb`.

**Runtime log levels (environment variable):**
```bash
export RKLLM_LOG_LEVEL=1   # TTFT, TPS, memory usage only
export RKLLM_LOG_LEVEL=2   # Plus cache length and more details
```

---

## 16. Callbacks

### 16.1 Result Callback (required)

Receives real-time inference results. Called once per token in normal mode.

```c
int callback(RKLLMResult* result, void* userdata, LLMCallState state) {
    if (state == LLM_RUN_NORMAL) {
        printf("%s", result->text);
    } else if (state == LLM_RUN_FINISH) {
        printf("finish\n");
    } else if (state == LLM_RUN_ERROR) {
        printf("run error\n");
    }
    return 0;  // Return 1 to pause inference (single-turn only)
}
```

Returning `1` pauses inference (KV cache preserved).

### 16.2 Tokenizer Callback (optional)

Only effective when the model does not have a built-in tokenizer. Encodes text into token IDs.

```c
int tokenizer_callback(void* userdata, const char* text, int32_t text_len,
                       int32_t* tokens, int32_t n_tokens_max);
```

### 16.3 Embed Callback (optional)

Only effective when the model does not have a built-in embedding layer. Retrieves embedding vectors for tokens.

```c
int embed_callback(void* userdata, int32_t* tokens, uint64_t num_tokens,
                   void* embed, uint64_t len);
```
Buffer size must equal `num_tokens × embedding_dim × sizeof(float32)`.

---

## 17. Cross-Attention Settings

**Function:** `rkllm_set_cross_attn_params(handle, &cross_attn_params)`

Only supported for custom model inference. `RKLLMCrossAttnParam` fields:
- `encoder_k_cache` — encoder output key cache
- `encoder_v_cache` — encoder output value cache
- `encoder_mask` — attention mask for encoder
- `encoder_pos` — positional information of encoder input tokens
- `num_tokens` — number of encoder input tokens

---

## 18. Server Deployment

The SDK includes `rkllm_server_demo` with two implementations:

| Implementation | Location | Description |
|---------------|----------|-------------|
| RKLLM-Server-Flask | `examples/rkllm_server_demo/flask_server.py` | Flask-based server, OpenAI API-compatible HTTP endpoints |
| RKLLM-Server-Gradio | `examples/rkllm_server_demo/gradio_server.py` | Gradio-based web UI + API access |

**Common deployment pattern (one-click scripts):**
```bash
./build_rkllm_server_flask.sh --workshop <path> --model_path <model.rkllm> --platform <RK3588|RK3576|RK3562|RV1126B> [--lora_model_path <path>] [--prompt_cache_path <path>] [--adb_device <serial>]
```

The deployment script automatically syncs the current `librkllmrt.so` to `rkllm_server/lib/librkllmrt.so`. The Python server uses `ctypes` to call the RKLLM Runtime library directly, with structures defined from `rkllm.h`.

**API endpoints:** OpenAI API-compatible (e.g., `POST /v1/chat/completions` with `stream: true`). Supports both standard chat completion and Function Calling.

**Gradio access:** Web interface at `board_IP:8080`. API access via `gradio_client`.

---

## 19. V1.3.1 Changes (Relevant to This Project)

- Added support for LFM2.5-VL and Spark-X2.5 models
- Added multimodal audio input interface and Gemma4 audio inference demo
- Added linear attention cache reuse strategy
- Fixed parsing of UINT32-type EOS token IDs
- Fixed Use-After-Free issue caused by multi-instance initialization failure

---

## 20. Notes for rkllm-shell Development

| Area | Guidance from SDK |
|------|-------------------|
| **Handle lifecycle** | The same `LLMHandle` must be used across init, inference, and destroy. Do not mix handles. |
| **Callback threading** | The callback is invoked synchronously during `rkllm_run`; one token per call in normal mode. |
| **Multi-turn** | Set `keep_history = 1` in `RKLLMInferParam`; ensure `n_keep` ≥ system prompt length. |
| **Thinking mode** | `RKLLMInput.enable_thinking` controls Qwen3 thinking. If `rkllm_set_chat_template` is called, `enable_thinking` is ignored. |
| **Function calling** | `rkllm_set_function_tools` is the official API. For Qwen3.5, see AGENTS.md workaround (embed tools in system prompt as XML). |
| **Tool results** | Pass with `role = "tool"` and JSON array input to `rkllm_run`. |
| **Prompt Cache** | Use for repeated system prefixes to reduce prefill time. Call `rkllm_release_prompt_cache` when done. |
| **KV Cache** | Use `rkllm_clear_kv_cache` between conversations; `keep_system_prompt=1` preserves system context. |
| **Performance** | Monitor via `RKLLMPerfStat` in `LLM_RUN_FINISH` callback or `RKLLM_LOG_LEVEL` env var. |
| **Multi-batch** | `n_batch` ≤ 8 recommended; all batches must complete before inference stops. |
| **Async mode** | `RKLLMParam.is_async` enables asynchronous inference. |
| **CPU affinity** | Use `enabled_cpus_num` / `enabled_cpus_mask` to bind inference to specific cores. |
| **Embed flash** | Set `embed_flash=1` to store vocabulary in flash and save RAM. |

---

## 21. Example Code Patterns (from SDK)

### Minimal initialization and inference:

```c
LLMHandle llmHandle = nullptr;
RKLLMParam param = rkllm_createDefaultParam();
param.model_path = "model.rkllm";
param.max_new_tokens = 256;
param.max_context_len = 512;
param.top_k = 1;
RKLLMCallback rkllm_cb = {};
rkllm_cb.result_callback = callback;
rkllm_init(&llmHandle, &param, &rkllm_cb);

RKLLMInput input;
memset(&input, 0, sizeof(input));
input.input_type = RKLLM_INPUT_PROMPT;
input.role = "user";
input.enable_thinking = false;
input.prompt_input = "Hello";

RKLLMInferParam infer_params;
memset(&infer_params, 0, sizeof(infer_params));
infer_params.mode = RKLLM_INFER_GENERATE;
infer_params.keep_history = 0;

rkllm_run(llmHandle, &input, &infer_params, NULL);
rkllm_destroy(llmHandle);
```

---

*End of reference. Source: Rockchip_RKLLM_SDK_EN_1.3.1.pdf (70 pages, ~107KB extracted text).*
