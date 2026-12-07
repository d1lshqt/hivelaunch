# ADR-0001: Стек Tauri 2 + React/TS
Статус: принято, 2026-12-07

**Контекс.** Нужен прямой доступ к Win32 (мьютексы, окна, DPAPI) и богатый анимированный UI.

**Решение.** Tauri 2, Rust (crate `windows`), React 19 + TypeScript + Tailwind 4 + Framer Motion (`motion`) + Zustand. IPC-типы генерируются из Rust (`tauri-specta`), чтобы фронт и бэк не расходились.

**Альтернативы.** Electron: установщик ~80 МБ против ~5-10 МБ, Win32 через native-модули. WinUI 3/C#: хороший Win32, но сложнее сделать «вау»-анимации и нельзя переиспользовать витрину для GitHub Pages.

**Последствия.** Требуется WebView2 (есть в Windows 10 1809+ и 11; установщик ставит bootstrapper при отсутствии).
