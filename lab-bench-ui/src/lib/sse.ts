// SSE (Server-Sent Events) parser for chunked byte streams.
// Accumulates raw text across reads and emits complete SSE events
// (terminated by a blank line) as they become available.

export interface SSEvent {
  event: string;
  data: string;
  id?: string;
}

export interface SSEParserState {
  buffer: string;
}

export const initialSSEState: SSEParserState = { buffer: '' };

/**
 * Parse all complete SSE events currently in the buffer.
 * Returns the events plus any leftover bytes that don't yet form a full event.
 */
export function parseSSEEvents(buffer: string): {
  events: SSEvent[];
  remaining: string;
} {
  const events: SSEvent[] = [];
  let remaining = buffer;

  while (true) {
    const sepIdx = remaining.indexOf('\n\n');
    if (sepIdx === -1) break;

    const block = remaining.slice(0, sepIdx);
    remaining = remaining.slice(sepIdx + 2);

    // Blank line separators produce an empty block; skip them.
    if (!block.trim()) continue;

    const evt = parseSSEBlock(block);
    if (evt) events.push(evt);
  }

  return { events, remaining };
}

/**
 * Parse a single SSE event block into an SSEvent.
 * Lines starting with `:` are comments and ignored.
 */
function parseSSEBlock(block: string): SSEvent | null {
  let eventType = 'message';
  let data = '';
  let id: string | undefined;

  // Normalise CRLF to LF first.
  const lines = block.replace(/\r\n/g, '\n').replace(/\r/g, '\n').split('\n');

  for (const line of lines) {
    if (line.startsWith(':')) {
      // Comment line — ignore.
      continue;
    }
    if (line.startsWith('event:')) {
      eventType = line.slice(6).trimStart() || 'message';
    } else if (line.startsWith('data:')) {
      const value = line.slice(5).trimStart();
      data = data ? `${data}\n${value}` : value;
    } else if (line.startsWith('id:')) {
      id = line.slice(3).trimStart();
    }
  }

  if (data === '' && id === undefined) return null;

  return { event: eventType, data, id };
}
