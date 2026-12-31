import { useCallback, useState } from 'react';
import type { RuntimeProps } from '../types';

interface MetricsPanelProps {
  props: RuntimeProps | null;
  onClose: () => void;
}

const labelColors: Record<string, string> = {
  model: 'text-ink font-medium',
  kv_cache_size: 'text-ink font-medium',
  n_ctx: 'text-ink font-medium',
  threads: 'text-ink font-medium',
  n_session: 'text-ink font-medium',
  queue_size: 'text-ink font-medium',
  n_batch: 'text-ink font-medium',
  temp: 'text-ink font-medium',
  top_p: 'text-ink font-medium',
  repeat_penalty: 'text-ink font-medium',
  kv_cache_status: 'text-ink font-medium',
  capabilities: 'text-ink font-medium',
  realtime: 'text-ink font-medium',
  checkpoint: 'text-ink font-medium',
};

export function MetricsPanel({ props, onClose }: MetricsPanelProps) {
  const [expanded, setExpanded] = useState(false);

  const kvCacheStatus = useCallback(() => {
    if (!props) return '--';
    return props.kv_cache_size > 0
      ? `${props.kv_cache_size} positions`
      : 'empty';
  }, [props]);

  const capabilityChips = useCallback(() => {
    if (!props) return [];
    const caps = props.capabilities;
    const active: string[] = [];
    if (caps.function_calling) active.push('function calling');
    if (caps.json_schema) active.push('JSON schema');
    if (caps.image) active.push('image');
    if (caps.audio) active.push('audio');
    if (caps.input_streaming) active.push('input streaming');
    if (caps.linear_attention_checkpoint) active.push('checkpoint');
    if (caps.checkpoint_compiled) active.push('compiled ckpt');
    return active;
  }, [props]);

  if (!props) {
    return null;
  }

  return (
    <div
      className="fixed inset-0 z-40 flex items-end justify-end p-4 pointer-events-none"
      role="region"
      aria-label="Runtime metrics"
    >
      <div
        className="pointer-events-auto bg-surface border border-line rounded-lg shadow-xl w-80 overflow-hidden text-ink"
      >
        <div
          className="flex items-center justify-between px-4 py-3 border-b border-line bg-surface/50 cursor-pointer"
          onClick={() => setExpanded((e) => !e)}
          aria-expanded={expanded}
          aria-label="Toggle metrics panel"
        >
          <div className="flex items-center gap-2">
            <span className="text-xs text-muted" aria-hidden="true">
              ⬡
            </span>
            <span className="text-sm font-medium">Runtime Metrics</span>
          </div>
          <span
            className={`w-4 h-4 transition-transform duration-200 ${
              expanded ? 'rotate-180' : ''
            }`}
            aria-hidden="true"
          >
            ▾
          </span>
        </div>

        {expanded && (
          <div className="p-4 space-y-4">
            {/* Core model info */}
            <div className="grid grid-cols-2 gap-3 text-xs">
              <div className="border border-line rounded-sm p-2">
                <div className="text-muted text-[10px] uppercase tracking-wider mb-1">Model</div>
                <div className="text-ink font-mono truncate">{props.model}</div>
              </div>
              <div className="border border-line rounded-sm p-2">
                <div className="text-muted text-[10px] uppercase tracking-wider mb-1">Platform</div>
                <div className="text-ink font-mono">{props.target_platform}</div>
              </div>
              <div className="border border-line rounded-sm p-2">
                <div className="text-muted text-[10px] uppercase tracking-wider mb-1">Build</div>
                <div className="text-ink font-mono">{props.build_type}</div>
              </div>
              <div className="border border-line rounded-sm p-2">
                <div className="text-muted text-[10px] uppercase tracking-wider mb-1">Context</div>
                <div className="text-ink font-mono">{props.n_ctx.toLocaleString()}</div>
              </div>
            </div>

            {/* KV Cache */}
            <div className="border border-line rounded-sm p-3">
              <div className="flex items-center justify-between mb-2">
                <div className="text-xs text-muted font-medium">KV Cache</div>
                <span className="text-xs text-ink">{kvCacheStatus()}</span>
              </div>
              <div className="w-full bg-line/50 rounded-sm h-2 overflow-hidden">
                <div
                  className="bg-ok h-full rounded-sm transition-all duration-500"
                  style={{
                    width: Math.min(
                      100,
                      Math.max(0, (props.kv_cache_size / props.n_ctx) * 100)
                    ),
                  }}
                />
              </div>
            </div>

            {/* Sampling & runtime params */}
            <div className="grid grid-cols-2 gap-3 text-xs">
              <div className="border border-line rounded-sm p-2">
                <div className="text-muted text-[10px] uppercase tracking-wider mb-1">Threads</div>
                <div className="text-ink font-mono">{props.threads}</div>
              </div>
              <div className="border border-line rounded-sm p-2">
                <div className="text-muted text-[10px] uppercase tracking-wider mb-1">Temperature</div>
                <div className="text-ink font-mono">{props.temp}</div>
              </div>
              <div className="border border-line rounded-sm p-2">
                <div className="text-muted text-[10px] uppercase tracking-wider mb-1">Top P</div>
                <div className="text-ink font-mono">{props.top_p}</div>
              </div>
              <div className="border border-line rounded-sm p-2">
                <div className="text-muted text-[10px] uppercase tracking-wider mb-1">Repeat Penalty</div>
                <div className="text-ink font-mono">{props.repeat_penalty}</div>
              </div>
              <div className="border border-line rounded-sm p-2">
                <div className="text-muted text-[10px] uppercase tracking-wider mb-1">Sessions</div>
                <div className="text-ink font-mono">{props.n_session}</div>
              </div>
              <div className="border border-line rounded-sm p-2">
                <div className="text-muted text-[10px] uppercase tracking-wider mb-1">Queue Size</div>
                <div className="text-ink font-mono">{props.queue_size}</div>
              </div>
            </div>

            {/* Capabilities */}
            <div className="border border-line rounded-sm p-3">
              <div className="text-xs text-muted font-medium mb-2">Capabilities</div>
              <div className="flex flex-wrap gap-1.5">
                {capabilityChips().length > 0 ? (
                  capabilityChips().map((chip) => (
                    <span
                      key={chip}
                      className="text-[10px] px-2 py-0.5 rounded border border-line/50 bg-line/25 text-muted"
                    >
                      {chip}
                    </span>
                  ))
                ) : (
                  <span className="text-[10px] text-muted">none enabled</span>
                )}
              </div>
            </div>

            {/* Realtime & checkpoint */}
            <div className="grid grid-cols-2 gap-3 text-xs">
              <div className="border border-line rounded-sm p-2">
                <div className="text-muted text-[10px] uppercase tracking-wider mb-1">Realtime</div>
                <div className="text-ink font-mono">
                  {props.realtime.enabled ? 'enabled' : 'disabled'}
                </div>
              </div>
              <div className="border border-line rounded-sm p-2">
                <div className="text-muted text-[10px] uppercase tracking-wider mb-1">Checkpoint</div>
                <div className="text-ink font-mono">
                  {props.checkpoint.enabled ? 'enabled' : 'disabled'}
                </div>
              </div>
            </div>

            <div className="pt-2 border-t border-line/50">
              <button
                type="button"
                className="w-full text-xs text-accent underline underline-offset-2 hover:text-accent-hover py-1.5"
                onClick={onClose}
              >
                Close
              </button>
            </div>
          </div>
        )}
      </div>
    </div>
  );
}
