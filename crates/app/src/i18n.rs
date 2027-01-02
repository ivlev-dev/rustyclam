#![allow(dead_code)]

use rustyclam_protocol::types::Language;

pub struct Strings {
    pub app_name: &'static str,
    pub tagline: &'static str,
    pub nav_overview: &'static str,
    pub nav_scan: &'static str,
    pub nav_quarantine: &'static str,
    pub nav_history: &'static str,
    pub nav_settings: &'static str,
    pub database_label: &'static str,
    pub database_loading: &'static str,
    pub database_compiling: &'static str,
    pub engine_first_load_hint: &'static str,
    pub database_missing: &'static str,
    pub database_error: &'static str,
    pub database_ready: &'static str,
    pub signatures_count: &'static str,
    pub update_button: &'static str,
    pub updating_button: &'static str,
    pub update_stage_checking: &'static str,
    pub update_stage_downloading: &'static str,
    pub update_stage_loading: &'static str,
    pub update_stage_done: &'static str,
    pub update_ok: &'static str,
    pub update_uptodate: &'static str,
    pub update_failed: &'static str,
    pub version_line: &'static str,
    pub overview_title: &'static str,
    pub overview_status_protected: &'static str,
    pub overview_status_threats: &'static str,
    pub overview_status_completed_with_errors: &'static str,
    pub overview_status_scanning: &'static str,
    pub overview_status_engine_error: &'static str,
    pub overview_status_updating: &'static str,
    pub overview_status_never: &'static str,
    pub overview_status_loading: &'static str,
    pub overview_status_cancelled: &'static str,
    pub overview_status_failed: &'static str,
    pub overview_subtitle_never: &'static str,
    pub overview_subtitle_clean: &'static str,
    pub overview_subtitle_threats: &'static str,
    pub overview_subtitle_engine_error: &'static str,
    pub overview_subtitle_failed: &'static str,
    pub scan_now: &'static str,
    pub quick_scan_hint: &'static str,
    pub ring_engine: &'static str,
    pub ring_last_scan: &'static str,
    pub ring_quarantine: &'static str,
    pub ring_ready: &'static str,
    pub ring_not_ready: &'static str,
    pub ring_never: &'static str,
    pub ring_clean: &'static str,
    pub ring_threats: &'static str,
    pub ring_completed_with_errors: &'static str,
    pub ring_cancelled: &'static str,
    pub ring_scanning: &'static str,
    pub last_scan_title: &'static str,
    pub last_scan_never: &'static str,
    pub last_scan_summary: &'static str,
    pub events_title: &'static str,
    pub events_empty: &'static str,
    pub events_history_link: &'static str,
    pub ledger_helper: &'static str,
    pub overview_action_scope: &'static str,
    pub overview_action_quarantine: &'static str,
    pub overview_action_settings: &'static str,
    pub empty_run_scan: &'static str,
    pub event_type_scan: &'static str,
    pub event_type_update: &'static str,
    pub event_type_quarantine: &'static str,
    pub event_clean: &'static str,
    pub event_threats: &'static str,
    pub event_scan_completed_with_errors: &'static str,
    pub event_cancelled: &'static str,
    pub event_failed: &'static str,
    pub event_updated: &'static str,
    pub event_up_to_date: &'static str,
    pub event_update_failed: &'static str,
    pub event_quarantined: &'static str,
    pub event_restored: &'static str,
    pub event_deleted: &'static str,
    pub scan_title: &'static str,
    pub scan_subtitle: &'static str,
    pub scope_quick: &'static str,
    pub scope_quick_desc: &'static str,
    pub scope_home: &'static str,
    pub scope_home_desc: &'static str,
    pub scope_full: &'static str,
    pub scope_full_desc: &'static str,
    pub scope_custom: &'static str,
    pub scope_custom_desc: &'static str,
    pub scope_helper_badge: &'static str,
    pub privileged_scan_hint: &'static str,
    pub privileged_scan_unavailable_hint: &'static str,
    pub targets_home_note: &'static str,
    pub targets_title: &'static str,
    pub targets_empty: &'static str,
    pub add_folder: &'static str,
    pub add_file: &'static str,
    pub remove_target: &'static str,
    pub start_scan: &'static str,
    pub stop_scan: &'static str,
    pub stopping_scan: &'static str,
    pub scan_stopping_hint: &'static str,
    pub scan_preparing: &'static str,
    pub scan_progress_title: &'static str,
    pub scan_progress_counts: &'static str,
    pub scan_progress_current: &'static str,
    pub scan_stat_files: &'static str,
    pub scan_stat_threats: &'static str,
    pub scan_stat_errors: &'static str,
    pub scan_stat_elapsed: &'static str,
    pub scan_detections_title: &'static str,
    pub scan_detections_empty: &'static str,
    pub scan_detection_signature: &'static str,
    pub quarantine_action: &'static str,
    pub quarantine_all: &'static str,
    pub quarantine_all_confirm_title: &'static str,
    pub quarantine_all_confirm_body: &'static str,
    pub quarantine_confirm_title: &'static str,
    pub quarantine_confirm_body: &'static str,
    pub quarantine_confirm_action: &'static str,
    pub quarantine_failed: &'static str,
    pub quarantined_toast: &'static str,
    pub scan_done_clean: &'static str,
    pub scan_done_threats: &'static str,
    pub scan_done_completed_with_errors: &'static str,
    pub scan_done_cancelled: &'static str,
    pub scan_failed: &'static str,
    pub scan_targets_invalid: &'static str,
    pub quarantine_title: &'static str,
    pub quarantine_subtitle: &'static str,
    pub quarantine_count: &'static str,
    pub quarantine_empty_title: &'static str,
    pub quarantine_empty_body: &'static str,
    pub col_file: &'static str,
    pub col_path: &'static str,
    pub col_detection: &'static str,
    pub col_date: &'static str,
    pub col_size: &'static str,
    pub action_restore: &'static str,
    pub action_delete: &'static str,
    pub restore_confirm_title: &'static str,
    pub restore_confirm_body: &'static str,
    pub restore_confirm_action: &'static str,
    pub delete_confirm_title: &'static str,
    pub delete_confirm_body: &'static str,
    pub delete_confirm_action: &'static str,
    pub restored_toast: &'static str,
    pub deleted_toast: &'static str,
    pub quarantine_error: &'static str,
    pub history_title: &'static str,
    pub history_subtitle: &'static str,
    pub history_empty_title: &'static str,
    pub history_empty_body: &'static str,
    pub history_count: &'static str,
    pub col_status: &'static str,
    pub col_scope: &'static str,
    pub col_files: &'static str,
    pub col_threats: &'static str,
    pub col_duration: &'static str,
    pub status_clean: &'static str,
    pub status_threats: &'static str,
    pub status_completed_with_errors: &'static str,
    pub status_cancelled: &'static str,
    pub status_failed: &'static str,
    pub history_scope_quick: &'static str,
    pub history_scope_home: &'static str,
    pub history_scope_custom: &'static str,
    pub history_scope_system: &'static str,
    pub clear_history: &'static str,
    pub clear_confirm_title: &'static str,
    pub clear_confirm_body: &'static str,
    pub clear_confirm_action: &'static str,
    pub history_cleared_toast: &'static str,
    pub settings_title: &'static str,
    pub settings_subtitle: &'static str,
    pub section_appearance: &'static str,
    pub section_scan: &'static str,
    pub section_notifications: &'static str,
    pub section_database: &'static str,
    pub theme_label: &'static str,
    pub theme_light: &'static str,
    pub theme_dark: &'static str,
    pub theme_system: &'static str,
    pub language_label: &'static str,
    pub language_ru: &'static str,
    pub language_en: &'static str,
    pub status_enabled: &'static str,
    pub status_disabled: &'static str,
    pub section_realtime: &'static str,
    pub toggle_realtime_label: &'static str,
    pub toggle_realtime_hint: &'static str,
    pub toggle_autostart_label: &'static str,
    pub toggle_autostart_hint: &'static str,
    pub event_type_realtime: &'static str,
    pub event_realtime_quarantined: &'static str,
    pub event_realtime_failed: &'static str,
    pub toast_realtime_quarantined: &'static str,
    pub toast_realtime_failed: &'static str,
    pub notifications_label: &'static str,
    pub notifications_hint: &'static str,
    pub auto_update_label: &'static str,
    pub auto_update_hint: &'static str,
    pub scan_archives_label: &'static str,
    pub scan_archives_hint: &'static str,
    pub heuristic_label: &'static str,
    pub heuristic_hint: &'static str,
    pub symlinks_label: &'static str,
    pub symlinks_hint: &'static str,
    pub scan_threads_label: &'static str,
    pub scan_threads_hint: &'static str,
    pub realtime_threads_label: &'static str,
    pub realtime_threads_hint: &'static str,
    pub max_size_label: &'static str,
    pub max_size_hint: &'static str,
    pub excludes_label: &'static str,
    pub excludes_empty: &'static str,
    pub add_exclude: &'static str,
    pub remove_path: &'static str,
    pub db_path_label: &'static str,
    pub db_path_hint: &'static str,
    pub db_path_reset: &'static str,
    pub db_path_choose: &'static str,
    pub saved_toast: &'static str,
    pub settings_save_failed: &'static str,
    pub daemon_error: &'static str,
    pub cancel: &'static str,
    pub close: &'static str,
    pub ok: &'static str,
    pub retry: &'static str,
    pub picker_folder_title: &'static str,
    pub picker_file_title: &'static str,
    pub picker_up: &'static str,
    pub picker_home: &'static str,
    pub picker_select_folder: &'static str,
    pub picker_select_file: &'static str,
    pub picker_empty: &'static str,
    pub picker_error: &'static str,
    pub unknown_error: &'static str,
    pub error_title: &'static str,
    pub engine_error_title: &'static str,
    pub engine_error_body: &'static str,
    pub loading_engine: &'static str,
    pub later: &'static str,
    pub database_stale_warning: &'static str,
    pub helper_active_label: &'static str,
    pub helper_inactive_label: &'static str,
}

