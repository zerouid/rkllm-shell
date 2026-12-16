import { useEffect, useRef } from 'react';
import type { Message } from '../types';
import MessageBubble from './MessageBubble';

interface ChatViewportProps {
  messages: Message[];
  isGenerating: boolean;
}

export function ChatViewport({ messages, isGenerating }: ChatViewportProps) {
  const scrollRef = useRef<HTMLDivElement>(null);

  useEffect(() => {
    if (scrollRef.current) {
      scrollRef.current.scrollTop = scrollRef.current.scrollHeight;
    }
  }, [messages]);

  if (messages.length === 0) {
    return (
      <div className="chat-viewport custom-scroll" ref={scrollRef}>
        <div className="empty-state">
          <span className="text-2xl font-display text-muted" aria-hidden="true">
            ┊
          </span>
          <p className="text-lg">Start a conversation.</p>
          <p className="text-sm text-muted">
            Select a model, attach a file, or type a prompt below.
          </p>
        </div>
      </div>
    );
  }

  return (
    <div className="chat-viewport custom-scroll" ref={scrollRef}>
      <ul className="space-y-4">
        {messages.map((m) => (
          <MessageBubble key={m.id} message={m} />
        ))}
        {isGenerating && (
          <li className="mb-4">
            <span className="text-xs text-muted ml-0.5">Assistant</span>
            <div className="message bot">
              <div className="flex items-center gap-1 px-3 py-2 text-sm leading-sans max-w-[60ch]">
                <span className="animate-pulse text-muted">Thinking</span>
                <span className="animate-pulse text-muted">.</span>
                <span className="animate-pulse text-muted">.</span>
                <span className="animate-pulse text-muted">.</span>
              </div>
            </div>
          </li>
        )}
      </ul>
    </div>
  );
}
