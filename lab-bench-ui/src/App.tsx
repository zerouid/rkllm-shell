import { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import type {
  Conversation,
  FileAttachment,
  Message,
  Settings,
  ToolCall,
} from './types';
import {
  loadActiveConversationId,
  loadConversations,
  loadSettings,
  loadSidebarCollapsed,
  loadTheme,
  saveActiveConversationId,
  saveConversations,
  saveSettings,
  saveSidebarCollapsed,
} from './lib/storage';
import { streamChat, streamToolCallToToolCall } from './lib/chatStream';
import { applyTheme } from './lib/theme';
import { ChatViewport } from './components/ChatViewport';
import { PromptComposer } from './components/PromptComposer';
import { SettingsModal } from './components/SettingsModal';
import { Sidebar } from './components/Sidebar';

export default function App() {
  const [sidebarCollapsed, setSidebarCollapsed] = useState(loadSidebarCollapsed);
  const [settings, setSettings] = useState<Settings>(loadSettings);
  const [conversations, setConversations] = useState<Conversation[]>(loadConversations);
  const [activeId, setActiveId] = useState<string | null>(loadActiveConversationId);
  const [settingsOpen, setSettingsOpen] = useState(false);

  // Streaming state
  const abortControllerRef = useRef<AbortController | null>(null);
  const streamingIdRef = useRef<string | null>(null);

  // Refs so callbacks always read the latest values without recreating the callback.
  const activeConversation = useMemo(
    () => conversations.find((c) => c.id === activeId),
    [conversations, activeId]
  );
  const messages = activeConversation?.messages ?? [];

  const settingsRef = useRef(settings);
  const conversationsRef = useRef(conversations);
  const activeIdRef = useRef(activeId);
  useEffect(() => { settingsRef.current = settings; }, [settings]);
  useEffect(() => { conversationsRef.current = conversations; }, [conversations]);
  useEffect(() => { activeIdRef.current = activeId; }, [activeId]);

  const [isGenerating, setIsGenerating] = useState(false);
  const [attachedFiles, setAttachedFiles] = useState<FileAttachment[]>([]);

  // Apply theme from localStorage / prefers-color-scheme
  useEffect(() => {
    applyTheme(loadTheme());
  }, []);

  // Persist conversations whenever they change
  useEffect(() => {
    saveConversations(conversations);
  }, [conversations]);

  // Persist active conversation
  useEffect(() => {
    saveActiveConversationId(activeId);
  }, [activeId]);

  // Persist settings
  useEffect(() => {
    saveSettings(settings);
  }, [settings]);

  // Clean up an in-flight stream on unmount
  useEffect(() => {
    return () => {
      if (abortControllerRef.current) {
        abortControllerRef.current.abort();
      }
    };
  }, []);

  const handleNewConversation = useCallback(() => {
    const id = crypto.randomUUID();
    const now = Date.now();
    const conv: Conversation = {
      id,
      title: 'New conversation',
      messages: [],
      updatedAt: now,
    };
    setConversations((prev) => [conv, ...prev]);
    setActiveId(id);
    setAttachedFiles([]);
  }, []);

  const handleSelectConversation = useCallback((id: string) => {
    setActiveId(id);
    setAttachedFiles([]);
  }, []);

  const handleDeleteConversation = useCallback((id: string) => {
    setConversations((prev) => prev.filter((c) => c.id !== id));
    if (activeId === id) {
      setActiveId(conversations.length > 1 ? conversations[0].id : null);
    }
  }, [activeId, conversations]);

  const handleAttach = useCallback(
    (files: File[]) => {
      const now = Date.now();
      const attachments: FileAttachment[] = files.map((f) => ({
        id: `${f.name}-${now}-${Math.random().toString(36).slice(2, 7)}`,
        name: f.name,
        type: f.type.startsWith('image')
          ? 'image'
          : f.type.startsWith('audio')
            ? 'audio'
            : f.type.startsWith('text') || f.name.includes('.')
              ? 'text'
              : 'other',
        size: f.size,
        url: URL.createObjectURL(f),
      }));
      setAttachedFiles((prev) => [...prev, ...attachments]);
    },
    []
  );

  const handleRemoveFile = useCallback((id: string) => {
    setAttachedFiles((prev) => {
      const removed = prev.find((f) => f.id === id);
      if (removed?.url) URL.revokeObjectURL(removed.url);
      return prev.filter((f) => f.id !== id);
    });
  }, []);

  const now = () => Date.now();

  const handleSend = useCallback(
    (text: string, files: FileAttachment[]) => {
      if (!text.trim() && files.length === 0) return;

      const targetId = activeIdRef.current ?? crypto.randomUUID();
      const userMessage: Message = {
        id: crypto.randomUUID(),
        role: 'user',
        content: text,
        createdAt: now(),
        files: files.length ? files : undefined,
      };

      // Abort any in-flight stream before starting a new one
      if (abortControllerRef.current) {
        abortControllerRef.current.abort();
        abortControllerRef.current = null;
      }
      setIsGenerating(true);
      setAttachedFiles([]);
      streamingIdRef.current = null;

      // Create / switch to the target conversation
      if (!activeIdRef.current) {
        const conv: Conversation = {
          id: targetId,
          title: text.trim().slice(0, 40) || 'New conversation',
          messages: [userMessage],
          updatedAt: now(),
        };
        setConversations((prev) => [conv, ...prev]);
        setActiveId(targetId);
      } else {
        setConversations((prev) =>
          prev.map((c) =>
            c.id === activeIdRef.current
              ? {
                  ...c,
                  messages: [...c.messages, userMessage],
                  updatedAt: now(),
                }
              : c
          )
        );
      }

      // Append an empty assistant message to stream into
      const assistantId = crypto.randomUUID();
      const emptyAssistant: Message = {
        id: assistantId,
        role: 'assistant',
        content: '',
        createdAt: now(),
        toolCalls: [],
      };
      setConversations((prev) =>
        prev.map((c) =>
          c.id === targetId
            ? {
                ...c,
                messages: [...c.messages, emptyAssistant],
                updatedAt: now(),
              }
            : c
        )
      );
      streamingIdRef.current = assistantId;

      // Start the SSE stream
      const ctrl = new AbortController();
      abortControllerRef.current = ctrl;

      const s = settingsRef.current;
      streamChat({
        baseUrl: s.apiBaseUrl,
        token: s.bearerToken,
        model: s.modelId,
        messages: [
          ...(conversationsRef.current.find((c) => c.id === activeIdRef.current)
            ?.messages ?? []),
          userMessage,
          emptyAssistant,
        ],
        callbacks: {
          onDelta: (delta) => {
            setConversations((prev) =>
              prev.map((c) => {
                if (c.id !== targetId) return c;
                const lastIdx = c.messages.length - 1;
                const last = c.messages[lastIdx];
                if (last.id !== assistantId || last.role !== 'assistant') return c;
                const updated: Message = {
                  ...last,
                  content: last.content + delta,
                };
                return {
                  ...c,
                  messages: [...c.messages.slice(0, lastIdx), updated],
                  updatedAt: now(),
                };
              })
            );
          },
          onToolCall: (call) => {
            const tc = streamToolCallToToolCall(call);
            setConversations((prev) =>
              prev.map((c) => {
                if (c.id !== targetId) return c;
                const lastIdx = c.messages.length - 1;
                const last = c.messages[lastIdx];
                if (last.id !== assistantId || last.role !== 'assistant') return c;
                const updated: Message = {
                  ...last,
                  toolCalls: [...(last.toolCalls ?? []), tc],
                };
                return {
                  ...c,
                  messages: [...c.messages.slice(0, lastIdx), updated],
                  updatedAt: now(),
                };
              })
            );
          },
          onStatus: (status) => {
            // Render intermediate status events as collapsible cards too.
            const tc: ToolCall = {
              id: `status_${now()}`,
              name: 'Status',
              arguments: JSON.stringify({ status }, null, 2),
            };
            setConversations((prev) =>
              prev.map((c) => {
                if (c.id !== targetId) return c;
                const lastIdx = c.messages.length - 1;
                const last = c.messages[lastIdx];
                if (last.id !== assistantId || last.role !== 'assistant') return c;
                const updated: Message = {
                  ...last,
                  toolCalls: [...(last.toolCalls ?? []), tc],
                };
                return {
                  ...c,
                  messages: [...c.messages.slice(0, lastIdx), updated],
                  updatedAt: now(),
                };
              })
            );
          },
          onDone: () => {
            setIsGenerating(false);
            abortControllerRef.current = null;
            streamingIdRef.current = null;
          },
          onError: (err) => {
            setIsGenerating(false);
            abortControllerRef.current = null;
            streamingIdRef.current = null;
            // Surface the error as an assistant message so it's visible in the UI.
            const errorMessage: Message = {
              id: crypto.randomUUID(),
              role: 'assistant',
              content: `Error: ${err.message}`,
              createdAt: now(),
            };
            setConversations((prev) =>
              prev.map((c) =>
                c.id === targetId
                  ? { ...c, messages: [...c.messages, errorMessage], updatedAt: now() }
                  : c
              )
            );
          },
        },
        signal: ctrl.signal,
      }).catch(() => {
        // streamChat already routes errors to onError; this is a safety net.
        setIsGenerating(false);
        abortControllerRef.current = null;
        streamingIdRef.current = null;
      });
    },
    []
  );

  const handleStop = useCallback(() => {
    if (abortControllerRef.current) {
      abortControllerRef.current.abort();
      abortControllerRef.current = null;
    }
    setIsGenerating(false);
    streamingIdRef.current = null;
  }, []);

  const handleSaveSettings = useCallback((next: Settings) => {
    setSettings(next);
  }, []);

  return (
    <div className="app">
      <Sidebar
        conversations={conversations}
        activeId={activeId}
        collapsed={sidebarCollapsed}
        onSelect={handleSelectConversation}
        onNew={handleNewConversation}
        onCollapseToggle={() => {
          const next = !sidebarCollapsed;
          setSidebarCollapsed(next);
          saveSidebarCollapsed(next);
        }}
        onSettings={() => setSettingsOpen(true)}
        onDelete={handleDeleteConversation}
      />

      <div className="main">
        <div className="flex flex-col h-full">
          <ChatViewport messages={messages} />

          <PromptComposer
            onSend={handleSend}
            onStop={handleStop}
            onAttach={handleAttach}
            isGenerating={isGenerating}
            attachedFiles={attachedFiles}
            onRemoveFile={handleRemoveFile}
          />
        </div>
      </div>

      <SettingsModal
        open={settingsOpen}
        onClose={() => setSettingsOpen(false)}
        settings={settings}
        onSave={handleSaveSettings}
      />
    </div>
  );
}
