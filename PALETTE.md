# MailFlow Palette — White, Gray & Green

The single palette used by the MailFlow desktop app: **white surfaces, green-tinted
grays, and one brand green**. There is no dark theme and no second accent hue —
everything on screen is built from the values below.

- **Source of truth:** `src/styles.css`, `:root` block.
- **Authored in OKLCH**, which is why the grays are not pure neutral: they all carry
  hue **165°** at a tiny chroma, so they read as a cool green-gray next to the brand green.
- **HEX / RGB below are exact sRGB conversions** for apps that do not support `oklch()`.
- Hue family: green **161–166°**. Everything outside it (red, amber, blue) is a
  semantic exception and is listed at the end — it is **not** part of this palette.

---

## 1. Brand green

| Name | CSS variable | OKLCH | HEX | RGB | Use |
|---|---|---|---|---|---|
| Brand | `--primary` | `oklch(0.43 0.095 166)` | `#006044` | `0, 96, 68` | Title bar, primary buttons, active tab, unread text, focus ring |
| On brand | `--primary-foreground` | `oklch(1 0 0)` | `#ffffff` | `255, 255, 255` | Text and icons on `--primary` |
| Success | `--success` | `oklch(0.57 0.12 162)` | `#148d61` | `20, 141, 97` | Status dot, delivered badge, success text |
| Provider green | `--provider-green` | `oklch(0.65 0.16 149)` | `#33a955` | `51, 169, 85` | Brand marks only (logo colours) |

**Primary hover:** `--primary` at 90% over white → `#197057` (`25, 112, 87`).
Use `color-mix(in srgb, var(--primary) 90%, white)` or the hex.

---

## 2. Green tints (surfaces & states)

| Name | CSS variable | OKLCH | HEX | RGB | Use |
|---|---|---|---|---|---|
| Accent | `--accent` | `oklch(0.946 0.025 163)` | `#dff3e8` | `223, 243, 232` | Selected sidebar row, hover fill on tinted items, badges |
| Selection | `--selection` | `oklch(0.962 0.018 163)` | `#e8f7ef` | `232, 247, 239` | Selected message row |
| Brand soft | `--brand-soft` | `oklch(0.91 0.04 161)` | `#cbead9` | `203, 234, 217` | Text selection (`::selection`), strongest tint |
| Primary 7% | `color-mix(in oklab, var(--primary) 7%, white)` | — | `#eef3f1` | `238, 243, 241` | Subtle selected/hover background |
| Success 8% | `color-mix(in oklab, var(--success) 8%, white)` | — | `#eef6f2` | `238, 246, 242` | Accepted / delivered banner background |
| Success 12% | `color-mix(in oklab, var(--success) 12%, transparent)` | — | `#e6f1eb` | `230, 241, 235` | Small success pill background |

Rule of thumb: **tint strength = how temporary the state is.** Hover → 7%,
selected → `--selection`/`--accent`, persistent highlight → `--brand-soft`.

---

## 3. Neutrals (white → near-black)

All neutrals use hue 165° with chroma ≤ 0.015, so they harmonise with the green.

| Name | CSS variable | OKLCH | HEX | RGB | Use |
|---|---|---|---|---|---|
| White | `--background` `--card` | `oklch(1 0 0)` | `#ffffff` | `255, 255, 255` | Page, cards, message pane, dialogs |
| Sidebar | `--sidebar` | `oklch(0.981 0.003 165)` | `#f7f9f8` | `247, 249, 248` | Sidebar, search field, toolbar strip |
| Muted surface | `--secondary` `--muted` | `oklch(0.969 0.004 165)` | `#f2f6f4` | `242, 246, 244` | Hover fill, secondary buttons, quiet chips |
| Border | `--border` | `oklch(0.925 0.006 165)` | `#e3e7e5` | `227, 231, 229` | Every 1 px divider, input outline, row separator |
| Subtle text | `--subtle` | `oklch(0.68 0.01 165)` | `#939a97` | `147, 154, 151` | Icons at rest, placeholder glyphs, disabled text |
| Muted text | `--muted-foreground` | `oklch(0.56 0.012 165)` | `#6e7773` | `110, 119, 115` | Secondary text, previews, timestamps, metadata |
| Foreground | `--foreground` | `oklch(0.255 0.015 165)` | `#1c2521` | `28, 37, 33` | Body text, headings, icons at rest |

**Never use pure `#000`.** The darkest value is `--foreground`; print styles alone
fall back to black.

**Hover fills:** `--secondary` at 80% over white → `#f5f8f6` (`245, 248, 246`).

---

## 4. Tinted borders (derived)

Used where a control is green-tinted but still needs a hairline:

| Recipe | HEX | RGB | Use |
|---|---|---|---|
| `--primary` 26% + `--border` | `#acc3b8` | `172, 195, 184` | Hover outline of a switchable card |
| `--primary` 34% + `--border` | `#9bb8ab` | `155, 184, 171` | Active/current card outline |
| `--success` 34% + `--border` | `#a6c9b6` | `166, 201, 182` | Success banner outline |

