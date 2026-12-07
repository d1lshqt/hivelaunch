# hackathon.kz: what we take and what we change

Captured 2026-12-07 from the live site in a real browser (computed styles plus CSS custom properties). We copy no assets, texts or logos. Only techniques and the overall feel carry over.

## Measured values

| Token | hackathon.kz | Hivelaunch |
|---|---|---|
| Background | `--ink #050505`, `--bg-base #06070a` | `#06090B` with a faint teal tint |
| Text | `--paper #f4f4f2`, `--smoke #8b8b89` | `#F2F6F5`, `#A9B8B6`, `#80908E` |
| Accent | `--accent #00c2d1` (light theme `#007782`) | `#1FE5D1`, hover `#5CF0E1`, press `#14B8A6`, deep `#0B6E6A` |
| Second accent | `--violet #8b7bff` (glow only) | `#A99BFF`, used for info states only |
| Surfaces | `rgba(255,255,255,.035)` / `.06`, borders `.1` / `.2` | same glass layers plus solid `#0B1114 / #101A1E / #162429` for long lists |
| Display font | Handjet 700 (variable pixel font), h1 71.7px, h2 46px, letter-spacing 0.01em | our own **HivePixel** (generated from Noto Sans), sizes in multiples of 13px |
| Body font | Inter 16px | Noto Sans 14px (app UI is denser than a website) |
| Mono | JetBrains Mono 11px for labels and counters | Noto Sans Mono for PID, RAM and version hashes |
| Radius | 18px cards, 12px small, 999px buttons | 16 / 12 / 8 / 4 (pixel chips) / pill |
| Easing | `cubic-bezier(.2,.7,.2,1)`, `cubic-bezier(.24,.75,.26,1)` | `cubic-bezier(.2,.7,.2,1)` for UI, springs for cards |
| Durations | buttons 0.15-0.2s, FAQ open 0.35s, map pulse 2.4s, trace 9s | 150 / 220 / 380 ms, glow pulse 2.4s |
| Breakpoints | 359 to 1279px | window 960x600 minimum, layout steps at 1100 and 1440 |

## Techniques seen

1. **Accent word in headings.** `<em>` in h2 is not italic: it only changes color to the accent (`Как это <em>работает</em>`). The brief asks for italic, so we use a real pixel italic (HivePixel Italic, sheared in whole pixels) plus the accent color.
2. **Typewriter headings.** Some h2 are split into per-letter spans with a blinking caret (`caretblink`, `steps(1)`). We use it once: the intro screen.
3. **Numbered blocks 01 / 02** in the accent color, in the display font at 24px. We number launch steps and quests.
4. **Flow of step cards** (`fnode`): dark card `#0c0c0d`, 12px radius, accent border at 55% opacity when active. We use it for the launch queue.
5. **Map with glowing dots** (`kzpulse` 2.4s ease-out infinite, `kztrace` 9s linear). Our version: the instance monitor's "hive" grid where each running client is a pulsing cell.
6. **FAQ accordions**: `#0c0c0d`, 1px border at 10% white, 12px radius, 18x22 padding, content fades in over 0.35s. Used on the safety screen.
7. **Pill buttons**: primary is light on dark, secondary is a 1px border at 20% white. Ours: primary is teal with dark text, secondary is a glass outline.
8. **Intro video** with a skip button, plus an "Animation: on" toggle in the footer (`data-motion="off"` disables all animation). We copy the idea: an intro on first launch, a motion toggle in settings, and `prefers-reduced-motion` respected by default.
9. **Light theme** exists with a darker accent (`#007782`) to keep contrast. We plan a light theme later with accent `#0B6E6A`.

## What is ours

- Pixel-art mascot **Bzz**, a teal bee (the name says "hive"), plus a set of 12x12 pixel icons.
- The HivePixel font.
- Quests instead of onboarding, with XP and a progress bar.
- The "hive" metaphor: accounts are bees, running clients are lit hex cells.

See `tokens.json` for every value and the WCAG contrast table.
