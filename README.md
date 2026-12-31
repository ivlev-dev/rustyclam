# RustyClam

Кроссплатформенный антивирус на движке ClamAV (`libclamav` / `libfreshclam` через FFI), с интерфейсом на Rust + GPUI, фоновым демоном `rustyclamd` и привилегированным помощником `rustyclam-helper` (fanotify on-access и системный скан, только Linux).

Поддерживаемые платформы:
- **Linux (Wayland)**: полная функциональность — UI, daemon, фоновый inotify-watcher, helper с fanotify on-access, системный плановый скан, трей `ksni`, systemd-юниты. Пакеты в AUR: `rustyclam` (сборка из исходников с `-C target-cpu=native`) и `rustyclam-bin` (готовый бинарник: определяет x86_64 v1/v2/v3/v4 или arm64 и скачивает соответствующий пакет из GitHub Releases).
- **macOS**: UI (GPUI), daemon (Unix-сокет), сканирование/карантин/обновление баз ClamAV, фоновая защита inotify-аналога (`notify`), нативный трей (`tray-icon` + `tao`) с шаблонной монохромной иконкой, адаптирующейся к светлой/тёмной теме меню-бара, автозапуск через LaunchAgent (`~/Library/LaunchAgents/org.rustyclam.daemon.plist`); daemon работает как фоновая программа (Accessory, без иконки в Dock). Системные уведомления отправляются от bundle id `org.rustyclam.RustyClam`. Установочный образ `RustyClam-*.dmg` (`.app` с вложенными ClamAV dylib, `freshclam`, `certs`). Helper/fanotify/systemd недоступны.
- **Windows**: UI (GPUI), daemon (loopback TCP + токен-рукопожатие вместо Unix-сокета), сканирование/карантин/обновление баз ClamAV, фоновая защита, нативный трей (`tray-icon` + `tao`, цветная иконка), автозапуск через `HKCU\Software\Microsoft\Windows\CurrentVersion\Run` (значение `RustyClamDaemon`); release-сборка `rustyclamd.exe` использует GUI-subsystem (без консольного окна). Для системных уведомлений регистрируется AppUserModelID `org.rustyclam.RustyClam` (`HKCU\Software\Classes\AppUserModelId\org.rustyclam.RustyClam`) и используется в toast. Установщики MSI для amd64 и arm64 с вложенными DLL ClamAV, `freshclam.exe`, `certs`. Helper/fanotify/systemd недоступны.
- **Форматы релизов**: Arch `.pkg.tar.zst`, `.deb` (Ubuntu и Debian), `.rpm` (Fedora и openSUSE), AppImage, Flatpak, Snap — для amd64 (`x86_64_v1`…`v4`) и arm64; macOS DMG (`x86_64`, `arm64`); Windows MSI (`amd64`, `arm64`). Все сборки — с `lto = "thin"`, `codegen-units = 1`. В Flatpak/Snap/AppImage доступны UI + daemon + сканирование (без привилегированного helper/fanotify/systemd).

## Возможности

