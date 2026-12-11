# Agent Instructions for rkllm-shell

## Git Workflow Requirements

### Branch Strategy
- **Always create a new branch** for each specific feature or bugfix
- Branch naming convention: `feature/<description>` or `fix/<description>` or `chore/<description>`
- Do NOT commit directly to `main` or `docs/user-guide` unless it's a direct continuation of planned work on that branch
- Example: `git checkout -b fix/qwen-chat-template`

### Commit Requirements
- **Every commit must be detailed and descriptive**
- Commit message format:
  ```
  <type>: <short summary>

  <detailed description of what was changed and why>

  Files changed:
  - file1.rs: description
  - file2.rs: description
  ```
- Types: `feat`, `fix`, `chore`, `docs`, `refactor`, `test`, `style`
- Include the reasoning behind changes, not just what changed
- Reference any related issues or feedback

### Example Commit Message
```
fix: resolve Qwen chat template override and quit command server shutdown

- Remove rkllm_set_chat_template() call that disabled Qwen's native ChatML
  template handling (including enable_thinking)
- Use ChatML format (\u{3000}{role}\u{3001}) for Qwen models instead of
  generic <|System|>/<|User|>/<|Assistant|> markers
- Fix quit command to keep server running in background after shell exits
  by forgetting the JoinHandle (std::mem::forget) to prevent tokio from
  aborting the server task
- Stop command still gracefully shuts down the server

Files changed:
- rkllm-shell/src/rkllm_runtime.rs: Removed rkllm_set_chat_template() call
- rkllm-shell/src/server/apis/chat.rs: Added ChatML formatting for Qwen
- rkllm-shell/src/server/apis/generate.rs: Added ChatML formatting for Qwen
- rkllm-shell/src/args.rs: Detach server handle on quit
- rkllm-shell/src/commands/mod.rs: Quit doesn't initiate shutdown
```

### PR Process
1. Create feature/fix branch from `main`
2. Implement changes with detailed commits
3. Push branch to origin
4. Open a Pull Request against `main`
5. Do not merge directly to `main` without review
## External Resources Reference

When making code changes that reference external resources, document them here so future agents understand the dependencies and integration points.

| Resource | Location | Used By | Purpose |
|----------|----------|---------|---------|
| Rockchip RKLLM Runtime | `rkllm-api-sys/vendor/include/rkllm.h` | `rkllm-shell/src/server/rkllm_runtime.rs` | FFI bindings for `rkllm_init`, `rkllm_run`, `rkllm_destroy`, `rkllm_set_function_tools`, `RKLLMInput`, `RKLLMInferParam`, `RKLLMSamplingParam`, `RKLLMResult`, `RKLLMCallback` |
| Rockchip rknn-llm reference server | https://github.com/airockchip/rknn-llm/blob/main/examples/rkllm_server_demo/rkllm_server/gradio_server.py | Design reference | Reference implementation for RKLLM server integration (chat template, sampling params, CPU affinity, callback pattern) |
| Hugging Face Hub | `hf-hub` crate | `rkllm-shell/src/server/apis/models.rs` | Model download via `hf_hub::api::sync::Api` |
| Qwen3.5 Chat Template | https://huggingface.co/Qwen/Qwen3.5-4B/blob/main/chat_template.jinja | `rkllm-shell/src/server/apis/chat.rs` | Reference for Qwen ChatML format (`lang{role}\n{content}lang\n`), tool calling XML format (`<function=name>\n
## Why rkllm_set_function_tools() Does NOT Work for Qwen3.5

The rkllm_set_function_tools() FFI call (from rkllm-api-sys) does NOT cause Qwen3.5-family models to emit tool calls. Testing on RK3588 NPU confirmed:

- The FFI call returns success ("Function tools set successfully")
- But the model ignores it and returns plain text instead of tool call output
- The model emits raw text rather than tool call XML blocks

**Root cause:** Qwen3.5 uses a built-in ChatML template that reads tool definitions from the system message content, not from the FFI-set function tools. The rknn-llm reference server (examples/rkllm_server_demo) confirms this: it embeds tools directly in the system prompt using Qwen3's XML format, NOT via rkllm_set_function_tools().

**Solution:** Inject tool definitions into the system message content using Qwen3's expected format:
- System prompt wrapped in <tools>...</tools> tags
- Tool calls emitted as function-name XML blocks

## External Resources Reference (Additional)

| Resource | Location | Used By | Purpose |
|----------|----------|---------|---------|
| Rockchip RKLLM SDK Documentation | https://github.com/airockchip/rknn-llm/blob/main/doc/Rockchip_RKLLM_SDK_EN_1.3.1.pdf | All | Official Rockchip RKLLM SDK documentation (PDF, 4MB) |
| Rockchip rknn-llm reference server | https://github.com/airockchip/rknn-llm/tree/main/examples/rkllm_server_demo | Design reference | Reference implementation for RKLLM server integration (chat template, sampling params, CPU affinity, callback pattern) |
| rknn-llm Server Demo README | https://github.com/airockchip/rknn-llm/blob/main/examples/rkllm_server_demo/README.md | `rkllm-shell/src/server/apis/chat.rs` | Function calling (tool use) guide, Qwen3 XML format specification, tool response format |
| Qwen3-VL-8B model config | /home/vanko/models/Qwen3-VL-8B-Instruct_RK3588_w8a8.rkllm.json | Model loading | Sidecar config: model_family=qwen3, tool_calling_format=qwen3_xml |
| Qwen3.5-9B model config | /home/vanko/models/qwen3.5-9b-stock-w8a8-g512-rk3588-ctx8192.rkllm.json | Model loading | Sidecar config: model_family=qwen3, tool_calling_format=qwen3_xml |
| Qwen2.5-7B model config | /home/vanko/models/Qwen2.5-7B-Coder-Instruct-rkllm/Qwen2.5-Coder-7B-Instruct.rkllm.json | Model loading | Sidecar config: model_family=qwen2, tool_calling_format=qwen2_xml (tool calling not supported in this export) |

# Project Rules
- Build a 100% static Single Page Application (SPA) with Vite, React, TypeScript, and Tailwind CSS.
- Do not add SSR, backend dependencies, or Node-only APIs.
- Store Base URL, optional Bearer Token, active model, and chat sessions in `localStorage`.
- Send `Authorization: Bearer <token>` on all requests when a token is configured.
- **Chat & Tool Calls (OpenAI API)**: Use `POST {baseUrl}/v1/chat/completions` with `stream: true`. Reassemble streamed `tool_calls` chunks by `index` and render tool name, JSON arguments, and results in collapsible accordion cards.
- **Model Management (Ollama API)**: Use `GET {baseUrl}/api/tags` to list models, `POST {baseUrl}/api/show` for details, `POST {baseUrl}/api/pull` (streaming NDJSON progress), and `DELETE {baseUrl}/api/delete`.
- Follow all visual tokens, typography, and layout rules defined in `DESIGN.md`.

