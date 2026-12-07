# Исследование: запуск и мультиклиент (проверено 2026-12-07)

Пометки: [подтв.] цитата из источника; [средн.] один источник или сниппет; [не подтв.] проверить на этапе 3.

## Мультиклиент
- [средн.] Создание мьютекса `ROBLOX_SingletonEvent` до запуска возвращает мультиклиент, ноябрь 2025: https://github.com/bloxstraplabs/bloxstrap/issues/6054
- [подтв.] MultiBloxy держит `ROBLOX_singletonEvent` до запуска, без инжектов: https://github.com/estevanhernandez-stack-ed/ROROROblox/blob/main/PROVENANCE.txt
- [подтв.] Официальная позиция Roblox, 2025-05-08: мультиклиент официально не поддерживается; способы без модификации бинарника не затронуты автоматическими санкциями против модифицированных клиентов: https://devforum.roblox.com/t/an-update-on-automated-action-against-modified-clients/3640609?page=19
- [средн.] Сотрудник Byfron: мультиклиент «может считаться вредоносным поведением»: https://devforum.roblox.com/t/do-something-with-x32-clients/2318875/126
- Отклонённый подход (закрытие хэндла в чужом процессе): https://github.com/sir49/SingleTonEventCloser

## Auth ticket
- [подтв.] Roblox Account Manager: `POST /v1/authentication-ticket/` с `X-CSRF-TOKEN` и `Referer`: https://github.com/ic3w0lf22/Roblox-Account-Manager/blob/master/RBX%20Alt%20Manager/Classes/Account.cs
- [средн.] Без `RBXAuthenticationNegotiation: 1` возвращается 400; тикет в заголовке `rbx-authentication-ticket`.
- [подтв.] Текст 429 в Swagger: «Too many attempts. Please try again later.» Числовой лимит не опубликован.

## URI
- [подтв.] Актуальный формат, сверенный с реальным нажатием Play (host `www.roblox.com/Game/PlaceLauncher.ashx`): https://github.com/Studstrap/Stud/blob/2.0.1/tests/launch_uri_test.cpp
- [подтв.] Типы запросов RequestGameJob (`gameId=`), RequestPrivateGame (`accessCode=`), Fishstrap: https://git.fishstrap.app/fishstrap/fishstrap/commit/ea27c54ce97bef8206de162ed35a85f759744e68.diff
- [не подтв.] RequestFollowUser (`userId=`): нет цитаты из свежего кода.

## Приватные серверы
- [подтв.] Новый формат `roblox.com/share?code=...&type=Server` с октября 2023: https://devforum.roblox.com/t/improved-private-server-links/2628225
- [средн.] Разрешение: `POST apis.roblox.com/sharelinks/v1/resolve-link` -> `privateServerInviteData {placeId, linkCode}`: https://cameronpcampbell.github.io/openblox/classic/shareLinks/shareLinkInfo

## Коды ошибок
- [подтв.] 280: «Your version of Roblox may be out of date»: https://en.help.roblox.com/hc/en-us/articles/36792120219284
- [средн.] 773: телепорт в закрытое/неопубликованное место. Источник перепроверить.
