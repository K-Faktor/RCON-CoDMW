<p align="center"><img src="packaging/linux/rcon-codmw.png" alt="Значок RCON CoDMW" width="128"></p>

# RCON CoDMW 1.0.8

**RCON CoDMW** — бесплатная программа для просмотра игровых серверов и администрирования по RCON. Проект основан на openHLSW 0.14.0 и написан на Rust.

- Сайт проекта: [codmw.ru](https://codmw.ru)
- Исходный код и релизы: [GitHub](https://github.com/K-Faktor/RCON-CoDMW)
- Порты, RCON и журналы серверов по играм: [docs/games.md](docs/games.md)
- Изменения: [CHANGELOG.md](CHANGELOG.md)

## Особенности этой версии

- русский язык интерфейса по умолчанию;
- тёмная тема по умолчанию;
- значок и бейдж окна «О программе» в тёмно-золотой стилистике CoDMW;
- переведённое отображение встроенного «Свой список серверов»;
- переведённая строка авторских прав с сохранением участников openHLSW;
- отдельные ссылки на сайт CoDMW и GitHub;
- понятные сообщения об ошибках проверки обновлений GitHub;
- автоматический выбор обновления того же типа: MSI, EXE или portable ZIP;
- для Call of Duty — свои RCON-команды (`clientkick`, `banClient`, `tempBanClient`, `map`) и зелёный ключ в списке серверов после проверки RCON;
- русские мастера установки MSI и EXE;
- SHA-256 для каждого выпускаемого пакета.

## Возможности программы

RCON CoDMW поддерживает серверы Source и GoldSrc, Call of Duty, игры на движке Quake, GameSpy, Unreal, Minecraft, TeamSpeak и многие другие протоколы из списка HLSW. Возможности включают списки серверов, сведения об игроках и правилах, RCON-консоль, чат, смену карт, списки запретов, журнал сервера, импорт и экспорт.

Подробности поддержки конкретной игры и её команд приведены в [docs/games.md](docs/games.md).

## Пакеты для Windows 10/11 x64

GitHub Actions собирает три независимых варианта:

| Пакет | Назначение |
|---|---|
| `rcon-codmw-v1.0.8-windows-x64.msi` | Установка через русский WiX-мастер, выбор папки, ярлык в меню «Пуск». |
| `rcon-codmw-v1.0.8-windows-x64-setup.exe` | Установка через русский NSIS-мастер, запись в «Установка и удаление программ», деинсталлятор. |
| `rcon-codmw-v1.0.8-windows-x64-portable.zip` | Portable-версия без установки. Распакуйте архив и запустите `RCON CoDMW.exe`. |

Дополнительно в пакеты входят консольные программы `rcon-codmw-cli` и `rcon-codmw-tui`, русский README, история изменений и лицензионные уведомления.

Каждый файл имеет отдельный `.sha256`. Проверка в PowerShell:

```powershell
$expected = (Get-Content '.\rcon-codmw-v1.0.8-windows-x64.msi.sha256').Split(' ')[0]
$actual = (Get-FileHash '.\rcon-codmw-v1.0.8-windows-x64.msi' -Algorithm SHA256).Hash.ToLowerInvariant()
if ($expected -ne $actual) { throw 'SHA-256 не совпадает' }
```

## Настройки и безопасность

Файл настроек:

```text
%APPDATA%\RCON CoDMW\config.json
```

Настройки portable-версии тоже хранятся в профиле пользователя, а не внутри ZIP. Встроенный идентификатор `Custom server list` остаётся неизменным в JSON и переводится только на экране; пользовательские названия списков не изменяются.

**Внимание:** если включено сохранение RCON-пароля, он записывается в `config.json` в открытом виде. Не публикуйте этот файл, его резервные копии или экспорт серверов с паролями. Не добавляйте их в Git.

Проверка обновлений использует публичный GitHub Releases API без встроенного токена. Токен GitHub нельзя встраивать в программу: любой пользователь сможет извлечь его. Для проверки обновлений репозиторий должен быть общедоступным, а релиз — опубликованным, не черновиком.

## Сборка на GitHub

Workflow [.github/workflows/build.yml](.github/workflows/build.yml) выполняет:

1. проверку `cargo fmt`;
2. Clippy с запретом предупреждений;
3. все тесты;
4. release-сборку трёх программ;
5. создание portable ZIP, MSI и EXE;
6. создание SHA-256;
7. публикацию релиза при запуске по тегу версии.

Основная ветка — `main`, runner — `windows-2025`, Rust — `1.95.0`, WiX — `5.0.2`, NSIS устанавливается через Chocolatey.

### Публикация версии 1.0.8

Создайте общедоступный репозиторий `K-Faktor/RCON-CoDMW`, поместите этот исходник в `main`, затем создайте тег **на том коммите, который должен быть выпущен**:

```bash
git fetch origin
git tag -a v1.0.8 -m "RCON CoDMW 1.0.8" origin/main
git push origin refs/tags/v1.0.8
```

Если тег уже указывает на старый коммит, его необходимо осознанно перенести на нужный коммит. Workflow проверяет совпадение `v1.0.8` с `version = "1.0.8"` в `Cargo.toml` и не публикует несоответствующий пакет.

Обычный push в `main` и pull request только проверяют проект и создают временный artifact, не публикуя релиз.

При использовании другого адреса репозитория замените его в `src/app.rs`, `packaging/windows/rcon-codmw.wxs`, `packaging/windows/rcon-codmw.nsi` и ссылках документации. Workflow подставляет фактический `github.repository` в адрес обновлений при сборке.

## Локальная сборка

Требуется Rust 1.95 или совместимая более новая версия:

```powershell
cargo fmt --all -- --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked --all-targets -- --test-threads=1
cargo build --release --locked --bins
```

Для MSI нужен WiX Toolset 5.0.2 с расширениями `WixToolset.UI.wixext` и `WixToolset.Util.wixext`; для EXE — NSIS. Точные команды упаковки находятся в workflow и работают на Windows. Linux не может создать MSI штатным WiX: WiX Toolset поддерживает только Windows.

Переменные окружения для сборки при необходимости переопределяют адреса:

- `RCON_CODMW_HOMEPAGE` — репозиторий GitHub и Releases API;
- `RCON_CODMW_WEBSITE` — публичный сайт;
- `RCON_CODMW_GAMES_DOC` — документация по играм.

## Лицензия и происхождение

Проект распространяется по [GNU GPL v3.0 или более поздней версии](LICENSE). Сохранены уведомления openHLSW, сведения об авторах и лицензии игровых значков, флагов и библиотек.

Базовая версия: **openHLSW 0.14.0**, upstream: [DennisPohlmann/openHLSW](https://github.com/DennisPohlmann/openHLSW). RCON CoDMW является отдельным форком и не связан с авторами оригинального HLSW. История upstream сохранена в `CHANGELOG.md`.

Использованы предоставленные владельцем проекта значки CoDMW. Окно «О программе» и изображения установщиков оформлены в палитре сайта: `#10171c`, `#daa04f`, `#536368`, `#eef0e9`.
