# Design system (stage 2)

- `tokens.json`: every color, size, radius, shadow and motion value, plus a WCAG contrast table.
- `hackathon-kz-analysis.md`: what we measured on hackathon.kz and what we changed.
- `fonts/`: HivePixel (our own pixel font, regular and italic), Noto Sans, Noto Sans Mono. All OFL, all bundled.
- `showcase/`: source of the component showcase and screen mockups. Build with `python tools/build_showcase.py`.
- `screens/`: 1280x800 PNGs of the 8 screens, rendered from the showcase (`site/index.html?solo=<screen>`).

The React app in stage 4 reads `tokens.json` into Tailwind and reuses the sprites from `showcase/pixel.js`.
