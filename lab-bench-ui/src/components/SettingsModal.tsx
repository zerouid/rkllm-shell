import { useCallback, useEffect, useRef, useState } from 'react';
import type { Settings } from '../types';
import {
  ollamaListModels,
  ollamaPullModel,
  ollamaDeleteModel,
  ollamaShowModel,
  type OllamaModel,
  type OllamaShowResponse,
  type OllamaPullProgress,
} from '../lib/ollama';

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
  const [tab, setTab] = useState<'connection' | 'models'>('connection');
  const [models, setModels] = useState<OllamaModel[]>([]);
  const [modelsLoading, setModelsLoading] = useState(false);
  const [pulling, setPulling] = useState<string | null>(null);
  const [pullProgress, setPullProgress] = useState<OllamaPullProgress | null>(
    null
  );
  const [pullInput, setPullInput] = useState('');
  const [showing, setShowing] = useState<string | null>(null);
  const [showResult, setShowResult] = useState<OllamaShowResponse | null>(null);
  const [error, setError] = useState<string | null>(null);

  const clientRef = useRef({
    baseUrl: values.apiBaseUrl,
    token: values.bearerToken,
  });
  useEffect(() => {
    clientRef.current = { baseUrl: values.apiBaseUrl, token: values.bearerToken };
  }, [values.apiBaseUrl, values.bearerToken]);

  const loadModels = useCallback(async () => {
    if (!clientRef.current.baseUrl.trim()) return;
    setModelsLoading(true);
    setError(null);
    try {
      const list = await ollamaListModels(clientRef.current);
      setModels(list);
    } catch (err) {
      setError(
        err instanceof Error ? err.message : 'Failed to list models'
      );
    } finally {
      setModelsLoading(false);
    }
  }, []);

  useEffect(() => {
    if (tab === 'models') loadModels();
  }, [tab, loadModels]);

  const handlePull = useCallback(
    async (name: string) => {
      setError(null);
      setPulling(name);
      setPullProgress(null);
      try {
        await ollamaPullModel(clientRef.current, name, (progress) => {
          setPullProgress(progress);
        });
        setPulling(null);
        setPullProgress(null);
        await loadModels();
      } catch (err) {
        setPulling(null);
        setPullProgress(null);
        setError(
          err instanceof Error ? err.message : 'Failed to pull model'
        );
      }
    },
    [loadModels]
  );

  const handleDelete = useCallback(
    async (name: string) => {
      if (!window.confirm(`Delete model "${name}"?`)) return;
      setError(null);
      try {
        await ollamaDeleteModel(clientRef.current, name);
        await loadModels();
      } catch (err) {
        setError(
          err instanceof Error ? err.message : 'Failed to delete model'
        );
      }
    },
    [loadModels]
  );

  const handleShow = useCallback(
    async (name: string) => {
      setError(null);
      setShowing(name);
      setShowResult(null);
      try {
        const details = await ollamaShowModel(clientRef.current, name);
        setShowResult(details);
      } catch (err) {
        setError(
          err instanceof Error ? err.message : 'Failed to get model details'
        );
      } finally {
        setShowing(null);
      }
    },
    []
  );

  const handleSave = () => {
    onSave(values);
    onClose();
  };

  if (!open) return null;

  return (
    <div className="modal-overlay" onClick={onClose} role="dialog" aria-modal="true">
      <div className="modal" onClick={(e) => e.stopPropagation()}>
        <div className="flex items-center justify-between mb-4">
          <div className="modal-title">Settings</div>
          <div className="flex gap-2">
            <button
              type="button"
              className={`px-3 py-2 rounded-sm text-sm font-medium transition-colors border border-line ${
                tab === 'connection'
                  ? 'bg-accent text-white'
                  : 'bg-surface text-ink hover:bg-accent-soft'
              }`}
              onClick={() => setTab('connection')}
            >
              Connection
            </button>
            <button
              type="button"
              className={`px-3 py-2 rounded-sm text-sm font-medium transition-colors border border-line ${
                tab === 'models'
                  ? 'bg-accent text-white'
                  : 'bg-surface text-ink hover:bg-accent-soft'
              }`}
              onClick={() => setTab('models')}
            >
              Models
            </button>
          </div>
        </div>

        {tab === 'connection' ? (
          <div>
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
                Base URL of the RKLLM HTTP server (OpenAI-compatible /v1/chat/completions endpoint).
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
          </div>
        ) : (
          <div>
            <div className="mb-3">
              {error && (
                <div className="mb-2 p-2 rounded-sm bg-error/10 text-error border border-error/20 text-sm">
                  {error}
                </div>
              )}
              {modelsLoading ? (
                <div className="flex items-center gap-2 text-sm text-muted">
                  <span className="animate-spin rounded-full border-2 border-accent border-t-transparent"></span>
                  Loading models…
                </div>
              ) : models.length === 0 ? (
                <p className="text-sm text-muted">No models found.</p>
              ) : (
                <div className="space-y-1">
                  {models.map((m) => (
                    <div
                      key={m.name}
                      className="flex items-center justify-between px-3 py-2 rounded-sm border border-line bg-surface hover:bg-accent-soft transition-colors"
                    >
                      <div className="flex items-center gap-2">
                        <span className="text-sm font-medium text-ink truncate mr-2 max-w-[200px]">
                          {m.name}
                        </span>
                        {m.details && (
                          <span className="text-xs text-muted">
                            {m.details.parameter_size ?? ''}
                            {m.details.quantization_level ? ` • ${m.details.quantization_level}` : ''}
                          </span>
                        )}
                      </div>
                      <div className="flex items-center gap-1">
                        <button
                          type="button"
                          className="icon-btn"
                          aria-label={`Show details for ${m.name}`}
                          onClick={() => handleShow(m.name)}
                          disabled={pulling === m.name || showing === m.name}
                        >
                          👁
                        </button>
                        <button
                          type="button"
                          className="icon-btn"
                          aria-label={`Pull ${m.name}`}
                          onClick={() => handlePull(m.name)}
                          disabled={pulling === m.name}
                        >
                          ⬇
                        </button>
                        <button
                          type="button"
                          className="icon-btn text-error hover:bg-error/10"
                          aria-label={`Delete ${m.name}`}
                          onClick={() => handleDelete(m.name)}
                          disabled={pulling === m.name || showing === m.name}
                        >
                          🗑
                        </button>
                        {pulling === m.name && (
                          <span className="text-xs text-muted">pulling…</span>
                        )}
                      </div>
                    </div>
                  ))}
                </div>
              )}

              {pullProgress && (
                <div className="mt-3 p-3 rounded-sm border border-line bg-accent-soft">
                  <div className="flex justify-between mb-1 text-xs text-muted">
                    <span>{pullProgress.status}</span>
                    <span>
                      {Math.round(((pullProgress.completed ?? 0) / (pullProgress.total ?? 1)) * 100)}%
                    </span>
                  </div>
                  <div className="w-full bg-line rounded-full h-1.5">
                    <div
                      className="bg-accent h-1.5 rounded-full"
                      style={{
                        width: Math.min(
                          100,
                          Math.round(
                            ((pullProgress.completed ?? 0) /
                              (pullProgress.total ?? 1)) *
                              100
                          )
                        ),
                      }}
                    ></div>
                  </div>
                </div>
              )}

              <div className="mt-3 flex gap-2">
                <input
                  id="pull-model-name"
                  className="flex-1 settings-input"
                  type="text"
                  placeholder="Enter model name to pull (e.g. qwen3.5-9b)"
                  value={pullInput}
                  onChange={(e) => setPullInput(e.target.value)}
                />
                <button
                  type="button"
                  className="send-btn"
                  onClick={() => {
                    if (pullInput.trim()) {
                      handlePull(pullInput.trim());
                      setPullInput('');
                    }
                  }}
                >
                  Pull
                </button>
              </div>
            </div>
          </div>
        )}

        {showResult && (
          <div className="mt-4 p-3 rounded-sm border border-line bg-surface">
            <div className="font-medium text-ink mb-1">{showResult.name}</div>
            <pre className="text-xs font-mono text-muted overflow-x-auto max-h-[300px]">{JSON.stringify(showResult, null, 2)}</pre>
          </div>
        )}

        <div className="modal-actions">
          <button type="button" className="icon-btn" onClick={onClose}>
            Cancel
          </button>
          <button
            type="button"
            className="send-btn"
            onClick={handleSave}
            disabled={tab === 'connection' && !values.apiBaseUrl.trim()}
          >
            Save
          </button>
        </div>
      </div>
    </div>
  );
}
