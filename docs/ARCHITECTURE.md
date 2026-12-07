# Hivelaunch: архитектура

Статус: черновик этапа 1 (2026-12-07). Решения: docs/adr/.

## Схема

```
React UI (WebView2)          Tauri IPC (typed, specta)        Rust core
------------------           -------------------------        ---------
screens/*  --invoke-->  commands.rs (allow-list) --> launcher ----> roblox_api --(HTTPS)--> *.roblox.com
stores/* (Zustand) <--events-- (masked DTO only)        |   \----> multi_instance (named objects)
                                                         |   \----> accounts_store (DPAPI) -> %APPDATA%\Hivelaunch\vault.json
                                                         |   \----> version_manager --(HTTPS)--> clientsettingscdn / setup.rbxcdn.com
                                                         +--> process_monitor (sysinfo, Toolhelp32)
                                                         +--> window_manager (EnumWindows, SetWindowPos)
                                                         +--> settings (JSON, no secrets)
```

## Модули Rust (`src-tauri/src/`)

| Модуль | Отвечает за | Ключевые API |
|---|---|---|
| `multi_instance` | Удержание singleton-объектов Roblox до старта клиента. Трейт `InstanceGuard`, реализация `NamedObjectGuard` со списком имён из конфига. | `CreateMutexW`, `CloseHandle` |
| `roblox_api` | CSRF, auth ticket, профиль, аватар, presence, resolve share-link. Только allow-list доменов Roblox. | reqwest + rustls |
| `launcher` | Очередь запуска, задержка, сборка URI, выбор исполнителя (официальный / Bloxstrap / Fishstrap / Froststrap / свой exe), привязка PID, запрет двойного запуска аккаунта. | `ShellExecuteW`, `CreateProcessW` |
| `accounts_store` | Зашифрованное хранилище, бэкап, мастер-пароль, импорт cookie, WebView-вход. | `CryptProtectData`, argon2, aes-gcm, zeroize |
| `process_monitor` | Список клиентов, CPU/RAM, аптайм, завершение, свободная RAM. Только чтение метрик ОС, не памяти процесса. | sysinfo, `TerminateProcess` |
| `window_manager` | Поиск окна по PID, сетки NxM, мониторы, раскладки. | `EnumWindows`, `SetWindowPos`, `EnumDisplayMonitors` |
| `version_manager` | Установленные версии, актуальная, скачивание по манифесту с MD5, поиск сторонних бутстрапперов. | reqwest, zip, md-5 |
| `settings` | Настройки, раскладки, профили, журнал событий с фильтром секретов. | serde |

Общее: `error.rs` (единый `AppError` с кодом для i18n, без секретов), `secret.rs` (тип `Secret<String>`: нет `Debug`/`Display`/`Serialize`, zeroize при drop).

## Фронтенд (`src/`)

`design-system/` (токены, компоненты, витрина), `screens/` (Intro, Dashboard, Launch, Monitor, Versions, Settings, TrayMini, Safety), `stores/` (Zustand), `ipc/` (сгенерированные типы из Rust через tauri-specta), `i18n/` (ru, en).

## Репозиторий и CI

- `.github/workflows/build.yml`: на каждый push на `windows-latest` гоняет cargo test, vitest, собирает NSIS-установщик и кладёт его в Artifacts.
- `.github/workflows/release.yml`: на тег `v*` создаёт GitHub Release с `.exe` и SHA-256.
- `.github/workflows/pages.yml`: публикует витрину дизайна (`showcase/`) на GitHub Pages.
