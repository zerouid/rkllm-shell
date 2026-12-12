import type { Message, ToolCall } from '../types';
import { parseSSEEvents } from './sse';

export interface StreamCallbacks {
  /** Called with each content delta to append to the active assistant message. */
  onDelta: (text: string) => void;
  /** Called when a reassembled tool call chunk arrives for a given index. */
  onToolCallDelta: (call: StreamToolCallDelta) => void;
  /** Called when the stream reaches its end (done event or closed connection). */
  onDone: () => void;
  /** Called on network / parse / HTTP errors. */
  onError: (error: Error) => void;
}

export interface StreamToolCallDelta {
  /** Index of the tool call within the chunk (used for reassembly). */
  index: number;
  /** Tool call id (present on the first chunk for a given index). */
  id?: string;
  /** Tool name (present on the first chunk for a given index). */
  name?: string;
  /** Accumulated JSON arguments string (appended across chunks). */
  arguments: string;
}

export interface StreamOptions {
  baseUrl: string;
  token: string;
  model: string;
  messages: Message[];
  callbacks: StreamCallbacks;
  signal?: AbortSignal;
}

/**
 * OpenAI-compatible SSE/stream chat client.
 *
 * POSTs to <baseUrl>/v1/chat/completions with `stream: true` and a Bearer
 * token (when configured). Streams ReadableStream chunks as SSE events and
 * reassembles streamed `tool_calls` chunks by `index`.
 *
 * Expected server SSE format (OpenAI chat.completion.chunk):
 *
 *   data: {"id": "...", "object": "chat.completion.chunk", "choices": [
 *     {"index": 0, "delta": {"content": "Hello wo"}}
 *   ]}
 *
 *   data: {"id": "...", "object": "chat.completion.chunk", "choices": [
 *     {"index": 0, "delta": {"tool_calls": [
 *       {"index": 0, "id": "call_1", "function": {"name": "edit_file", "arguments": "{\"pa"}}
 *     ]}}
 *   ]}
 *
 *   data: [DONE]
 */
export async function streamChat({
  baseUrl,
  token,
  model,
  messages,
  callbacks,
  signal,
}: StreamOptions): Promise<void> {
  const url = baseUrl.endsWith('/')
    ? `${baseUrl.slice(0, -1)}/v1/chat/completions`
    : `${baseUrl}/v1/chat/completions`;

  const headers: Record<string, string> = {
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
  const toolCallBuffer = new Map<number, StreamToolCallDelta>();

  try {
    while (true) {
      const { done, value } = await reader.read();
      if (done) break;

      buffer += decoder.decode(value, { stream: true });
      const { events, remaining } = parseSSEEvents(buffer);
      buffer = remaining;

      for (const evt of events) {
        // OpenAI streams end with a [DONE] marker.
        if (evt.data === '[DONE]') {
          callbacks.onDone();
          return;
        }

        try {
          const payload = evt.data ? JSON.parse(evt.data) : {};
          const choices = Array.isArray(payload.choices) ? payload.choices : [];

          for (const choice of choices) {
            const delta = choice.delta ?? {};

            // Content delta.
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

              const merged: StreamToolCallDelta = {
                index,
                arguments: (existing?.arguments ?? '') +
                  (typeof tc.function?.arguments === 'string'
                    ? tc.function.arguments
                    : ''),
                id: tc.id ?? existing?.id,
                name: tc.function?.name ?? existing?.name,
              };

              toolCallBuffer.set(index, merged);
              callbacks.onToolCallDelta(merged);
            }
          }
        } catch {
          // Malformed individual event — skip and continue streaming.
        }
      }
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

/**
 * Convert a reassembled stream tool call delta into a Message-shaped ToolCall
 * so it can be stored in the conversation and rendered by MessageBubble's
 * collapsible cards.
 */
export function streamToolCallDeltaToToolCall(
  call: StreamToolCallDelta
): ToolCall {
  return {
    id: call.id ?? `call_${call.index}`,
    name: call.name ?? `tool_${call.index}`,
    arguments: call.arguments,
  };
}
