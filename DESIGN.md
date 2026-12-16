# Lab Bench Design System

AI agent workbench SPA — local/edge LLM inference on Rockchip NPU hardware, with Ollama model management and OpenAI-compatible streaming chat.

**Subject:** Lab Bench — a single-page workbench for conversing with AI agents, managing Ollama models, and inspecting tool calls.  
**Audience:** developers and embedded engineers running models on-device.  
**Primary job:** chat with streaming agents, pull/delete/list Ollama models, reassemble and inspect OpenAI tool-call chunks in collapsible accordions, and send prompts with attachments — all client-side state persisted in `localStorage`.

This document is the single source of truth for the UI's visual design. Implementers should follow the tokens and component specs here exactly; deviations require updating this file.

---

## 1. Design plan

### Color — dark-first "ink & blueprint"

Grounded in the subject: dark-room engineering vernacular (deep slate paper, warm ink text, blueprint accent lines), local/edge AI (grounded, not cloud-pastel). Dark mode is the primary design; light mode is a derived inversion. One accent only: deep blue (#1D4ED8). Everything else stays quiet.

**Dark mode (primary)**

| Token | Hex | Role |
|-------|-----|------|
| `--color-paper` | `#0F172A` | Page base — deep slate (not near-black `#0B0B0B`/`#111`) |
| `--color-surface` | `#1E293B` | Raised panels, message bubbles, modal |
| `--color-line` | `#334155` | Borders, dividers, rules |
| `--color-ink` | `#F8FAFC` | Primary text — near-white (not sterile `#FFF`) |
| `--color-accent` | `#1D4ED8` | Primary actions, user message bubbles, active states (deep blue — white text 4.8:1 ✓) |
| `--color-accent-hover` | `#1E40AF` | Slightly darker accent for button hover states |
| `--color-accent-soft` | `#1E3A8A` | Tinted accent backgrounds, hover states on dark |

**Light mode (derived)**

| Token | Hex | Role |
|-------|-----|------|
| `--color-paper` | `#F8FAFC` | Page base — cool light slate (not cream) |
| `--color-surface` | `#FFFFFF` | Raised panels, message bubbles, modal |
| `--color-line` | `#E2E8F0` | Borders, dividers, rules |
| `--color-ink` | `#0F172A` | Primary text — near-black |
| `--color-accent` | `#1D4ED8` | Primary actions, user message bubbles, active states (deep blue — white text 4.8:1 ✓) |
| `--color-accent-hover` | `#1E40AF` | Slightly darker accent for button hover states |
| `--color-accent-soft` | `#DBEAFE` | Tinted accent backgrounds, hover states |

**Functional tokens** (used sparingly, both modes)

| Token | Light | Dark | Role |
|-------|-------|------|------|
| `--color-muted` | `#64748B` | `#94A3B8` | Secondary labels, timestamps, captions, connection status text |
| `--color-error` | `#B3402E` | `#D87A62` | Connection offline, errors, delete actions |
| `--color-ok` | `#3A7D44` | `#5FA866` | Connection online, success states |
| `--color-progress-bg` | `#E2E8F0` | `#334155` | NDJSON pull progress bar track |
| `--color-progress-fill` | `#1D4ED8` | `#1D4ED8` | NDJSON pull progress bar fill (accent) |

Contrast floor: normal text ≥ 4.5:1 against its background; large text ≥ 3:1; accent buttons pass AA for their chosen text color. User message bubbles use `--color-accent` background with white text (4.8:1 in both modes).

### Type

Two families, clearly differentiated; monospace reserved for machine content (code, tool-call JSON, file contents) — never used as a decorative small-data label.

| Role | Family | Classification | Use |
|------|--------|----------------|-----|
| Display | Source Serif 4 | Serif | App name, section headers, the one typographic personality moment |
| Body/UI | IBM Plex Sans | Sans | Messages, buttons, labels, composer, dropdowns |
| Code | IBM Plex Mono | Monospace | Tool-call accordion JSON, reasoning, inline code, model details |

Type scale (base 16px, ratio 1.25 / major third):

| Step | Size | Use |
|------|------|-----|
| `--text-xs` | 0.75rem (12px) | Captions, file sizes, progress percentages |
| `--text-sm` | 0.875rem (14px) | Metadata, chip labels, dropdown text |
| `--text-base` | 1rem (16px) | Message body, composer placeholder |
| `--text-lg` | 1.25rem (20px) | Message role labels, header items |
| `--text-xl` | 1.5625rem (25px) | Section headers |
| `--text-2xl` | 1.953rem (31px) | App display name |
| `--text-3xl` | 2.441rem (39px) | Hero/landing headline, if ever added |

Line-height: sans 1.5, serif 1.65. Line length capped at ~72 characters for body copy; message bubbles max ~60ch. All copy sentence case. No tracked-out ALL-CAPS eyebrows, no middle-dot meta strings, no "WORD — fragment" labels, no trailing `→` on buttons.

### Layout

Three-zone shell: top header (sticky), central scrollable chat viewport, bottom sticky composer. Left-aligned content throughout — never justified. User messages flip to the right; assistant/tool messages stay left.

ASCII wireframe (desktop):

```
┌─────────────────────────────────────────────────────────────────────────┐
│ Lab Bench  [▾ qwen3.5-9b]  ● connected  ⚙  ?  ⤢                    │  header (sticky top)
├─────────────────┬───────────────────────────────────────────────────────┤
│                 │                                                       │
│  ☰ Sessions     │  ●  You told the agent to refactor...                 │  collapsible sidebar (left)
│                 │                                                       │
│  ── recent ──   │         ○  Calling tool: edit_file { path... }       │  tool-call accordion (collapsed ▾)
│                 │              [═══ reasoning ═══]                      │  reasoning accordion (collapsed ▾)
│                 │                                                       │
│                 │        [chip: parser.rs] [chip: log.txt ▾]           │  file chips under message
│                 │                                                       │
│                 │         ○  Done. See the diff above.                 │  assistant message (left)
│                 │                                                       │
│                 │                                          ●  Looks good│  user message (right)
│                 │                                                       │
│                 │                                                       │  chat area (scrolls)
├─────────────────┴───────────────────────────────────────────────────────┤
│  [parser.rs] [log.txt]  [✎ Ask about the diff…↗]  [Send] [⏹]           │  sticky composer (bottom)
└─────────────────────────────────────────────────────────────────────────┘
```

Mobile: single column, sidebar collapses to icon-only drawer, header compresses, composer textarea grows for touch, bubbles widen to ~90vw.

### Principles

1. **Dark-first workbench.** Dark mode is the primary, considered design; light mode is a faithful inversion, not an afterthought. Warm deep charcoal page base, never near-black.
2. **One accent.** Petrol teal is the only saturated color — used for the model selector, connection indicator, send button, active states, and progress bar fills. Nothing else competes.
3. **Typography carries personality.** Source Serif 4 for the app name; IBM Plex Sans for the interface; IBM Plex Mono strictly for machine content. Type treatment is active, not neutral delivery.
4. **Everything agent-related is collapsible.** Tool calls and reasoning live in accordion cards (OpenAI `tool_calls` reassembled by `index`); sessions live in a collapsible sidebar. The user chooses when to expand.
5. **Messages differ by role, not wrapper.** Assistant vs. user vs. tool are distinguished by alignment and color, not by wrapping every bubble in the same rounded card.
6. **Model management is first-class.** The Model Manager modal lists Ollama models with NDJSON pull progress bars — pulling a model is a visible, participatory action, not a silent background task.
7. **Accessibility is a constraint.** Visible focus rings, reduced-motion respected, WCAG contrast, responsive to mobile, semantic HTML.

---

## 2. Review against the brief (generic-default check)

| Generic default | My choice for this brief | Reason |
|-----------------|--------------------------|--------|
| Light-first palette, dark as afterthought | Dark-first: dark tokens defined as primary, light derived | Matches "dark-first palette" requirement; dark room fits edge/NPU workbench |
| Warm cream `#F4F1EA` + terracotta `#D97757` | Warm deep charcoal `#12100E` + petrol teal `#8FB7BE` | Avoids the Claude-interaction cream/terracotta tell |
| Near-black `#0B0B0B`/`#111` + acid-green | Warm deep charcoal + petrol teal | Distinct from near-black/acid-green tell |
| SaaS-card kit: identical rounded bubbles, soft grey shadows | Role-differentiated bubbles, borders over shadows, no uniform shadow | Avoids one-border-radius-on-everything default |
| Header is just a title | Header has Ollama model selector dropdown + connection status indicator | Required component; model management is first-class |
| Tool calls shown inline or hidden | Collapsible accordion cards per OpenAI `tool_calls` index | Required: name, JSON arguments, results |
| No model management | Model Manager modal with NDJSON pull progress bars | Required component |
| ALL-CAPS eyebrows, middle-dot metas, trailing `→` | Sentence case, no glue labels, plain button text | Removes template chrome |

---

## 3. Design tokens (CSS custom properties)

```css
/* Dark mode first — the primary design */
:root {
  --color-paper: #12100E;
  --color-surface: #1A1712;
  --color-line: #2B2721;
  --color-ink: #EAE9E3;
  --color-accent: #8FB7BE;
  --color-accent-hover: #7aa3ad;
  --color-accent-soft: #243234;
  --color-muted: #A6A196;
  --color-error: #D87A62;
  --color-ok: #5FA866;
  --color-progress-bg: #2B2721;
  --color-progress-fill: #8FB7BE;

  --font-display: "Source Serif 4", ui-serif, Georgia, serif;
  --font-body: "IBM Plex Sans", ui-sans-serif, system-ui, sans-serif;
  --font-code: "IBM Plex Mono", ui-monospace, Menlo, monospace;

  --text-xs: 0.75rem;
  --text-sm: 0.875rem;
  --text-base: 1rem;
  --text-lg: 1.25rem;
  --text-xl: 1.5625rem;
  --text-2xl: 1.953rem;
  --text-3xl: 2.441rem;

  --leading-sans: 1.5;
  --leading-serif: 1.65;

  --space-1: 0.25rem;
  --space-2: 0.5rem;
  --space-3: 0.75rem;
  --space-4: 1rem;
  --space-5: 1.5rem;
  --space-6: 2rem;
  --space-8: 3rem;

  --radius-sm: 6px;
  --radius-md: 10px;
  --radius-lg: 14px;

  --transition-fast: 120ms ease;
}

/* Light mode — derived inversion */
@media (prefers-color-scheme: light) {
  :root {
    --color-paper: #F4F5F7;
    --color-surface: #FFFFFF;
    --color-line: #E4E7EB;
    --color-ink: #121418;
    --color-accent: #2F6B7A;
    --color-accent-hover: #245863;
    --color-accent-soft: #DCE8EC;
    --color-muted: #6B7078;
    --color-error: #B3402E;
    --color-ok: #3A7D44;
    --color-progress-bg: #E4E7EB;
    --color-progress-fill: #2F6B7A;
  }
}

body.dark, [data-theme="dark"] {
  /* manual override forces dark tokens regardless of OS preference */
}
```

Apply `color-scheme: light dark` on `<html>` so form controls and scrollbars follow the mode.

---

## 4. Component specs

### 4.1 Collapsible session sidebar

Left rail, collapsible to an icon-only narrow strip. Persists collapsed state in `localStorage`.

**Open state**
- Width: fixed (e.g. `256px`), `border-right: 1px solid var(--color-line)`, background `var(--color-surface)`.
- Top: app wordmark (Source Serif 4, display role, `--text-2xl`) + collapse toggle.
- Sessions list: "New session" button (accent-filled when open), then "Recent" section with session entries.
- Each session entry: left-aligned text, `--text-sm`, active session tinted with `--color-accent` background + `--color-ink` text; inactive entries hover to `--color-accent-soft`. Active session gets a small accent dot.
- Delete action per session: small error-styled button, visible on hover.
- Bottom: Settings gear button.

**Collapsed state**
- Width shrinks to ~`64px`; wordmark and session titles hidden; only icons shown. Tooltips on hover for clarity.

**Alignment**: all sidebar text left-aligned; list items full-width.

### 4.2 Top header

Sticky full-width bar at the top of the shell, `border-bottom: 1px solid var(--color-line)`, background `var(--color-surface)`.

Left to right:
1. App wordmark (Source Serif 4, `--text-xl`, `--color-ink`).
2. **Ollama model selector dropdown**: labeled "Model", shows current model ID (e.g. `qwen3.5-9b`), opens a list of available models from `GET /api/tags`. Styled as a button with `--text-sm` text, `--color-line` border, `--color-surface` background; chevron down on right. Selected model gets accent text color.
3. **Connection status indicator**: filled dot (`8px`, `border-radius: 50%`) + text label. `--color-ok` dot + "connected" when online; `--color-error` dot + "offline" when offline. Text `--text-xs`, `--color-muted`.
4. Spacer (flex: 1).
5. Settings gear icon button, help icon button, fullscreen toggle.

No ALL-CAPS labels; dropdown uses sentence case.

### 4.3 Message bubbles with collapsible OpenAI tool-call accordions

Every message is a `li.message` inside the scrollable chat viewport. Roles: `assistant`, `user`, `tool`, `system`.

**Shared rules**
- `max-width: 60ch`; `padding: var(--space-3) var(--space-4)`; `border-radius: var(--radius-md)`; `border: 1px solid var(--color-line)`; `line-height: var(--leading-sans)`.
- Content left-aligned inside the bubble; no justified text.
- No uniform soft shadow; elevation from border + surface contrast only.

**Assistant (left)**
- `background: var(--color-surface)`; `color: var(--color-ink)`; `margin-right: auto` (pinned left).

**User (right)**
- `background: var(--color-accent)`; text color per mode; `margin-left: auto` (pinned right).
- `border-bottom-right-radius: 2px` — the "tail" indicates authorship, structural not decorative.

**Tool / system (left, smaller)**
- `background: var(--color-accent-soft)`; `color: var(--color-ink)`; `font-size: var(--text-sm)`; `border-style: dashed` — dashed structurally signals machine-generated.

**Role label**
- `--text-xs`, `--color-muted`, sentence case, above the bubble ("Assistant", "You", "tool: edit_file"), no colon, no ALL CAPS.

**Metadata** (timestamp)
- `--text-sm`, `--color-muted`, beneath the bubble.

**Collapsible tool-call accordions** (within assistant messages)
OpenAI `tool_calls` are reassembled by `index` across streamed chunks; each index renders once as an accordion card.

**Markup pattern**
```html
<details class="accordion accordion--tool">
  <summary>Tool: edit_file — parser.rs</summary>
  <div class="accordion-body">
    <pre><code>…JSON arguments…</code></pre>
  </div>
</details>
<details class="accordion accordion--reasoning">
  <summary>Reasoning</summary>
  <div class="accordion-body">
    <pre><code>…trace…</code></pre>
  </div>
</details>
```

**Styling rules**
- `.accordion { border: 1px solid var(--color-line); background: var(--color-surface); border-radius: var(--radius-md); overflow: hidden; margin: var(--space-3) 0; }`
- `summary { padding: var(--space-3) var(--space-4); cursor: pointer; list-style: none; font: var(--text-sm) var(--font-body); display: flex; align-items: center; justify-content: space-between; }` — default disclosure triangle removed; replaced with CSS-generated `▸`/`▾` chevron that rotates 90° on `details[open]`.
- Chevron: `--color-muted`, `transition-transform`.
- `.accordion-body { padding: var(--space-3) var(--space-4); border-top: 1px solid var(--color-line); }`
- Inner code: `--font-code`, `--text-xs`, `line-height: 1.55`, `overflow-x: auto`, `max-height: 40vh`.
- No "Show/Hide" labels — the chevron is the affordance; summary text names the block.

### 4.4 Sticky prompt composer

Fixed/sticky to the bottom of the viewport, always reachable while scrolling long replies.

**Structure**
```
[file chips row]      ← attached files, hidden when empty
[textarea↗] [attach] [send] [stop]
```

**Styling rules**
- `position: sticky; bottom: 0`; background `var(--color-surface)`; `border-top: 1px solid var(--color-line)`; padding `var(--space-3) var(--space-4)`; z-index above chat, below toasts.
- Mobile: `position: fixed` with `bottom: env(safe-area-inset-bottom)`.
- Textarea: `flex: 1`; `min-height: 2.5rem`; `max-height: 12rem`; `resize: vertical`; `font: var(--text-base) var(--font-body)`; `color: var(--color-ink)`; background `var(--color-paper)` / `var(--color-surface)`; `border: 1px solid var(--color-line)`; `border-radius: var(--radius-md)`; padding `var(--space-2) var(--space-3)`.
  - Focus: `border-color: var(--color-accent)`; `box-shadow: 0 0 0 3px var(--color-accent-soft)`; no outline.
  - Placeholder: `--color-muted`, sentence case ("Ask about the diff…").
- Attach button: `36×36px`, `--radius-sm`, transparent background, `--color-muted` text, `--color-line` border; hover → border `--color-accent`. `aria-label="Attach files"`.
- Send button: `--color-accent` background; text per mode; `border: none`; `--radius-md`; padding `0 var(--space-4)`; `font-weight: 600`; disabled: `opacity: 0.5`, `cursor: not-allowed`. Label "Send" — no `→`.
- Stop button: shown only while generating; `--color-error` background; text `#FFFFFF`; same shape as send. Label "Stop".
- Enter sends; Shift+Enter newline (standard, no label).

**File chips** (in composer)
- Row above textarea: `flex-wrap`, `gap: var(--space-2)`.
- Chip: `border: 1px solid var(--color-line)`; `background: var(--color-surface)`; `--radius-sm`; padding `var(--space-2) var(--space-3)`; inline-flex, gap `var(--space-2)`.
- Leading icon (`📄`/`🖼️`/`🔊`), name (ellipsized, `--text-sm`), size (`--text-xs`, `--color-muted`), remove button (`24×24px`, round, error-colored on hover, `×` icon).

**Empty state**
- Centered invitation: `--text-lg`, `--color-muted`, max 60ch: "Start a conversation. Pull a model, attach a file, or type a prompt." No illustration.

### 4.5 Model Manager modal

Opened from the header (gear → Models tab, or dedicated affordance). Lists Ollama models with NDJSON pull progress.

**Overlay**
- Fixed inset-0, `bg-black/40`, `backdrop-blur-sm`, z-index above composer.

**Panel**
- `background: var(--color-surface)`; `border: 1px solid var(--color-line)`; `--radius-lg`; padding `var(--space-5)`; max-width `560px`; max-height `85vh`; scrollable.
- Title: Source Serif 4, `--text-xl`, `--color-ink`.
- Tabbed: "Connection" / "Models" (accent-filled active tab).

**Models tab**
- List of models: each row `flex items-center justify-between`, `--radius-sm`, border, padding `var(--space-3)`, hover `--color-accent-soft`.
- Model name: `--text-sm`, `--color-ink`, truncate. Details (`parameter_size`, `quantization_level`): `--text-xs`, `--color-muted`.
- Actions per row: 👁 (show details), ⬇ (pull), 🗑 (delete, error-colored).
- Pull row: status text + progress bar (`--radius-full` track `--color-progress-bg`, fill `--color-progress-fill`, height `1.5px`), percentage `--text-xs`.
- "Pull model" input: `--text-sm`, `--color-line` border, `--radius-sm`; "Pull" button accent-filled.

**Connection tab**
- Base URL input (type url), Bearer Token input (type password), Model ID input.
- Hint text `--text-xs`, `--color-muted`, sentence case.

**Actions**
- Cancel (outline) + Save (accent-filled). Save disabled when Base URL empty on Connection tab.

---

## 5. Interaction & motion rules

- **Page load:** one fade-in (opacity 0→1, 300ms) of header + composer together. No staggered reveals.
- **Hover:** single property change (border or background) on interactive buttons/chips; no transforms, no scales, no new shadows.
- **Accordion open:** chevron rotates; body fades in (opacity only, no slide).
- **NDJSON pull progress:** bar fills incrementally as streamed chunks arrive; no looping spinner.
- **Reduced motion:** `@media (prefers-reduced-motion: reduce)` disables animations/transitions except instant focus states; accordions still open/close.
- **Focus:** visible `--color-accent` focus ring (3px, 2px offset) on every interactive element.
- **Responsive:** single column at all sizes; < 640px → header compresses, sidebar icon-only drawer, bubbles ~90vw, composer min-height grows for touch.

---

## 6. Intentionally out of scope

- No illustrations, no gradient washes as decoration, no "big number + small label + stats" hero.
- No numbered markers (01/02/03) — chat and model list are not sequences.
- No near-black `#0B0B0B`/`#111`; dark page is warm charcoal `#12100E`.
- No monospace as decorative small-data face.
- No ALL-CAPS labels, no middle-dot meta strings, no trailing arrows on buttons.
