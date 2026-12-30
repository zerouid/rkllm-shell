# RKLLM v2.0 Upgrade Design Doc

**Date:** 2026-12-27  
**Branch:** `feature/rkllm-v2-full-upgrade`  
**Status:** Approved — implementation in progress

## 1. Intent and why

Upgrade rkllm-shell to track the Rockchip RKLLM runtime **release-v2.0.0** (`rkllm.h` + C++ reference server) and adopt the reference server's capabilities that the shell currently lacks: KV cache control, checkpoints, position IDs, CPU core ordering, per-model sessions, structured JSON output, performance stats, realtime WebSocket input streaming, System One, multimodal (RKNN vision/audio) encoders, prompt-cache files, and a Prometheus `/metrics` endpoint.

The shell keeps its **multi-model-per-process** architecture (a strength over the demo's single-model-per-process) but aligns its inference engine, API surface, and observability with v2.0.

## 2. Goals / non-goals / anti-goals

### Goals
- Sync `rkllm-api-sys/vendor/include/rkllm.h` to v2.0.0 and add all new FFI bindings.
- Expose v2.0 inference controls: `position_ids`, `enabled_cpus_order`, `ignore_eos_token`, `is_async`, `save_checkpoint`, `RKLLMPerfStat`.
- Add KV cache clear/size, checkpoint prefix reuse, per-model sessions, structured JSON output (with retry), and performance stats in chat responses.
- Add realtime WebSocket `/v1/realtime` (input streaming, prefill, cancel).
- Add System One endpoints (`/v1/systemone*`) with PointerHead + temperature calibration.
- Add multimodal image/audio input via RKNN encoders.
- Add prompt-cache file load/release.
- Add Prometheus `/metrics`.
- Keep all existing OpenAI + Ollama endpoints working; no regressions.

### Non-goals
- Single-model-per-process architecture (shell keeps multi-model).
- Replacing axum with the C++ httplib server (shell stays Rust/axum).
- Model quantization/export tooling (that's `rkllm-toolkit`, out of scope).

### Anti-goals
- Do not break existing `/v1/chat/completions` or `/api/*` clients.
- Do not add SSR, backend dependencies, or Node-only APIs (per project rules).
- Do not ship without tests for each new capability.

## 3. Constraints
- Rust edition 2024, rust-version 1.85; `unsafe_code = warn`.
- All FFI calls wrapped in `spawn_blocking`; raw handles moved as `usize`.
- `Authorization: Bearer <token>` on all requests when token configured.
- Static SPA frontend (Vite/React/TS/Tailwind) untouched by this Rust work.
- Multi-model concurrency: each loaded model has its own RKLLM handle; inference serialized per model via NPU mutex.

## 4. Approaches considered
- **A (FFI-only):** rejected — too little value, leaves most v2.0 features out.
- **B (full rewrite to single-model):** rejected — abandons the shell's multi-model advantage.
- **C (incremental, multi-model, everything included):** **selected.** Adopts all v2.0 capabilities while keeping per-model handles and sessions.

## 5. Architecture decisions (the "how")

### 5.1 FFI layer (`rkllm-api-sys`)
- Replace vendor header with v2.0 `rkllm.h`.
- Add bindings: `rkllm_run_async`, `rkllm_abort`, `rkllm_is_running`, `rkllm_clear_kv_cache`, `rkllm_get_kv_cache_size`.
- Add struct fields: `RKLLMInput.position_ids`/`n_position_ids`, `RKLLMExtendParam.enabled_cpus_order[8]`, `RKLLMParam.ignore_eos_token`/`is_async`, `RKLLMInferParam.save_checkpoint`, `RKLLMPerfStat` by value, `RKLLMCheckpointParam`.
- Keep `rkllm_set_chat_template()` NOT called (per existing AGENTS.md guidance).

### 5.2 Per-model runtime (`rkllm_runtime.rs`)
- `RkllmModel` gains: `kv_cache_clear()`, `kv_cache_size()`, `abort()`, `is_running()`, `set_checkpoint()`, `load_prompt_cache(path)`, `release_prompt_cache()`.
- `RkllmRuntime` gains per-model `NpuDomainAllocator` stays; add per-model `BoundedInferenceQueue` (1 active + queue) and `SessionManager` (n_session slots).
- `run_inference_with_params` accepts `position_ids`, `checkpoint`, `sampling_params`, `max_new_tokens`; returns `RKLLMPerfStat` alongside tokens.
- `Drop` calls `rkllm_destroy`; also `rkllm_release_prompt_cache` if a prompt cache file was loaded.

### 5.3 Sessions (`server/session_manager.rs` new module)
- Per-model `SessionManager` with `n_session` slots (1–16).
- Resolve `session_id` / `id_slot` / `X-Session-Id` (priority: id_slot > session_id > header).
- `session_mode`: auto (append single user turn), append, replace.
- `GET /slots`, `POST /slots/{id}/reset`, `/kvcache/clear`, `/interrupt`; save/load/pause/resume return 501.
- Sessions keyed per loaded model key.

### 5.4 Chat templates & tool calling
- Template resolution: auto/chatml/gemma4/runtime by model path (mirror v2.0 `prompt.cpp`).
- Tools injected into system prompt via `<tools>` XML + `<tool_call>`/`</tool_call>` blocks (existing workaround, kept and hardened).
- `rkllm_set_function_tools()` used only when template == `runtime`.
- Tool-call parsing from model output; `tool_choice` auto/none/required/function; `parallel_tool_calls`.

### 5.5 Structured JSON output
- `response_format: {type: json_schema, json_schema: {...}}` and `json_schema` shorthand.
- Schema validation after generation; one regeneration retry.
- Returns 422 `invalid_model_output` on persistent failure.

### 5.6 Realtime WebSocket (`/v1/realtime`)
- One active realtime session at a time (per model / globally, lock via NPU mutex).
- Events: `session.created`/`.updated`, `input_text.append`/`.replace`/`.delete`, `conversation.item.create`/`.delete`, `response.create`/`.cancel`, `session.close`.
- Prompt-cache prefill per append; deferred final prefill on `response_create` chain.
- Cancel via `response.cancel` → `rkllm_abort`.
- `stream: false` omits deltas, returns full text + done.

### 5.7 System One (`/v1/systemone*`)
- `POST /v1/systemone` and `/v1/systemone/auto`: state + questions (choice/score/noul).
- `GET /v1/systemone/auto/ping`; `POST /v1/systemone/encode` (tokenize/decode debug).
- `debug: true` returns `trace` (token counts, raw/scaled logits).
- Assets: `--pointer-head`, `--pointer-meta`, `--temperature`, `--tokenizer-dir`; `--systemone-preload`.
- 409 if a realtime session owns the runtime.

### 5.8 Multimodal (images + audio via RKNN)
- `MultimodalEncoder` wraps RKNN vision/audio (existing `StubVisionEncoder` → real RKNN backend).
- Content parts: `image_url` (base64 data URI or board path), `input_audio` (WAV base64 or path).
- Qwen3-ASR: fixed transcription prompt, one audio per request, no tools/system/sessions/thinking.
- Gemma4: image/audio tags configurable via `--img-*`/`--audio-*`.

### 5.9 Prompt cache file
- `--prompt-cache FILE` → `rkllm_load_prompt_cache` at init; `rkllm_release_prompt_cache` on shutdown.
- `file_prefix_ready` armed once per independent request (per v2.0 `runtime.cpp`).

### 5.10 Metrics (`/metrics`)
- Prometheus text format: requests total/failed, chat/tool/structured/realtime counters, prompt/generated tokens, inference active/queue depth/rejected/wait seconds, KV cache positions, realtime active gauge.

### 5.11 API surface
- Existing `/health`, `/v1/health`, `/props`, `/v1/models`, `/v1/chat/completions`, Ollama `/api/*` — extended with new fields (kv_cache_size, checkpoint, capabilities flags).
- New: `GET /metrics`, `GET/POST /slots/*`, `POST /v1/systemone*`, `WS /v1/realtime`.

## 6. Implementation stages

| Stage | Focus |
|-------|-------|
| 0 | FFI header sync + new bindings |
| 1 | Core inference: KV cache, checkpoint, position IDs, CPU order, perf stats |
| 2 | Per-model sessions (`/slots/*`) |
| 3 | Structured JSON output (`response_format`) |
| 4 | Tool calling improvements (`tool_choice`, `parallel_tool_calls`) |
| 5 | Realtime WebSocket (`/v1/realtime`) |
| 6 | System One (`/v1/systemone*`) |
| 7 | Multimodal RKNN vision/audio encoders |
| 8 | Prompt cache file (`--prompt-cache`) |
| 9 | Prometheus metrics (`/metrics`) |
| 10 | API surface alignment + `/props` enhancement |

## 7. What's left to the builder
- Exact RKNN encoder crate choice and FFI bindings for vision/audio.
- Session slot count default and per-model vs global queue sizing.
- Whether `/slots` save/load/pause/resume ever graduate from 501.
- Test model files (mock `.rkllm`) for integration testing.
- CI clippy/pedantic enforcement threshold.
