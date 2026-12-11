import type { Message, ToolCall } from '../types';
import { parseSSEEvents } from './sse';

export interface StreamCallbacks {
  /** Called with each content delta to append to the active assistant message. */
  onDelta: (text: string) => void;
  /** Called when an intermediate tool call / status event arrives. */
  onToolCall: (call: StreamToolCall) => void;
  /** Called when a status event arrives (e.g. "thinking", "calling tool"). */
  onStatus: (status: string) => void;
  /** Called when the stream reaches its end (done event or closed connection). */
  onDone: () => void;
  /** Called on network / parse / HTTP errors. */
  onError: (error: Error) => void;
}

export interface StreamToolCall {
  id: string;
  name: string;
  arguments: string;
  reasoning?: string;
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
 * SSE/stream chat client.
 *
 * POSTs to <baseUrl>/api/chat with a Bearer token from localStorage and streams
 * ReadableStream chunks as SSE events. Content deltas are fed to onDelta,
 * intermediate tool calls / status events to onToolCall / onStatus.
 *
 * This service is backend-agnostic: it expects the server to emit SSE events of
 * the form:
 *
 *   event: delta
 *   data: {"delta": "Hello wo"}
 *
 *   event: tool_call
 *   data: {"id": "call_1", "name": "edit_file", "arguments": {...}, "reasoning": "..."}
 *
 *   event: status
 *   data: {"status": "thinking"}
 *
 *   event: done
 */
export async function streamChat({
  baseUrl,
  token,
  model,
  messages,
  callbacks,
  signal,
}: StreamOptions): Promise<void> {
  const url = baseUrl.endsWith('/') ? `${baseUrl.slice(0, -1)}/api/chat` : `${baseUrl}/api/chat`;

  let response: Response;
  try {
    response = await fetch(url, {
      method: 'POST',
      headers: {
        'Content-Type': 'application/json',
        Accept: 'text/event-stream',
        Authorization: `Bearer ${token}`,
      },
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

  try {
    while (true) {
      const { done, value } = await reader.read();
      if (done) break;

      buffer += decoder.decode(value, { stream: true });
      const { events, remaining } = parseSSEEvents(buffer);
      buffer = remaining;

      for (const evt of events) {
        try {
          const payload = evt.data ? JSON.parse(evt.data) : {};

          switch (evt.event) {
            case 'delta':
            case 'message':
              if (payload.delta) callbacks.onDelta(payload.delta);
              else if (typeof payload.content === 'string')
                callbacks.onDelta(payload.content);
              break;

            case 'tool_call':
            case 'tool_calls': {
              if (payload.id && payload.name) {
                callbacks.onToolCall({
                  id: payload.id,
                  name: payload.name,
                  arguments:
                    typeof payload.arguments === 'string'
                      ? payload.arguments
                      : JSON.stringify(payload.arguments ?? {}, null, 2),
                  reasoning: payload.reasoning,
                });
              }
              break;
            }

            case 'status':
              callbacks.onStatus(
                typeof payload.status === 'string'
                  ? payload.status
                  : typeof payload.message === 'string'
                    ? payload.message
                    : ''
              );
              break;

            case 'done':
              callbacks.onDone();
              return;
          }
        } catch {
          // Malformed individual event — skip and continue streaming.
        }
      }
    }

    // Connection closed without an explicit done event.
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
 * Convert a streamed tool call event into a Message-shaped ToolCall so it can
 * be stored in the conversation and rendered by MessageBubble's collapsible
 * cards.
 */
export function streamToolCallToToolCall(call: StreamToolCall): ToolCall {
  return {
    id: call.id,
    name: call.name,
    arguments: call.arguments,
    reasoning: call.reasoning,
  };
}
