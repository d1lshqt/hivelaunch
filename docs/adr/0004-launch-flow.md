# ADR-0004: Запуск и привязка PID
Статус: принято

1. CSRF: POST `https://auth.roblox.com/v1/authentication-ticket/` без токена -> 403, токен из заголовка `x-csrf-token`.
2. Тикет: повтор с `X-CSRF-TOKEN`, `RBXAuthenticationNegotiation: 1`, `Referer: https://www.roblox.com/`; тикет в заголовке `rbx-authentication-ticket`.
3. URI: `roblox-player:1+launchmode:play+gameinfo:<ticket>+launchtime:<ms>+placelauncherurl:<urlencoded https://www.roblox.com/Game/PlaceLauncher.ashx?...>+browsertrackerid:<id>+robloxLocale:ru_ru+gameLocale:ru_ru+channel:`
   - RequestGame (placeId), RequestGameJob (placeId, gameId=JobId), RequestPrivateGame (placeId, linkCode/accessCode), RequestFollowUser (userId).
   - Ссылки `roblox.com/share?code=...&type=Server` разрешаются через `POST apis.roblox.com/sharelinks/v1/resolve-link`.
4. Исполнитель: «авто» = зарегистрированный обработчик `roblox-player` (читаем HKCU\Software\Classes\roblox-player\shell\open\command, не меняем); явный выбор Bloxstrap/Fishstrap/Froststrap/свой exe = `CreateProcessW(exe, "-player \"<uri>\"")` или аргументы из профиля.
5. PID: лаунчер и бутстраппер порождают `RobloxPlayerBeta.exe` косвенно, поэтому берём снимок PID до запуска и ждём новый `RobloxPlayerBeta.exe` (таймаут 60 с). Очередь строго последовательная, поэтому новый PID однозначно принадлежит текущему аккаунту. Память и командная строка другого процесса не читаются.
6. Запрет двойного запуска: `launcher` держит `HashMap<AccountId, InstanceState>`; кнопка запуска неактивна, команда возвращает `AlreadyRunning`.
7. Ошибки и тексты: 401 = «Cookie устарел, войдите заново»; 403 без токена = повтор CSRF 1 раз; 429 = пауза по Retry-After или 15/30/60 с; 773 = «Место закрыто или недоступно для телепорта»; 280 = «Версия клиента устарела» + кнопка обновления; нет обработчика `roblox-player` = «Roblox не установлен»; свободно < порога RAM = предупреждение до запуска.
   Ошибки 273/280/773 показывает сам клиент в своём окне; читать их из процесса нельзя. Лаунчер объясняет их в справочнике ошибок и в тосте при аварийном выходе клиента вскоре после старта. Чтение логов клиента в %LOCALAPPDATA%\Roblox\logs (обычные файлы, не память) оставлено открытым вопросом для этапа 4.
