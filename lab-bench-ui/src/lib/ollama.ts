/**
 * Ollama API client for model management.
 *
 * All requests send `Authorization: Bearer <token>` when a token is
 * configured in localStorage.
 *
 * Endpoints:
 *   GET  {baseUrl}/api/tags          - list available models
 *   POST {baseUrl}/api/show          - model details
 *   POST {baseUrl}/api/pull          - pull model (streaming NDJSON progress)
 *   DELETE {baseUrl}/api/delete      - delete a model
 */

export interface OllamaModel {
  name: string;
  modified_at: string;
  size: number;
  digest: string;
  details?: {
    format: string;
    family: string;
    families: string[];
    parameter_size: string;
    quantization_level: string;
  };
}

export interface OllamaTagsResponse {
  models: OllamaModel[];
}

export interface OllamaShowRequest {
  name: string;
}

export interface OllamaShowResponse {
  name: string;
  model: string;
  modified_at: string;
  size: number;
  digest: string;
  details?: Record<string, unknown>;
  parameters?: string;
  template?: string;
  system?: string;
}

export interface OllamaPullRequest {
  name: string;
  stream?: boolean;
}

export interface OllamaPullProgress {
  status: string;
  digest?: string;
  total: number;
  completed: number;
  percent?: number;
}

export interface OllamaDeleteRequest {
  name: string;
}

interface OllamaClientOptions {
  baseUrl: string;
  token: string;
}

function baseUrlFor(options: OllamaClientOptions): string {
  return options.baseUrl.endsWith('/')
    ? options.baseUrl.slice(0, -1)
    : options.baseUrl;
}

function authHeaders(options: OllamaClientOptions): HeadersInit {
  const headers: HeadersInit = {
    'Content-Type': 'application/json',
  };
  if (options.token) {
    headers['Authorization'] = `Bearer ${options.token}`;
  }
  return headers;
}

/** List available models via GET /api/tags. */
export async function ollamaListModels(
  options: OllamaClientOptions
): Promise<OllamaModel[]> {
  const url = `${baseUrlFor(options)}/api/tags`;
  const response = await fetch(url, {
    method: 'GET',
    headers: authHeaders(options),
  });
  if (!response.ok) {
    throw new Error(`HTTP ${response.status}: ${response.statusText}`);
  }
  const data: OllamaTagsResponse = await response.json();
  return data.models ?? [];
}

/** Get model details via POST /api/show. */
export async function ollamaShowModel(
  options: OllamaClientOptions,
  name: string
): Promise<OllamaShowResponse> {
  const url = `${baseUrlFor(options)}/api/show`;
  const response = await fetch(url, {
    method: 'POST',
    headers: authHeaders(options),
    body: JSON.stringify({ name }),
  });
  if (!response.ok) {
    throw new Error(`HTTP ${response.status}: ${response.statusText}`);
  }
  return (await response.json()) as OllamaShowResponse;
}

/**
 * Pull a model via POST /api/pull (streaming NDJSON progress).
 *
 * `onProgress` is called with each NDJSON progress line parsed as
 * OllamaPullProgress. Returns when the stream completes.
 */
export async function ollamaPullModel(
  options: OllamaClientOptions,
  name: string,
  onProgress: (progress: OllamaPullProgress) => void
): Promise<void> {
  const url = `${baseUrlFor(options)}/api/pull`;
  const response = await fetch(url, {
    method: 'POST',
    headers: authHeaders(options),
    body: JSON.stringify({ name, stream: true }),
  });
  if (!response.ok) {
    throw new Error(`HTTP ${response.status}: ${response.statusText}`);
  }

  const body = response.body;
  if (!body) {
    throw new Error('Pull response had no body');
  }

  const reader = body.getReader();
  const decoder = new TextDecoder();
  let buffer = '';

  try {
    while (true) {
      const { done, value } = await reader.read();
      if (done) break;

      buffer += decoder.decode(value, { stream: true });
      const lines = buffer.split('\n');
      buffer = lines.pop() ?? ''; // keep incomplete line in buffer

      for (const line of lines) {
        const trimmed = line.trim();
        if (!trimmed) continue;
        try {
          const progress = JSON.parse(trimmed) as OllamaPullProgress;
          onProgress(progress);
        } catch {
          // Malformed NDJSON line — skip and continue.
        }
      }
    }
  } catch (err) {
    if (err instanceof DOMException && err.name === 'AbortError') {
      return;
    }
    throw err;
  }
}

/** Delete a model via DELETE /api/delete. */
export async function ollamaDeleteModel(
  options: OllamaClientOptions,
  name: string
): Promise<void> {
  const url = `${baseUrlFor(options)}/api/delete`;
  const response = await fetch(url, {
    method: 'DELETE',
    headers: authHeaders(options),
    body: JSON.stringify({ name }),
  });
  if (!response.ok) {
    throw new Error(`HTTP ${response.status}: ${response.statusText}`);
  }
}