static RU: Strings = Strings {
    app_name: "RustyClam",
    tagline: "Антивирус на движке ClamAV",
    nav_overview: "Обзор",
    nav_scan: "Проверка",
    nav_quarantine: "Карантин",
    nav_history: "История",
    nav_settings: "Настройки",
    database_label: "Базы сигнатур",
    database_loading: "Загрузка баз…",
    database_compiling: "Компиляция сигнатур…",
    engine_first_load_hint: "Движок ClamAV загружается один раз при старте демона; следующие запуски окна не ждут базы.",
    database_missing: "Базы не найдены",
    database_error: "Ошибка движка",
    database_ready: "Базы загружены",
    signatures_count: "Сигнатур: {n}",
    update_button: "Обновить базы",
    updating_button: "Обновление…",
    update_stage_checking: "Проверяем обновления…",
    update_stage_downloading: "Загружаем {name}…",
    update_stage_loading: "Применяем обновления…",
    update_stage_done: "Обновление завершено",
    update_ok: "Базы сигнатур обновлены",
    update_uptodate: "Базы уже актуальны",
    update_failed: "Не удалось обновить базы: {error}",
    version_line: "ClamAV {version}",
    overview_title: "Обзор",
    overview_status_protected: "Угроз не обнаружено",
    overview_status_threats: "Обнаружены угрозы",
    overview_status_completed_with_errors: "Проверка завершена с ошибками",
    overview_status_scanning: "Идёт проверка",
    overview_status_engine_error: "Движок недоступен",
    overview_status_updating: "Обновляем базы…",
    overview_status_never: "Проверка не запускалась",
    overview_status_loading: "Подготовка движка…",
    overview_status_cancelled: "Проверка отменена",
    overview_status_failed: "Проверка завершилась с ошибкой",
    overview_subtitle_never: "Проверка ещё не запускалась. Быстрая проверка займёт пару минут.",
    overview_subtitle_clean: "Последняя проверка не нашла угроз. Базы сигнатур загружены.",
    overview_subtitle_threats: "Найдено угроз: {n}. Переместите заражённые файлы в карантин.",
    overview_subtitle_engine_error: "Не удалось загрузить базы сигнатур. Проверьте каталог баз или обновите базы.",
    overview_subtitle_failed: "Последняя проверка завершилась с ошибкой. Запустите её снова.",
    scan_now: "Проверить компьютер",
    quick_scan_hint: "Быстрая проверка: Загрузки, Документы, Рабочий стол, Музыка, Видео, Изображения и временные файлы",
    ring_engine: "Движок",
    ring_last_scan: "Последняя проверка",
    ring_quarantine: "Карантин",
    ring_ready: "Готов",
    ring_not_ready: "Нет баз",
    ring_never: "Не было",
    ring_clean: "Чисто",
    ring_threats: "Угроз: {n}",
    ring_completed_with_errors: "С ошибками",
    ring_cancelled: "Отменено",
    ring_scanning: "Проверка…",
    last_scan_title: "Последняя проверка",
    last_scan_never: "Проверок ещё не было",
    last_scan_summary: "Файлов проверено: {files}  ·  {duration}  ·  {date}",
    events_title: "Журнал событий",
    events_empty: "Событий пока нет. Здесь появятся результаты проверок и обновлений.",
    events_history_link: "Вся история",
    ledger_helper: "Помощник",
    overview_action_scope: "Выбрать область",
    overview_action_quarantine: "Открыть карантин",
    overview_action_settings: "Настройки баз",
    empty_run_scan: "Запустить проверку",
    event_type_scan: "Проверка",
    event_type_update: "Обновление",
    event_type_quarantine: "Карантин",
    event_clean: "Угроз не найдено",
    event_threats: "Найдено угроз: {n}",
    event_scan_completed_with_errors: "Проверка завершена с ошибками",
    event_cancelled: "Проверка отменена",
    event_failed: "Ошибка проверки",
    event_updated: "Базы сигнатур обновлены",
    event_up_to_date: "Базы уже актуальны",
    event_update_failed: "Не удалось обновить базы",
    event_quarantined: "Файл перемещён в карантин: {name}",
    event_restored: "Файл восстановлен: {name}",
    event_deleted: "Файл удалён из карантина: {name}",
    scan_title: "Проверка",
    scan_subtitle: "Выберите, что проверить: быстрая проверка папок пользователя, вся домашняя папка со скрытыми файлами, полная проверка системы или свои пути.",
    scope_quick: "Быстрая проверка",
    scope_quick_desc: "Загрузки, Документы, Рабочий стол, Музыка, Видео, Изображения и временные файлы",
    scope_home: "Домашняя папка",
    scope_home_desc: "Весь домашний каталог, включая скрытые файлы и папки",
    scope_full: "Полная проверка",
    scope_full_desc: "Все файлы системы от корня /, включая скрытые",
    scope_custom: "Свои пути",
    scope_custom_desc: "Отдельные файлы и папки на выбор",
    scope_helper_badge: "root-помощник",
    privileged_scan_hint: "Проверка выполняется привилегированным помощником (root) — доступны все файлы.",
    privileged_scan_unavailable_hint: "Помощник не активен: проверка идёт от пользователя, часть файлов может быть недоступна.",
    targets_home_note: "Скрытые файлы и папки (.config, .cache и другие) включаются в проверку.",
    targets_title: "Область проверки",
    targets_empty: "Пути не выбраны. Добавьте папку или файл.",
    add_folder: "Добавить папку",
    add_file: "Добавить файл",
    remove_target: "Убрать",
    start_scan: "Начать проверку",
    stop_scan: "Остановить",
    stopping_scan: "Останавливается…",
    scan_stopping_hint: "Останавливаем проверку: завершаем текущий файл…",
    scan_preparing: "Подготовка: собираем список файлов…",
    scan_progress_title: "Проверяется",
    scan_progress_counts: "Обработано {done} из {total}",
    scan_progress_current: "Текущий файл",
    scan_stat_files: "Файлов проверено",
    scan_stat_threats: "Найдено угроз",
    scan_stat_errors: "Ошибок",
    scan_stat_elapsed: "Время",
    scan_detections_title: "Найденные угрозы",
    scan_detections_empty: "Во время проверки здесь появятся обнаруженные файлы.",
    scan_detection_signature: "Сигнатура",
    quarantine_action: "В карантин",
    quarantine_all: "Переместить все в карантин",
    quarantine_all_confirm_title: "Переместить все файлы в карантин?",
    quarantine_all_confirm_body: "Файлов: {n}. Они будут зашифрованы и удалены из исходных расположений.",
    quarantine_confirm_title: "Переместить файл в карантин?",
    quarantine_confirm_body: "Файл «{name}» будет зашифрован и удалён из исходного расположения.",
    quarantine_confirm_action: "Переместить",
    quarantine_failed: "Не удалось переместить файл в карантин: {error}",
    quarantined_toast: "Файл перемещён в карантин",
    scan_done_clean: "Проверка завершена. Угроз не найдено.",
    scan_done_threats: "Проверка завершена. Найдено угроз: {n}.",
    scan_done_completed_with_errors: "Проверка завершена с ошибками. Файлов обработано: {files}, ошибок: {errors}.",
    scan_done_cancelled: "Проверка отменена. Обработано файлов: {n}.",
    scan_failed: "Не удалось выполнить проверку: {error}",
    scan_targets_invalid: "Не выбрано ни одного пути для проверки.",
    quarantine_title: "Карантин",
    quarantine_subtitle: "Заражённые файлы хранятся в зашифрованном виде и изолированы от системы.",
    quarantine_count: "Файлов в карантине: {n}",
    quarantine_empty_title: "Карантин пуст",
    quarantine_empty_body: "Сюда попадают заражённые файлы, которые вы решили изолировать после проверки.",
    col_file: "Файл",
    col_path: "Исходный путь",
    col_detection: "Обнаружение",
    col_date: "Дата",
    col_size: "Размер",
    action_restore: "Восстановить",
    action_delete: "Удалить навсегда",
    restore_confirm_title: "Восстановить файл?",
    restore_confirm_body: "Файл «{name}» вернётся в исходное расположение. Он может быть опасен для системы.",
    restore_confirm_action: "Восстановить",
    delete_confirm_title: "Удалить файл навсегда?",
    delete_confirm_body: "Файл «{name}» будет безвозвратно удалён из карантина. Это действие нельзя отменить.",
    delete_confirm_action: "Удалить навсегда",
    restored_toast: "Файл восстановлен: {path}",
    deleted_toast: "Файл удалён из карантина",
    quarantine_error: "Ошибка карантина: {error}",
    history_title: "История",
    history_subtitle: "Результаты прошлых проверок. Хранятся последние 200 записей.",
    history_empty_title: "Проверок ещё не было",
    history_empty_body: "Запустите проверку — её результат появится здесь.",
    history_count: "Записей: {n}",
    col_status: "Статус",
    col_scope: "Область",
    col_files: "Файлов",
    col_threats: "Угроз",
    col_duration: "Время",
    status_clean: "Чисто",
    status_threats: "Угрозы",
    status_completed_with_errors: "Завершено с ошибками",
    status_cancelled: "Отменено",
    status_failed: "Ошибка",
    history_scope_quick: "Быстрая проверка",
    history_scope_home: "Домашняя папка",
    history_scope_custom: "Свои пути",
    history_scope_system: "Системная проверка",
    clear_history: "Очистить историю",
    clear_confirm_title: "Очистить историю проверок?",
    clear_confirm_body: "Записи истории пользовательских проверок будут удалены. Системные отчёты, карантин и настройки останутся на месте.",
    clear_confirm_action: "Очистить",
    history_cleared_toast: "История очищена",
    settings_title: "Настройки",
    settings_subtitle: "Язык, оформление, параметры проверки и расположение баз сигнатур.",
    section_appearance: "Оформление",
    section_scan: "Проверка",
    section_notifications: "Уведомления",
    section_database: "Базы сигнатур",
    theme_label: "Тема",
    theme_light: "Светлая",
    theme_dark: "Тёмная",
    theme_system: "Как в системе",
    language_label: "Язык интерфейса",
    language_ru: "Русский",
    language_en: "English",
    status_enabled: "Включена",
    status_disabled: "Выключена",
    section_realtime: "Фоновая защита",
    toggle_realtime_label: "Проверять новые и изменённые файлы",
    toggle_realtime_hint: "Демон автоматически проверяет Загрузки, Документы и Рабочий стол.",
    toggle_autostart_label: "Запускать при входе в систему",
    toggle_autostart_hint: "Фоновая защита работает без открытого окна.",
    event_type_realtime: "Фоновая защита",
    event_realtime_quarantined: "Файл {name} перемещён в карантин",
    event_realtime_failed: "Угроза в {name}: не удалось переместить в карантин",
    toast_realtime_quarantined: "Фоновая защита: {name} перемещён в карантин",
    toast_realtime_failed: "Фоновая защита: не удалось изолировать {name}",
    notifications_label: "Уведомлять о завершении проверки",
    notifications_hint: "Системное уведомление с итогом проверки или обновления баз.",
    auto_update_label: "Автообновление баз сигнатур",
    auto_update_hint: "Фоновый демон сам проверяет и загружает обновления баз по расписанию.",
    scan_archives_label: "Сканировать архивы",
    scan_archives_hint: "Проверять содержимое zip, tar, 7z и других контейнеров.",
    heuristic_label: "Эвристический анализ",
    heuristic_hint: "Искать подозрительные конструкции без известной сигнатуры.",
    symlinks_label: "Переходить по символическим ссылкам",
    symlinks_hint: "Может привести к повторному сканированию одних и тех же файлов.",
    scan_threads_label: "Потоков сканирования",
    scan_threads_hint: "Сколько файлов проверяется параллельно во время проверки. Потолок — число ядер (до 16).",
    realtime_threads_label: "Потоков фоновой защиты",
    realtime_threads_hint: "Сколько файлов проверяется параллельно при появлении новых файлов.",
    max_size_label: "Максимальный размер файла, МБ",
    max_size_hint: "Файлы больше указанного размера пропускаются.",
    excludes_label: "Исключённые пути",
    excludes_empty: "Исключений нет.",
    add_exclude: "Добавить папку",
    remove_path: "Убрать",
    db_path_label: "Каталог баз сигнатур",
    db_path_hint: "По умолчанию используется системный каталог ClamAV.",
    db_path_reset: "Сбросить",
    db_path_choose: "Выбрать папку",
    saved_toast: "Настройки сохранены",
    settings_save_failed: "Не удалось сохранить настройки: {error}",
    daemon_error: "Ошибка демона: {error}",
    cancel: "Отмена",
    close: "Закрыть",
    ok: "Понятно",
    retry: "Повторить",
    picker_folder_title: "Выберите папку",
    picker_file_title: "Выберите файл",
    picker_up: "Наверх",
    picker_home: "Домашняя папка",
    picker_select_folder: "Выбрать эту папку",
    picker_select_file: "Выбрать файл",
    picker_empty: "Здесь ничего нет.",
    picker_error: "Не удалось открыть папку: {error}",
    unknown_error: "Неизвестная ошибка",
    error_title: "Ошибка",
    engine_error_title: "Движок ClamAV не запущен",
    engine_error_body: "Не удалось загрузить базы сигнатур из каталога {path}. Проверьте каталог в настройках или обновите базы.",
    loading_engine: "Загружаем базы сигнатур…",
    later: "Позже",
    database_stale_warning: "Базы сигнатур устарели (старше 3 суток). Обновите базы.",
    helper_active_label: "Фоновая защита: fanotify активна",
    helper_inactive_label: "Фоновая защита: inotify",
};

