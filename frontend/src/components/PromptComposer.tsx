import { useRef, useState } from 'react';
import type { FileAttachment } from '../types';
import { FileChip } from './FileChip';

interface PromptComposerProps {
  onSend: (text: string, files: FileAttachment[]) => void;
  onStop: () => void;
  onAttach: (files: File[]) => void;
  isGenerating: boolean;
  attachedFiles: FileAttachment[];
  onRemoveFile: (id: string) => void;
}

export function PromptComposer({
  onSend,
  onStop,
  onAttach,
  isGenerating,
  attachedFiles,
  onRemoveFile,
}: PromptComposerProps) {
  const [text, setText] = useState('');
  const [dragging, setDragging] = useState(false);
  const textareaRef = useRef<HTMLTextAreaElement>(null);
  const fileInputRef = useRef<HTMLInputElement>(null);

  const handleAttachClick = () => {
    fileInputRef.current?.click();
  };

  const handleFileChange = (e: React.ChangeEvent<HTMLInputElement>) => {
    const files = Array.from(e.target.files ?? []);
    if (files.length) onAttach(files);
    e.target.value = ''; // reset so same file can be re-selected
  };

  const handleDrop = (e: React.DragEvent<HTMLDivElement>) => {
    e.preventDefault();
    setDragging(false);
    const files = Array.from(e.dataTransfer.files ?? []);
    if (files.length) onAttach(files);
  };

  const handleKeyDown = (e: React.KeyboardEvent<HTMLTextAreaElement>) => {
    if (e.key === 'Enter' && !e.shiftKey && !isGenerating) {
      e.preventDefault();
      onSend(text, attachedFiles);
      setText('');
      textareaRef.current?.focus();
    }
  };

  const handleSend = () => {
    if (!text.trim() && attachedFiles.length === 0) return;
    onSend(text, attachedFiles);
    setText('');
  };

  const disabled = !text.trim() && attachedFiles.length === 0;

  return (
    <div className="composer">
      {/* Attached files row */}
      {attachedFiles.length > 0 && (
        <div className="flex flex-wrap gap-2 p-3 border-b border-line bg-surface/50">
          {attachedFiles.map((f) => (
            <FileChip key={f.id} file={f} onRemove={onRemoveFile} />
          ))}
        </div>
      )}

      <div className="p-3">
        <div
          className="relative"
          onDragOver={(e) => { e.preventDefault(); setDragging(true); }}
          onDragLeave={() => setDragging(false)}
          onDrop={handleDrop}
        >
          <textarea
            ref={textareaRef}
            id="promptInput"
            className="composer-textarea"
            placeholder="Ask your question…"
            value={text}
            onChange={(e) => setText(e.target.value)}
            onKeyDown={handleKeyDown}
            rows={2}
            aria-label="Prompt"
          />
          {dragging && (
            <span className="absolute inset-0 flex items-center justify-center border-2 border-dashed border-accent rounded-md bg-accent/10 text-accent font-medium text-sm">
              Drop files here
            </span>
          )}
          <button
            type="button"
            className="icon-btn absolute left-3 bottom-3"
            aria-label="Attach files or images"
            onClick={handleAttachClick}
            title="Attach files"
          >
            📎
          </button>
          <input
            ref={fileInputRef}
            type="file"
            multiple
            accept="text/*,.txt,.md,.py,.js,.json,.yaml,.yml,.html,.css,.xml,.log,.sh,.c,.cpp,.h,.java,.go,.rs,.php,.rb,.swift,.kt,.ts,.tsx,.jsx,.sql,.csv,.r,image/*,audio/*,.wav,.mp3"
            onChange={handleFileChange}
            className="hidden"
            aria-hidden="true"
          />
          <div className="composer-actions">
            <button
              type="button"
              className="icon-btn"
              aria-label="Stop generation"
              disabled={!isGenerating}
              onClick={onStop}
              title="Stop generation"
            >
              ⏹
            </button>
            <button
              type="button"
              className="send-btn"
              disabled={disabled || isGenerating}
              onClick={handleSend}
              title="Send message (Enter)"
            >
              Send
            </button>
          </div>
        </div>
      </div>
    </div>
  );
}