---

## 5. Contrast checks (WCAG)

| Pair | Ratio | Verdict |
|---|---|---|
| `--foreground` on white | 15.72:1 | AAA |
| `--foreground` on `--sidebar` | 14.87:1 | AAA |
| White on `--primary` | 7.62:1 | AAA |
| `--primary` on white | 7.62:1 | AAA |
| `--primary` on `--accent` | 6.57:1 | AA+ |
| `--primary` on `--selection` | 6.89:1 | AA+ |
| `--muted-foreground` on white | 4.62:1 | AA |
| `--muted-foreground` on `--secondary` | 4.23:1 | AA large text only |
| `--subtle` on white | 2.87:1 | **Decorative only** — never body text |
| `--success` on white | 4.19:1 | AA large text / icons |

So: `--subtle` is for icons and placeholders, `--muted-foreground` is the smallest
allowed body text, and green text on white must be `--primary` (not `--success`).

---

## 6. Ready to copy

### CSS custom properties

```css
:root {
  /* brand */
  --primary: oklch(0.43 0.095 166);
  --primary-foreground: oklch(1 0 0);
  --success: oklch(0.57 0.12 162);
  --provider-green: oklch(0.65 0.16 149);

  /* green tints */
  --accent: oklch(0.946 0.025 163);
  --selection: oklch(0.962 0.018 163);
  --brand-soft: oklch(0.91 0.04 161);

  /* neutrals */
  --background: oklch(1 0 0);
  --card: oklch(1 0 0);
  --sidebar: oklch(0.981 0.003 165);
  --secondary: oklch(0.969 0.004 165);
  --muted: oklch(0.969 0.004 165);
  --border: oklch(0.925 0.006 165);
  --subtle: oklch(0.68 0.01 165);
  --muted-foreground: oklch(0.56 0.012 165);
  --foreground: oklch(0.255 0.015 165);
}
```

### Tailwind CSS v4 (`@theme`)

```css
@theme inline {
  --color-background: #ffffff;
  --color-foreground: #1c2521;
  --color-card: #ffffff;
  --color-sidebar: #f7f9f8;
  --color-muted: #f2f6f4;
  --color-border: #e3e7e5;
  --color-subtle: #939a97;
  --color-muted-foreground: #6e7773;
  --color-primary: #006044;
  --color-primary-foreground: #ffffff;
  --color-accent: #dff3e8;
  --color-selection: #e8f7ef;
  --color-brand-soft: #cbead9;
  --color-success: #148d61;
}
```

### JSON

```json
{
  "brand": {
    "primary": "#006044",
    "primaryForeground": "#ffffff",
    "primaryHover": "#197057",
    "success": "#148d61",
    "providerGreen": "#33a955"
  },
  "greenTints": {
    "accent": "#dff3e8",
    "selection": "#e8f7ef",
    "brandSoft": "#cbead9",
    "primary7": "#eef3f1",
    "success8": "#eef6f2",
    "success12": "#e6f1eb"
  },
  "neutral": {
    "background": "#ffffff",
    "sidebar": "#f7f9f8",
    "secondary": "#f2f6f4",
    "secondaryHover": "#f5f8f6",
    "border": "#e3e7e5",
    "subtle": "#939a97",
    "mutedForeground": "#6e7773",
    "foreground": "#1c2521"
  },
  "tintedBorder": {
    "primary26": "#acc3b8",
    "primary34": "#9bb8ab",
    "success34": "#a6c9b6"
  }
}
```

---

## 7. Usage rules

1. **One accent only.** Green means *action, selection, or success*. Nothing
   decorative is green; decoration is a gray fill.
2. **Surfaces climb by lightness, not by hue.** `#ffffff` → `#f7f9f8` → `#f2f6f4`,
   then a green tint when the surface is selected.
3. **Borders are always `--border`.** A tinted border is a state, never a style.
4. **Text ladder:** `--foreground` (primary) → `--muted-foreground` (secondary) →
   `--subtle` (icons/placeholder only).
5. **Inverted blocks** (title bar, primary button) are `--primary` + white, with no
   border and no shadow other than the shared subtle shadow.
6. **Opacity over new colours.** Hover/active states are the same token at 80–90%
   or a `color-mix` with the surface, so no extra hex values enter the codebase.

---

## 8. Not part of this palette

These exist in the app for semantics and are deliberately **excluded** from the
white/gray/green system — do not copy them unless you need the same meaning:

| Token | HEX | Meaning |
|---|---|---|
| `--destructive` | `#c9372f` | Delete, error, bounced |
| `--warning` | `#d08b19` | Reconnect needed, offline |
| `--link` | `#1f6fd0` | Links inside message bodies |
| `--avatar-peach/blue/rose/lilac` | `#ffe2cf` `#d7ebfe` `#ffe1e3` `#ebe6f8` | Generated sender avatars |
| `--favorite` | `#e3a52b` | Starred |