- **Проверка** файлов и каталогов через `libclamav` (FFI, без CLI-обёрток): быстрая проверка (Загрузки, Документы, Рабочий стол, `/tmp`) и свои пути; многопоточное сканирование (до 32 потоков, `cl_engine_addref` на поток), отменяемый обход файлов, лимит `max_file_count`; прогресс, текущий файл, отмена, статистика, список найденных угроз с перемещением в карантин.
- **Честная классификация результата** (`ScanStatus`): `clean`, `threats_found`, `completed_with_errors`, `cancelled`, `failed`. Ошибки доступа/чтения и ошибки движка больше не маскируются под «чисто»: скан с ошибками получает `completed_with_errors` (или `failed`, если не проверен ни один файл), а UI показывает предупреждение и событие.
- **Одно окно.** Повторный запуск приложения или клик по значку в трее не создают новое окно: единственный экземпляр защищён `flock` на `ui.lock` (без гонки `remove_file`), повторный процесс активирует открытое окно или запускает быструю проверку и выходит. Закрытие окна на Windows/macOS скрывает окно/приложение в трей (процесс UI остаётся, повторный запуск или клик по трею восстанавливает окно); на Linux закрытие окна завершает UI.
- **Демон `rustyclamd`** — отдельный процесс, который держит загруженный движок и базы в памяти постоянно, обслуживает UI по Unix-сокету и обеспечивает фоновую защиту:
  - повторный запуск окна не перезагружает базы;
  - автозапуск при входе в систему: Linux — XDG desktop entry (`~/.config/autostart/rustyclamd.desktop`) и systemd user unit с `WantedBy=default.target` в `packaging/` (hardening-опции systemd); Windows — значение `RustyClamDaemon` в `HKCU\Software\Microsoft\Windows\CurrentVersion\Run`; macOS — LaunchAgent `~/Library/LaunchAgents/org.rustyclam.daemon.plist` (`RunAtLoad`, `ProcessType=Background`, `LimitLoadToSessionType=Aqua`);
  - значок в трее с меню «Открыть RustyClam», «Проверить компьютер», «Выход» (Ru/En), левый клик открывает UI, «Выход» отправляет `quit` в UI и останавливает демон (UI завершается полностью): Linux — StatusNotifierItem через `ksni`, Windows/macOS — нативный трей через `tray-icon` + `tao` (на macOS иконка шаблонная монохромная, на Windows/Linux — цветная);
  - одна копия демона защищена lock-файлом, права сокета `0600`/каталога `0700`, проверка `SO_PEERCRED` (только свой UID);
  - протокол JSON-lines: `Status`, `Subscribe`, `Scan`, `Cancel`, `Update`, `SetConfig`, `GetSettings`, `SaveSettings`, `QuarantineList/Add/Restore/Delete`, `HistoryList/Delete/Clear`, `ScanPath`, `SystemReports`. Настройки, история и карантин изменяются только через демон (единый писатель, права `0600`, атомарная запись с `fsync`). Пути в протоколе сериализуются lossless: UTF-8 — строкой (обратная совместимость), не-UTF-8 Unix — `{"unix_bytes":[…]}` (Windows — `{"windows_wide":[…]}`).
- **Обновление баз**: ручное обновление из UI и опциональное автообновление (по умолчанию выключено, включается в настройках; интервал по умолчанию 24 ч). Скачивание через `libfreshclam` (с межпроцессной блокировкой `flock`, с корректно заданным каталогом сертификатов), при отсутствии `libfreshclam` — fallback на `/usr/bin/freshclam`. Движок перезагружается только если базы реально обновились. Если системный каталог `/var/lib/clamav` недоступен на запись, daemon использует `~/.local/share/rustyclam/database` и при первом запуске копирует туда существующие базы. UI предупреждает баннером, если база старше 3 суток.
- **Привилегированный помощник `rustyclam-helper`** (systemd system unit, root):
  - **on-access защита через fanotify** (`FAN_OPEN_PERM`/`FAN_OPEN_EXEC_PERM`): файл проверяется до открытия/исполнения и блокируется (`FAN_DENY`) при угрозе; помощник сканирует локальным root-движком (`EngineProvider`), не доверяя пользовательскому сокету; карантин выполняется локально в `/var/lib/rustyclam/quarantine`; кэш чистых вердиктов по `(dev, ino, ctime, mtime, size)` (учитывает изменение метаданных) с TTL 600 с, пул воркеров, ожидание вердикта для повторных открытий, сканирование по event fd с перепроверкой перед карантином; при fallback на inode-марки новые каталоги отслеживаются через inotify и рекурсивно получают inode-марки, остановка по сигналу; переполнение очередей — fail-open с ограничением частоты записей в журнал;
  - **плановый полный скан системы** (при старте через 60 с и далее каждые `scan_interval_hours`), карантин находок, отчёт в `/var/lib/rustyclam/reports/<id>.json` (виден в истории UI как «Системная проверка»);
  - без root/fanotify помощник не падает: пишет предупреждение и работает в режиме планового скана;
  - конфиг `/etc/rustyclam/helper.json` (пример — `packaging/rustyclam-helper.json.example`, устанавливается с правами `0600` и владельцем root), marker `/run/rustyclam/helper.active`; пути и размер файла в конфиге валидируются. Конфиг читается без TOCTOU: `O_NOFOLLOW|O_CLOEXEC`, проверка регулярного файла, размера ≤ 64 KiB, владельца root и запрета записи для группы/других по `fstat` уже открытого дескриптора, симлинк отклоняется. Systemd-юнит работает с `NoNewPrivileges=true`, `ProtectSystem=full`, `ProtectKernelLogs=true`, `ProtectClock=true`, `ProtectHostname=true`, `RestrictRealtime=true`, `SystemCallArchitectures=native`.
