# TODO: security-долги

- [x] **Не-UTF-8 пути в протоколе (`crates/protocol`)**
  - Добавить lossless-сериализацию путей: UTF-8 — строкой (обратная совместимость), не-UTF-8 Unix — `{"unix_bytes":[...]}`, Windows — `{"windows_wide":[...]}`.
  - Проаннотировать все поля `PathBuf`, `Option<PathBuf>`, `Vec<PathBuf>` в `types.rs` и `protocol.rs`.
  - Покрыть тестами round-trip (UTF-8, не-UTF-8, обратная совместимость старых сообщений).
  - Обновить упоминания в `README.md`.

- [x] **Helper: inotify-марки и безопасный конфиг (`crates/helper`)**
  - При fallback inode-марках fanotify следить через inotify за новыми каталогами и рекурсивно ставить inode-марки; корректная остановка по сигналу.
  - Читать `helper.json` без TOCTOU: `O_NOFOLLOW|O_CLOEXEC`, проверка по `fstat` открытого fd (владелец root, режим, размер ≤ 64 KiB), симлинк отклоняется.
  - Тесты: новые каталоги в inode-режиме, отказ на симлинк/большой файл/неверный владелец или режим, overflow (fail-open с ограничением частоты логирования).
  - Обновить `README.md`.

- [x] **Daemon и updater: безопасное открытие (`crates/daemon`, `crates/core`)**
  - `handle_system_reports`: открытие отчётов helper через `O_NOFOLLOW` + `fstat` (регулярный файл, лимит размера).
  - `FileLock` в `updater.rs`: `O_NOFOLLOW|O_CLOEXEC`, права `0600`, проверка регулярного файла.
  - Тесты: симлинки и не-регулярные файлы отклоняются, корректный файл открывается.

- [x] **Systemd hardening и документация (`packaging/`, `README.md`)**
  - Юниты `rustyclam-helper.service` и `rustyclamd.service`: `ProtectKernelLogs`, `ProtectClock`, `ProtectHostname`, `RestrictRealtime`, `SystemCallArchitectures=native`.
  - Актуализировать `README.md`: безопасное чтение конфига, inotify-марки, `O_NOFOLLOW`, hardening, lossless-пути.
