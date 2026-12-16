import { memo, useEffect, useRef } from 'react';
import type { JSX } from 'react';
import type { Message } from '../types';
import { CollapsibleBlock } from './CollapsibleBlock';
import { FileChip } from './FileChip';

import { marked } from 'marked';
import hljs from 'highlight.js/lib/common';

function renderMarkdown(content: string): JSX.Element {
  // Split content into code blocks and plain text so we can render
  // fenced code blocks separately with syntax highlighting.
  const parts = content.split(/```(\w+)?\n([\s\S]*?)```/g);
  const elements: JSX.Element[] = [];

  let index = 0;
  for (let i = 0; i < parts.length; i++) {
    const part = parts[i];
    if (i % 4 === 0) {
      // Plain text between fences — render as markdown
      if (part.trim()) {
        const html = marked.parse(part);
        elements.push(
          <div
            key={`md-${index++}`}
            className="mb-2 last:mb-0 whitespace-pre-wrap text-ink"
            dangerouslySetInnerHTML={{ __html: html }}
          />
        );
      }
    } else if (i % 4 === 2) {
      // Code block body
      const lang = parts[i - 1] ?? 'plaintext';
      elements.push(
        <pre
          key={`code-${index++}`}
          className="mb-2 last:mb-0 rounded-sm border border-line bg-paper p-3 font-mono text-sm leading-relaxed overflow-x-auto"
        >
          <code className={`language-${lang}`}>{part}</code>
        </pre>
      );
    }
  }

  if (elements.length === 0) {
    return <p className="whitespace-pre-wrap text-ink">{content}</p>;
  }

  return <div className="space-y-2">{elements}</div>;
}

function MessageBubble({ message }: { message: Message }) {
  const roleLabels: Record<Message['role'], string> = {
    user: 'You',
    assistant: 'Assistant',
    tool: 'Tool',
    system: 'System',
  };

  const isUser = message.role === 'user';
  const contentRef = useRef<HTMLDivElement>(null);

  // Syntax-highlight code blocks after render
  useEffect(() => {
    if (contentRef.current) {
      contentRef.current.querySelectorAll('pre code').forEach((block) => {
        hljs.highlightElement(block as HTMLElement);
      });
    }
  });

  const renderContent = () => {
    return (
      <div ref={contentRef} className="space-y-2">
        {renderMarkdown(message.content)}
      </div>
    );
  };

  return (
    <li className="mb-4">
      <span className="message-label">{roleLabels[message.role]}</span>
      <div
        className={`message ${isUser ? 'user' : message.role === 'tool' ? 'tool' : 'bot'}`}
      >
        {renderContent()}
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

export default memo(MessageBubble);