- **Фоновая защита (inotify) в пользовательском демоне**: новые и изменённые файлы в Загрузках, Документах, Рабочем столе, а также в `~/.config/autostart`, `~/.config/systemd/user`, `~/.local/bin`, `~/.bashrc`, `~/.profile`, `~/.zshrc` автоматически проверяются; угрозы шифруются и переносятся в карантин, приходят системные уведомления и события в UI. Пул воркеров, дедупликация, дебаунс, ограниченные очереди. Уведомления о realtime-детекциях из daemon отключаются настройкой «Уведомлять о завершении проверки» (флаг `notifications` проброшен в `DaemonConfig`).
- **Карантин v2**: потоковый ChaCha20-Poly1305 по чанкам 1 MiB (файл не читается целиком в память — нет OOM на больших файлах), случайный nonce, AAD = id + counter чанка; заголовок `RQTN2`, временный файл с `O_EXCL|O_NOFOLLOW` и `0600`, атомарный индекс, межпроцессная блокировка `flock`; восстановление в исходный путь без перезаписи (`name.restored.ext`) с сохранением прав и mtime; безвозвратное удаление; валидация id.
- **История проверок** (JSON, до 200 записей, flock, атомарная запись с уникальным tmp + fsync каталога), **журнал событий**, **обновление баз** через `libfreshclam` с прогрессом и перезагрузкой движка в демоне; системные отчёты помощника отображаются в истории.
- **Настройки**: язык интерфейса (русский / English), тема (светлая / тёмная / как в системе), сканирование архивов, эвристика, символические ссылки, лимит размера файла, потоки сканирования (1…ядра, до 16), потоки фоновой защиты (1…ядра), автообновление баз (по умолчанию выключено), исключённые пути, каталог баз, фоновая защита, автозапуск, уведомления (настройка «Уведомлять о завершении проверки» также отключает фоновые уведомления daemon о realtime-детекциях). Повреждённый `settings.json` сохраняется как `settings.json.corrupt-<ts>` (не перезаписывается молча) и возвращается ошибка. Сохранение настроек в UI сериализовано и коалесцируется единым фоновым воркером.
- **Дизайн**: темы «морская соль» и «ночная вахта», шрифты IBM Plex Sans / Mono, радиальный индикатор-«раковина» на обзоре, адаптивная вёрстка, пружинные анимации, fade+slide переходы, баннер устаревших баз, статус fanotify/inotify в настройках; при `reduce_motion` анимации отключаются.

## Скриншоты

| Обзор (светлая тема) | Обзор (тёмная тема) |
| --- | --- |
| ![Обзор](docs/screenshots/overview-light.png) | ![Тёмная тема](docs/screenshots/overview-dark.png) |

| Результат проверки | Карантин |
| --- | --- |
| ![Проверка](docs/screenshots/scan-result.png) | ![Карантин](docs/screenshots/quarantine.png) |

| История | Настройки |
| --- | --- |
| ![История](docs/screenshots/history.png) | ![Настройки](docs/screenshots/settings.png) |

| Компактный обзор | Компактный карантин |
| --- | --- |
| ![Компактный обзор](docs/screenshots/compact-overview.png) | ![Компактный карантин](docs/screenshots/compact-quarantine.png) |

## Архитектура и лицензии

```
crates/protocol  — MIT: DTO, JSON-lines протокол, пути, кроссплатформенный IPC (Unix-сокет / Windows TCP+токен)
crates/core      — GPL-2.0-only: FFI ClamAV (clamav-sys), сканер (1 и N потоков), потоковый карантин, история, настройки, обновление баз
crates/clamav-sys — GPL-2.0-only: FFI-привязки libclamav/libfreshclam, проверка версии >= 1.0 в build.rs, layout-тесты fc_config
crates/daemon    — GPL-2.0-only: rustyclamd — сокет, движок в памяти, фоновая защита, автообновление, трей, автозапуск, логирование
crates/helper    — GPL-2.0-only: rustyclam-helper — fanotify on-access, плановый скан системы, системный карантин/отчёты
crates/app       — Apache-2.0: GPUI-приложение rustyclam (Wayland). Не линкуется с GPL-крейтами, общается с демоном только по сокету
```