static EN: Strings = Strings {
    app_name: "RustyClam",
    tagline: "Antivirus powered by ClamAV",
    nav_overview: "Overview",
    nav_scan: "Scan",
    nav_quarantine: "Quarantine",
    nav_history: "History",
    nav_settings: "Settings",
    database_label: "Signature databases",
    database_loading: "Loading databases…",
    database_compiling: "Compiling signatures…",
    engine_first_load_hint: "The ClamAV engine loads once when the daemon starts; later window launches do not wait for databases.",
    database_missing: "Databases not found",
    database_error: "Engine error",
    database_ready: "Databases loaded",
    signatures_count: "Signatures: {n}",
    update_button: "Update databases",
    updating_button: "Updating…",
    update_stage_checking: "Checking for updates…",
    update_stage_downloading: "Downloading {name}…",
    update_stage_loading: "Applying updates…",
    update_stage_done: "Update complete",
    update_ok: "Signature databases updated",
    update_uptodate: "Databases are already up to date",
    update_failed: "Could not update databases: {error}",
    version_line: "ClamAV {version}",
    overview_title: "Overview",
    overview_status_protected: "No threats found",
    overview_status_threats: "Threats detected",
    overview_status_completed_with_errors: "Scan completed with errors",
    overview_status_scanning: "Scan in progress",
    overview_status_engine_error: "Engine unavailable",
    overview_status_updating: "Updating databases…",
    overview_status_never: "No scan run yet",
    overview_status_loading: "Preparing the engine…",
    overview_status_cancelled: "Scan cancelled",
    overview_status_failed: "The scan failed",
    overview_subtitle_never: "No scan has been run yet. A quick scan takes a couple of minutes.",
    overview_subtitle_clean: "The last scan found no threats. Signature databases are loaded.",
    overview_subtitle_threats: "Threats found: {n}. Move infected files to quarantine.",
    overview_subtitle_engine_error: "Could not load signature databases. Check the database directory or update the databases.",
    overview_subtitle_failed: "The last scan failed. Run it again.",
    scan_now: "Scan computer",
    quick_scan_hint: "Quick scan: Downloads, Documents, Desktop, Music, Videos, Pictures and temporary files",
    ring_engine: "Engine",
    ring_last_scan: "Last scan",
    ring_quarantine: "Quarantine",
    ring_ready: "Ready",
    ring_not_ready: "No databases",
    ring_never: "Never",
    ring_clean: "Clean",
    ring_threats: "Threats: {n}",
    ring_completed_with_errors: "Errors",
    ring_cancelled: "Cancelled",
    ring_scanning: "Scanning…",
    last_scan_title: "Last scan",
    last_scan_never: "No scans yet",
    last_scan_summary: "Files scanned: {files}  ·  {duration}  ·  {date}",
    events_title: "Event log",
    events_empty: "No events yet. Scan results and database updates will appear here.",
    events_history_link: "All history",
    ledger_helper: "Helper",
    overview_action_scope: "Choose scope",
    overview_action_quarantine: "Open quarantine",
    overview_action_settings: "Database settings",
    empty_run_scan: "Run a scan",
    event_type_scan: "Scan",
    event_type_update: "Update",
    event_type_quarantine: "Quarantine",
    event_clean: "No threats found",
    event_threats: "Threats found: {n}",
    event_scan_completed_with_errors: "Scan completed with errors",
    event_cancelled: "Scan cancelled",
    event_failed: "Scan failed",
    event_updated: "Signature databases updated",
    event_up_to_date: "Databases already up to date",
    event_update_failed: "Database update failed",
    event_quarantined: "File moved to quarantine: {name}",
    event_restored: "File restored: {name}",
    event_deleted: "File removed from quarantine: {name}",
    scan_title: "Scan",
    scan_subtitle: "Choose what to scan: user folders, the whole home folder with hidden files, a full system scan, or custom paths.",
    scope_quick: "Quick scan",
    scope_quick_desc: "Downloads, Documents, Desktop, Music, Videos, Pictures and temporary files",
    scope_home: "Home folder",
    scope_home_desc: "The entire home directory, including hidden files and folders",
    scope_full: "Full scan",
    scope_full_desc: "Every file on the system from /, including hidden files",
    scope_custom: "Custom paths",
    scope_custom_desc: "Pick specific files and folders",
    scope_helper_badge: "root helper",
    privileged_scan_hint: "Scan runs through the privileged helper (root), so all files are accessible.",
    privileged_scan_unavailable_hint: "Helper is not active: the scan runs as your user and some files may be inaccessible.",
    targets_home_note: "Hidden files and folders (.config, .cache and others) are included in the scan.",
    targets_title: "Scan targets",
    targets_empty: "No paths selected. Add a folder or a file.",
    add_folder: "Add folder",
    add_file: "Add file",
    remove_target: "Remove",
    start_scan: "Start scan",
    stop_scan: "Stop",
    stopping_scan: "Stopping…",
    scan_stopping_hint: "Stopping the scan: finishing the current file…",
    scan_preparing: "Preparing: collecting the file list…",
    scan_progress_title: "Scanning",
    scan_progress_counts: "Processed {done} of {total}",
    scan_progress_current: "Current file",
    scan_stat_files: "Files scanned",
    scan_stat_threats: "Threats found",
    scan_stat_errors: "Errors",
    scan_stat_elapsed: "Elapsed",
    scan_detections_title: "Detections",
    scan_detections_empty: "Detected files will appear here during the scan.",
    scan_detection_signature: "Signature",
    quarantine_action: "Quarantine",
    quarantine_all: "Quarantine all",
    quarantine_all_confirm_title: "Move all files to quarantine?",
    quarantine_all_confirm_body: "Files: {n}. They will be encrypted and removed from their original locations.",
    quarantine_confirm_title: "Move file to quarantine?",
    quarantine_confirm_body: "The file “{name}” will be encrypted and removed from its original location.",
    quarantine_confirm_action: "Move",
    quarantine_failed: "Could not move the file to quarantine: {error}",
    quarantined_toast: "File moved to quarantine",
    scan_done_clean: "Scan complete. No threats found.",
    scan_done_threats: "Scan complete. Threats found: {n}.",
    scan_done_completed_with_errors: "Scan completed with errors. Files processed: {files}, errors: {errors}.",
    scan_done_cancelled: "Scan cancelled. Files processed: {n}.",
    scan_failed: "Could not run the scan: {error}",
    scan_targets_invalid: "No scan paths selected.",
    quarantine_title: "Quarantine",
    quarantine_subtitle: "Infected files are stored encrypted and isolated from the system.",
    quarantine_count: "Files in quarantine: {n}",
    quarantine_empty_title: "Quarantine is empty",
    quarantine_empty_body: "Infected files you choose to isolate after a scan will appear here.",
    col_file: "File",
    col_path: "Original path",
    col_detection: "Detection",
    col_date: "Date",
    col_size: "Size",
    action_restore: "Restore",
    action_delete: "Delete permanently",
    restore_confirm_title: "Restore file?",
    restore_confirm_body: "The file “{name}” will return to its original location. It may be dangerous.",
    restore_confirm_action: "Restore",
    delete_confirm_title: "Delete file permanently?",
    delete_confirm_body: "The file “{name}” will be permanently removed from quarantine. This cannot be undone.",
    delete_confirm_action: "Delete permanently",
    restored_toast: "File restored: {path}",
    deleted_toast: "File removed from quarantine",
    quarantine_error: "Quarantine error: {error}",
    history_title: "History",
    history_subtitle: "Results of previous scans. The latest 200 records are kept.",
    history_empty_title: "No scans yet",
    history_empty_body: "Run a scan and its result will appear here.",
    history_count: "Records: {n}",
    col_status: "Status",
    col_scope: "Scope",
    col_files: "Files",
    col_threats: "Threats",
    col_duration: "Duration",
    status_clean: "Clean",
    status_threats: "Threats",
    status_completed_with_errors: "Completed with errors",
    status_cancelled: "Cancelled",
    status_failed: "Failed",
    history_scope_quick: "Quick scan",
    history_scope_home: "Home folder",
    history_scope_custom: "Custom paths",
    history_scope_system: "System scan",
    clear_history: "Clear history",
    clear_confirm_title: "Clear scan history?",
    clear_confirm_body: "User scan history records will be removed. System reports, quarantine and settings will stay intact.",
    clear_confirm_action: "Clear",
    history_cleared_toast: "History cleared",
    settings_title: "Settings",
    settings_subtitle: "Language, appearance, scan options and signature database location.",
    section_appearance: "Appearance",
    section_scan: "Scanning",
    section_notifications: "Notifications",
    section_database: "Signature databases",
    theme_label: "Theme",
    theme_light: "Light",
    theme_dark: "Dark",
    theme_system: "System",
    language_label: "Interface language",
    language_ru: "Русский",
    language_en: "English",
    status_enabled: "On",
    status_disabled: "Off",
    section_realtime: "Real-time protection",
    toggle_realtime_label: "Scan new and changed files",
    toggle_realtime_hint: "The daemon automatically scans user folders: Downloads, Documents, Music, Videos, Pictures and others.",
    toggle_autostart_label: "Start at login",
    toggle_autostart_hint: "Real-time protection runs without keeping the window open.",
    event_type_realtime: "Real-time protection",
    event_realtime_quarantined: "File {name} was moved to quarantine",
    event_realtime_failed: "Threat in {name}: could not move to quarantine",
    toast_realtime_quarantined: "Real-time protection: {name} moved to quarantine",
    toast_realtime_failed: "Real-time protection: could not isolate {name}",
    notifications_label: "Notify when a scan finishes",
    notifications_hint: "A system notification with the scan or update result.",
    auto_update_label: "Automatic signature updates",
    auto_update_hint: "The background daemon checks and downloads database updates on a schedule.",
    scan_archives_label: "Scan archives",
    scan_archives_hint: "Inspect the contents of zip, tar, 7z and other containers.",
    heuristic_label: "Heuristic analysis",
    heuristic_hint: "Look for suspicious patterns without a known signature.",
    symlinks_label: "Follow symbolic links",
    symlinks_hint: "May cause the same files to be scanned more than once.",
    scan_threads_label: "Scan threads",
    scan_threads_hint: "How many files are scanned in parallel during a scan. The limit is the number of CPU cores (up to 16).",
    realtime_threads_label: "Real-time protection threads",
    realtime_threads_hint: "How many files are scanned in parallel when new files appear.",
    max_size_label: "Maximum file size, MB",
    max_size_hint: "Files larger than this limit are skipped. Maximum is 4096 MB (4 GB).",
    excludes_label: "Excluded paths",
    excludes_empty: "No exclusions.",
    add_exclude: "Add folder",
    remove_path: "Remove",
    db_path_label: "Signature database directory",
    db_path_hint: "The system ClamAV directory is used by default.",
    db_path_reset: "Reset",
    db_path_choose: "Choose folder",
    saved_toast: "Settings saved",
    settings_save_failed: "Could not save settings: {error}",
    daemon_error: "Daemon error: {error}",
    cancel: "Cancel",
    close: "Close",
    ok: "OK",
    retry: "Retry",
    picker_folder_title: "Choose folder",
    picker_file_title: "Choose file",
    picker_up: "Up",
    picker_home: "Home",
    picker_select_folder: "Select this folder",
    picker_select_file: "Select file",
    picker_empty: "Nothing here.",
    picker_error: "Could not open the folder: {error}",
    unknown_error: "Unknown error",
    error_title: "Error",
    engine_error_title: "ClamAV engine is not running",
    engine_error_body: "Could not load signature databases from {path}. Check the directory in settings or update the databases.",
    loading_engine: "Loading signature databases…",
    later: "Later",
    database_stale_warning: "Signature databases are stale (older than 3 days). Update the databases.",
    helper_active_label: "Real-time protection: fanotify active",
    helper_inactive_label: "Real-time protection: inotify",
};

