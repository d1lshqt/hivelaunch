# Исследование: версии клиента (проверено 2026-12-07)

- Актуальная версия: `https://clientsettingscdn.roblox.com/v2/client-version/WindowsPlayer` (поля `version`, `clientVersionUpload`, `bootstrapperVersion`); канал пользователя: `clientsettings.roblox.com/v2/user-channel?binaryType=WindowsPlayer`. [средн., по исходникам Bloxstrap/Fishstrap; живой ответ проверить]
- Скачивание: `/{hash}-rbxPkgManifest.txt`, строка 1 `v0`, далее по 4 строки на пакет (имя, MD5, размер zip, размер распакованный). Bloxstrap v2.11.4: файлы всегда из `/channels/common/`. MD5 проверяется.
- Неизвестный пакет в манифесте ломал старые сборки Bloxstrap: https://github.com/bloxstraplabs/bloxstrap/issues/5074
- DeployHistory.txt: с ~марта 2026 хэши заменены на `version-hidden`. [средн., сторонние источники]
- Закрепление старых версий практически не работает: ошибка 280; большинство каналов закрыто в ноябре 2023 (https://devforum.roblox.com/t/bloxstrap-an-open-source-feature-packed-alternative-bootstrapper-for-roblox/2217489?page=12); Bloxstrap убрал выбор канала в 2.6.0.
- Регистрация протокола: `HKCU\Software\Classes\roblox-player\shell\open\command`. Лаунчер её только читает.
