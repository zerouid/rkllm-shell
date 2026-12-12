import type { FileAttachment } from '../types';

const ICONS: Record<FileAttachment['type'], string> = {
  text: '📄',
  image: '🖼️',
  audio: '🔊',
  other: '📎',
};

export function FileChip({
  file,
  onRemove,
}: {
  file: FileAttachment;
  onRemove: (id: string) => void;
}) {
  const icon = ICONS[file.type];
  const sizeKB = (file.size / 1024).toFixed(1);

  return (
    <div
      className={`file-chip ${file.type === 'image' ? 'image' : ''}`}
      title={file.name}
    >
      <span aria-hidden="true">{icon}</span>
      <span
        className="truncate"
        title={file.name}
      >
        {file.name}
      </span>
      <span className="text-xs text-muted">{sizeKB} KB</span>
      <button
        type="button"
        className="remove"
        aria-label={`Remove ${file.name}`}
        onClick={() => onRemove(file.id)}
      >
        ×
      </button>
    </div>
  );
}
