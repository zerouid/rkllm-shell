import type { Conversation, Settings } from '../types';

const CONVERSATIONS_KEY = 'rkllm_conversations';
const SETTINGS_KEY = 'rkllm_settings';
const ACTIVE_CONVERSATION_KEY = 'rkllm_active_conversation';
const THEME_KEY = 'rkllm_theme';
const SIDEBAR_COLLAPSED_KEY = 'rkllm_sidebar_collapsed';

const DEFAULT_SETTINGS: Settings = {
  apiBaseUrl: '',
  bearerToken: '',
  modelId: '',
  systemPrompt: 'You are a helpful assistant.',
};

export function loadConversations(): Conversation[] {
  try {
    const raw = localStorage.getItem(CONVERSATIONS_KEY);
    return raw ? JSON.parse(raw) : [];
  } catch {
    return [];
  }
}

export function saveConversations(conversations: Conversation[]): void {
  localStorage.setItem(CONVERSATIONS_KEY, JSON.stringify(conversations));
}

export function loadSettings(): Settings {
  try {
    const raw = localStorage.getItem(SETTINGS_KEY);
    const saved = raw ? JSON.parse(raw) : {};
    const settings = { ...DEFAULT_SETTINGS, ...saved };
    // Migration: treat the old hardcoded default 'http://localhost:3000'
    // as same-origin (empty) so existing users don't keep hitting the
    // wrong host after the relative-URL change.
    if (settings.apiBaseUrl === 'http://localhost:3000') {
      settings.apiBaseUrl = '';
      saveSettings(settings);
    }
    return settings;
  } catch {
    return { ...DEFAULT_SETTINGS };
  }
}

export function saveSettings(settings: Settings): void {
  localStorage.setItem(SETTINGS_KEY, JSON.stringify(settings));
}

export function loadActiveConversationId(): string | null {
  return localStorage.getItem(ACTIVE_CONVERSATION_KEY);
}

export function saveActiveConversationId(id: string | null): void {
  if (id === null) {
    localStorage.removeItem(ACTIVE_CONVERSATION_KEY);
  } else {
    localStorage.setItem(ACTIVE_CONVERSATION_KEY, id);
  }
}

export function loadTheme(): 'light' | 'dark' | 'system' {
  try {
    const raw = localStorage.getItem(THEME_KEY);
    return (raw ?? 'system') as 'light' | 'dark' | 'system';
  } catch {
    return 'system';
  }
}

export function saveTheme(theme: 'light' | 'dark' | 'system'): void {
  localStorage.setItem(THEME_KEY, theme);
}

export function loadSidebarCollapsed(): boolean {
  try {
    return localStorage.getItem(SIDEBAR_COLLAPSED_KEY) === 'true';
  } catch {
    return false;
  }
}

export function saveSidebarCollapsed(collapsed: boolean): void {
  localStorage.setItem(SIDEBAR_COLLAPSED_KEY, String(collapsed));
}
