# RKLLM SDK Design System

Static AI agent web UI for RKLLM Shell — local/edge LLM inference on Rockchip NPU hardware.

**Subject:** nChat ("The BROKE Team") — a browser chat front end for the RKLLM HTTP server.  
**Audience:** developers and embedded engineers running models on-device.  
**Primary job:** converse with AI agents, inspect agent tool calls and reasoning traces, attach files (code, logs, images), and send prompts — all on a single page, without an account or a cloud round-trip to a SaaS provider.

This document is the single source of truth for the UI's visual design. Implementers should follow the tokens and component specs here exactly; deviations require updating this file.

---

## 1. Design plan

### Color — "drafting bench"

Grounded in the subject: engineering/drafting vernacular (paper, ink, blueprint lines), local/edge AI (grounded, not cloud-pastel), beaver-builder industriousness (warm dark ink rather than cold void). One accent only: petrol teal. Everything else stays quiet.

**Light mode**

| Token | Hex | Role |
|-------|-----|------|
| `--ink` | `#121418` | Primary text, darkest element |
| `--paper` | `#F4F5F7` | Page base (cool light slate — not cream) |
| `--surface` | `#FFFFFF` | Raised panels, message bubbles |
| `--line` | `#E4E7EB` | Borders, dividers, rules |
| `--accent` | `#2F6B7A` | Primary actions, send button, active states (petrol teal) |
| `--accent-soft` | `#DCE8EC` | Tinted accent backgrounds, hover states |

**Dark mode**

