import { useCallback } from 'react';
import type { OllamaModel } from '../lib/ollamaClient';

interface HeaderProps {
  models: OllamaModel[];
  selectedModel: string | null;
  connectionStatus: 'connected' | 'offline' | 'connecting';
  onModelChange: (modelId: string) => void;
  onSettings: () => void;
  onRefreshModels: () => void;
  onModelManager: () => void;
  onMetricsToggle: () => void;
  onFullscreenToggle?: () => void;
  isFullscreen?: boolean;
}

export function Header({
  models,
  selectedModel,
  connectionStatus,
  onModelChange,
  onSettings,
  onRefreshModels,
  onModelManager,
  onMetricsToggle,
  onFullscreenToggle,
  isFullscreen,
}: HeaderProps) {
  const handleModelChange = useCallback(
    (e: React.ChangeEvent<HTMLSelectElement>) => {
      onModelChange(e.target.value);
    },
    [onModelChange]
  );

  const statusColors: Record<'connected' | 'offline' | 'connecting', string> = {
    connected: 'text-ok',
    offline: 'text-error',
    connecting: 'text-muted',
  };
  const statusDots: Record<'connected' | 'offline' | 'connecting', string> = {
    connected: 'bg-ok',
    offline: 'bg-error',
    connecting: 'bg-muted',
  };
  const statusLabels: Record<'connected' | 'offline' | 'connecting', string> = {
    connected: 'Connected',
    offline: 'Offline',
    connecting: 'Connecting…',
  };

  return (
    <header
      className="flex items-center justify-between gap-3 px-4 py-3 border-b border-line bg-surface shrink-0 z-10"
    >
      <div className="flex items-center gap-4">
        <span className="font-display text-xl font-semibold text-ink tracking-tight">
          Lab Bench
        </span>

        <div className="flex items-center gap-2 border border-line rounded-md bg-surface px-2 py-1">
          <label className="text-xs text-muted font-sans">Model</label>
          <select
            className="bg-transparent border-none text-sm text-ink focus:outline-none focus:ring-0 cursor-pointer appearance-none"
            value={selectedModel ?? ''}
            onChange={handleModelChange}
            disabled={models.length === 0}
          >
            {models.map((m) => (
              <option key={m.name} value={m.model ?? m.name}>
                {m.name}
              </option>
            ))}
          </select>
          {models.length === 0 && (
            <span className="text-xs text-muted">No models</span>
          )}
          <button
            type="button"
            className="p-1 text-muted hover:text-accent transition-colors"
            aria-label="Refresh models"
            onClick={onRefreshModels}
            title="Refresh models"
          >
            ↻
          </button>
        </div>

        <div className="flex items-center gap-1.5 px-2 py-1 border border-line rounded-md bg-surface text-xs">
          <span
            className={`w-1.5 h-1.5 rounded-full ${statusDots[connectionStatus]}`}
            aria-hidden="true"
          />
          <span className={`${statusColors[connectionStatus]} font-medium`}>
            {statusLabels[connectionStatus]}
          </span>
        </div>
      </div>

      <div className="flex items-center gap-2">
        <button
          type="button"
          className="icon-btn"
          aria-label="Settings"
          onClick={onSettings}
          title="Settings"
        >
          ⚙
        </button>
        <button
          type="button"
          className="icon-btn"
          aria-label="Model Manager"
          onClick={onModelManager}
          title="Model Manager"
        >
          📦
        </button>
        {onFullscreenToggle && (
          <button
            type="button"
            className="icon-btn"
            aria-label={isFullscreen ? 'Exit fullscreen' : 'Toggle fullscreen'}
            onClick={onFullscreenToggle}
            title={isFullscreen ? 'Exit fullscreen' : 'Toggle fullscreen'}
          >
            {isFullscreen ? '⤡' : '⤢'}
          </button>
        )}
        <button
          type="button"
          className="icon-btn"
          aria-label="Runtime metrics"
          onClick={onMetricsToggle}
          title="Runtime metrics"
        >
          ⬡
        </button>
      </div>
    </header>
  );
}