Разделение лицензий: `libclamav`/`libfreshclam` распространяются под GPL-2.0-only, поэтому ядро, демон и помощник — `GPL-2.0-only`. UI-бинарник `rustyclam` — самостоятельная программа под `Apache-2.0` (совместима с GPUI), зависящая только от MIT-крейта `rustyclam-protocol` и общающаяся с GPL-демоном через Unix-сокет (агрегация отдельных программ). Это снимает прежнюю несовместимость GPUI (Apache-2.0) и GPL-2.0-only. Проверка границы лицензий автоматизирована в CI (`cargo tree -p rustyclam-app | grep -E 'rustyclam-(core|daemon|helper)'`).

- Сокет демона: `$XDG_RUNTIME_DIR/rustyclam/daemon.sock` (или `$RUSTYCLAM_HOME/run/daemon.sock`), права `0600`, каталог `0700`.
- Протокол: по одному JSON-объекту на строку. Потоковые события: `Engine`, `Scan`, `UpdateProgress`, `UpdateFinished`, `Realtime`. Одноразовые ответы: `Status`, `Settings`, `QuarantineList/Added/Restored`, `History`, `Reports`, `Verdict`, `Ack`, `Error`. Запросы ограничены 1 МБ, число соединений 64, подписчиков 32, таймауты сокета.
- UI открывает окно сразу и подключается к демону в фоне. Если демон не запущен, UI запускает `rustyclamd` (detached, `setsid`), подписывается на события и запрашивает настройки/историю/карантин/отчёты.
- Демон читает `settings.json` при старте (при повреждении — предупреждение и дефолты, файл не теряется); изменения из UI приходят через `SaveSettings` и применяются на лету (перезагрузка движка — только при смене каталога баз).

## Сборка

Требования: Rust 1.100.0 (зафиксирован в `rust-toolchain.toml`), `pkg-config`, `libclamav` 1.x (проверяется `>= 1.0` в `clamav-sys/build.rs`) + `libfreshclam` (опционально; иначе fallback на бинарник `freshclam`), для GPUI/Wayland (Linux) — `libwayland`, `libxkbcommon`, `fontconfig`, Vulkan loader (или OpenGL), `clang`/`cmake` для сборки wgpu.

- **Linux (Arch)**: зависимости `clamav wayland libxkbcommon fontconfig vulkan-icd-loader`, для сборки `cargo rust pkgconf clang cmake vulkan-headers`.
- **macOS**: `brew install clamav pkg-config`, затем `cargo build --release --locked -p rustyclam-app -p rustyclam-daemon`; `libclamav`/`libfreshclam` ищутся через pkg-config или Homebrew-префиксы (`/opt/homebrew`, `/usr/local`).
- **Windows (MSVC)**: скачайте официальный `clamav-1.5.5.win.x64.zip`, задайте `CLAMAV_LIB_DIR` (каталог с `clamav.lib`, `freshclam.lib`) и `CLAMAV_INCLUDE_DIR` (каталог `include`), затем `cargo build --release --locked -p rustyclam-app -p rustyclam-daemon`; рядом с `.exe` должны лежать DLL ClamAV и `freshclam.exe`. Release-сборка `rustyclamd.exe` использует GUI-subsystem (без консольного окна), поэтому по умолчанию лог пишется в файл.

```bash
cargo build --release --workspace
```

Бинари: `target/release/rustyclam` (UI, Apache-2.0), `target/release/rustyclamd` (демон), `target/release/rustyclam-helper` (привилегированный помощник, Linux; на macOS/Windows собирается заглушка).

