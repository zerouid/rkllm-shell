export type Role = 'user' | 'assistant' | 'tool' | 'system';

export interface FileAttachment {
  id: string;
  name: string;
  type: 'text' | 'image' | 'audio' | 'other';
  size: number; // bytes
  url?: string; // data URL / blob URL for preview
}

export interface ToolCall {
  id: string;
  name: string;
  arguments: string;
  reasoning?: string;
}

export interface Message {
  id: string;
  role: Role;
  content: string;
  createdAt: number;
  toolCalls?: ToolCall[];
  files?: FileAttachment[];
}

export interface Conversation {
  id: string;
  title: string;
  messages: Message[];
  updatedAt: number;
}

export interface Settings {
  apiBaseUrl: string;
  bearerToken: string;
  modelId: string;
}
