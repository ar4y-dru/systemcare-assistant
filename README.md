# SystemCareAssistant

Консольная утилита и графический интерфейс для диагностики Linux: батарея,
SMART накопителей, оперативная память, целостность пакетов и события ядра.
Проверки можно запускать по расписанию и сохранять в историю отчётов.

- [Скачать сборки для Linux x86_64 и AArch64](https://github.com/ar4y-dru/systemcare-assistant/releases)
- [Руководство пользователя (PDF)](SystemCareAssistant-UserGuide-RU.pdf)
- [История изменений](CHANGELOG.md)
- [Сообщить об ошибке или предложить улучшение](https://github.com/ar4y-dru/systemcare-assistant/issues/new/choose)
- [Задать вопрос или оставить отзыв](https://github.com/ar4y-dru/systemcare-assistant/discussions)

В замечаниях указывайте версию программы, дистрибутив и шаги воспроизведения.
Не прикладывайте пароли, ключи, серийные номера, IP-адреса и полные журналы диагностики.


## Установка на Linux x86_64 и AArch64

Скачайте установочный пакет для своего дистрибутива и архитектуры со страницы
выпуска.

| Дистрибутив | Пакет | Архитектуры пакета |
| --- | --- | --- |
| Debian, Ubuntu, Linux Mint | `.deb` | `amd64`, `arm64` |
| Fedora, openSUSE | `.rpm` | `x86_64`, `aarch64` |
| Arch Linux и совместимые системы | `.pkg.tar.zst` | `x86_64`, `aarch64` |

Откройте скачанный файл в графическом установщике пакетов и нажмите
«Установить». Если файл открылся как архив, щёлкните по нему правой кнопкой и
выберите установщик пакетов через «Открыть с помощью». В Arch используйте пункт
установки локального пакета в графическом менеджере, если он поддерживает эту
операцию. После установки найдите **SystemCareAssistant** в общем меню приложений
или через системный поиск.
Пакетный менеджер установит Tcl/Tk из репозиториев и удалит ярлык при удалении
программы. Графический интерфейс работает в X11, Wayland через XWayland, а установочные
пакеты также включают нативный GTK4-интерфейс: `systemcare gui --wayland`.
В openSUSE установщик может запросить подтверждение установки локального RPM
без подписи.

Если текст в окне Hyprland выглядит пиксельным при увеличенном масштабе монитора,
проверьте параметр `xwayland.force_zero_scaling`. Он отключает увеличение готового
изображения окна средствами композитора, поэтому на HiDPI окно может стать мельче.
После переключения закройте и заново запустите SystemCareAssistant.
[Документация Hyprland](https://wiki.hypr.land/configuring/extra/xwayland/)

## Запуск из переносимого архива

В выпуске публикуются архивы `systemcare-linux-x86_64.zip` для x86_64 и
`systemcare-linux-aarch64.zip` для AArch64. Архив содержит исполняемый файл
`systemcare` и `LICENSE`. Распакуйте подходящий архив в отдельную папку с
сохранением Unix-прав (проверено с `bsdtar` на Arch):

```sh
archive="systemcare-linux-$(uname -m).zip"
bsdtar -xf "$archive"
./systemcare --help
./systemcare gui
```

Для `gui` нужны Tcl/Tk (`wish`) и сессия X11 или XWayland. Команды в терминале
работают без Tk. Запускайте интерфейс из своей графической сессии, без `sudo`.
В узком или низком окне команды находятся в меню «Проверки», экспорт остаётся
отдельной кнопкой, а `Ctrl+F` открывает поиск по журналу.

## Расписание

Ежемесячная проверка на конкретную дату задаётся числом от 1 до 31. Если нужен
запуск в последний день каждого месяца независимо от его длины, используйте
`last`:

```sh
systemcare schedule add monthly last 09:00
```

По умолчанию задание сохраняет полный отчёт. Для периодического сбора лёгких
замеров батареи и накопителей добавьте перед расписанием слово `health`:

```sh
systemcare schedule add health daily 09:00
systemcare schedule add health weekly mon 09:00
systemcare schedule add health monthly last 09:00
```

Такое задание выполняет `health --record --scheduled --json`; затем данные доступны в
`systemcare trends`, а при включённых уведомлениях оно сообщает о новых пороговых
предупреждениях. Просмотр и удаление выполняются обычно, например
`systemcare schedule list` и `systemcare schedule remove health-daily-0900`.
Для cron SystemCareAssistant добавляет защиту от запуска 28–31 числа в месяце,
где этот день не является последним.

## Структурированная диагностика

Для автоматизации и интеграции предусмотрен стабильный машиночитаемый формат:

```sh
systemcare diagnose quick --json
systemcare diagnose storage --json --include-output
```

Доступные профили: `quick` (батарея и события ядра), `storage` (пакеты,
файловые системы и SMART), `boot` (загрузка и обновления ядра) и `full` (все
проверки и тест памяти). Без аргумента используется `quick`. В Tk-интерфейсе
профиль выбирается через «Проверки → Структурированная диагностика», а в
нативной GTK4-оболочке Wayland — через список профилей рядом с кнопкой
«Диагностика».

Результат содержит версию схемы, профиль, сведения об окружении, сводку,
отдельные проверки и замечания с устойчивыми кодами, например
`integrity.findings`, `smart.failure` или `kernel.updates_available`. Контракт
описан в [JSON Schema v1](schemas/diagnostic-report-v1.schema.json).

Коды возврата: `0` — проверка завершена без замечаний, `1` — найдены
замечания или доступны обновления, `3` — данные получены не полностью,
`4` — ошибка запуска или обработки отчёта.

После диагностики Tk- и GTK4-интерфейсы предлагают безопасные следующие шаги:
`scrub` открывается только для фактических замечаний `filesystem.findings`,
`health` — для SMART и недоступной батареи, отчёт о загрузке — для `boot.*` и
`events.*`, а для неполных или неизвестных результатов предлагаются повтор и
пакет поддержки. Для `integrity.*` очистка пакетов автоматически не
предлагается; отсутствие батареи на стационарной системе считается
информационным результатом без лишних действий. Эти действия не удаляют
пакеты и не изменяют накопители автоматически. Для
`kernel.updates_available` показывается только рекомендация установить
обновления штатным способом вручную: GUI не запускает установку ядра.

По умолчанию технический вывод команд в JSON не включается. Флаг
`--include-output` добавляет его в поле `evidence`. Такой вывод может содержать
имена пользователей, пути, серийные номера устройств и другие локальные данные:
проверьте его перед публикацией. Полные отчёты, сохранённые через
`systemcare full --save`, также содержат структурированное поле
`diagnostic_report` в `systemcare reports --history --json`.

## Тренды состояния батареи и накопителей

`systemcare health --record` сохраняет измеренные показатели в историю. По этим
замерам команда `systemcare trends` показывает компактную сводку без серийных
номеров и других идентификаторов оборудования:

```sh
systemcare health --record
systemcare trends
systemcare trends --limit 14
systemcare trends --json
```

Для каждого устройства и показателя выводятся текущее, минимальное и
максимальное значения, изменение к первому и предыдущему измерению, число точек
и границы периода. `--limit` ограничивает последние N файлов замеров (от 1 до
120, по умолчанию 30). Формат `--json` версионирован и описан в
[JSON Schema v1](schemas/health-trends-v1.schema.json). Если история пуста,
команда завершается успешно и подсказывает, как сохранить первый замер.

### Пороговые предупреждения

По умолчанию `health` предупреждает о снижении остаточной ёмкости батареи ниже
80 % и достижении 1000 циклов зарядки, износе накопителя от 80 %, температуре
накопителя от 70 °C, а также о любых ошибках носителя и секторов. В JSON-выводе
поля `alerts` содержат все текущие срабатывания, а `new_alerts` — только новые
относительно предыдущего сохранённого замера.

Плановые задания и прямой запуск
`systemcare health --record --scheduled --json` отправляют desktop-уведомление,
если включён режим `systemcare reports --notifications on`. Повторный замер с
тем же состоянием не создаёт дубликат: уведомление снова появится после смены
устройства, изменения порога или нового типа срабатывания. Серийные номера и
внутренние идентификаторы в предупреждения и `new_alerts` не попадают.

Пороги настраиваются в разделе `health.*`; значение `0` отключает отдельный
порог:

```sh
systemcare config set health.battery_health_percent 75
systemcare config set health.battery_cycle_count 800
systemcare config set health.disk_wear_percent 85
systemcare config set health.disk_temperature_c 65
systemcare config set health.media_errors 1
systemcare config set health.sector_errors 1
```

## Пакет поддержки для обращения в поддержку

Команда `support export` собирает один JSON-файл для передачи разработчику без
ручного копирования журналов:

```sh
systemcare support export
systemcare support export --all --output systemcare-problem.json
systemcare support export --output - --failed-services
```

По умолчанию создаётся файл `systemcare-support-ГГГГММДД-ЧЧММСС.json` с правами
`0600`: читать его может только владелец. Существующий файл не перезаписывается;
для осознанной замены добавьте `--force`. Флаг `--all` включает сбойные службы и
ошибки загрузки, а `--output -` печатает JSON в стандартный вывод.

Перед записью экспорт удаляет из строк значения, похожие на пароли, токены,
приватные ключи, URL, адреса электронной почты, IP- и MAC-адреса, UUID, имена
пользователей и хостов, а также домашние пути. Это автоматическая защита
best-effort: она не гарантирует удаление всех локальных сведений. Перед
публикацией файла обязательно просмотрите его. В Tk-интерфейсе пакет
открывается через «Проверки → Отчёт для поддержки», а нативная GTK4-оболочка
Wayland использует тот же безопасный экспорт через кнопку «Безопасный пакет».

## Конфигурация и хранение истории
Настройки хранятся в JSON-файле `$XDG_CONFIG_HOME/systemcare/config.json`
(по умолчанию `~/.config/systemcare/config.json`) и доступны через CLI:

```sh
systemcare config show
systemcare config set reports.retention_days 30
systemcare config set reports.max_reports 100
systemcare config set reports.auto_prune off
systemcare config set health.disk_temperature_c 65
systemcare config reset
```

По умолчанию сохраняется не более 200 отчётов, а отчёты старше 90 дней
удаляются автоматически после сохранения нового полного отчёта. Значение `0`
отключает соответствующее ограничение; `reports.auto_prune off` оставляет
очистку только явной. Перед удалением можно посмотреть список:

```sh
systemcare reports --prune --dry-run
systemcare reports --prune --dry-run --json
systemcare reports --prune
```

Команда очистки обрабатывает только файлы отчётов, созданные SystemCareAssistant,
и не затрагивает незавершённые `.partial`-файлы.

## Сборка и проверки

Из корня проекта в PowerShell с Docker и Python 3 (архив сначала собираем отдельно
от опубликованного файла):

```powershell
docker build --platform linux/amd64 --target binary --output type=local,dest=target/staging .
python scripts/package-linux-zip.py target/staging/systemcare target/staging/systemcare-linux-x86_64.zip --license LICENSE
.\tests\matrix.ps1 -Output target/staging -ReuseBinary

docker build --platform linux/arm64 --target binary --output type=local,dest=target/staging-aarch64 .
python scripts/package-linux-zip.py target/staging-aarch64/systemcare target/staging-aarch64/systemcare-linux-aarch64.zip --license LICENSE
```

На GitHub Actions проверки выполняются для обычной и Wayland-конфигурации:
`cargo fmt --check`, `cargo test --locked`, Clippy, ShellCheck, проверки Python и
метаданных пакетов. CLI-матрица запускает бинарник на Debian, Ubuntu, Fedora,
openSUSE и Alpine, а для x86_64 дополнительно на Arch Linux. AArch64 собирается
на нативном ARM64 runner. Скрипт упаковки сохраняет права `0755` и создаёт
одинаковый ZIP при повторной упаковке того же бинарника в той же среде.

Установочные пакеты используют отдельный релизный бинарник с включённым GTK4
Wayland-интерфейсом. Версия берётся из `Cargo.toml`.

```powershell
docker build --platform linux/amd64 --target packages --output type=local,dest=target/packages
docker build --platform linux/arm64 --target packages --output type=local,dest=target/packages-aarch64
```

Для регрессии интерфейса на Linux используйте изолированный Xvfb с Xauthority.
Тест запускает собранный `systemcare gui` в локалях `C` и `C.utf8`, проверяет
компоновку при `227×303`, переход в широкий режим, команды меню, поиск, фильтр
и сохранение журнала. Для PNG-снимков можно задать `SYSTEMCARE_TK_CAPTURE=import`.

```sh
mkdir -p target/tk-smoke
xvfb-run -a -s '-screen 0 1440x900x24 -dpi 96' \
  sh tests/tk-layout-smoke.sh target/staging/systemcare target/tk-smoke
```

## Проверка очистки и расписаний перед релизом

Запускайте её только в одноразовой QEMU-ВМ. Тест создаёт виртуальные диски,
устанавливает в госте три тестовых пакета и проверяет, что предпросмотр и отмена
не меняют список пакетов, а подтверждение удаляет только выбранный пакет.
Затем он проверяет запуск отчётов по cron и пользовательскому systemd и удаляет
созданные расписания. Оба монтирования данных хоста — только для чтения:

```powershell
docker build -f tests/Dockerfile.vm -t systemcare-test-vm:trixie tests
$binary = (Resolve-Path -LiteralPath 'target/staging/systemcare').Path
$tests = (Resolve-Path -LiteralPath 'tests').Path
docker run --rm --network none -e VM_MODE=release `
  --mount "type=bind,source=$binary,target=/build/systemcare,readonly" `
  --mount "type=bind,source=$tests,target=/tests,readonly" `
  systemcare-test-vm:trixie /bin/sh /tests/vm-run.sh
```

## Совместимость: проверено и в планах

На физическом Arch-ноутбуке для 0.1.0 проверены физическая батарея, NVMe SMART,
один короткий проход `memtester`, сохранение и повторное открытие полного отчёта.

Актуальный статус выполненных и оставшихся работ: [PLAN.md](PLAN.md).

- [ ] Повторить проверку компактного окна и экспорта в пользовательской сессии Hyprland.
      Предыдущая сборка от 27.11.2026 проверена на Xvfb и на Arch/Sway с XWayland при 200%.
- [ ] Сверить SMART с `smartctl` на физическом SATA-накопителе, когда он будет доступен.

## Лицензия

Проект распространяется по лицензии MIT. Полный текст находится в [LICENSE](LICENSE).
