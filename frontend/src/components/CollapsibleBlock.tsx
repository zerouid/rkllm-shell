import { useState } from 'react';

export function CollapsibleBlock({
  title,
  open = false,
  children,
}: {
  title: string;
  open?: boolean;
  children: React.ReactNode;
}) {
  const [isOpen, setIsOpen] = useState(open);

  return (
    <details
      className="collapsible"
      open={isOpen}
      onToggle={(e) => setIsOpen(e.currentTarget.open)}
    >
      <summary className="relative">
        <span>{title}</span>
        <span className={`chevron ${isOpen ? 'rotate-90' : ''}`}>▾</span>
      </summary>
      <div className="collapsible-content">{children}</div>
    </details>
  );
}
