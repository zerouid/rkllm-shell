# Bug Report: Models in Subdirectories Fail to Load

**Status:** Open  
**Severity:** High  
**Component:** Backend API (`/api/tags`, model loading) + Frontend UI (model selection)  
**Related files:** See "Files involved" below.

---

## 1. Symptom

When a user selects a model that lives in a subdirectory of the models folder (e.g., `~/models/DeepSeek-R1/DeepSeek-R1-Distill-Qwen-1.5B_W4A16_RK3588.rkllm` or `~/models/NextCoder/...`), the model is listed in the UI but fails to load when selected. The chat/generate endpoints return an error because the backend cannot resolve the model name to an actual filesystem path.

## 2. Root Cause

There are **three interacting bugs**, all in how model names/paths flow from `/api/tags` through to model loading:

### Bug A: `/api/tags` strips subdirectory paths (backend)

**File:** `rkllm-shell/src/server/apis/models.rs`, lines 221-290 (`list_local_models`)

The handler recursively collects all `.rkllm` files but extracts only the **basename** (filename without directory) at lines 251-255:

```rust
let file_name = path
    .file_name()
    .and_then(|n| n.to_str())
    .unwrap_or("unknown")
    .to_string();
```

It then uses that basename for both `name` and `model` fields (lines 270-271):

```rust
models.push(ListModelResponse {
    name: file_name.clone(),
    model: file_name.clone(),
    ...
});
```

**Effect:** For a model at `models/DeepSeek-R1/DeepSeek-R1-Distill-Qwen-1.5B.rkllm`, the API returns `name: "DeepSeek-R1-Distill-Qwen-1.5B.rkllm"` and `model: "DeepSeek-R1-Distill-Qwen-1.5B.rkllm"` — the `DeepSeek-R1/` subdirectory prefix is lost. The frontend has no way to know the file is in a subdirectory.

### Bug B: `get_model_path()` can't match subdirectory models (backend)

**File:** `rkllm-shell/src/server/rkllm_runtime.rs`, lines 717-761 (`get_model_path`)

When a chat/generate request arrives, `get_request_model()` calls `get_model_path()` to resolve the model name to a filesystem path. Step 3 of `get_model_path()` searches subdirectories but has a **type mismatch**:

```rust
// rkllm_runtime.rs lines 746-751
let file_stem = rkllm
    .file_stem()
    .and_then(|s| s.to_str())
    .unwrap_or("")
    .to_lowercase();
if file_stem.contains(&model.to_lowercase()) {
```

- `file_stem` = filename **without** `.rkllm` extension (e.g., `"deepseek-r1-distill-qwen-1.5b_w4a16_rk3588"`)
- `model` = the basename **with** `.rkllm` extension (e.g., `"deepseek-r1-distill-qwen-1.5b_w4a16_rk3588.rkllm"`)

`"deepseek-r1-distill-qwen-1.5b_w4a16_rk3588".contains("deepseek-r1-distill-qwen-1.5b_w4a16_rk3588.rkllm")` is **always `false`** because the stem is shorter than the model name (missing `.rkllm`). The `contains()` check fails, execution falls through to step 4, which returns `base.join(model)` — a path like `models/DeepSeek-R1-Distill-Qwen-1.5B.rkllm` that does not exist (the file is in a subdirectory). `rkllm_init()` then fails with file-not-found.

Additionally, step 3 only searches **one level deep** (`read_dir(base)` then checks immediate child directories). Nested subdirectories (e.g., `models/NextCoder/some_folder/model.rkllm`) are never found.

### Bug C: `find_model_file()` has the same mismatch (backend)

**File:** `rkllm-shell/src/server/apis/models.rs`, lines 75-111 (`find_model_file`)

Used by `/api/show` (line 358) and `/api/delete` (line 153). Same bug at lines 99-104:

```rust
let file_stem = path.file_stem()...to_lowercase();
if file_stem.contains(&model_name.to_lowercase()) {
```

`model_name` includes `.rkllm`, `file_stem` does not. Match always fails for subdirectory models.

### Bug D: `list_running_models()` splits on hyphens (backend, minor)

**File:** `rkllm-shell/src/server/rkllm_runtime.rs`, lines 467-474

```rust
models
    .keys()
    .filter_map(|k| k.split('-').next().map(str::to_string))
    .collect()
```

For a model like `DeepSeek-R1-Distill-Qwen-1.5B.rkllm`, this returns just `"DeepSeek"` instead of the full model name. This affects `/api/ps` display.

---

## 3. How the Bug Manifests End-to-End

