import { useState } from 'react';
import type { Settings } from '../types';

interface SettingsModalProps {
  open: boolean;
  onClose: () => void;
  settings: Settings;
  onSave: (settings: Settings) => void;
}

export function SettingsModal({
  open,
  onClose,
  settings,
  onSave,
}: SettingsModalProps) {
  const [values, setValues] = useState(settings);

  const handleSave = () => {
    onSave(values);
    onClose();
  };

  if (!open) return null;

  return (
    <div
      className="fixed inset-0 z-50 flex items-center justify-center bg-black/40 backdrop-blur-sm"
      onClick={onClose}
      role="dialog"
      aria-modal="true"
    >
      <div
        className="bg-surface border border-line rounded-lg p-5 w-full max-w-md max-h-[85vh] overflow-y-auto text-ink"
        onClick={(e) => e.stopPropagation()}
      >
        <div className="flex items-center justify-between mb-4">
          <h2 className="text-lg font-display font-semibold text-ink">Settings</h2>
          <button
            type="button"
            className="icon-btn"
            onClick={onClose}
            title="Close"
          >
            ×
          </button>
        </div>

        <div className="settings-field">
          <label className="settings-label" htmlFor="api-base-url">
            Agent API Base URL
          </label>
          <input
            id="api-base-url"
            className="settings-input"
            type="text"
            placeholder="(same-origin)"
            value={values.apiBaseUrl}
            onChange={(e) =>
              setValues({ ...values, apiBaseUrl: e.target.value })
            }
          />
          <p className="settings-hint">
            Agent API Base URL. Leave empty for same-origin (UI and API served
            by the same RKLLM service). Set only when the API is on a different
            host/port (OpenAI-compatible /v1/chat/completions endpoint).
          </p>
        </div>

        <div className="settings-field">
          <label className="settings-label" htmlFor="bearer-token">
            Bearer Token
          </label>
          <input
            id="bearer-token"
            className="settings-input"
            type="password"
            placeholder="••••••••"
            value={values.bearerToken}
            onChange={(e) =>
              setValues({ ...values, bearerToken: e.target.value })
            }
          />
          <p className="settings-hint">
            Optional bearer token sent with all API requests.
          </p>
        </div>

        <div className="settings-field">
          <label className="settings-label" htmlFor="model-id">
            Model ID
          </label>
          <input
            id="model-id"
            className="settings-input"
            placeholder="qwen3.5-9b"
            value={values.modelId}
            onChange={(e) => setValues({ ...values, modelId: e.target.value })}
          />
          <p className="settings-hint">
            Model ID used for chat completion requests. Leave empty for server default.
          </p>
        </div>

        <div className="settings-field">
          <label className="settings-label" htmlFor="system-prompt">
            System Prompt
          </label>
          <textarea
            id="system-prompt"
            className="settings-input"
            rows={4}
            placeholder="You are a helpful assistant."
            value={values.systemPrompt}
            onChange={(e) =>
              setValues({ ...values, systemPrompt: e.target.value })
            }
          />
          <p className="settings-hint">
            Injected as the system message in every chat completion request.
          </p>
        </div>

        <div className="modal-actions">
          <button type="button" className="icon-btn" onClick={onClose}>
            Cancel
          </button>
          <button
            type="button"
            className="send-btn"
            onClick={handleSave}
          >
            Save
          </button>
        </div>
      </div>
    </div>
  );
}
