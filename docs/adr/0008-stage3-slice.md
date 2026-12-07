# ADR-0008: Как устроен вертикальный срез (этап 3)
Статус: принято

**Контекст.** Код пишется в Linux-песочнице без Rust, без Windows и без доступа к crates.io. Первая компиляция происходит только в GitHub Actions. Чем меньше в коде предположений об API сторонних крейтов, тем выше шанс, что сборка пройдёт с первого раза.

**Решение.**
- Win32 вызовы объявлены вручную в `src-tauri/src/win.rs` (`extern "system"`), а не через крейт `windows`: сигнатуры видны при ревью и сверяются с документацией Microsoft. Используются только CreateMutexW, Toolhelp32, OpenProcess (QUERY_LIMITED_INFORMATION / TERMINATE), GetExitCodeProcess, GlobalMemoryStatusEx, CryptProtectData/CryptUnprotectData, ShellExecuteW, RegGetValueW (только чтение).
- Зависимости: tauri 2, serde, serde_json, reqwest (rustls), tokio (time), zeroize. Без base64/uuid/rand/chrono: hex, UUID v4 и дата сделаны вручную и покрыты тестами.
- Интерфейс среза: статический HTML/CSS/JS в `ui/` с `withGlobalTauri`, без npm. React + TS + Zustand + Framer Motion приходят на этапе 4, когда ядро доказано.
- Запуск идёт через зарегистрированный в Windows обработчик `roblox-player` (официальный клиент или Bloxstrap). Регистрация только читается.
- Ru-only тексты в срезе; i18n ru/en на этапе 4.
- Вход через WebView и мастер-пароль перенесены на этапы 4 и 5; в срезе только импорт cookie.

**Последствия.** Если CI упадёт на компиляции, правка будет точечной (сигнатура или версия крейта). Cargo.lock появится после первой успешной сборки.