1. User places `.rkllm` files in `models/DeepSeek-R1/` and `models/NextCoder/` subdirectories.
2. Frontend calls `GET /api/tags` → receives basenames only (e.g., `DeepSeek-R1-Distill-Qwen-1.5B.rkllm`), no subdirectory info.
3. User selects the model from the dropdown → `modelId` = `"DeepSeek-R1-Distill-Qwen-1.5B.rkllm"`.
4. Frontend sends `POST /v1/chat/completions` with `model: "DeepSeek-R1-Distill-Qwen-1.5B.rkllm"`.
5. Backend calls `get_model_path("DeepSeek-R1-Distill-Qwen-1.5B.rkllm")`:
   - Step 1: `models/DeepSeek-R1-Distill-Qwen-1.5B.rkllm` → not a file (it's in a subdirectory)
   - Step 2: not a directory
   - Step 3: finds `models/DeepSeek-R1/DeepSeek-R1-Distill-Qwen-1.5B.rkllm`, but `file_stem.contains("...rkllm")` is false → no match
   - Step 4: returns `models/DeepSeek-R1-Distill-Qwen-1.5B.rkllm` (doesn't exist)
6. `rkllm_init()` fails → model not loaded → error returned to user.

---

## 4. Proposed Fix

### Fix 1 (Primary): Return relative paths from `/api/tags`

**File:** `rkllm-shell/src/server/apis/models.rs`, `list_local_models()` (lines 221-290)

Compute the relative path from `models_dir` to each `.rkllm` file and use it as the `model` field. Keep `name` as the basename for display purposes.

```rust
// New: compute relative path from models_dir
let relative_path = path
    .strip_prefix(&models_dir)
    .ok()
    .and_then(|p| p.to_str())
    .unwrap_or(&file_name)
    .to_string();

models.push(ListModelResponse {
    name: file_name.clone(),           // basename for display
    model: relative_path,              // relative path for API calls (e.g., "DeepSeek-R1/file.rkllm")
    ...
});
```

For top-level models, `relative_path` == `file_name` (no change in behavior). For subdirectory models, `model` now includes the subdirectory prefix (e.g., `"DeepSeek-R1/DeepSeek-R1-Distill-Qwen-1.5B.rkllm"`).

### Fix 2: Frontend uses `model` field for API calls

**Files:** 
- `lab-bench-ui/src/components/Header.tsx` — use `m.model` as the `<option>` value (instead of `m.name`), keep `m.name` for display
- `lab-bench-ui/src/components/ModelManagerModal.tsx` — use `m.model` for `onModelSelected`, `handleShow`, `handleDelete`, `handlePull`

This ensures the relative path (with subdirectory prefix) is sent as the `model` parameter in chat/generate/show/delete requests.

### Fix 3 (Defense in depth): Fix `get_model_path()` matching and recursion

**File:** `rkllm-shell/src/server/rkllm_runtime.rs`, `get_model_path()` (lines 717-761)

1. Fix the `contains()` mismatch: compare `file_name()` (with `.rkllm` extension) against `model` (with `.rkllm` extension), OR compare `file_stem()` against `model` with `.rkllm` stripped.
2. Make the subdirectory search recursive (walk all nested directories, not just immediate children).

This provides a fallback if a model name is sent without the full relative path.

### Fix 4 (Defense in depth): Fix `find_model_file()` matching

**File:** `rkllm-shell/src/server/apis/models.rs`, `find_model_file()` (lines 75-111)

Same fix as Fix 3: compare `file_name()` (with extension) against `model_name` (with extension).

### Fix 5 (Minor): Fix `list_running_models()` hyphen split

**File:** `rkllm-shell/src/server/rkllm_runtime.rs`, lines 467-474

Return the full model key (or the full model name portion) instead of splitting on the first hyphen.

---

## 5. Files Involved

| File | Role | Lines |
|------|------|-------|
| `rkllm-shell/src/server/apis/models.rs` | `/api/tags`, `/api/show`, `/api/delete` handlers; `list_local_models`, `find_model_file` | 75-111, 221-290, 357-358, 152-153 |
| `rkllm-shell/src/server/rkllm_runtime.rs` | `get_model_path`, `list_running_models`, `get_request_model` | 467-474, 717-761 |
| `rkllm-shell/src/server/mod.rs` | Route registration (`/api/tags`, `/v1/models`) | 255, 264 |
| `lab-bench-ui/src/lib/ollamaClient.ts` | Frontend API client (`listModels`, `showModel`, `deleteModel`) | 88-101, 103-118, 186-200 |
| `lab-bench-ui/src/components/Header.tsx` | Model dropdown (uses `m.name` as value) | 60-72 |
| `lab-bench-ui/src/components/ModelManagerModal.tsx` | Model manager modal (uses `m.name` for all actions) | 174-242 |
| `lab-bench-ui/src/App.tsx` | Wires `onModelSelected` → `settings.modelId` | 482-485 |

---

## 6. Testing Plan

1. Place `.rkllm` files in `models/DeepSeek-R1/` and `models/NextCoder/` subdirectories.
2. Start the server, call `GET /api/tags`, verify `model` field contains relative paths (e.g., `"DeepSeek-R1/file.rkllm"`).
3. Select a subdirectory model in the UI, start a chat, verify the model loads and responds.
4. Verify `/api/show` and `/api/delete` work for subdirectory models.
5. Verify top-level models (no subdirectory) still work (backward compatibility).
6. Verify `/api/ps` displays correct model names.

---

## 7. References

- AGENTS.md Project Rules: "Build a 100% static Single Page Application (SPA) with Vite, React, TypeScript, and Tailwind CSS."
- RKLLM SDK reference: `docs/rkllm-sdk-reference.md` (extracted from Rockchip_RKLLM_SDK_EN_1.3.1.pdf)