/**
 * Apply the UI theme to the document element.
 * Reads from localStorage (rkllm_theme) and falls back to
 * prefers-color-scheme when set to "system".
 */
export function applyTheme(theme: 'light' | 'dark' | 'system'): void {
  const html = document.documentElement;
  html.classList.remove('dark');
  if (theme === 'dark') {
    html.classList.add('dark');
  } else if (theme === 'system') {
    if (window.matchMedia('(prefers-color-scheme: dark)').matches) {
      html.classList.add('dark');
    }
  }
}