Готовые сборки публикуются в GitHub Releases workflow `.github/workflows/release.yml` на тег `v*`:
- Linux: `x86_64_v1`…`v4` и `aarch64` (через официальные бинарники ClamAV 1.5.5, вложенные в `/usr/lib/rustyclam`; rpath `$ORIGIN/../lib/rustyclam`): `.tar.gz`, Arch `.pkg.tar.zst`, `.deb` (Ubuntu/Debian), `.rpm` (Fedora/openSUSE), AppImage, Flatpak, Snap;
- macOS: `RustyClam-<ver>-macos-x86_64.dmg` и `...-macos-arm64.dmg`;
- Windows: `RustyClam-<ver>-amd64.msi` и `...-arm64.msi`;
- на тег `v*` также обновляются AUR-пакеты `rustyclam` (исходники, `-C target-cpu=native`) и `rustyclam-bin` (динамический выбор готового пакета по CPU/архитектуре, с проверкой SHA-256).

## Установка

**Arch Linux (AUR):**
```bash
yay -S rustyclam        # сборка из исходников с target-cpu=native
yay -S rustyclam-bin    # готовый пакет под ваш x86_64 v1-v4 / aarch64
# или вручную:
git clone https://aur.archlinux.org/rustyclam.git && cd rustyclam && makepkg -si
```
`rustyclam-bin` при сборке определяет микроархитектуру CPU (`v1`…`v4`) или `aarch64`, скачивает соответствующий `rustyclam-<ver>-<arch>_<variant>.pkg.tar.zst` из GitHub Releases и проверяет SHA-256.
После установки: `systemctl --user enable --now rustyclamd` (демон/фоновая защита), при необходимости `sudo systemctl enable --now rustyclam-helper` (fanotify on-access; конфиг `/etc/rustyclam/helper.json`, пример в `/usr/share/rustyclam/helper.json.example`).

**Из исходников / локально:**
```bash
./packaging/install.sh
```

Скрипт копирует бинари в `~/.local/bin`, иконку и `.desktop` в `~/.local/share`, устанавливает user unit `rustyclamd.service` и автозапуск, а при наличии root/sudo — system unit `rustyclam-helper.service`, конфиг `/etc/rustyclam/helper.json` и включает помощник. Без root помощник не устанавливается, но выводится точная команда для `sudo`. Удаление — `./packaging/uninstall.sh`.

## Производительность

Замеры на тестовой машине (release-сборка, ClamAV 1.5.5, 3 628 218 сигнатур):

- **Загрузка баз.** `libclamav` компилирует сигнатуры в памяти ~9,7 с при старте демона (пик ~1 ГБ). Демон хранит движок постоянно: загрузка один раз при старте демона с прогрессом в UI, а не при каждом запуске окна; автозапуск делает загрузку незаметной. При перезагрузке баз старый рабочий экземпляр сохраняется до успешной загрузки нового.
- **Запуск демона и окна.** Сокет демона готов через ~16 мс после запуска (UI подключается, не дожидаясь баз). Повторный запуск окна не ждёт загрузку баз.
- **Сканирование.** 401 файл (400 чистых + EICAR) — ~0,97 с; 74 файла исходников — 0,27 с. Потоки задаются в настройках (по умолчанию min(8, ядра), до 16): `/usr/bin` (4389 файлов) один поток — 231,6 с, 4 потока — 51,5 с (×4,5). Список файлов собирается через `HashSet` с проверкой отмены и лимитом `max_file_count`; прогресс батчится и троттлится (60 мс UI, 100 мс демон), отмена — отдельным запросом. Настройки «архивы», «эвристика», лимит размера и `max_file_count`/`max_recursion` применяются в движке/фильтрации. Отмена прерывает текущий файл через scan-callback ClamAV, а UI показывает состояние «Останавливается…».
- **Карантин.** Потоковое шифрование чанками по 1 МиБ: память O(1) от размера файла, SHA-256 инкрементально.
- **Фоновая защита.** Пул воркеров (по умолчанию 2), общий движок (`Arc<ClamEngine>` + `thread_ref`), дедупликация в watcher и в пуле.
- **On-access (helper).** fanotify permission events + кэш чистых вердиктов с учётом `ctime` (TTL 600 с, до 8192 записей) + пул воркеров; mount-марки для точек монтирования (с fallback на рекурсивные inode-марки для вложенных путей); в inode-режиме inotify следит за новыми каталогами и рекурсивно ставит inode-марки, корректно останавливается по сигналу; при переполнении очереди событие пропускается с `FAN_ALLOW` и предупреждением в журнал (логирование троттлится); при таймауте ожидания вердикта по повторному открытию — `FAN_DENY`.

