# ADR-0003: Хранение cookie
Статус: принято

- Файл `%APPDATA%\Hivelaunch\vault.json`: профиль аккаунта открытым JSON (id, ник, аватар, маска cookie), сам cookie шифруется `CryptProtectData` (CurrentUser, с entropy приложения) и хранится как hex. Запись атомарная (tmp + rename), битый файл переименовывается, а не удаляется. (Уточнено на этапе 3.)
- Мастер-пароль (опция): Argon2id (m=64 МиБ, t=3, p=1, соль 16 Б) -> ключ AES-256-GCM, слой поверх DPAPI. Сам пароль не хранится; хранится только проверочный шифротекст.
- Расшифровка только в Rust, в тип `Secret<String>` (без Debug/Display/Serialize, zeroize при drop). Во фронтенд уходит только `{ has_cookie, masked: "_|WARNING…ab12", valid_until? }`.
- Импорт cookie: вставка идёт в поле, которое сразу отправляет значение в Rust и очищается; значение не попадает в Zustand.
- WebView-вход: отдельное окно Tauri с изолированным data-directory на каждый вход, без IPC-прав, навигация только на *.roblox.com. Cookie читается из cookie-менеджера WebView2 в Rust, папка профиля стирается.
- Логи: слой `tracing` с фильтром, вырезающим `_|WARNING:-DO-NOT-SHARE-THIS` и длинные токены; тест на отсутствие утечки.
- Бэкап: только с паролем бэкапа (Argon2id + AES-GCM), потому что DPAPI не переносится между ПК.
- Сеть: reqwest с allow-list `roblox.com`, `*.roblox.com`, `*.rbxcdn.com`; cookie прикрепляется только к `*.roblox.com`.
