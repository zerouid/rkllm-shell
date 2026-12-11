import { useCallback, useEffect, useMemo, useState } from 'react';
import type { Conversation, Message, FileAttachment, Settings } from './types';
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
import { ChatViewport } from './components/ChatViewport';
import { PromptComposer } from './components/PromptComposer';
import { SettingsModal } from './components/SettingsModal';
import { Sidebar } from './components/Sidebar';

function applyTheme(theme: 'light' | 'dark' | 'system') {
  const html = document.documentElement;
  html.classList.remove('dark');
  if (theme === 'dark') {
    html.classList.add('dark');
  } else if (theme === 'system') {
    if (window.matchMedia('(prefers-color-scheme: dark)').matches) {
      html.classList.add('dark');
    }
  }
}

export default function App() {
  const [sidebarCollapsed, setSidebarCollapsed] = useState(loadSidebarCollapsed);
  const [settings, setSettings] = useState<Settings>(loadSettings);
  const [conversations, setConversations] = useState<Conversation[]>(loadConversations);
  const [activeId, setActiveId] = useState<string | null>(loadActiveConversationId);
  const [settingsOpen, setSettingsOpen] = useState(false);

  const activeConversation = useMemo(
    () => conversations.find((c) => c.id === activeId),
    [conversations, activeId]
  );
  const messages = activeConversation?.messages ?? [];

  const [isGenerating, setIsGenerating] = useState(false);
  const [attachedFiles, setAttachedFiles] = useState<FileAttachment[]>([]);

  // Persisted preferences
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

  // Apply theme from localStorage / prefers-color-scheme
  useEffect(() => {
    applyTheme(loadTheme());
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

  const handleSend = useCallback(
    (text: string, files: FileAttachment[]) => {
      if (!text.trim() && files.length === 0) return;
      const now = Date.now();
      const userMessage: Message = {
        id: crypto.randomUUID(),
        role: 'user',
        content: text,
        createdAt: now,
        files: files.length ? files : undefined,
      };

      setAttachedFiles([]);
      setIsGenerating(true);

      const targetId = activeId ?? crypto.randomUUID();

      if (!activeId) {
        const conv: Conversation = {
          id: targetId,
          title: text.trim().slice(0, 40) || 'New conversation',
          messages: [userMessage],
          updatedAt: now,
        };
        setConversations((prev) => [conv, ...prev]);
        setActiveId(targetId);
      } else {
        setConversations((prev) =>
          prev.map((c) =>
            c.id === activeId
              ? { ...c, messages: [...c.messages, userMessage], updatedAt: now }
              : c
          )
        );
      }

      // Stub assistant response (no backend dependency — static SPA)
      setTimeout(() => {
        const assistantMessage: Message = {
          id: crypto.randomUUID(),
          role: 'assistant',
          content:
            "I received your message. This is a static SPA scaffold — wire the `settings.apiBaseUrl`, `bearerToken`, and `modelId` (saved in localStorage via Settings) to your RKLLM HTTP server's `/api/chat` endpoint to send real requests.",
          createdAt: Date.now(),
          toolCalls: [
            {
              id: 'call_1',
              name: 'acknowledge',
              arguments: JSON.stringify({ received: true }, null, 2),
              reasoning: 'User sent a message; acknowledging receipt in the static scaffold.',
            },
          ],
        };
        setConversations((prev) =>
          prev.map((c) =>
            c.id === targetId
              ? {
                  ...c,
                  messages: [...c.messages, assistantMessage],
                  updatedAt: Date.now(),
                }
              : c
          )
        );
        setIsGenerating(false);
      }, 1200);
    },
    [activeId]
  );

  const handleStop = useCallback(() => {
    setIsGenerating(false);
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
