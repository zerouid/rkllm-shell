import type { Message } from '../types';
import type { JSX } from 'react';
import { CollapsibleBlock } from './CollapsibleBlock';
import { FileChip } from './FileChip';

function renderContent(content: string): JSX.Element[] {
  const parts = content.split(/```(\w+)?\n([\s\S]*?)```/g);
  const elements: JSX.Element[] = [];

  let index = 0;
  for (let i = 0; i < parts.length; i++) {
    const part = parts[i];
    if (i % 4 === 0) {
      // plain text between fences
      if (part.trim()) {
        elements.push(
          <p key={`p-${index++}`} className="mb-2 last:mb-0 whitespace-pre-wrap text-ink">
            {part}
          </p>
        );
      }
    } else if (i % 4 === 2) {
      // code block body
      elements.push(
        <pre
          key={`code-${index++}`}
          className="mb-2 last:mb-0 rounded-sm border border-line bg-paper p-3 font-mono text-sm leading-relaxed overflow-x-auto"
        >
          <code>{part}</code>
        </pre>
      );
    }
  }

  return elements.length > 0 ? elements : [<p key="empty" className="whitespace-pre-wrap">{content}</p>];
}

export function MessageBubble({ message }: { message: Message }) {
  const roleLabels: Record<Message['role'], string> = {
    user: 'You',
    assistant: 'Assistant',
    tool: 'Tool',
    system: 'System',
  };

  const isUser = message.role === 'user';

  return (
    <li className="mb-4">
      <span className="message-label">{roleLabels[message.role]}</span>
      <div
        className={`message ${isUser ? 'user' : message.role === 'tool' ? 'tool' : 'bot'}`}
      >
        {renderContent(message.content)}
      </div>

      {message.toolCalls && message.toolCalls.length > 0 && (
        <div className="mt-2 space-y-2">
          {message.toolCalls.map((tc) => (
            <CollapsibleBlock key={tc.id} title={`Tool: ${tc.name}`} open={false}>
              <div className="mb-2">
                <span className="text-xs text-muted">Arguments</span>
                <pre className="font-mono text-xs leading-relaxed">{tc.arguments}</pre>
              </div>
              {tc.reasoning && (
                <div>
                  <span className="text-xs text-muted mb-1 block">Reasoning</span>
                  <pre className="font-mono text-xs leading-relaxed">{tc.reasoning}</pre>
                </div>
              )}
            </CollapsibleBlock>
          ))}
        </div>
      )}

      {message.files && message.files.length > 0 && (
        <div className="mt-2 flex flex-wrap gap-2">
          {message.files.map((f) => (
            <FileChip key={f.id} file={f} onRemove={() => {}} />
          ))}
        </div>
      )}

      <span className="message-meta">
        {new Date(message.createdAt).toLocaleTimeString([], {
          hour: '2-digit',
          minute: '2-digit',
        })}
      </span>
    </li>
  );
}
