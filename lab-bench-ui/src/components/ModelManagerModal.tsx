import { useCallback, useEffect, useRef, useState } from 'react';
import type { OllamaModel, OllamaShowResponse, OllamaPullProgress } from '../lib/ollamaClient';
import {
  listModels,
  showModel,
  pullModel,
  deleteModel,
  type OllamaClientOptions,
} from '../lib/ollamaClient';

interface ModelManagerModalProps {
  open: boolean;
  onClose: () => void;
  clientOptions: OllamaClientOptions;
  onModelSelected?: (modelName: string) => void;
}

function formatBytes(bytes: number): string {
  if (bytes === 0) return '0 B';
  const k = 1024;
  const sizes = ['B', 'KB', 'MB', 'GB', 'TB'];
  const i = Math.floor(Math.log(bytes) / Math.log(k));
  return parseFloat((bytes / Math.pow(k, i)).toFixed(2)) + ' ' + sizes[i];
}

export function ModelManagerModal({
  open,
  onClose,
  clientOptions,
  onModelSelected,
}: ModelManagerModalProps) {
  if (!open) return null;

  const [models, setModels] = useState<OllamaModel[]>([]);
  const [loading, setLoading] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [pulling, setPulling] = useState<string | null>(null);
  const [pullProgress, setPullProgress] = useState<OllamaPullProgress | null>(
    null
  );
  const [showing, setShowing] = useState<string | null>(null);
  const [showResult, setShowResult] = useState<OllamaShowResponse | null>(null);
  const [pullInput, setPullInput] = useState('');
  const [deleteConfirm, setDeleteConfirm] = useState<string | null>(null);

  const clientRef = useRef(clientOptions);
  useEffect(() => {
    clientRef.current = clientOptions;
  }, [clientOptions]);

  const loadModels = useCallback(async () => {
    setLoading(true);
    setError(null);
    try {
      const list = await listModels(clientRef.current);
      setModels(list);
    } catch (err) {
      setError(err instanceof Error ? err.message : 'Failed to list models');
    } finally {
      setLoading(false);
    }
  }, []);

  useEffect(() => {
    if (open) loadModels();
  }, [open, loadModels]);

  const handlePull = useCallback(
    async (name: string) => {
      setError(null);
      setPulling(name);
      setPullProgress(null);
      try {
        await pullModel(clientRef.current, name, (progress) => {
          setPullProgress(progress);
          if (progress.status === 'success') {
            setPulling(null);
            setPullProgress(null);
            loadModels();
          }
        });
        setPulling(null);
        setPullProgress(null);
        await loadModels();
      } catch (err) {
        setPulling(null);
        setPullProgress(null);
        setError(err instanceof Error ? err.message : 'Failed to pull model');
      }
    },
    [loadModels]
  );

  const handleDelete = useCallback(
    async (name: string) => {
      setDeleteConfirm(null);
      setError(null);
      try {
        await deleteModel(clientRef.current, name);
        await loadModels();
      } catch (err) {
        setError(err instanceof Error ? err.message : 'Failed to delete model');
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
        const details = await showModel(clientRef.current, name);
        setShowResult(details);
      } catch (err) {
        setError(err instanceof Error ? err.message : 'Failed to get model details');
      } finally {
        setShowing(null);
      }
    },
    []
  );

  const handleSavePull = useCallback(() => {
    if (!pullInput.trim()) return;
    handlePull(pullInput.trim());
    setPullInput('');
  }, [pullInput, handlePull]);

  return (
    <div
      className="fixed inset-0 z-50 flex items-center justify-center bg-black/40 backdrop-blur-sm"
      onClick={onClose}
      role="dialog"
      aria-modal="true"
    >
      <div
        className="bg-surface border border-line rounded-lg p-5 w-full max-w-2xl max-h-[85vh] overflow-y-auto text-ink"
        onClick={(e) => e.stopPropagation()}
      >
        <div className="flex items-center justify-between mb-4">
          <h2 className="text-lg font-display font-semibold text-ink">Model Manager</h2>
          <button
            type="button"
            className="icon-btn"
            onClick={onClose}
            title="Close"
          >
            ×
          </button>
        </div>

        {error && (
          <div className="mb-3 p-2 rounded-sm bg-error/10 text-error border border-error/20 text-sm">
            {error}
          </div>
        )}

        {/* Model list */}
        <div className="mb-4">
          <h3 className="text-sm font-sans font-semibold text-ink mb-2 uppercase tracking-wider">
            Installed models
          </h3>
          {loading ? (
            <div className="flex items-center gap-2 text-sm text-muted py-4">
              <span className="animate-spin rounded-full border-2 border-accent border-t-transparent"></span>
              Loading models…
            </div>
          ) : models.length === 0 ? (
            <p className="text-sm text-muted py-4">No models found.</p>
          ) : (
            <div className="space-y-1">
              {models.map((m) => {
                const quant = m.details?.quantization_level ?? '-';
                const paramSize = m.details?.parameter_size ?? '-';
                const isPulling = pulling === (m.model ?? m.name);
                const isShowing = showing === (m.model ?? m.name);
                return (
                  <div
                    key={m.name}
                    className="flex items-center justify-between gap-2 px-3 py-2 rounded-sm border border-line bg-surface hover:bg-accent-soft transition-colors"
                  >
                    <div className="flex items-center gap-3 flex-1 min-w-0">
                      <span className="text-sm font-medium text-ink truncate mr-2">
                        {m.name}
                      </span>
                      <span className="text-xs text-muted truncate mr-2">
                        {paramSize} • {quant}
                      </span>
                      <span className="text-xs text-muted truncate">
                        {formatBytes(m.size)}
                      </span>
                    </div>
                    <div className="flex items-center gap-1">
                      <button
                        type="button"
                        className="icon-btn text-xs p-1.5"
                        aria-label={`View details for ${m.name}`}
                        onClick={() => handleShow(m.model ?? m.name)}
                        disabled={isPulling || isShowing}
                        title="View details"
                      >
                        👁
                      </button>
                      <button
                        type="button"
                        className="icon-btn text-xs p-1.5"
                        aria-label={`Pull ${m.name}`}
                        onClick={() => handlePull(m.model ?? m.name)}
                        disabled={isPulling}
                        title="Pull model"
                      >
                        ⬇
                      </button>
                      <button
                        type="button"
                        className="icon-btn text-xs p-1.5 text-error hover:bg-error/10"
                        aria-label={`Delete ${m.name}`}
                        onClick={() => setDeleteConfirm(m.model ?? m.name)}
                        disabled={isPulling || isShowing}
                        title="Delete model"
                      >
                        🗑
                      </button>
                      {isPulling && (
                        <span className="text-[10px] text-muted">pulling…</span>
                      )}
                      {onModelSelected && (
                        <button
                          type="button"
                          className="icon-btn text-xs p-1.5 text-accent hover:bg-accent-soft"
                          onClick={() => onModelSelected(m.model ?? m.name)}
                          title="Use this model"
                        >
                          ✓
                        </button>
                      )}
                    </div>
                  </div>
                );
              })}
            </div>
          )}
        </div>

        {/* Pull new model */}
        <div className="border-t border-line pt-4 mb-3">
          <h3 className="text-sm font-sans font-semibold text-ink mb-2 uppercase tracking-wider">
            Pull a new model
          </h3>
          <div className="flex gap-2">
            <input
              id="pull-model-input"
              className="flex-1 settings-input"
              type="text"
              placeholder="e.g. qwen3.5-9b"
              value={pullInput}
              onChange={(e) => setPullInput(e.target.value)}
              onKeyDown={(e) => e.key === 'Enter' && handleSavePull()}
            />
            <button
              type="button"
              className="send-btn"
              disabled={!pullInput.trim() || pulling !== null}
              onClick={handleSavePull}
            >
              Pull
            </button>
          </div>
          {pullProgress && (
            <div className="mt-3 p-3 rounded-sm border border-line bg-accent-soft">
              <div className="flex justify-between mb-1 text-xs text-muted">
                <span>{pullProgress.status}</span>
                <span>
                  {pullProgress.total > 0
                    ? Math.round(
                        (pullProgress.completed / pullProgress.total) * 100
                      )
                    : 0
                  }%
                </span>
              </div>
              <div className="w-full bg-progress-bg rounded-full h-1.5">
                <div
                  className="bg-progress-fill h-1.5 rounded-full"
                  style={{
                    width: Math.min(
                      100,
                      Math.round(
                        (pullProgress.completed /
                          (pullProgress.total || 1)) *
                          100
                      )
                    ),
                  }}
                ></div>
              </div>
            </div>
          )}
        </div>

        {/* Model details */}
        {showResult && (
          <div className="border-t border-line pt-4">
            <h3 className="text-sm font-sans font-semibold text-ink mb-2 uppercase tracking-wider">
              Details: {showResult.name}
            </h3>
            <pre className="text-xs font-mono text-muted overflow-x-auto max-h-[300px] p-2 rounded-sm bg-surface/50 border border-line">{JSON.stringify(showResult, null, 2)}</pre>
          </div>
        )}

        <div className="modal-actions mt-5">
          <button type="button" className="icon-btn" onClick={onClose}>
            Close
          </button>
        </div>

        {/* Delete confirmation inline */}
        {deleteConfirm && (
          <div className="fixed inset-0 z-[60] flex items-center justify-center bg-black/50 backdrop-blur-sm" onClick={(e) => { if (e.target === e.currentTarget) setDeleteConfirm(null); }}>
            <div className="bg-surface border border-line rounded-lg p-5 w-full max-w-md text-ink" onClick={(e) => e.stopPropagation()}>
              <h3 className="font-semibold mb-2">Delete model</h3>
              <p className="text-sm text-muted mb-4">Delete "{deleteConfirm}"? This cannot be undone.</p>
              <div className="flex justify-end gap-2">
                <button type="button" className="icon-btn" onClick={() => setDeleteConfirm(null)}>
                  Cancel
                </button>
                <button type="button" className="send-btn" onClick={() => handleDelete(deleteConfirm)}>
                  Delete
                </button>
              </div>
            </div>
          </div>
        )}
      </div>
    </div>
  );
}
