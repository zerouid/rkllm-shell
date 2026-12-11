import type { Conversation } from '../types';

interface SidebarProps {
  conversations: Conversation[];
  activeId: string | null;
  collapsed: boolean;
  onSelect: (id: string) => void;
  onNew: () => void;
  onCollapseToggle: () => void;
  onSettings: () => void;
  onDelete?: (id: string) => void;
}

export function Sidebar({
  conversations,
  activeId,
  collapsed,
  onSelect,
  onNew,
  onCollapseToggle,
  onSettings,
  onDelete,
}: SidebarProps) {
  return (
    <aside
      className={`sidebar ${collapsed ? 'collapsed' : ''}`}
      aria-label="Conversations"
    >
      <div className="flex items-center gap-2 p-3 border-b border-line bg-surface">
        {!collapsed && (
          <span className="font-serif text-xl font-semibold text-ink tracking-tight">
            Lab Bench
          </span>
        )}
        <button
          type="button"
          className="icon-btn ml-auto"
          aria-label={collapsed ? 'Expand sidebar' : 'Collapse sidebar'}
          onClick={onCollapseToggle}
          title={collapsed ? 'Expand sidebar' : 'Collapse sidebar'}
        >
          {collapsed ? '◀' : '▶'}
        </button>
      </div>

      <div className="flex-1 overflow-y-auto p-2 space-y-1">
        <button
          type="button"
          className={`w-full flex items-center gap-2 px-3 py-2 rounded-sm text-sm font-medium transition-colors ${
            !collapsed
              ? 'bg-accent text-white'
              : 'bg-surface text-ink border border-line hover:bg-accent-soft'
          }`}
          onClick={onNew}
          title="New conversation"
          aria-label="New conversation"
        >
          <span aria-hidden="true">✚</span>
          {!collapsed && <span>New conversation</span>}
        </button>

        <div className="mt-3">
          {!collapsed && (
            <h3 className="text-xs text-muted font-semibold mb-2 uppercase tracking-wider ml-2">
              Recent
            </h3>
          )}
          {conversations.length === 0 && !collapsed && (
            <p className="text-xs text-muted ml-2">No conversations yet.</p>
          )}
          {conversations.map((c) => {
            const active = c.id === activeId;
            return (
              <div
                key={c.id}
                className="group relative"
              >
                <button
                  type="button"
                  className={`w-full flex items-center gap-2 px-3 py-2 rounded-sm text-sm text-left transition-colors ${
                    active
                      ? 'bg-accent text-white'
                      : 'hover:bg-accent-soft text-ink'
                  }`}
                  onClick={() => onSelect(c.id)}
                  aria-pressed={active}
                  title={c.title}
                >
                  <span className={`truncate ${!collapsed ? 'flex-1' : ''}`}>
                    {c.title}
                  </span>
                  {active && (
                    <span className="w-1.5 h-1.5 rounded-full bg-accent" aria-hidden="true" />
                  )}
                </button>
                {onDelete && !collapsed && (
                  <button
                    type="button"
                    className="absolute right-1 top-1 opacity-0 group-hover:opacity-100 p-1 rounded text-error hover:bg-error/10 transition-opacity"
                    aria-label={`Delete ${c.title}`}
                    onClick={(e) => {
                      e.stopPropagation();
                      onDelete!(c.id);
                    }}
                  >
                    🗑️
                  </button>
                )}
              </div>
            );
          })}
        </div>
      </div>

      <div className="p-3 border-t border-line bg-surface">
        <button
          type="button"
          className={`w-full flex items-center gap-2 px-3 py-2 rounded-sm text-sm font-medium transition-colors border border-line bg-surface text-ink hover:bg-accent-soft`}
          onClick={onSettings}
          title="Settings"
          aria-label="Settings"
        >
          <span aria-hidden="true">⚙</span>
          {!collapsed && <span>Settings</span>}
        </button>
      </div>
    </aside>
  );
}
