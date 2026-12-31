export type Role = 'user' | 'assistant' | 'tool' | 'system';

export interface ChatMessage {
  role: 'system' | 'user' | 'assistant' | 'tool';
  content: string;
  tool_calls?: ChatToolCall[];
  tool_call_id?: string;
  name?: string;
}

export interface ChatToolCall {
  index: number;
  id: string;
  type: 'function';
  function: {
    name: string;
    arguments: string;
  };
}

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
  systemPrompt: string;
}

export interface ConnectionStatus {
  status: 'connected' | 'offline' | 'connecting';
  message?: string;
}

export interface RuntimeCapabilities {
  function_calling: boolean;
  json_schema: boolean;
  json_schema_native_grammar: boolean;
  image: boolean;
  audio: boolean;
  input_streaming: boolean;
  linear_attention_checkpoint: boolean;
  checkpoint_compiled: boolean;
}

export interface RuntimeRealtime {
  enabled: boolean;
  path: string;
  protocol: string;
  max_active: number;
  chat_template: string;
}

export interface RuntimeCheckpoint {
  enabled: boolean;
  start_pos: number;
  interval: number;
  max_count: number;
  tail_overwrite: boolean;
}

export interface RuntimeProps {
  model: string;
  alias: string;
  model_path: string;
  target_platform: string;
  build_type: string;
  n_ctx: number;
  n_predict: number;
  threads: number;
  cpu_mask: number;
  prompt_cache: boolean;
  n_session: number;
  queue_size: number;
  n_batch: number;
  temp: number;
  top_k: number;
  top_p: number;
  repeat_penalty: number;
  presence_penalty: number;
  frequency_penalty: number;
  id_slot: number;
  kv_cache_size: number;
  chat_template: string;
  capabilities: RuntimeCapabilities;
  realtime: RuntimeRealtime;
  checkpoint: RuntimeCheckpoint;
}
