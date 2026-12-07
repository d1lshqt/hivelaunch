# ADR-0006: Границы безопасности Tauri
Статус: принято

- Capabilities: только наши команды + `core:window` (свернуть/закрыть), `tray`, `global-shortcut`, `autostart`, `dialog` (выбор exe и файла бэкапа). Нет `shell`, `fs` и `http` для фронтенда.
- CSP: `default-src 'self'; img-src 'self' https://tr.rbxcdn.com data:; style-src 'self'; script-src 'self'; connect-src ipc: http://ipc.localhost; frame-src 'none'`. Шрифты локальные.
- Окно входа Roblox без доступа к IPC.
- Нет телеметрии, crash-репортеров и автообновления, пока нет ключа подписи Tauri updater. Проверка обновлений = ссылка на GitHub Releases.