## Тесты и CI

```bash
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
cargo fmt --all -- --check
```

- `rustyclam-protocol` (21 тест) — DTO, сериализация запросов/событий, lossless-пути (UTF-8, не-UTF-8 Unix, обратная совместимость строк), санитизация, обратная совместимость настроек, `UpdateFinished` в `request_once_timeout`.
- `clamav-sys` (3 теста) — константы и layout `fc_config`.
- `rustyclam-core` (68 тестов) — детекция EICAR, классификация статусов (включая ошибки сбора, обрезку лимитов, `completed_with_errors`/`failed`), паритет 1/N потоков, лимит потоков, отмена через callback ClamAV, потоковый карантин (большие файлы, порча чанка, права/mtime, конкурентность, симлинки, повреждённый индекс, атомарный restore), история (включая backup повреждённого файла), настройки, обновления (HTTPS-зеркало, `certs_directory`/`temp_directory`, блокировка загрузки баз на время обновления, безопасный lock-файл).
- `rustyclam-daemon` (36 тестов) — протокол, скан/отмена/карантин/история/настройки через сокет, `ScanPath`, `Status`, realtime EICAR → карантин, автозапуск, трей, выход/удаление подписчиков, дедупликация realtime, безопасное чтение отчётов helper.
- `rustyclam-helper` (51 тест + 1 интеграционный под root) — конфиг (включая безопасное чтение без TOCTOU, симлинки, лимит размера), фильтры, кэш с `ctime`, marker/синглтон, разбор fanotify-событий, inotify-наблюдение за новыми каталогами в inode-режиме, троттлинг overflow, ожидание вердикта, отчёты, планировщик.
- `rustyclam-app` (30 тестов) — i18n RU/EN, форматирование, пикер, блокировка единственного экземпляра, статусы, устаревание баз, строгая проверка ответов, синхронизация истории.
- CI (`.github/workflows/ci.yml`): fmt, clippy `-D warnings`, проверка лицензионной границы UI, тесты с установленным ClamAV и обновлёнными базами; в jobs `build-macos` и `build-windows` после сборки также запускаются тесты демона (`cargo test --locked -p rustyclam-daemon --lib`) с путями к ClamAV SDK.

## Безопасность и модель угроз

