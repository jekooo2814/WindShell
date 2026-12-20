use serde::Deserialize;
use std::{cell::Cell, sync::OnceLock};

#[derive(Default, Debug, Deserialize, Clone, Copy, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Language {
    #[default]
    Auto,
    En,
    Ru,
}

impl Language {
    pub fn code(self) -> &'static str {
        match self {
            Self::Auto => "auto",
            Self::En => "en",
            Self::Ru => "ru",
        }
    }
    pub fn is_ru(self) -> bool {
        static SYSTEM: OnceLock<bool> = OnceLock::new();
        match self {
            Self::Ru => true,
            Self::En => false,
            Self::Auto => *SYSTEM.get_or_init(|| unsafe {
                windows_sys::Win32::Globalization::GetUserDefaultUILanguage() & 0x3ff == 0x19
            }),
        }
    }
}
// Workers send language-independent states. Resolve text on the UI thread.
thread_local! { static ACTIVE: Cell<Language> = const { Cell::new(Language::Auto) }; }
pub fn set_language(lang: Language) {
    ACTIVE.set(lang);
}
fn russian() -> bool {
    ACTIVE.get().is_ru()
}

pub fn preview<T>(lang: Language, draw: impl FnOnce() -> T) -> T {
    struct Restore(Language);
    impl Drop for Restore {
        fn drop(&mut self) {
            set_language(self.0)
        }
    }
    let _restore = Restore(ACTIVE.replace(lang));
    draw()
}