pub fn strings(language: Language) -> &'static Strings {
    match language {
        Language::Ru => &RU,
        Language::En => &EN,
    }
}

pub fn format(template: &str, args: &[(&str, &str)]) -> String {
    let mut result = String::with_capacity(template.len());
    let mut rest = template;
    while let Some(start) = rest.find('{') {
        result.push_str(&rest[..start]);
        let after = &rest[start + 1..];
        if let Some(end) = after.find('}') {
            let key = &after[..end];
            match args.iter().find(|(name, _)| *name == key) {
                Some((_, value)) => result.push_str(value),
                None => {
                    result.push('{');
                    result.push_str(key);
                    result.push('}');
                }
            }
            rest = &after[end + 1..];
        } else {
            result.push_str(&rest[start..]);
            rest = "";
        }
    }
    result.push_str(rest);
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    macro_rules! for_each_field {
        ($m:ident, $ru:expr, $en:expr) => {
            $m!($ru.app_name, $en.app_name);
            $m!($ru.tagline, $en.tagline);
            $m!($ru.nav_overview, $en.nav_overview);
            $m!($ru.nav_scan, $en.nav_scan);
            $m!($ru.nav_quarantine, $en.nav_quarantine);
            $m!($ru.nav_history, $en.nav_history);
            $m!($ru.nav_settings, $en.nav_settings);
            $m!($ru.database_label, $en.database_label);
            $m!($ru.database_loading, $en.database_loading);
            $m!($ru.database_compiling, $en.database_compiling);
            $m!($ru.engine_first_load_hint, $en.engine_first_load_hint);
            $m!($ru.database_missing, $en.database_missing);
            $m!($ru.database_error, $en.database_error);
            $m!($ru.database_ready, $en.database_ready);
            $m!($ru.signatures_count, $en.signatures_count);
            $m!($ru.update_button, $en.update_button);
            $m!($ru.updating_button, $en.updating_button);
            $m!($ru.update_stage_checking, $en.update_stage_checking);
            $m!($ru.update_stage_downloading, $en.update_stage_downloading);
            $m!($ru.update_stage_loading, $en.update_stage_loading);
            $m!($ru.update_stage_done, $en.update_stage_done);
            $m!($ru.update_ok, $en.update_ok);
            $m!($ru.update_uptodate, $en.update_uptodate);
            $m!($ru.update_failed, $en.update_failed);
            $m!($ru.version_line, $en.version_line);
            $m!($ru.overview_title, $en.overview_title);
            $m!($ru.overview_status_protected, $en.overview_status_protected);
            $m!($ru.overview_status_threats, $en.overview_status_threats);
            $m!(
                $ru.overview_status_completed_with_errors,
                $en.overview_status_completed_with_errors
            );
            $m!($ru.overview_status_scanning, $en.overview_status_scanning);
            $m!(
                $ru.overview_status_engine_error,
                $en.overview_status_engine_error
            );
            $m!($ru.overview_status_updating, $en.overview_status_updating);
            $m!($ru.overview_status_never, $en.overview_status_never);
            $m!($ru.overview_status_loading, $en.overview_status_loading);
            $m!($ru.overview_status_cancelled, $en.overview_status_cancelled);
            $m!($ru.overview_status_failed, $en.overview_status_failed);
            $m!($ru.overview_subtitle_never, $en.overview_subtitle_never);
            $m!($ru.overview_subtitle_clean, $en.overview_subtitle_clean);
            $m!($ru.overview_subtitle_threats, $en.overview_subtitle_threats);
            $m!(
                $ru.overview_subtitle_engine_error,
                $en.overview_subtitle_engine_error
            );
            $m!($ru.overview_subtitle_failed, $en.overview_subtitle_failed);
            $m!($ru.scan_now, $en.scan_now);
            $m!($ru.quick_scan_hint, $en.quick_scan_hint);
            $m!($ru.ring_engine, $en.ring_engine);
            $m!($ru.ring_last_scan, $en.ring_last_scan);
            $m!($ru.ring_quarantine, $en.ring_quarantine);
            $m!($ru.ring_ready, $en.ring_ready);
            $m!($ru.ring_not_ready, $en.ring_not_ready);
            $m!($ru.ring_never, $en.ring_never);
            $m!($ru.ring_clean, $en.ring_clean);
            $m!($ru.ring_threats, $en.ring_threats);
            $m!(
                $ru.ring_completed_with_errors,
                $en.ring_completed_with_errors
            );
            $m!($ru.ring_cancelled, $en.ring_cancelled);
            $m!($ru.ring_scanning, $en.ring_scanning);
            $m!($ru.last_scan_title, $en.last_scan_title);
            $m!($ru.last_scan_never, $en.last_scan_never);
            $m!($ru.last_scan_summary, $en.last_scan_summary);
            $m!($ru.events_title, $en.events_title);
            $m!($ru.events_empty, $en.events_empty);
            $m!($ru.events_history_link, $en.events_history_link);
            $m!($ru.ledger_helper, $en.ledger_helper);
            $m!($ru.overview_action_scope, $en.overview_action_scope);
            $m!(
                $ru.overview_action_quarantine,
                $en.overview_action_quarantine
            );
            $m!($ru.overview_action_settings, $en.overview_action_settings);
            $m!($ru.empty_run_scan, $en.empty_run_scan);
            $m!($ru.event_type_scan, $en.event_type_scan);
            $m!($ru.event_type_update, $en.event_type_update);
            $m!($ru.event_type_quarantine, $en.event_type_quarantine);
            $m!($ru.event_clean, $en.event_clean);
            $m!($ru.event_threats, $en.event_threats);
            $m!(
                $ru.event_scan_completed_with_errors,
                $en.event_scan_completed_with_errors
            );
            $m!($ru.event_cancelled, $en.event_cancelled);
            $m!($ru.event_failed, $en.event_failed);
            $m!($ru.event_updated, $en.event_updated);
            $m!($ru.event_up_to_date, $en.event_up_to_date);
            $m!($ru.event_update_failed, $en.event_update_failed);
            $m!($ru.event_quarantined, $en.event_quarantined);
            $m!($ru.event_restored, $en.event_restored);
            $m!($ru.event_deleted, $en.event_deleted);
            $m!($ru.scan_title, $en.scan_title);
            $m!($ru.scan_subtitle, $en.scan_subtitle);
            $m!($ru.scope_quick, $en.scope_quick);
            $m!($ru.scope_quick_desc, $en.scope_quick_desc);
            $m!($ru.scope_home, $en.scope_home);
            $m!($ru.scope_home_desc, $en.scope_home_desc);
            $m!($ru.scope_full, $en.scope_full);
            $m!($ru.scope_full_desc, $en.scope_full_desc);
            $m!($ru.scope_custom, $en.scope_custom);
            $m!($ru.scope_custom_desc, $en.scope_custom_desc);
            $m!($ru.scope_helper_badge, $en.scope_helper_badge);
            $m!($ru.privileged_scan_hint, $en.privileged_scan_hint);
            $m!(
                $ru.privileged_scan_unavailable_hint,
                $en.privileged_scan_unavailable_hint
            );
            $m!($ru.targets_home_note, $en.targets_home_note);
            $m!($ru.targets_title, $en.targets_title);
            $m!($ru.targets_empty, $en.targets_empty);
            $m!($ru.add_folder, $en.add_folder);
            $m!($ru.add_file, $en.add_file);
            $m!($ru.remove_target, $en.remove_target);
            $m!($ru.start_scan, $en.start_scan);
            $m!($ru.stop_scan, $en.stop_scan);
            $m!($ru.stopping_scan, $en.stopping_scan);
            $m!($ru.scan_stopping_hint, $en.scan_stopping_hint);
            $m!($ru.scan_preparing, $en.scan_preparing);
            $m!($ru.scan_progress_title, $en.scan_progress_title);
            $m!($ru.scan_progress_counts, $en.scan_progress_counts);
            $m!($ru.scan_progress_current, $en.scan_progress_current);
            $m!($ru.scan_stat_files, $en.scan_stat_files);
            $m!($ru.scan_stat_threats, $en.scan_stat_threats);
            $m!($ru.scan_stat_errors, $en.scan_stat_errors);
            $m!($ru.scan_stat_elapsed, $en.scan_stat_elapsed);
            $m!($ru.scan_detections_title, $en.scan_detections_title);
            $m!($ru.scan_detections_empty, $en.scan_detections_empty);
            $m!($ru.scan_detection_signature, $en.scan_detection_signature);
            $m!($ru.quarantine_action, $en.quarantine_action);
            $m!($ru.quarantine_all, $en.quarantine_all);
            $m!(
                $ru.quarantine_all_confirm_title,
                $en.quarantine_all_confirm_title
            );
            $m!(
                $ru.quarantine_all_confirm_body,
                $en.quarantine_all_confirm_body
            );
            $m!($ru.quarantine_confirm_title, $en.quarantine_confirm_title);
            $m!($ru.quarantine_confirm_body, $en.quarantine_confirm_body);
            $m!($ru.quarantine_confirm_action, $en.quarantine_confirm_action);
            $m!($ru.quarantine_failed, $en.quarantine_failed);
            $m!($ru.quarantined_toast, $en.quarantined_toast);
            $m!($ru.scan_done_clean, $en.scan_done_clean);
            $m!($ru.scan_done_threats, $en.scan_done_threats);
            $m!(
                $ru.scan_done_completed_with_errors,
                $en.scan_done_completed_with_errors
            );
            $m!($ru.scan_done_cancelled, $en.scan_done_cancelled);
            $m!($ru.scan_failed, $en.scan_failed);
            $m!($ru.scan_targets_invalid, $en.scan_targets_invalid);
            $m!($ru.quarantine_title, $en.quarantine_title);
            $m!($ru.quarantine_subtitle, $en.quarantine_subtitle);
            $m!($ru.quarantine_count, $en.quarantine_count);
            $m!($ru.quarantine_empty_title, $en.quarantine_empty_title);
            $m!($ru.quarantine_empty_body, $en.quarantine_empty_body);
            $m!($ru.col_file, $en.col_file);
            $m!($ru.col_path, $en.col_path);
            $m!($ru.col_detection, $en.col_detection);
            $m!($ru.col_date, $en.col_date);
            $m!($ru.col_size, $en.col_size);
            $m!($ru.action_restore, $en.action_restore);
            $m!($ru.action_delete, $en.action_delete);
            $m!($ru.restore_confirm_title, $en.restore_confirm_title);
            $m!($ru.restore_confirm_body, $en.restore_confirm_body);
            $m!($ru.restore_confirm_action, $en.restore_confirm_action);
            $m!($ru.delete_confirm_title, $en.delete_confirm_title);
            $m!($ru.delete_confirm_body, $en.delete_confirm_body);
            $m!($ru.delete_confirm_action, $en.delete_confirm_action);
            $m!($ru.restored_toast, $en.restored_toast);
            $m!($ru.deleted_toast, $en.deleted_toast);
            $m!($ru.quarantine_error, $en.quarantine_error);
            $m!($ru.history_title, $en.history_title);
            $m!($ru.history_subtitle, $en.history_subtitle);
            $m!($ru.history_empty_title, $en.history_empty_title);
            $m!($ru.history_empty_body, $en.history_empty_body);
            $m!($ru.history_count, $en.history_count);
            $m!($ru.col_status, $en.col_status);
            $m!($ru.col_scope, $en.col_scope);
            $m!($ru.col_files, $en.col_files);
            $m!($ru.col_threats, $en.col_threats);
            $m!($ru.col_duration, $en.col_duration);
            $m!($ru.status_clean, $en.status_clean);
            $m!($ru.status_threats, $en.status_threats);
            $m!(
                $ru.status_completed_with_errors,
                $en.status_completed_with_errors
            );
            $m!($ru.status_cancelled, $en.status_cancelled);
            $m!($ru.status_failed, $en.status_failed);
            $m!($ru.history_scope_quick, $en.history_scope_quick);
            $m!($ru.history_scope_home, $en.history_scope_home);
            $m!($ru.history_scope_custom, $en.history_scope_custom);
            $m!($ru.history_scope_system, $en.history_scope_system);
            $m!($ru.clear_history, $en.clear_history);
            $m!($ru.clear_confirm_title, $en.clear_confirm_title);
            $m!($ru.clear_confirm_body, $en.clear_confirm_body);
            $m!($ru.clear_confirm_action, $en.clear_confirm_action);
            $m!($ru.history_cleared_toast, $en.history_cleared_toast);
            $m!($ru.settings_title, $en.settings_title);
            $m!($ru.settings_subtitle, $en.settings_subtitle);
            $m!($ru.section_appearance, $en.section_appearance);
            $m!($ru.section_scan, $en.section_scan);
            $m!($ru.section_notifications, $en.section_notifications);
            $m!($ru.section_database, $en.section_database);
            $m!($ru.theme_label, $en.theme_label);
            $m!($ru.theme_light, $en.theme_light);
            $m!($ru.theme_dark, $en.theme_dark);
            $m!($ru.theme_system, $en.theme_system);
            $m!($ru.language_label, $en.language_label);
            $m!($ru.language_ru, $en.language_ru);
            $m!($ru.language_en, $en.language_en);
            $m!($ru.status_enabled, $en.status_enabled);
            $m!($ru.status_disabled, $en.status_disabled);
            $m!($ru.section_realtime, $en.section_realtime);
            $m!($ru.toggle_realtime_label, $en.toggle_realtime_label);
            $m!($ru.toggle_realtime_hint, $en.toggle_realtime_hint);
            $m!($ru.toggle_autostart_label, $en.toggle_autostart_label);
            $m!($ru.toggle_autostart_hint, $en.toggle_autostart_hint);
            $m!($ru.event_type_realtime, $en.event_type_realtime);
            $m!(
                $ru.event_realtime_quarantined,
                $en.event_realtime_quarantined
            );
            $m!($ru.event_realtime_failed, $en.event_realtime_failed);
            $m!(
                $ru.toast_realtime_quarantined,
                $en.toast_realtime_quarantined
            );
            $m!($ru.toast_realtime_failed, $en.toast_realtime_failed);
            $m!($ru.notifications_label, $en.notifications_label);
            $m!($ru.notifications_hint, $en.notifications_hint);
            $m!($ru.auto_update_label, $en.auto_update_label);
            $m!($ru.auto_update_hint, $en.auto_update_hint);
            $m!($ru.scan_archives_label, $en.scan_archives_label);
            $m!($ru.scan_archives_hint, $en.scan_archives_hint);
            $m!($ru.heuristic_label, $en.heuristic_label);
            $m!($ru.heuristic_hint, $en.heuristic_hint);
            $m!($ru.symlinks_label, $en.symlinks_label);
            $m!($ru.symlinks_hint, $en.symlinks_hint);
            $m!($ru.scan_threads_label, $en.scan_threads_label);
            $m!($ru.scan_threads_hint, $en.scan_threads_hint);
            $m!($ru.realtime_threads_label, $en.realtime_threads_label);
            $m!($ru.realtime_threads_hint, $en.realtime_threads_hint);
            $m!($ru.max_size_label, $en.max_size_label);
            $m!($ru.max_size_hint, $en.max_size_hint);
            $m!($ru.excludes_label, $en.excludes_label);
            $m!($ru.excludes_empty, $en.excludes_empty);
            $m!($ru.add_exclude, $en.add_exclude);
            $m!($ru.remove_path, $en.remove_path);
            $m!($ru.db_path_label, $en.db_path_label);
            $m!($ru.db_path_hint, $en.db_path_hint);
            $m!($ru.db_path_reset, $en.db_path_reset);
            $m!($ru.db_path_choose, $en.db_path_choose);
            $m!($ru.saved_toast, $en.saved_toast);
            $m!($ru.settings_save_failed, $en.settings_save_failed);
            $m!($ru.daemon_error, $en.daemon_error);
            $m!($ru.cancel, $en.cancel);
            $m!($ru.close, $en.close);
            $m!($ru.ok, $en.ok);
            $m!($ru.retry, $en.retry);
            $m!($ru.picker_folder_title, $en.picker_folder_title);
            $m!($ru.picker_file_title, $en.picker_file_title);
            $m!($ru.picker_up, $en.picker_up);
            $m!($ru.picker_home, $en.picker_home);
            $m!($ru.picker_select_folder, $en.picker_select_folder);
            $m!($ru.picker_select_file, $en.picker_select_file);
            $m!($ru.picker_empty, $en.picker_empty);
            $m!($ru.picker_error, $en.picker_error);
            $m!($ru.unknown_error, $en.unknown_error);
            $m!($ru.error_title, $en.error_title);
            $m!($ru.engine_error_title, $en.engine_error_title);
            $m!($ru.engine_error_body, $en.engine_error_body);
            $m!($ru.loading_engine, $en.loading_engine);
            $m!($ru.later, $en.later);
            $m!($ru.database_stale_warning, $en.database_stale_warning);
            $m!($ru.helper_active_label, $en.helper_active_label);
            $m!($ru.helper_inactive_label, $en.helper_inactive_label);
        };
    }

    fn placeholders(text: &str) -> Vec<&str> {
        let mut found = Vec::new();
        let mut rest = text;
        while let Some(start) = rest.find('{') {
            let after = &rest[start + 1..];
            if let Some(end) = after.find('}') {
                found.push(&after[..end]);
                rest = &after[end + 1..];
            } else {
                break;
            }
        }
        found.sort_unstable();
        found.dedup();
        found
    }

    macro_rules! assert_non_empty {
        ($ru:expr, $en:expr) => {
            assert!(!$ru.is_empty());
            assert!(!$en.is_empty());
        };
    }

    macro_rules! assert_same_placeholders {
        ($ru:expr, $en:expr) => {
            assert_eq!(placeholders($ru), placeholders($en));
        };
    }

    #[test]
    fn i18n_fields_are_non_empty() {
        for_each_field!(assert_non_empty, RU, EN);
    }

    #[test]
    fn i18n_placeholders_match() {
        for_each_field!(assert_same_placeholders, RU, EN);
    }

    #[test]
    fn i18n_strings_returns_matching_language() {
        assert_eq!(strings(Language::Ru).nav_scan, "Проверка");
        assert_eq!(strings(Language::En).nav_scan, "Scan");
    }

    #[test]
    fn i18n_format_replaces_all_placeholders() {
        let template = "{a}-{b}-{a}";
        let result = format(template, &[("a", "1"), ("b", "2")]);
        assert_eq!(result, "1-2-1");
    }

    #[test]
    fn i18n_format_keeps_missing_placeholders() {
        let template = "{a} {missing} {a}";
        let result = format(template, &[("a", "yes")]);
        assert_eq!(result, "yes {missing} yes");
    }

    #[test]
    fn i18n_format_handles_unclosed_brace() {
        let result = format("prefix {a} {tail", &[("a", "x")]);
        assert_eq!(result, "prefix x {tail");
    }

    #[test]
    fn i18n_format_handles_empty_input() {
        assert_eq!(format("", &[]), "");
        assert_eq!(format("plain", &[]), "plain");
    }

    #[test]
    fn completed_with_errors_strings_are_localized() {
        assert_eq!(
            strings(Language::Ru).status_completed_with_errors,
            "Завершено с ошибками"
        );
        assert_eq!(
            strings(Language::En).status_completed_with_errors,
            "Completed with errors"
        );
        assert_eq!(
            format(
                strings(Language::En).scan_done_completed_with_errors,
                &[("files", "12"), ("errors", "2")],
            ),
            "Scan completed with errors. Files processed: 12, errors: 2."
        );
        assert!(strings(Language::Ru).database_stale_warning.contains("3"));
        assert!(strings(Language::En).database_stale_warning.contains("3"));
        assert!(
            strings(Language::Ru)
                .helper_active_label
                .contains("fanotify")
        );
        assert!(
            strings(Language::En)
                .helper_inactive_label
                .contains("inotify")
        );
    }
}