| Token | Hex | Role |
|-------|-----|------|
| `--ink` | `#EAE9E3` | Primary text (warm off-white — not sterile #FFF) |
| `--paper` | `#12100E` | Page base (warm deep charcoal — not near-black `#0B0B0B`/`#111`) |
| `--surface` | `#1A1712` | Raised panels, message bubbles |
| `--line` | `#2B2721` | Borders, dividers, rules |
| `--accent` | `#8FB7BE` | Primary actions (lighter petrol teal for dark ground) |
| `--accent-soft` | `#243234` | Tinted accent backgrounds, hover states |

**Functional tokens** (used sparingly, both modes)

| Token | Light | Dark | Role |
|-------|-------|------|------|
| `--muted` | `#6B7078` | `#A6A196` | Secondary labels, timestamps, captions |
| `--error` | `#B3402E` | `#D87A62` | Connection offline, errors, delete actions |
| `--ok` | `#3A7D44` | `#5FA866` | Connection online, success toasts |

Contrast floor: normal text ≥ 4.5:1 against its background; large text ≥ 3:1; accent buttons pass AA for their chosen text color (white text on `--accent` light; `--ink` text on `--accent` dark).

### Type

Two families, clearly differentiated; monospace reserved for machine content (code, tool-call JSON, file contents) — never used as a decorative small-data label.

| Role | Family | Classification | Use |
|------|--------|----------------|-----|
| Display | Source Serif 4 | Serif | App name, section headers, the one typographic personality moment |
| Body/UI | IBM Plex Sans | Sans | Messages, buttons, labels, composer |
| Code | IBM Plex Mono | Monospace | Tool-call blocks, reasoning JSON, file chip previews, inline code |

Type scale (base 16px, ratio 1.25 / major third):

| Step | Size | Use |
|------|------|-----|
| `--text-xs` | 0.75rem (12px) | Captions, file sizes |
| `--text-sm` | 0.875rem (14px) | Metadata, chip labels |
| `--text-base` | 1rem (16px) | Message body, composer placeholder |
| `--text-lg` | 1.25rem (20px) | Message role labels |
| `--text-xl` | 1.5625rem (25px) | Section headers |
| `--text-2xl` | 1.953rem (31px) | App display name |
| `--text-3xl` | 2.441rem (39px) | Hero/landing headline, if ever added |

Line-height: sans 1.5, serif 1.65 (serif gets slightly more air). Line length capped at ~72 characters for body copy; message bubbles max ~60ch so long agent replies stay scannable. All copy sentence case. No tracked-out ALL-CAPS eyebrows, no middle-dot meta strings, no "WORD — fragment" labels, no trailing `→` on buttons.

### Layout

Single-column chat shell, vertically stacked. Content is **left-aligned** — never justified. User messages flip to the right; bot/agent/tool messages stay left. Header and composer are sticky; the chat area scrolls between them.

ASCII wireframe (desktop):

```
┌─────────────────────────────────────────────────────────────┐
│  nChat  [beaver]           ☰  ?  ⤢                         │  header (sticky top)
├─────────────────────────────────────────────────────────────┤
│                                                             │
│   ●  You told the agent to refactor the parser...          │  bot message (left)
│                                                             │
│         ○  Calling tool: edit_file { path: ... }          │  tool-call block (collapsed ▾)
│              [═══ reasoning ═══]                           │  reasoning block (collapsed ▾)
│                                                             │
│   [chip: parser.rs] [chip: log.txt ▾]                      │  file chips (left, under bot msg)
│                                                             │
│         ○  Done. See the diff above.                       │  bot message (left)
│                                                             │
│                                          ●  Looks good.    │  user message (right)
│                                                             │
│                                                             │  chat area (scrolls)
│                                                             │
├─────────────────────────────────────────────────────────────┤
│  [parser.rs] [log.txt]  [✎ Ask about the diff…↗]  [➤] ⏹   │  sticky composer (bottom)
└─────────────────────────────────────────────────────────────┘
```

Mobile: same stack, header compresses, composer textarea grows, bubbles widen to ~90% of screen width.

### Principles

1. **Edge AI, not SaaS pastel.** Grounded drafting vernacular (slate paper, warm ink, single petrol accent). No warm-cream + terracotta, no near-black + acid-green, no identical rounded cards with soft grey shadows.
2. **One accent.** Petrol teal is the only saturated color; every other surface is neutral. Buttons, links, and active states share it — nothing else competes.
3. **Typography carries personality.** Source Serif 4 for the app name and headers; IBM Plex Sans for the interface. Type treatment is active, not neutral delivery.
4. **Agent verbosity is collapsible.** Tool calls and reasoning traces live in collapsible blocks so the conversation stays readable; the user chooses when to expand.
5. **Messages differ by role, not by wrapper.** Bot vs. user vs. tool messages are distinguished by alignment and color, not by wrapping every bubble in the same rounded card.
6. **Accessibility is a constraint, not a feature.** Visible focus states, reduced-motion respected, WCAG contrast, responsive down to mobile, semantic HTML throughout.

---

## 2. Review against the brief (generic-default check)

Before building, I reviewed this plan against the output I would generate for *any* generic chat UI, and revised the parts that read as defaults:

| Generic default | My choice for this brief | Reason |
|-----------------|--------------------------|--------|
| Warm cream `#F4F1EA` + terracotta `#D97757` + high-contrast serif | Cool light-slate paper `#F4F5F7` + petrol teal `#2F6B7A` + serif display | Keeps the distinctive serif but drops the cream+terracotta combination that reads as the Claude-interaction tell |
| Near-black `#0B0B0B`/`#111` + acid-green accent | Warm deep charcoal `#12100E` + petrol teal | Distinct from the near-black+acid-green tell; warm charcoal fits the drafting/ink vernacular |
| SaaS-card kit: identical rounded bubbles, `rgba(0,0,0,.1)` shadows on everything | Role-differentiated bubbles (alignment + color, varying radii), borders over shadows, no uniform shadow | Avoids the "one border-radius on everything" default; borders feel more drafting-table than SaaS |
| ALL-CAPS tracked-out eyebrow labels, `A · B · C` meta strings, `WORD — fragment` labels | Sentence case everywhere, spaced labels only where structurally useful, em dashes never used as label glue | Removes template chrome that appears regardless of subject |
| Monospace face for small data labels | Monospace only for code/tool JSON/file content (functional) | Monospace as small-label decoration is a listed tell |
| `→` appended to buttons/links | Plain button text ("Send", "Stop", "Copy", "Expand") | Removes the trailing-arrow tell |
| Fade-and-slide-up on every section, hover transitions on every card | One orchestrated moment: page-load fade-in of the header + composer; subtle hover only on interactive buttons/chips | Motion is restrained and answers user action |

---

## 3. Design tokens (CSS custom properties)

```css
:root {
  /* Color — "drafting bench" light mode */
  --color-ink: #121418;
  --color-paper: #F4F5F7;
  --color-surface: #FFFFFF;
  --color-line: #E4E7EB;
  --color-accent: #2F6B7A;
  --color-accent-hover: #245863;
  --color-accent-soft: #DCE8EC;
  --color-muted: #6B7078;
  --color-error: #B3402E;
  --color-ok: #3A7D44;

  /* Typography */
  --font-sans: "IBM Plex Sans", ui-sans-serif, system-ui, sans-serif;
  --font-serif: "Source Serif 4", ui-serif, Georgia, serif;
  --font-mono: "IBM Plex Mono", ui-monospace, Menlo, "Courier New", monospace;

  /* Spacing (Tailwind default scale matches DESIGN.md: 1=4px … 8=48px) */
  --spacing-1: 0.25rem;  /* 4px */
  --spacing-2: 0.5rem;   /* 8px */
  --spacing-3: 0.75rem;  /* 12px */
  --spacing-4: 1rem;     /* 16px */
  --spacing-5: 1.5rem;   /* 24px */
  --spacing-6: 2rem;     /* 32px */
  --spacing-8: 3rem;     /* 48px */

  /* Radius */
  --radius-sm: 6px;
  --radius-md: 10px;
  --radius-lg: 14px;

  /* Type scale */
  --text-xs: 0.75rem;
  --text-sm: 0.875rem;
  --text-base: 1rem;
  --text-lg: 1.25rem;
  --text-xl: 1.5625rem;
  --text-2xl: 1.953rem;
  --text-3xl: 2.441rem;

  --leading-sans: 1.5;
  --leading-serif: 1.65;
}

@theme when=dark {
  /* Color — warm deep charcoal dark mode */
  --color-ink: #EAE9E3;
  --color-paper: #12100E;
  --color-surface: #1A1712;
  --color-line: #2B2721;
  --color-accent: #8FB7BE;
  --color-accent-hover: #7aa3ad;
  --color-accent-soft: #243234;
  --color-muted: #A6A196;
  --color-error: #D87A62;
  --color-ok: #5FA866;
}

body.dark, [data-theme="dark"] { /* manual override class if needed */ }
```

Apply `color-scheme: light` / `color-scheme: dark` on `<html>` so form controls and scrollbars follow the mode.

---

## 4. Component specs

### 4.1 Message bubbles

Every message is a `li.message` inside the scrollable chat area. Roles: `bot` (agent), `user`, `tool`, `system`.

**Shared rules**
- `max-width: 60ch`; `padding: var(--space-3) var(--space-4)`; `border-radius: var(--radius-md)`; `border: 1px solid var(--color-line)`; `line-height: var(--leading-sans)`.
- Content left-aligned inside the bubble; no justified text.
- No uniform soft shadow. Elevation comes from border + surface color contrast only.
- Varying radius by role is allowed (bot slightly rounder, user slightly squarer) but never identical across all roles.

**Bot / agent (left)**
- `background: var(--color-surface)`; `color: var(--color-ink)`; `margin-right: auto` (pinned left).
- Border-color: `var(--color-line)`.

**User (right)**
- `background: var(--color-accent)`; `color: #FFFFFF` (light mode) / `var(--color-ink)` (dark mode — passes contrast).
- `margin-left: auto` (pinned right).
- Border-radius: `var(--radius-md)` with `border-bottom-right-radius: 2px` (the "tail" points to the conversation edge — a structural device indicating authorship, not decoration).

**Tool / system (left, smaller)**
- `background: var(--color-accent-soft)`; `color: var(--color-ink)`; `font-size: var(--text-sm)`; `border-style: dashed` — the dashed line structurally signals "machine-generated, not a conversation turn."

**Role label**
- Small `--text-xs` `--color-muted` font-sans label above the bubble ("Assistant", "You", "tool: edit_file"), sentence case, no colon, no ALL CAPS. Positioned outside the bubble so it doesn't cramp the text.

**Metadata** (timestamps, model name, complexity)
- `--text-sm`, `--color-muted`, placed beneath the bubble, left-aligned for bot messages, right-aligned for user messages. Never joined with middle dots.

### 4.2 Collapsible tool-call / reasoning blocks

Agent reasoning traces and tool calls are often long; they must be collapsible by default.

**Markup pattern**
```html
<details class="block block--reasoning">
  <summary>Reasoning</summary>
  <pre><code>…</code></pre>
</details>
<details class="block block--tool">
  <summary>Tool: edit_file — parser.rs</summary>
  <pre><code>…diff…</code></pre>
</details>
```

**Styling rules**
- `.block { border: 1px solid var(--color-line); background: var(--color-surface); border-radius: var(--radius-md); margin: var(--space-3) 0; overflow: hidden; }`
- `summary { padding: var(--space-3) var(--space-4); font: var(--text-sm) var(--font-body); cursor: pointer; list-style: none; }` — remove the default disclosure triangle; replace with a right-pointing `▸`/`▾` CSS-generated chevron that rotates on open (motion answers the user's action).
- Chevron color: `var(--color-muted)`; rotates 90° when `details[open]`.
- `summary::-webkit-details-marker { display: none; }` for cross-browser consistency.
- `summary::marker { content: ""; }` for cross-browser consistency.
- Content inside (`pre code`) uses `--font-code`, `--text-sm`, `line-height: 1.55`, `overflow-x: auto`, `max-height: 40vh`, with a subtle inner border-top separating summary from content.
- Expanded blocks keep the same border; no new shadow appears.
- "Show reasoning" / "Hide reasoning" labels are not used — the chevron is the affordance; summary text names the block ("Reasoning", "Tool: ...").

### 4.3 File upload chips

Two contexts: the composer's attached-files area (pre-send) and in-message file chips (post-send, e.g. agent returns a file or user attaches an image).

**Composer attached-files area**
- Row of chips above the textarea, `display: flex; flex-wrap: wrap; gap: var(--space-2); margin-bottom: var(--space-3);`.
- Each chip: `border: 1px solid var(--color-line); background: var(--color-surface); border-radius: var(--radius-sm); padding: var(--space-2) var(--space-3); display: inline-flex; align-items: center; gap: var(--space-2); font-size: var(--text-sm);`

**Chip anatomy**
- Leading icon (emoji or small SVG, flex-shrink: 0): `📄` text, `🖼️` image, `🔊` audio.
- Name: `--font-body`, `--color-ink`, `text-overflow: ellipsis`, `white-space: nowrap`, `overflow: hidden`, `max-width: 26ch` so long paths don't break layout.
- Size: `--text-xs`, `--color-muted`, e.g. "24 KB".
- Remove button: `24×24px`, `border-radius: 50%`, `background: var(--color-line)`, `color: var(--color-muted)`, `border: none`; hover → `background: var(--color-error); color: #FFFFFF`. Icon `×` (not a trash can — structural, reads as remove).

**Image chips**
- Include a `48×48px` thumbnail (`object-fit: cover`, `border-radius: var(--radius-sm)`, `border: 1px solid var(--color-line)`) instead of the generic icon.
- Hover reveals a lightweight overlay (no new animation beyond opacity).

**In-message file chips**
- Placed beneath the associated message bubble, left-aligned for bot messages, right-aligned for user messages, `margin-top: var(--space-2)`.
- Same chip styling; tapping an image chip opens it inline (or in the existing lightbox) — no page navigation.

### 4.4 Sticky prompt composer

Fixed to the bottom of the viewport, always reachable while scrolling long agent replies.

**Structure**
```
[file chips row]     ← attached files (hidden when empty)
[textarea↗] [attach] [send] [stop]
```

**Styling rules**
- `position: sticky; bottom: 0;` on the composer wrapper; `background: var(--color-surface)`; `border-top: 1px solid var(--color-line)`; `padding: var(--space-3) var(--space-4)`; `z-index` above chat area but below toasts.
- On mobile, use `position: fixed` with `bottom: env(safe-area-inset-bottom)` to respect the home indicator; sticky can be unreliable on mobile browsers.
- Textarea: `flex: 1`; `min-height: 2.5rem`; `max-height: 12rem`; `resize: vertical`; `font: var(--text-base) var(--font-body)`; `color: var(--color-ink)`; `background: var(--color-paper)` (light) / `var(--color-surface)` (dark); `border: 1px solid var(--color-line)`; `border-radius: var(--radius-md)`; `padding: var(--space-2) var(--space-3)`.
  - Focus: `border-color: var(--color-accent)`; outline: none; `box-shadow: 0 0 0 3px var(--color-accent-soft)` — visible focus indicator that works in both modes.
  - Placeholder: `--color-muted`, sentence case ("Ask about the diff…").
- Attach button: `36×36px`, `border-radius: var(--radius-sm)`, `background: transparent`, `color: var(--color-muted)`, `border: 1px solid var(--color-line)`; hover → `border-color: var(--color-accent)`. Label via `aria-label="Attach files"`.
- Send button: `background: var(--color-accent)`; text color per mode (white light / ink dark); `border: none`; `border-radius: var(--radius-md)`; `padding: 0 var(--space-4)`; `font-weight: 600`. Disabled state: `opacity: 0.5`, `cursor: not-allowed`, no hover lift. No `→` in the label — text is "Send".
- Stop button: shown only while generating; `background: var(--color-error)`; text `#FFFFFF`; same shape as send. Label "Stop".
- Enter sends; Shift+Enter new line (communicated nowhere — it's standard, no label needed).

**Empty state**
- Composer is never "empty mood" — when no files are attached and no conversation exists, the chat area shows a single centered invitation sentence (`--text-lg`, `--color-muted`, max 60ch): "Start a conversation. Attach a file, or type a prompt." No illustration, no illustration-as-decoration.

---

## 5. Interaction & motion rules

- **Page load:** one fade-in (opacity 0→1, 300ms) of header + composer together. No section-by-section reveal, no stagger.
- **Hover:** interactive buttons and chips get a single property change (border color or background); no transforms, no scales, no shadows appearing on hover.
- **Expanded collapsible blocks:** chevron rotates; content fades in (opacity only, no slide).
- **Reduced motion:** `@media (prefers-reduced-motion: reduce)` disables all animations and transitions except instant focus states; `details` still open/close without animation.
- **Focus:** visible focus ring on every interactive element (`--color-accent` ring, 3px, offset 2px) — works for keyboard and pointer users alike.
- **Responsive:** single column at all sizes; on screens < 640px, header padding shrinks, bubbles widen to ~90vw, composer textarea min-height grows for touch.

---

## 6. What is intentionally out of scope

- No illustrations, no gradient washes as decoration, no "hero with big number + small label + stats."
- No numbered markers (01/02/03) — the chat is not a sequence.
- No dark-mode tinted near-black (`#0B0B0B`, `#111`); dark mode is warm charcoal `#12100E`.
- No monospace used as a decorative small-data face.
- No ALL-CAPS labels, no middle-dot meta strings, no trailing arrows on buttons.