macro_rules! messages {
    ($($key:ident => $en:literal, $ru:literal;)*) => {
        $(pub fn $key() -> &'static str {
            if russian() && !$ru.is_empty() { $ru } else { $en }
        })*
    };
}
messages! {
    focus => "Focus", "Фокус";
    timer => "Timer", "Таймер";
    stop => "Stop", "Остановить";
    focus_session => "Focus", "Фокусировка";
    expected_rrggbb => "Expected #RRGGBB", "Ожидается #RRGGBB";
    invalid_dimensions => "Check the height, intervals and font size in windbar.toml", "Проверьте высоту, интервалы и размер шрифта в windbar.toml";
    invalid_taskbar => "Check taskbar transparency and icon zoom", "Проверьте прозрачность и увеличение значков панели задач";
    invalid_opacity => "Mini player transparency must be between 0 and 60%", "Прозрачность мини-плеера должна быть от 0 до 60%";
    missing_clock_format => "Select a date or time format", "Выберите формат даты или времени";
    duplicate_widget => "Duplicate widget", "Повтор элемента";
    the_bar_is_empty => "The bar is empty", "Панель пуста";
    launcher_search => "Type a file, folder or app name", "Начните вводить название файла, папки или приложения";
    desktop => "Desktop", "Рабочий стол";
    search_results => "Search results", "Результаты поиска";
    loading => "Loading…", "Загрузка…";
    your_desktop_is_empty => "Your desktop is empty", "Рабочий стол пуст";
    no_results_found => "No results found", "Ничего не найдено";
    launcher_keys => "← ↑ ↓ →   Select       Enter   Open       Esc   Close", "← ↑ ↓ →   Выбрать       Enter   Открыть       Esc   Закрыть";
    open_failed => "Windows could not open this page.", "Windows не удалось открыть выбранный раздел.";
    windbar_settings => "Windbar settings", "Настройки Windbar";
    registration_failed => "Could not register the bar with Explorer.", "Не удалось зарегистрировать панель в Explorer.";
    offline => "Offline", "Нет сети";
    cellular => "Cellular", "Мобильная сеть";
    network => "Network", "Сеть";
    searching => "Searching…", "Поиск…";
    please_wait => "Please wait…", "Подождите…";
    connection_failed => "Connection failed", "Сбой подключения";
    scanning_for_networks => "Scanning for networks…", "Поиск сетей…";
    allow_location_access => "Allow location access", "Разрешите доступ к геолокации";
    network_list_unavailable => "Network list unavailable", "Список сетей недоступен";
    task_manager => "Task Manager", "Диспетчер задач";
    windows_settings => "Windows settings", "Параметры Windows";
    reload_settings => "Reload settings", "Перечитать настройки";
    exit_windbar => "Exit Windbar", "Закрыть панель";
    off => "Off", "Выключено";
    no_devices_found => "No devices found", "Устройства не найдены";
    no_networks_available => "No networks available", "Нет доступных сетей";
    location_access => "Location access", "Доступ к геолокации";
    add_device => "Add device", "Добавить устройство";
    windows_networks => "Windows networks", "Сети в Windows";
    connected => "Connected", "Подключено";
    paired => "Paired", "Сопряжено";
    secured => "Secured", "Защищено";
    open_network => "Open network", "Открытая сеть";
    available_to_pair => "Available to pair", "Доступно для сопряжения";
    manage_in_windows => "Manage in Windows", "Управление в Windows";
    pair => "Pair", "Сопряжение";
    disconnect => "Disconnect", "Отключиться";
    connect_in_windows => "Connect in Windows", "Подключить в Windows";
    connect => "Connect", "Подключиться";
    network_connections => "Network & connections", "Сеть и подключения";
    settings => "Settings", "Параметры";
    no_devices_connected => "No devices connected", "Нет подключений";
    not_connected => "Not connected", "Нет подключения";
    internet => "Internet", "Интернет";
    no_internet => "No internet", "Без интернета";
    access_to_this_switch_is => "Access to this switch is restricted", "Доступ к переключателю ограничен";
    choose_a_network => "Choose a network", "Выбрать сеть";
    airplane => "Airplane", "Самолёт";
    hotspot => "Hotspot", "Хот-спот";
    sound => "Sound", "Звук";
    output => "Output", "Вывод";
    microphone => "Microphone", "Микрофон";
    no_active_device => "No active device", "Нет активного устройства";
    check_sound_settings => "Check sound settings", "Проверьте параметры звука";
    mixer => "Mixer", "Микшер";
    now_playing => "Now playing", "Сейчас играет";
    paused => "Paused", "На паузе";
    power => "Power", "Питание";
    charging => "Charging", "Заряжается";
    plugged_in => "Plugged in", "От сети";
    on_battery => "On battery", "От батареи";
    energy_saver => "Energy saver", "Энергосбережение";
    no_battery_detected => "No battery detected", "Батарея не обнаружена";
    screen_brightness_try_again => "Screen brightness  ·  Try again", "Яркость экрана  ·  Повторите попытку";
    screen_brightness => "Screen brightness", "Яркость экрана";
    display_settings => "Display settings", "Параметры экрана";
    dynamic_lighting => "Dynamic lighting", "Динамическая подсветка";
    keyboard_backlight => "Keyboard backlight", "Подсветка клавиатуры";
    fan_profile => "Fan profile", "Профиль вентиляторов";
    office => "Office", "Офис";
    balanced => "Balanced", "Баланс";
    turbo => "Turbo", "Турбо";
    power_battery => "Power & battery", "Питание и батарея";
    processor => "Processor", "Процессор";
    graphics => "Graphics", "Графика";
    busiest_engine => "Busiest engine", "Самый загруженный движок";
    memory => "Memory", "Память";
    no_counter_data => "No counter data", "Нет данных счётчика";
    notifications => "Notifications", "Уведомления";
    allow_windbar_to_read_notifications => "Allow Windbar to read notifications", "Разрешите Windbar читать уведомления";
    allow => "Allow", "Разрешить";
    windows_blocked_notification_access => "Windows blocked notification access", "Windows закрыла доступ к уведомлениям";
    privacy_settings => "Privacy settings", "Параметры доступа";
    could_not_load_notifications => "Could not load notifications", "Не удалось получить уведомления";
    retry => "Retry", "Повторить";
    some_notifications_are_unavailable => "Some notifications are unavailable", "Часть уведомлений недоступна";
    no_notifications_yet => "No notifications yet", "Уведомлений пока нет";
    cancel => "Cancel", "Отмена";
    clear => "Clear", "Удалить";
    clear_all => "Clear all", "Удалить все";
    some_actions_are_unavailable => "Some actions are unavailable", "Часть операций недоступна";
    menu => "Menu", "Меню";
    graphics_card => "Graphics card", "Видеокарта";
    ram_widget => "Memory", "Оперативная память";
    date_time => "Date & time", "Дата и время";
    battery => "Battery", "Батарея";
    music => "Music", "Музыка";
    style => "Style", "Вид";
    widgets => "Widgets", "Виджеты";
    clock => "Clock", "Часы";
    metrics => "Metrics", "Нагрузка";
    motion => "Motion", "Анимации";
    taskbar => "Taskbar", "Панель задач";
    preview_on_hover => "Preview on hover", "Предпросмотр при наведении";
    background_transparency => "Background transparency", "Прозрачность фона";
    icon_zoom_on_hover => "Icon zoom on hover", "Увеличение значков при наведении";
    off_short => "Off", "Выкл.";
    transparent => "Transparent", "Без фона";
    taskbar_help => "Effects attach a Windbar module to Explorer via XAML Diagnostics.", "Эффекты подключают модуль Windbar к Проводнику через XAML Diagnostics.";
    mini_player_transparency => "Mini player transparency", "Прозрачность мини-плеера";
    show_artist_on_the_bar => "Show artist on the bar", "Исполнитель на панели";
    repeat_and_shuffle => "Repeat and shuffle", "Повтор и перемешивание";
    app_volume_and_equalizer => "App volume and equalizer", "Громкость приложения и эквалайзер";
    shown => "Shown", "Показано";
    hidden => "Hidden", "Скрыто";
    playback_help => "Seeking, repeat and shuffle depend on player support.", "Перемотка, повтор и перемешивание доступны, если их поддерживает плеер.";
    date => "Date", "Дата";
    time => "Time", "Время";
    weekday => "Weekday", "День недели";
    seconds => "Seconds", "Секунды";
    hide => "Hide", "Скрыть";
    format_24_hour => "24-hour", "24 часа";
    format_12_hour => "12-hour", "12 часов";
    on => "On", "Включено";
    metric => "Metric", "Показатель";
    usage_display => "Usage display", "Отображение нагрузки";
    temperature => "Temperature", "Температура";
    no_data => "No data", "Нет данных";
    percent => "Percent", "Проценты";
    bar => "Bar", "Полоса";
    shown_temperature => "Shown", "Показана";
    hidden_temperature => "Hidden", "Скрыта";
    below_60 => "Below 60%", "До 60%";
    high_load => "85% and up", "От 85%";
    sensor_help => "No data? Check sensors in LibreHardwareMonitor or OpenHardwareMonitor.", "Нет данных — проверьте датчики в LibreHardwareMonitor или OpenHardwareMonitor.";
    bar_height => "Bar height", "Высота панели";
    font_size => "Font size", "Размер шрифта";
    widget_spacing => "Widget spacing", "Расстояние между виджетами";
    refresh_interval => "Refresh interval", "Обновление показателей";
    show_details => "Show details", "Появление подробностей";
    open_and_close_widgets => "Open and close widgets", "Открытие и закрытие виджетов";
    hover_highlight => "Hover highlight", "Подсветка при наведении";
    px => "px", "пкс";
    ms => "ms", "мс";
    background => "Background", "Фон";
    text => "Text", "Текст";
    accent => "Accent", "Акцент";
    disable_animations => "Disable animations", "Отключение анимаций";
    animation_help => "Set “Show details” to 0 ms to disable all effects.", "Установите «Появление подробностей» на 0 мс, чтобы отключить все эффекты.";
    widget_order_help => "Widgets in each group appear on the bar from left to right.", "Порядок внутри каждой группы соответствует расположению на панели слева направо.";
    centered_while_playing_or_paused => "Centered while playing or paused", "По центру при воспроизведении и на паузе";
    enabled => "Enabled", "Включена";
    left => "Left", "Слева";
    right => "Right", "Справа";
    defaults => "Defaults", "По умолчанию";
    apply => "Apply", "Применить";
    using_the_windows_taskbar_style => "Using the Windows taskbar style", "Сейчас используется оформление Windows";
    cannot_reach_the_windows_taskbar => "Cannot reach the Windows taskbar", "Нет связи с панелью задач Windows";
    background_unavailable => "Background effects unavailable on this Windows build", "Фон панели недоступен в этой сборке Windows";
    zoom_unavailable => "Icon zoom unavailable on this Windows build", "Увеличение значков недоступно в этой сборке Windows";
    windbar_styling_is_active => "Windbar styling is active", "Оформление Windbar активно";
}
pub fn minutes(count: impl std::fmt::Display) -> String {
    if russian() {
        format!("{} мин", count)
    } else {
        format!("{} min", count)
    }
}
pub fn settings_for(name: impl std::fmt::Display) -> String {
    if russian() {
        format!("Параметры {name}")
    } else {
        format!("{name} settings")
    }
}
pub fn link_speed(receive: impl std::fmt::Display, send: impl std::fmt::Display) -> String {
    if russian() {
        format!("Приём {}   ·   Передача {} Мбит/с", receive, send)
    } else {
        format!("Receive {}   ·   Send {} Mbps", receive, send)
    }
}
pub fn devices(count: impl std::fmt::Display) -> String {
    if russian() {
        format!("Устройства   ·   {count}")
    } else {
        format!("Devices   ·   {count}")
    }
}
pub fn remaining(hours: impl std::fmt::Display, minutes: impl std::fmt::Display) -> String {
    if russian() {
        format!("   ·   ~{} ч {} мин", hours, minutes)
    } else {
        format!("   ·   ~{} h {} min", hours, minutes)
    }
}
pub fn logical_processors(count: impl std::fmt::Display) -> String {
    if russian() {
        format!("Логических процессоров  ·  {}", count)
    } else {
        format!("Logical processors  ·  {}", count)
    }
}
pub fn memory_usage(used: f64, total: f64) -> String {
    if russian() {
        format!("{:.1} из {:.1} ГиБ", used, total)
    } else {
        format!("{:.1} of {:.1} GiB", used, total)
    }
}
pub fn confirm_clear(count: usize) -> String {
    if russian() {
        format!("Удалить уведомления ({}) и из Windows?", count)
    } else {
        if count == 1 {
            "Also clear this notification from Windows?".into()
        } else {
            format!("Also clear {count} notifications from Windows?")
        }
    }
}
pub fn notification_count(count: impl std::fmt::Display) -> String {
    if russian() {
        format!("В центре Windows  ·  {}", count)
    } else {
        format!("Notification Center  ·  {}", count)
    }
}
pub fn save_error(e: impl std::fmt::Display) -> String {
    if russian() {
        format!("Не удалось сохранить настройки.\n{e}")
    } else {
        format!("Could not save settings.\n{e}")
    }
}

#[test]
fn language_preview_restores_previous_selection() {
    use Language::*;
    preview(Ru, || {
        assert_eq!(apply(), "Применить");
        preview(En, || {
            assert_eq!(apply(), "Apply");
            assert_eq!(minutes(1), "1 min");
            assert_eq!(minutes(30), "30 min");
            assert!(confirm_clear(1).contains("this notification"));
            assert!(confirm_clear(3).contains("3 notifications"));
            assert_eq!(settings_for("Wi-Fi"), "Wi-Fi settings");
        });
        assert_eq!(settings_for("Wi-Fi"), "Параметры Wi-Fi");
    });
}
