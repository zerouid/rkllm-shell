import { useEffect, useRef } from 'react';
import type { Message } from '../types';
import { MessageBubble } from './MessageBubble';

interface ChatViewportProps {
  messages: Message[];
  onScrollBottom?: () => void;
}

export function ChatViewport({ messages, onScrollBottom }: ChatViewportProps) {
  const scrollRef = useRef<HTMLDivElement>(null);

  useEffect(() => {
    if (scrollRef.current) {
      scrollRef.current.scrollTop = scrollRef.current.scrollHeight;
    }
    onScrollBottom?.();
  }, [messages, onScrollBottom]);

  if (messages.length === 0) {
    return (
      <div className="chat-viewport custom-scroll" ref={scrollRef}>
        <div className="empty-state">
          <span className="text-2xl font-serif text-muted" aria-hidden="true">
            ┊
          </span>
          <p className="text-lg">Start a conversation.</p>
          <p className="text-sm">
            Attach a file, or type a prompt in the composer below.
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
      </ul>
    </div>
  );
}
