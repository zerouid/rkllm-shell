// OpenAI-compatible chat client for Lab Bench.
//
// Streams POST {baseUrl}/v1/chat/completions using fetch + ReadableStream
// with AbortSignal. Yields text deltas and reassembles streamed
// tool_calls chunks by `index` so each tool call is rendered once as it
// accumulates.
//
// All requests send `Authorization: Bearer <token>` when a token is
// configured (per AGENTS.md Project Rules).

export interface ChatMessage {
  role: 'system' | 'user' | 'assistant' | 'tool';
  content: string;
  tool_calls?: ChatToolCall[];
  tool_call_id?: string;
  name?: string;
}

export interface ChatToolCall {
  index: number;
  id: string;
  type: 'function';
  function: {
    name: string;
    arguments: string;
  };
}

export interface OpenAIChatRequest {
  model: string;
  messages: ChatMessage[];
  stream?: boolean;
  temperature?: number;
  top_p?: number;
  max_tokens?: number;
}

export interface OpenAIChatResponse {
  id: string;
  object: string;
  created: number;
  model: string;
  choices: Array<{
    index: number;
    message: ChatMessage;
    finish_reason: string | null;
  }>;
}

// A single SSE chunk from OpenAI chat/completions streaming.
export interface ChatChunk {
  id: string;
  object: string;
  created: number;
  model: string;
  system_fingerprint: string | null;
  choices: Array<{
    index: number;
    delta: {
      role?: string;
      content?: string;
      tool_calls?: Array<{
        index: number;
        id?: string;
        type?: string;
        function?: {
          name?: string;
          arguments?: string;
        };
      }>;
    };
    logprobs: null;
    finish_reason: string | null;
  }>;
}

// A reassembled tool call delta for a single index, ready to render.
export interface ToolCallDelta {
  index: number;
  id: string;
  name: string;
  arguments: string;
}

export interface StreamCallbacks {
  onDelta: (text: string) => void;
  onToolCallDelta: (call: ToolCallDelta) => void;
  onDone: () => void;
  onError: (error: Error) => void;
}

export interface StreamOptions {
  baseUrl: string;
  token: string;
  model: string;
  messages: ChatMessage[];
  callbacks: StreamCallbacks;
  signal?: AbortSignal;
}

/**
 * Stream an OpenAI-compatible chat completion.
 *
 * Reassembles streamed `tool_calls` chunks by `index`, merging partial
 * `function.arguments` across chunks. Each completed tool call is emitted
 * via onToolCallDelta as it evolves.
 */
export async function streamChat({
  baseUrl,
  token,
  model,
  messages,
  callbacks,
  signal,
}: StreamOptions): Promise<void> {
  // Same-origin by default (UI and API served by the same service).
  // Prepend baseUrl only when explicitly configured.
  const path = '/v1/chat/completions';
  const url = baseUrl.trim()
    ? `${baseUrl.endsWith('/') ? baseUrl.slice(0, -1) : baseUrl}${path}`
    : path;

  const headers: HeadersInit = {
    'Content-Type': 'application/json',
    Accept: 'text/event-stream',
  };
  if (token) {
    headers['Authorization'] = `Bearer ${token}`;
  }

  let response: Response;
  try {
    response = await fetch(url, {
      method: 'POST',
      headers,
      body: JSON.stringify({
        model,
        messages,
        stream: true,
      }),
      signal,
    });
  } catch (err) {
    callbacks.onError(
      err instanceof Error ? err : new Error(String(err))
    );
    return;
  }

  if (!response.ok) {
    callbacks.onError(
      new Error(`HTTP ${response.status}: ${response.statusText}`)
    );
    return;
  }

  const body = response.body;
  if (!body) {
    callbacks.onError(new Error('Stream response had no body'));
    return;
  }

  const reader = body.getReader();
  const decoder = new TextDecoder();
  let buffer = '';

  // Reassemble tool_calls chunks by index across the stream.
  const toolCallBuffer = new Map<number, ToolCallDelta>();

  try {
    while (true) {
      const { done, value } = await reader.read();
      if (done) break;

      buffer += decoder.decode(value, { stream: true });

      // Split on SSE event boundaries (blank lines).
      let eventStart = 0;
      while (eventStart < buffer.length) {
        const end = buffer.indexOf('\n\n', eventStart);
        if (end === -1) break;

        const block = buffer.slice(eventStart, end);
        eventStart = end + 2;

        if (!block.trim()) continue;

        // Parse SSE fields.
        let data = '';
        const lines = block.replace(/\r\n/g, '\n').replace(/\r/g, '\n').split('\n');
        for (const line of lines) {
          if (line.startsWith(':')) continue; // comment
          if (line.startsWith('data:')) {
            const value = line.slice(5).trimStart();
            data = data ? `${data}\n${value}` : value;
          }
        }

        if (data === '[DONE]') {
          callbacks.onDone();
          return;
        }

        try {
          const payload = data ? JSON.parse(data) : null as ChatChunk | null;
          if (!payload) continue;

          for (const choice of payload.choices ?? []) {
            const delta = choice.delta ?? {};

            // Text delta.
            if (typeof delta.content === 'string' && delta.content) {
              callbacks.onDelta(delta.content);
            }

            // Tool call deltas — reassemble by index.
            const toolCalls = Array.isArray(delta.tool_calls)
              ? delta.tool_calls
              : [];

            for (const tc of toolCalls) {
              const index = typeof tc.index === 'number' ? tc.index : 0;
              const existing = toolCallBuffer.get(index);

              const merged: ToolCallDelta = {
                index,
                id: tc.id ?? existing?.id ?? `call_${index}`,
                name: tc.function?.name ?? existing?.name ?? `tool_${index}`,
                arguments:
                  (existing?.arguments ?? '') +
                  (typeof tc.function?.arguments === 'string'
                    ? tc.function.arguments
                    : ''),
              };

              toolCallBuffer.set(index, merged);
              callbacks.onToolCallDelta(merged);
            }
          }
        } catch {
          // Malformed individual event — skip and continue streaming.
        }
      }

      buffer = buffer.slice(eventStart);
    }

    // Connection closed without an explicit [DONE] marker.
    callbacks.onDone();
  } catch (err) {
    if (err instanceof DOMException && err.name === 'AbortError') {
      // Stream was aborted by the user (stop button). Not an error.
      return;
    }
    callbacks.onError(
      err instanceof Error ? err : new Error(String(err))
    );
  }
}