- **Демон.** Сокет/каталог `0600`/`0700`, проверка `SO_PEERCRED` (uid процесса-клиента равен uid демона), singleton через `flock`, лимиты соединений/подписчиков/размера запроса/таймаутов, сериализация обновления и перезагрузки движка, сохранение последнего рабочего движка при ошибке. Systemd user unit: `NoNewPrivileges=true`, `ProtectSystem=full`, `ProtectKernelLogs=true`, `ProtectClock=true`, `ProtectHostname=true`, `RestrictRealtime=true`, `SystemCallArchitectures=native`.
- **Валидация.** `ScanConfig` санитизируется и доходит до `cl_engine_set_num`/`cl_scanfile_ex`; пути в C-строки конвертируются побайтово (NUL/не-UTF-8 обрабатываются); FFI-вызовы и layout структур проверены тестами, версия `libclamav >= 1.0` проверяется при сборке.
- **Карантин.** Потоковый ChaCha20-Poly1305, случайный nonce, AAD = id + counter, ключ 32 байта `0600` через `O_EXCL|O_NOFOLLOW`, каталог `0700`, атомарный индекс, повреждённый индекс не перезаписывается, восстановление не перезаписывает файлы и не следует симлинкам, id валидируются. Ключ хранится рядом с данными и доступен владельцу-пользователю: это защита от случайного доступа/индексаторов и целостности, но не от вредоноса/root с теми же правами.
- **Фоновая защита и helper.** Внутренние каталоги исключены; симлинки по умолчанию не обходятся; watcher использует ограниченный канал и дебаунс, для realtime-проверки путь канонизируется и проверяется на симлинк. Helper запускается от root через systemd (`NoNewPrivileges=true`, `ProtectSystem=full`, `ProtectKernelLogs=true`, `ProtectClock=true`, `ProtectHostname=true`, `RestrictRealtime=true`, `SystemCallArchitectures=native`, `ProtectHome=false` для доступа к сканируемым каталогам), конфиг устанавливается `0600` и читается без TOCTOU (`O_NOFOLLOW|O_CLOEXEC`, регулярный файл ≤ 64 KiB, проверка владельца/режима по `fstat`, симлинк отклоняется), карантин root-only (`0700`), отчёты читаются daemon через `O_NOFOLLOW|O_CLOEXEC` с проверкой регулярного файла и лимита размера, отображаются в истории. Файл блокировки обновления баз создаётся с `O_NOFOLLOW|O_CLOEXEC`, правами `0600` и проверкой регулярности. Helper имеет защиту от повторного запуска (`flock`), обрабатывает рекурсивные fanotify-события, в fallback-режиме следит за новыми каталогами через inotify, не доверяет пользовательскому сокету, не следует симлинкам и не кэширует неудачный карантин. Если базы/движок недоступны или очередь переполнена, on-access не блокирует систему (fail-open с записью в журнал); при дубликате во время скана и таймауте — `FAN_DENY`.
- **UI.** Действия с файлами требуют подтверждения и выполняются в фоне; обрыв связи с демоном переводит скан в ошибку; `ui.sock`/`ui.lock` создаются в каталоге `0700` с правами `0600`; лицензионная граница от GPL-крейтов проверяется в CI.
- **Данные.** Каталоги `0700`, файлы настроек/истории `0600`, запись атомарная (`create_new` + `O_NOFOLLOW` + `fsync` файла и каталога); повреждённые `settings.json`/`history.json` не приводят к панике.
- **Логи.** Демон и helper пишут структурированные строки с RFC3339 в stderr (journald) и (для демона) в `RUSTYCLAM_LOG_FILE` с ротацией ~1 МиБ; на Windows в release-сборке с GUI-subsystem (без консольного окна) лог по умолчанию пишется в файл. Содержимое файлов не логируется.

## Отладочные переменные окружения

| Переменная | Назначение |
| --- | --- |
| `RUSTYCLAM_HOME` | Изолированный каталог конфигурации/данных/сокета (для тестов и разработки). |
| `RUSTYCLAM_WINDOW_SIZE` | Стартовый размер окна, например `640x760`. |
| `RUSTYCLAM_START_SCREEN` | Стартовый экран: `scan`, `quarantine`, `history`, `settings`. |
| `RUSTYCLAM_OPEN_PICKER` | Сразу открыть файловый пикер: `scan_folder`, `scan_file`, `exclude`, `db`. |
| `RUSTYCLAM_DEMO_CONFIRM` | Открыть диалог подтверждения (демонстрация). |
| `RUSTYCLAM_AUTO_SCAN=quick` | Запустить быструю проверку после готовности движка. |
| `RUSTYCLAM_AUTO_TARGET=<путь>` | Вместе с `RUSTYCLAM_AUTO_SCAN` — сканировать указанный путь. |
| `RUSTYCLAM_LOG_FILE` | Файл лога демона (с ротацией). |
| `RUSTYCLAM_HELPER_CONFIG` | Путь к конфигу helper (по умолчанию `/etc/rustyclam/helper.json`). |
| `RUSTYCLAM_HELPER_RUNTIME` | Runtime-каталог helper (по умолчанию `/run/rustyclam`). |
| `RUSTYCLAM_HELPER_ACTIVE` | Путь к marker-файлу активного helper (по умолчанию `/run/rustyclam/helper.active`). |
| `RUSTYCLAM_HELPER_REPORTS` | Каталог системных отчётов (по умолчанию `/var/lib/rustyclam/reports`). |

Демо-данные для разработки: `RUSTYCLAM_HOME=/tmp/rustyclam-demo cargo run -p rustyclam-core --example seed_demo`.

## Лицензия

- `crates/core`, `crates/clamav-sys`, `crates/daemon`, `crates/helper` — GPL-2.0-only (см. `LICENSE`).
- `crates/protocol` — MIT (`crates/protocol/LICENSE`).
- `crates/app` — Apache-2.0 (`crates/app/LICENSE-APACHE`), совместима с GPUI.
- Шрифты IBM Plex — SIL OFL 1.1 (`crates/app/assets/fonts/OFL.txt`).
