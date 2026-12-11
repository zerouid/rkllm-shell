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
    <div className="modal-overlay" onClick={onClose} role="dialog" aria-modal="true">
      <div className="modal" onClick={(e) => e.stopPropagation()}>
        <div className="modal-title">Settings</div>

        <div className="settings-field">
          <label className="settings-label" htmlFor="api-base-url">
            Agent API Base URL
          </label>
          <input
            id="api-base-url"
            className="settings-input"
            type="url"
            placeholder="http://localhost:3000"
            value={values.apiBaseUrl}
            onChange={(e) =>
              setValues({ ...values, apiBaseUrl: e.target.value })
            }
            required
          />
          <p className="settings-hint">
            Base URL of the RKLLM HTTP server (OpenAI-compatible /api/chat endpoint).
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
            Optional bearer token sent with each request.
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

        <div className="modal-actions">
          <button type="button" className="icon-btn" onClick={onClose}>
            Cancel
          </button>
          <button
            type="button"
            className="send-btn"
            onClick={handleSave}
            disabled={!values.apiBaseUrl.trim()}
          >
            Save
          </button>
        </div>
      </div>
    </div>
  );
}
