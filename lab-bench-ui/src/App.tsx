import { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import type {
  Conversation,
  FileAttachment,
  Message,
  Settings,
  ToolCall,
  ChatMessage,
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
import { streamChat, type ToolCallDelta } from './lib/openaiClient';
import {
  listModels,
  type OllamaClientOptions,
  type OllamaModel,
} from './lib/ollamaClient';
import { fetchRuntimeProps, type MetricsClientOptions, type RuntimeProps } from './lib/metricsClient';
import { applyTheme } from './lib/theme';
import { ChatViewport } from './components/ChatViewport';
import { Header } from './components/Header';
import { ModelManagerModal } from './components/ModelManagerModal';
import { PromptComposer } from './components/PromptComposer';
import { SettingsModal } from './components/SettingsModal';
import { Sidebar } from './components/Sidebar';
import { MetricsPanel } from './components/MetricsPanel';

export default function App() {
  // UUID helper with fallback for browsers without crypto.randomUUID
  function generateUUID(): string {
    if (
      typeof crypto !== 'undefined' &&
      typeof crypto.randomUUID === 'function'
    ) {
      return crypto.randomUUID();
    }
    return 'xxxxxxxx-xxxx-4xxx-yxxx-xxxxxxxxxxxx'.replace(/[xy]/g, (c) => {
      const r = (Math.random() * 16) | 0;
      const v = c === 'x' ? r : (r & 0x3) | 0x8;
      return v.toString(16);
    });
  }
  // Persisted state
  const [sidebarCollapsed, setSidebarCollapsed] = useState(loadSidebarCollapsed);
  const [settings, setSettings] = useState<Settings>(loadSettings);
  const [conversations, setConversations] = useState<Conversation[]>(loadConversations);
  const [activeId, setActiveId] = useState<string | null>(loadActiveConversationId);

  // UI state
  const [settingsOpen, setSettingsOpen] = useState(false);
  const [modelManagerOpen, setModelManagerOpen] = useState(false);
  const [isGenerating, setIsGenerating] = useState(false);
  const [attachedFiles, setAttachedFiles] = useState<FileAttachment[]>([]);
  const [models, setModels] = useState<OllamaModel[]>([]);
  const [connectionStatus, setConnectionStatus] = useState<'connected' | 'offline' | 'connecting'>('connecting');
  const [runtimeProps, setRuntimeProps] = useState<RuntimeProps | null>(null);
  const [metricsOpen, setMetricsOpen] = useState(false);

  // Refs for latest values in callbacks
  const settingsRef = useRef(settings);
  const conversationsRef = useRef(conversations);
  const activeIdRef = useRef(activeId);
  useEffect(() => { settingsRef.current = settings; }, [settings]);
  useEffect(() => { conversationsRef.current = conversations; }, [conversations]);
  useEffect(() => { activeIdRef.current = activeId; }, [activeId]);

  // Streaming
  const abortControllerRef = useRef<AbortController | null>(null);
  const streamingIdRef = useRef<string | null>(null);
  const toolCallsByIndexRef = useRef<Map<number, ToolCallDelta>>(new Map());

  const activeConversation = useMemo(
    () => conversations.find((c) => c.id === activeId),
    [conversations, activeId]
  );
  const messages = activeConversation?.messages ?? [];

  const now = () => Date.now();

  // Effects
  useEffect(() => {
    applyTheme(loadTheme());
  }, []);

  useEffect(() => {
    saveConversations(conversations);
  }, [conversations]);

  useEffect(() => {
    saveActiveConversationId(activeId);
  }, [activeId]);

  useEffect(() => {
    saveSettings(settings);
  }, [settings]);

  useEffect(() => {
    return () => {
      if (abortControllerRef.current) {
        abortControllerRef.current.abort();
      }
    };
  }, []);

  // Fetch available models for header dropdown
  const refreshModels = useCallback(async () => {
    try {
      const clientOptions: OllamaClientOptions = {
        baseUrl: settings.apiBaseUrl,
        token: settings.bearerToken,
      };
      const list = await listModels(clientOptions);
      setModels(list);
      setConnectionStatus('connected');
    } catch {
      setModels([]);
      setConnectionStatus('offline');
    }
  }, [settings.apiBaseUrl, settings.bearerToken]);

  useEffect(() => {
    refreshModels();
    const interval = setInterval(refreshModels, 30000);
    return () => clearInterval(interval);
  }, [refreshModels]);

  const refreshMetrics = useCallback(async () => {
    try {
      const clientOptions: MetricsClientOptions = {
        baseUrl: settings.apiBaseUrl,
        token: settings.bearerToken,
      };
      const props = await fetchRuntimeProps(clientOptions);
      setRuntimeProps(props);
    } catch {
      setRuntimeProps(null);
    }
  }, [settings.apiBaseUrl, settings.bearerToken]);

  useEffect(() => {
    refreshMetrics();
    const interval = setInterval(refreshMetrics, 30000);
    return () => clearInterval(interval);
  }, [refreshMetrics]);

  // Conversation actions
  const handleNewConversation = useCallback(() => {
    const id = generateUUID();
    const conv: Conversation = {
      id,
      title: 'New conversation',
      messages: [],
      updatedAt: now(),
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

  // File actions
  const handleAttach = useCallback(
    (files: File[]) => {
      const attachments: FileAttachment[] = files.map((f) => ({
        id: `${f.name}-${Date.now()}-${Math.random().toString(36).slice(2, 7)}`,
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

  // Send message — starts OpenAI stream
  const handleSend = useCallback(
    (text: string, files: FileAttachment[]) => {
      if (!text.trim() && files.length === 0) return;

      const targetId = activeIdRef.current ?? generateUUID();
      const userMessage: Message = {
        id: generateUUID(),
        role: 'user',
        content: text,
        createdAt: now(),
        files: files.length ? files : undefined,
      };

      // Abort any in-flight stream
      if (abortControllerRef.current) {
        abortControllerRef.current.abort();
        abortControllerRef.current = null;
      }
      setIsGenerating(true);
      setAttachedFiles([]);
      streamingIdRef.current = null;
      toolCallsByIndexRef.current.clear();

      // Create / switch to target conversation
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

      // Build OpenAI messages with system prompt
      const s = settingsRef.current;
      const openaiMessages: ChatMessage[] = [];
      if (s.systemPrompt.trim()) {
        openaiMessages.push({ role: 'system', content: s.systemPrompt });
      }
      const recentConversations = conversationsRef.current.find(
        (c) => c.id === targetId
      );
      openaiMessages.push(
        ...(recentConversations?.messages ?? []).map(
          (m: Message) => ({
            role: m.role as ChatMessage['role'],
            content: m.content,
            tool_calls: m.toolCalls?.map(
              (tc: ToolCall) => ({
                index: tc.id ? parseInt(tc.id.replace('call_', ''), 10) || 0 : 0,
                id: tc.id,
                type: 'function' as const,
                function: { name: tc.name, arguments: tc.arguments },
              })
            ),
          })
        ),
        { role: 'user', content: text }
      );

      // Append empty assistant message to stream into
      const assistantId = generateUUID();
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

      // Start SSE stream
      const ctrl = new AbortController();
      abortControllerRef.current = ctrl;

      streamChat({
        baseUrl: s.apiBaseUrl,
        token: s.bearerToken,
        model: s.modelId,
        messages: openaiMessages,
        callbacks: {
          onDelta: (delta) => {
            setConversations((prev) =>
              prev.map((c) => {
                if (c.id !== targetId) return c;
                // Find the assistant message we're streaming into (search
                // from the end, as state updates may shift indices).
                let idx = c.messages.length - 1;
                let msg = c.messages[idx];
                if (msg.id !== assistantId || msg.role !== 'assistant') {
                  const foundIdx = c.messages.findLastIndex(
                    (m) => m.id === assistantId && m.role === 'assistant'
                  );
                  if (foundIdx === -1) return c;
                  idx = foundIdx;
                  msg = c.messages[foundIdx];
                }
                const updated: Message = {
                  ...msg,
                  content: msg.content + delta,
                };
                return {
                  ...c,
                  messages: [
                    ...c.messages.slice(0, idx),
                    updated,
                    ...c.messages.slice(idx + 1),
                  ],
                  updatedAt: now(),
                };
              })
            );
          },
          onToolCallDelta: (delta) => {
            toolCallsByIndexRef.current.set(delta.index, delta);
            setConversations((prev) =>
              prev.map((c) => {
                if (c.id !== targetId) return c;
                let idx = c.messages.length - 1;
                let msg = c.messages[idx];
                if (msg.id !== assistantId || msg.role !== 'assistant') {
                  const foundIdx = c.messages.findLastIndex(
                    (m) => m.id === assistantId && m.role === 'assistant'
                  );
                  if (foundIdx === -1) return c;
                  idx = foundIdx;
                  msg = c.messages[foundIdx];
                }
                const toolCalls = Array.from(
                  toolCallsByIndexRef.current.values()
                ).map((tc) => ({
                  id: tc.id,
                  name: tc.name,
                  arguments: tc.arguments,
                }));
                const updated: Message = {
                  ...msg,
                  toolCalls,
                };
                return {
                  ...c,
                  messages: [
                    ...c.messages.slice(0, idx),
                    updated,
                    ...c.messages.slice(idx + 1),
                  ],
                  updatedAt: now(),
                };
              })
            );
          },
          onDone: () => {
            toolCallsByIndexRef.current.clear();
            setIsGenerating(false);
            abortControllerRef.current = null;
            streamingIdRef.current = null;
          },
          onError: (err) => {
            toolCallsByIndexRef.current.clear();
            setIsGenerating(false);
            abortControllerRef.current = null;
            streamingIdRef.current = null;
            const errorMessage: Message = {
              id: generateUUID(),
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
    toolCallsByIndexRef.current.clear();
  }, []);

  const handleSaveSettings = useCallback((next: Settings) => {
    setSettings(next);
  }, []);

  const isFullscreen = document.body.classList.contains('fullscreen-mode');

  return (
    <div className="app">
      <div className="flex flex-1 h-full">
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
          <Header
            models={models}
            selectedModel={settings.modelId || null}
            connectionStatus={connectionStatus}
            onModelChange={(modelId) => {
              setSettings((prev: Settings) => ({ ...prev, modelId }));
            }}
            onSettings={() => setSettingsOpen(true)}
            onModelManager={() => setModelManagerOpen(true)}
            onMetricsToggle={() => setMetricsOpen((prev) => !prev)}
            onRefreshModels={refreshModels}
            onFullscreenToggle={() => {
              document.body.classList.toggle('fullscreen-mode');
            }}
            isFullscreen={isFullscreen}
          />

          <div className="flex flex-1 min-w-0 overflow-hidden">
            <ChatViewport messages={messages} isGenerating={isGenerating} />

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
      </div>
    </div>

    <SettingsModal
        open={settingsOpen}
        onClose={() => setSettingsOpen(false)}
        settings={settings}
        onSave={handleSaveSettings}
      />

      <ModelManagerModal
        open={modelManagerOpen}
        onClose={() => setModelManagerOpen(false)}
        clientOptions={{
          baseUrl: settings.apiBaseUrl,
          token: settings.bearerToken,
        }}
        onModelSelected={(modelName) => {
          setSettings((prev: Settings) => ({ ...prev, modelId: modelName }));
          setModelManagerOpen(false);
        }}
      />

      {runtimeProps && metricsOpen && (
        <MetricsPanel
          props={runtimeProps}
          onClose={() => setMetricsOpen(false)}
        />
      )}
    </div>
  );
}
