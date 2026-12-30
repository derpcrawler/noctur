//! The interface's texts in English, Russian and Chinese. Each text stands with its three versions in one
//! place, so none can be left out. "{}" is where a value goes (`fill`).

use chrono::{DateTime, Datelike, Local};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Language {
    English,
    Russian,
    Chinese,
}

macro_rules! texts {
    ($($name:ident: $english:literal, $russian:literal, $chinese:literal;)*) => {
        #[derive(Debug, PartialEq, Eq)]
        pub struct Texts {
            pub language: Language,
            $(pub $name: &'static str,)*
        }

        const ENGLISH: Texts = Texts { language: Language::English, $($name: $english,)* };
        const RUSSIAN: Texts = Texts { language: Language::Russian, $($name: $russian,)* };
        const CHINESE: Texts = Texts { language: Language::Chinese, $($name: $chinese,)* };
    };
}

texts! {
    // The sidebar.
    home: "Home", "Главная", "首页";
    proxy_groups: "Proxy Groups", "Группы прокси", "代理组";
    profiles: "Profiles", "Профили", "订阅";
    connections: "Connections", "Соединения", "连接";
    rules: "Rules", "Правила", "规则";
    logs: "Logs", "Журнал", "日志";
    settings: "Settings", "Настройки", "设置";
    rule: "Rule", "Правила", "规则";
    global: "Global", "Глобально", "全局";
    tun: "TUN", "TUN", "TUN";
    proxy: "Proxy", "Прокси", "代理";

    // The connection.
    connected: "Connected", "Подключено", "已连接";
    disconnected: "Disconnected", "Отключено", "已断开";
    connecting: "Connecting…", "Подключение…", "连接中…";
    disconnecting: "Disconnecting…", "Отключение…", "断开中…";
    connect: "Connect", "Подключить", "连接";
    disconnect: "Disconnect", "Отключить", "断开";
    ready: "Ready to connect", "Готово к подключению", "可以连接";
    direct: "Direct", "Напрямую", "直连";
    timeout: "Timeout", "Тайм-аут", "超时";
    search: "Search", "Поиск", "搜索";
    no_matches: "No Matches", "Ничего не найдено", "无匹配项";
    picks_itself: "This group picks its server itself.", "Эта группа выбирает сервер сама.", "此代理组会自动选择节点。";
    test_all: "Test All", "Проверить все", "全部测速";

    // The plan.
    update: "Update", "Обновить", "更新";
    updated: "Updated {}", "Обновлено {}", "{}更新";
    every: "every {}", "каждые {}", "每 {}";
    days_short: "d", "д", " 天";
    hours_short: "h", "ч", " 小时";
    minutes_short: "m", "м", " 分钟";
    support: "Support", "Поддержка", "技术支持";
    traffic_left: "Traffic Left", "Осталось трафика", "剩余流量";
    plan: "Plan", "Тариф", "套餐";
    used: "{} of {} used", "Использовано {} из {}", "已用 {} / {}";
    ends_today: "Your subscription ends today", "Подписка закончится сегодня", "订阅将于今天到期";
    ended: "Your subscription has ended", "Подписка закончилась", "订阅已到期";
    renew_before: "Renew before {} to keep your access", "Продлите до {}, чтобы не потерять доступ", "请在 {} 前续费，以免中断使用";
    renew_now: "Renew your subscription to restore access", "Продлите подписку, чтобы восстановить доступ", "请续费以恢复访问";
    renew: "Pay", "Оплатить", "立即续费";
    no_profiles: "No Profiles Yet", "Профилей пока нет", "暂无订阅";
    no_profiles_hint: "Add a profile to get started", "Добавьте профиль, чтобы начать", "添加订阅以开始使用";

    // Profiles.
    profiles_title: "Profiles", "Профили", "订阅管理";
    add_profile: "Add Profile", "Добавить профиль", "添加订阅";
    update_all: "Update All Profiles", "Обновить все профили", "更新全部订阅";
    drop_file: "Drop config file here", "Перетащите файл конфигурации сюда", "将配置文件拖放到此处";
    unsupported_file: "Unsupported file type", "Неподдерживаемый тип файла", "不支持的文件类型";
    homepage: "Homepage", "Главная страница", "主页";
    support_item: "Support", "Поддержка", "技术支持";
    edit_info: "Edit Info", "Редактировать информацию", "编辑信息";
    open_file: "Open File", "Открыть файл", "打开文件";
    delete: "Delete", "Удалить", "删除";
    delete_question: "Confirm Delete Profile?", "Удалить профиль?", "确认删除配置？";
    edit_action: "Edit", "Редактировать", "编辑";
    save: "Save", "Сохранить", "保存";
    remote: "Remote", "Удалённый", "远程";
    local: "Local", "Локальный", "本地";
    import_remote: "Import Remote Config", "Импорт удалённой конфигурации", "导入远程配置";
    import_local: "Import Local Config", "Импорт локальной конфигурации", "导入本地配置";
    select_file: "Select File", "Выбрать файл", "选择文件";
    create_empty: "Create Empty", "Создать пустой", "创建空配置";
    file_selected: "File selected: {}", "Файл выбран: {}", "已选择文件：{}";
    blank_profile: "Blank Profile", "Пустой профиль", "空白配置";
    link_placeholder: "Enter subscription URL...", "Введите ссылку на подписку...", "输入订阅链接…";
    paste_link: "Paste From Clipboard", "Вставить из буфера обмена", "从剪贴板粘贴";
    invalid_link: "Invalid URL", "Некорректный URL", "无效的链接";
    advanced: "Advanced Settings", "Дополнительные настройки", "高级设置";
    name: "Name", "Имя", "名称";
    custom_agent: "Custom UA", "Пользовательский UA", "指定 UA";
    verify: "Verify Subscription Format", "Проверять формат подписки", "验证订阅格式";
    via_proxy: "Update via Proxy", "Обновлять через прокси", "使用代理更新";
    auto_update: "Auto Update", "Автообновление", "自动更新";
    interval: "Update Interval (Minutes)", "Интервал обновления (минуты)", "更新间隔（分钟）";
    interval_locked: "The update interval is managed remotely", "Интервал обновления задаётся удалённо", "当前更新间隔由远程管理";
    link_field: "Subscription Address", "Адрес подписки", "订阅地址";
    local_file: "Local File", "Локальный файл", "本地文件";
    edited: "edited {}", "изменён {}", "编辑于 {}";
    used_word: "used", "потрачено", "已用";

    // Proxy Groups.
    expand_all: "Expand All", "Развернуть все", "展开全部";
    collapse_all: "Collapse All", "Свернуть все", "收起全部";
    group_settings: "Proxy Group Settings", "Настройки группы прокси", "代理组设置";
    search_servers: "Search nodes", "Поиск узлов", "搜索节点";
    locate: "Locate Current Node", "Найти текущий узел", "定位到当前节点";
    delay_test: "Delay Test", "Тест задержки", "延迟测试";
    direct_mode: "Direct Mode", "Прямой режим", "直连模式";
    direct_mode_text: "All traffic goes direct, past every proxy group.", "Весь трафик идёт напрямую, мимо групп прокси.", "所有流量直连，不经过任何代理组。";
    back_to_rule: "Back to Rule Mode", "Вернуться к правилам", "返回规则模式";
    unpin: "Unpin", "Открепить", "取消固定";
    columns: "Proxy Node Display Columns", "Количество столбцов узлов прокси", "代理节点展示列数";
    columns_auto: "Auto", "Авто", "自动";
    sort: "Node Sort Method", "Метод сортировки узлов", "节点排序方式";
    sort_default: "Default", "По умолчанию", "默认";
    sort_delay: "Delay", "Задержка", "延迟";
    sort_name: "Name", "Имя", "名称";
    group_details: "Proxy Group Details", "Подробности группы прокси", "代理组详细信息";
    server_details: "Proxy Node Details", "Подробности узла прокси", "代理节点详细信息";
    lines_hidden: "Hidden", "Скрыто", "隐藏";
    lines_single: "Single Line", "Одна строка", "单行";
    lines_double: "Double Line", "Две строки", "双行";
    close_on_switch: "Disconnect on Node Switch", "Разрывать соединения при смене узла", "切换节点时断开连接";
    expand_groups: "Expand Groups by Default", "Раскрывать группы по умолчанию", "默认展开代理组";
    test_url: "Delay Test URL", "URL для теста задержки", "延迟测试地址";
    test_url_default: "Default: https://www.gstatic.com/generate_204", "По умолчанию: https://www.gstatic.com/generate_204", "默认 https://www.gstatic.com/generate_204";
    tests_at_once: "Delay Test Concurrency", "Количество параллельных тестов задержки", "延迟测试并发数量";
    tests_at_once_default: "Default: 50", "По умолчанию: 50", "默认 50";
    test_timeout: "Delay Test Timeout", "Тайм-аут теста задержки", "延迟测试超时时间";
    test_timeout_default: "Default: 5000", "По умолчанию: 5000", "默认 5000";

    // Settings.
    settings_title: "Settings", "Настройки", "应用设置";
    section_connection: "Connection", "Подключение", "连接";
    section_general: "General", "Основные", "通用";
    section_appearance: "Appearance", "Оформление", "外观";
    section_advanced: "Advanced", "Дополнительно", "高级";
    section_shortcuts: "Shortcuts", "Сочетания клавиш", "快捷键";
    shortcuts_wayland: "Wayland gives apps no system-wide shortcuts, so these work only in an X11 session.", "Wayland не даёт приложениям глобальных сочетаний клавиш, поэтому они работают только в сеансе X11.", "Wayland 不允许应用使用全局快捷键，因此这些快捷键仅在 X11 会话中有效。";
    section_about: "About", "О программе", "关于";
    github: "GitHub Repository", "GitHub-репозиторий", "GitHub 仓库";
    main_switch: "Main Switch", "Основной переключатель", "主开关";
    auto_start: "Auto Start", "Автозапуск", "开机自启";
    silent_start: "Silent Start", "Тихий запуск", "静默启动";
    check_versions: "Check for New Versions", "Проверять новые версии", "检查新版本";
    language_label: "Language", "Язык", "语言";
    theme: "Theme", "Тема", "主题";
    theme_auto: "Auto", "Авто", "自动";
    theme_dark: "Dark", "Тёмная", "深色";
    theme_light: "Light", "Светлая", "浅色";
    skin: "Skin", "Стиль", "皮肤";
    skin_plain: "Plain", "Без фона", "纯色";
    fps: "Background Frame Rate", "Частота кадров фона", "背景帧率";
    fps_custom: "Custom", "Своя", "自定义";
    fps_unit: "fps", "к/с", "帧/秒";
    addresses_home: "IP Addresses on Home", "IP-адреса на главной", "首页显示 IP 地址";
    addresses_help: "Your IP is looked up directly, outside the proxy, at ipwho.is, api4.ipify.org and api6.ipify.org, and at ipinfo.io when ipwho.is does not answer. Proxy IP is looked up through your main proxy group at api-ipv4.ip.sb and api-ipv6.ip.sb. These services see the address each request comes from. Results are kept for 10 minutes.", "Ваш IP запрашивается напрямую, мимо прокси, у ipwho.is, api4.ipify.org и api6.ipify.org, а если ipwho.is не отвечает, у ipinfo.io. IP прокси запрашивается через основную группу прокси у api-ipv4.ip.sb и api-ipv6.ip.sb. Эти сервисы видят адрес, с которого пришёл запрос. Результат хранится 10 минут.", "你的 IP 直接（不经过代理）向 ipwho.is、api4.ipify.org 和 api6.ipify.org 查询，ipwho.is 无响应时改向 ipinfo.io 查询。代理 IP 通过主代理组向 api-ipv4.ip.sb 和 api-ipv6.ip.sb 查询。这些服务能看到每个请求的来源地址。结果保留 10 分钟。";
    traffic_home: "Traffic on Home", "Трафик на главной", "首页显示流量";
    home_layout: "Home", "Главная", "首页";
    layout_full: "Full", "Полная", "完整";
    layout_minimal: "Minimalistic", "Минимальная", "简洁";
    // The first start.
    welcome: "Welcome to Noctur", "Добро пожаловать в Noctur", "欢迎使用 Noctur";
    welcome_text: "Choose your home page. You can change it later in Settings.", "Выберите вид главной страницы. Его можно изменить в настройках.", "选择首页样式，之后可在设置中更改。";
    welcome_full: "Traffic, IP addresses and proxy groups", "Трафик, IP-адреса и группы прокси", "流量、IP 地址和代理组";
    welcome_minimal: "Just the connection", "Только подключение", "仅显示连接";
    welcome_continue: "Continue", "Продолжить", "继续";
    home_groups: "Proxy Groups on Home", "Группы прокси на главной", "首页代理组";
    groups_list: "List", "Список", "列表";
    groups_tiles: "Tiles", "Плитки", "卡片";
    top_apps: "Top Apps", "Приложения", "流量最多的应用";
    all_apps: "All", "Все", "全部";
    no_connections_yet: "No Connections Yet", "Пока нет соединений", "暂无连接";
    nav_icons: "Sidebar Icons", "Значки в боковой панели", "侧边栏图标";
    liquid_glass: "Liquid Glass", "Жидкое стекло", "液态玻璃";
    liquid_glass_help: "Glass that bends the moving background. Turn it off on slower computers for a lighter frosted look. Plain always uses the frosted look.", "Стекло, которое преломляет движущийся фон. На слабых компьютерах его можно выключить: останется более лёгкое матовое стекло. С вариантом «Без фона» стекло всегда матовое.", "玻璃会折射流动的背景。在性能较弱的电脑上可以关闭，改用更轻量的磨砂效果。选择“纯色”时始终使用磨砂效果。";
    show_tray: "Show Tray Icon", "Показать иконку в трее", "显示托盘图标";
    tray_servers: "Show Node Info in Tray Menu", "Показать информацию об узле в меню трея", "托盘菜单显示节点信息";
    dock_icon: "Dock Icon", "Иконка в Dock", "Dock 图标";
    dock_help: "macOS shows Noctur's menu at the top of the screen only while Noctur is in the Dock. With Window: both appear with the window and go when you close it.", "macOS показывает меню Noctur вверху экрана, только пока Noctur есть в Dock. «С окном»: иконка и меню появляются вместе с окном и исчезают, когда вы его закрываете.", "只有当 Noctur 显示在 Dock 中时，macOS 才会在屏幕顶部显示它的菜单。选择“随窗口”时，图标和菜单随窗口出现，关闭窗口后消失。";
    dock_always: "Always", "Всегда", "始终";
    dock_window: "With Window", "С окном", "随窗口";
    dock_never: "Never", "Никогда", "从不";
    on_top: "Always on Top", "Поверх всех окон", "窗口置顶";
    take_dns: "Take Over DNS Settings", "Управлять настройками DNS", "接管 DNS 设置";
    take_sniffer: "Take Over Domain Sniffing Settings", "Управлять настройками определения доменов", "接管域名嗅探设置";
    work_folders: "Separate Work Directory per Profile", "Отдельный рабочий каталог для каждого профиля", "为不同订阅分别指定工作目录";
    work_folders_help: "When enabled, avoids conflicts when different profiles share the same proxy group name", "При включении избегаются конфликты, если в разных профилях совпадают имена групп прокси", "开启后可以避免不同订阅中存在相同代理组名时无法分别保存选择的节点";
    hot_reload: "Hot Reload Config on Profile Switch", "Горячая перезагрузка конфигурации при смене профиля", "切换订阅时热重载配置";
    hot_reload_help: "When enabled, switching profiles or saving them reloads the config via API without restarting the core. When disabled, the core restarts.", "Если включено, при смене или сохранении профиля конфигурация обновляется через API без перезапуска ядра. Иначе ядро перезапускается.", "启用后切换或保存订阅时通过 API 热重载配置而无需重启内核，禁用时仍使用重启方式切换";
    stop_core: "Stop Core on Disconnect", "Останавливать ядро при потере сети", "断网时停止内核";
    stop_core_help: "When enabled, app will automatically stop core when network is disconnected and restart when network is restored", "Если включено, приложение автоматически остановит ядро при потере сети и запустит его снова после восстановления", "开启后，应用会在检测到网络断开时自动停止内核，并在网络恢复后自动重启内核";
    detect_interval: "Disconnect Detect Interval", "Интервал проверки соединения", "断网检测间隔";
    detect_bypass: "Bypass Detect Interfaces", "Исключить интерфейсы из проверки", "排除检测的接口";
    seconds: "s", "с", "秒";
    check_update: "Check for Updates", "Проверить обновления", "检查更新";
    quit_app: "Quit Application", "Выйти из приложения", "退出应用";
    core_settings: "Core Settings", "Настройки ядра", "内核设置";
    open: "Open", "Открыть", "打开";
    core_version: "Mihomo Version", "Версия Mihomo", "Mihomo 版本";
    app_version: "App Version", "Версия приложения", "应用版本";
    attributions: "Open-Source Attributions", "Открытое ПО и лицензии", "开源软件声明";
    attributions_intro: "Noctur is free software under GPL-3.0. It is a rewrite in Rust of Noctur 1.5, which was based on these projects:", "Noctur — свободная программа под лицензией GPL-3.0. Это переписанная на Rust версия Noctur 1.5, которая была основана на этих проектах:", "Noctur 是依据 GPL-3.0 发布的自由软件。它是用 Rust 重写的 Noctur 1.5，后者基于以下项目：";
    attributions_based_on: "Based on", "В основе", "基于";
    attributions_full: "The full list, with the licences and the Rust libraries Noctur is built with, is in ATTRIBUTIONS.md in Noctur's source.", "Полный список с лицензиями и библиотеками Rust, из которых собран Noctur, — в файле ATTRIBUTIONS.md в исходном коде Noctur.", "完整列表（含许可证及构建 Noctur 所用的 Rust 库）见 Noctur 源代码中的 ATTRIBUTIONS.md。";
    attributions_included: "Also included", "Также входят", "另外包含";
    attr_mihomo: "The proxy core Noctur runs", "Прокси-ядро, которое запускает Noctur", "Noctur 运行的代理内核";
    attr_party: "A client for mihomo, now Clash Party by mihomo-party-org", "Клиент для mihomo, теперь Clash Party от mihomo-party-org", "mihomo 客户端，现为 mihomo-party-org 的 Clash Party";
    attr_sparkle: "Based on Mihomo Party", "Основан на Mihomo Party", "基于 Mihomo Party";
    attr_koala: "Based on Sparkle", "Основан на Sparkle", "基于 Sparkle";
    attr_iced: "The window and its controls", "Окно и элементы управления", "窗口与控件";
    attr_sysproxy: "Sets the system proxy", "Включает системный прокси", "设置系统代理";
    attr_tray: "The status icon and its menu", "Значок состояния и его меню", "状态图标及其菜单";
    attr_lucide: "Icons", "Значки", "图标";
    attr_onest: "The interface font", "Шрифт интерфейса", "界面字体";
    attr_mono: "The font for addresses and code", "Шрифт для адресов и кода", "地址与代码字体";
    attr_twemoji: "Flags in server names", "Флаги в названиях серверов", "节点名称中的旗帜图标";
    update_available: "A new version of Noctur is available: {}", "Доступна новая версия Noctur: {}", "Noctur 有新版本：{}";
    up_to_date: "Noctur is up to date", "У вас последняя версия Noctur", "Noctur 已是最新版本";
    new_version: "Noctur {} Is Available", "Доступна версия Noctur {}", "Noctur {} 已可更新";
    you_have: "You have version {}.", "Установлена версия {}.", "当前版本：{}。";
    update_check_failed: "Couldn't check for updates. Try again later.", "Не удалось проверить обновления. Попробуйте позже.", "无法检查更新，请稍后再试。";

    // The update on Home.
    whats_new: "What's New", "Что нового", "新功能";
    notes_title: "What's New in Noctur {}", "Что нового в Noctur {}", "Noctur {} 新功能";
    update_noctur: "Update Noctur", "Обновить Noctur", "更新 Noctur";
    downloading_update: "Downloading Noctur {}", "Загрузка Noctur {}", "正在下载 Noctur {}";
    confirm_update: "Confirm in the system window to install Noctur {}", "Подтвердите в системном окне, чтобы установить Noctur {}", "请在系统窗口中确认以安装 Noctur {}";
    installing_update: "Installing Noctur {}…", "Установка Noctur {}…", "正在安装 Noctur {}…";
    closing_for_update: "Noctur will close and reopen after installing {}", "Noctur закроется и откроется снова после установки {}", "Noctur 将关闭，安装 {} 后重新打开";
    restarting_update: "Installed. Restarting Noctur…", "Установлено. Перезапуск Noctur…", "已安装，正在重启 Noctur…";
    update_download_failed: "Couldn't download Noctur {}.", "Не удалось скачать Noctur {}.", "无法下载 Noctur {}。";
    update_install_failed: "Couldn't install Noctur {}.", "Не удалось установить Noctur {}.", "无法安装 Noctur {}。";
    from_github: "Download From GitHub", "Скачать с GitHub", "从 GitHub 下载";
    on_github: "Open on GitHub", "Открыть на GitHub", "在 GitHub 上打开";
    try_again: "Try Again", "Повторить", "重试";

    // Shortcuts.
    shortcut_window: "Toggle Window", "Переключить окно", "打开/关闭窗口";
    shortcut_proxy: "Toggle System Proxy", "Переключить системный прокси", "打开/关闭系统代理";
    shortcut_tun: "Toggle TUN", "Переключить TUN", "打开/关闭 TUN";
    shortcut_rule: "Switch to Rule Mode", "Переключить на режим правил", "切换规则模式";
    shortcut_global: "Switch to Global Mode", "Переключить на глобальный режим", "切换全局模式";
    shortcut_direct: "Switch to Direct Mode", "Переключить на прямой режим", "切换直连模式";
    not_set: "Not set", "Не задано", "未设置";
    press_keys: "Press keys", "Нажмите сочетание", "请按下快捷键";
    shortcut_failed: "Shortcut registration failed", "Не удалось зарегистрировать горячую клавишу", "快捷键注册失败";

    // The Core page.
    core_title: "Core", "Ядро", "内核设置";
    core_section: "Core", "Ядро", "内核";
    core_note_windows: "Downloads come from MetaCubeX on GitHub and are checked against the SHA-256 GitHub publishes.", "Ядро скачивается с GitHub MetaCubeX и проверяется по SHA-256, который публикует GitHub.", "内核从 GitHub 上的 MetaCubeX 下载，并按 GitHub 公布的 SHA-256 校验。";
    core_in_use: "Core in Use", "Используемое ядро", "当前内核";
    built_in: "Built-in", "Встроенное", "内置";
    use_built_in: "Use Built-in", "Вернуть встроенное", "使用内置内核";
    newest_core: "Newest mihomo Release", "Новейшая версия mihomo", "最新 mihomo 版本";
    github_unreachable: "Could not reach GitHub", "Не удалось связаться с GitHub", "无法连接 GitHub";
    same_as_built_in: "{}, same as built-in", "{}, совпадает со встроенным", "{}，与内置版本相同";
    download: "Download", "Скачать", "下载";
    use_core: "Use", "Использовать", "使用";
    remove: "Remove", "Удалить", "删除";
    core_note: "Downloads come from MetaCubeX on GitHub and are checked against the SHA-256 GitHub publishes. Your password is asked once per core, to let it run TUN.", "Ядро скачивается с GitHub MetaCubeX и проверяется по SHA-256, который публикует GitHub. Пароль запрашивается один раз для каждого ядра, чтобы оно могло запускать TUN.", "内核从 GitHub 上的 MetaCubeX 下载，并按 GitHub 公布的 SHA-256 校验。每个内核需要输入一次密码，以便运行 TUN。";
    core_in_use_now: "mihomo {} is now in use", "Теперь используется mihomo {}", "已切换到 mihomo {}";
    core_kind: "Core Version", "Версия ядра", "内核版本";
    built_in_stable: "Built-in Stable", "Встроенное стабильное", "内置稳定版";
    system_core: "Use System Core", "Использовать системное ядро", "使用系统内核";
    system_core_path: "System Core Path Selection", "Путь к системному ядру", "系统内核路径选择";
    core_not_found: "No mihomo or clash core found in the system, please install and try again", "В системе не найдено ядро mihomo или clash. Установите его и попробуйте снова", "未在系统中找到 mihomo 或 clash 内核，请安装后重试";
    rights: "Authorization Status", "Статус авторизации", "授权状态";
    rights_checking: "Checking", "Проверка", "检查中";
    rights_of_system_core: "Only for Noctur’s own cores", "Только для ядер Noctur", "仅限 Noctur 管理的内核";
    rights_given: "Authorized", "Авторизовано", "已授权";
    rights_missing: "Unauthorized", "Не авторизовано", "未授权";
    other_cores: "Other Cores", "Другие ядра", "其他内核";
    grant_rights: "Authorize Core", "Авторизовать ядро", "授权内核";
    revoke_rights: "Revoke Authorization", "Отозвать авторизацию", "撤销授权";
    log_days: "Log Retention Days", "Дни хранения логов", "日志保留天数";
    log_level: "Log Level", "Уровень логирования", "日志等级";
    level_silent: "Silent", "Тихий режим", "静默";
    level_error: "Error", "Ошибка", "错误";
    level_warning: "Warning", "Предупреждение", "警告";
    level_info: "Info", "Информация", "信息";
    level_debug: "Debug", "Отладка", "调试";
    ports_section: "Port Settings", "Настройки портов", "端口设置";
    mixed_port: "Mixed Port", "Смешанный порт", "混合端口";
    socks_port: "SOCKS Port", "SOCKS-порт", "SOCKS 端口";
    http_port: "HTTP Port", "HTTP-порт", "HTTP 端口";
    redir_port: "Redir Port", "Redir-порт", "Redir 端口";
    from_profile: "from subscription", "из подписки", "来自订阅";
    profile_port: "Use the Subscription Port ({})", "Вернуть порт из подписки ({})", "使用订阅中的端口（{}）";
    confirm: "Confirm", "Подтвердить", "确认";
    allow_lan: "Allow LAN Connection", "Разрешить подключения из локальной сети", "允许局域网连接";
    lan_allowed: "Allowed IP Ranges", "Разрешённые диапазоны IP", "允许连接的 IP 段";
    lan_denied: "Denied IP Ranges", "Запрещённые диапазоны IP", "禁止连接的 IP 段";
    authentication: "Authentication", "Аутентификация", "用户验证";
    skip_authentication: "IP Ranges Allowed to Skip Authentication", "IP-диапазоны без аутентификации", "允许跳过验证的 IP 段";
    env_section: "Environment Variables", "Переменные окружения", "环境变量";
    no_system_ca: "Disable System CA", "Отключить системный CA", "禁用系统 CA";
    no_built_in_ca: "Disable Built-in CA", "Отключить встроенный CA", "禁用内置 CA";
    no_loopback_check: "Disable Loopback Detection", "Отключить обнаружение петли", "禁用回环检测";
    trusted_paths: "Trusted Path", "Доверенный путь", "可信路径";
    core_advanced: "Advanced Settings", "Расширенные настройки", "高级设置";
    find_process: "Find Process", "Поиск процесса", "查找进程";
    find_auto: "Auto", "Авто", "自动";
    find_off: "Off", "Выкл.", "关闭";
    find_always: "On", "Вкл.", "开启";
    store_selected: "Store Selected Node", "Сохранять выбранный узел", "存储已选节点";
    store_fake_ip: "Store Fake IP", "Сохранять Fake IP", "存储 FakeIP";
    unified_delay: "Use RTT Delay Test", "Использовать RTT-тест задержки", "使用 RTT 延迟测试";
    unified_delay_help: "When enabled, unified delay tests are used to measure node latency, reducing the impact of handshake time differences", "При включении для измерения задержки узлов используется единый RTT-тест, что снижает влияние времени рукопожатия", "开启后会使用统一延迟测试来获取节点延迟，以消除不同节点握手时间的影响";
    tcp_concurrent: "TCP Concurrency", "TCP-параллелизм", "TCP 并发";
    tcp_concurrent_help: "Perform TCP concurrent connections for multiple IPs resolved by DNS, using the one with the shortest handshake time", "Выполнять параллельные TCP-подключения к нескольким IP-адресам, полученным через DNS, и использовать соединение с самым быстрым рукопожатием", "对 DNS 解析出的多个 IP 地址进行 TCP 并发连接，使用握手时间最短的连接";
    no_keep_alive: "Disable TCP Keep Alive", "Отключить TCP Keep-Alive", "禁用 TCP Keep Alive";
    keep_alive_interval: "TCP Keep Alive Interval", "Интервал TCP Keep-Alive", "TCP Keep Alive 间隔";
    keep_alive_idle: "TCP Keep Alive Idle", "Простой TCP Keep-Alive", "TCP Keep Alive 空闲时间";
    fingerprint: "uTLS Fingerprint", "Отпечаток uTLS", "uTLS 指纹";
    fingerprint_off: "Disabled", "Отключено", "禁用";
    fingerprint_random: "Random", "Случайно", "随机";
    outbound_interface: "Outbound Interface", "Исходящий интерфейс", "指定出站接口";

    // Connections.
    processes: "Processes:", "Процессов:", "进程：";
    back: "Back", "Назад", "返回";
    conn_active: "Active", "Активные", "活动中";
    conn_closed: "Closed", "Закрытые", "已关闭";
    filter: "Filter", "Фильтр", "筛选";
    by_download: "Download", "Скачано", "下载量";
    by_upload: "Upload", "Отдано", "上传量";
    by_download_speed: "Download Speed", "Скорость скачивания", "下载速度";
    by_upload_speed: "Upload Speed", "Скорость отдачи", "上传速度";
    by_time: "Time", "Время", "时间";
    by_process: "Process Name", "Имя процесса", "进程名";
    table_columns: "Columns", "Колонки", "列";
    to_table: "Switch to Table View", "Переключить на табличный вид", "切换到表格视图";
    to_list: "Switch to List View", "Переключить на список", "切换到列表视图";
    pause: "Pause", "Пауза", "暂停";
    reverse_order: "Reverse Order", "Обратный порядок", "反转顺序";
    new_secret: "New Secret", "Новый ключ", "生成新密钥";
    view_file: "View File", "Показать файл", "查看文件";
    resume: "Resume", "Продолжить", "恢复";
    close_all: "Close All Connections", "Закрыть все подключения", "关闭全部连接";
    clear_closed: "Clear Closed Connections", "Очистить закрытые подключения", "清空已关闭连接";
    connection_settings: "Connection Settings", "Настройки подключения", "连接设置";
    unknown_process: "Unknown", "Неизвестный", "未知";
    list_mode: "Connections Display Mode", "Режим отображения соединений", "连接显示模式";
    classic_view: "Classic View", "Классический вид", "经典视图";
    process_view: "By Process", "По процессам", "按进程";
    show_app_icon: "Show App Icon", "Показывать значок приложения", "显示应用图标";
    show_app_name: "Show App Name", "Показывать имя приложения", "显示应用名称";
    refresh_interval: "Refresh Interval", "Интервал обновления", "刷新间隔";
    refresh_default: "Default: 500", "По умолчанию: 500", "默认 500";
    ms: "ms", "мс", "ms";
    empty_active: "No Active Connections", "Нет активных подключений", "暂无活动连接";
    empty_active_text: "Nothing is going through the proxy right now. New connections will show up here as soon as an app starts sending traffic.", "Сейчас через прокси ничего не идёт. Новые подключения появятся здесь, как только приложение начнёт передавать трафик.", "当前没有流量经过代理。应用开始联网后，新连接会显示在这里。";
    empty_closed: "No Closed Connections", "Нет закрытых подключений", "暂无已关闭连接";
    empty_closed_text: "Connections that finish or get closed will be kept here.", "Здесь будут храниться завершённые и закрытые подключения.", "已结束或被关闭的连接会保留在这里。";
    empty_processes: "No Connections Yet", "Подключений пока нет", "暂无连接";
    empty_processes_text: "Apps that go through the proxy will appear here grouped by process.", "Приложения, которые ходят через прокси, появятся здесь с группировкой по процессам.", "经过代理的应用会按进程分组显示在这里。";
    empty_filter: "Nothing Matches the Filter", "Ничего не найдено", "没有匹配的结果";
    empty_filter_text: "Try a different query or clear the filter to see everything again.", "Измените запрос или сбросьте фильтр, чтобы увидеть всё снова.", "换个关键词，或清除筛选条件查看全部内容。";
    clear_filter: "Clear Filter", "Сбросить фильтр", "清除筛选";
    show_closed: "Show Closed", "Показать закрытые", "查看已关闭";
    // A connection's details and the table's columns.
    detail_active: "Active", "Активно", "活动中";
    detail_closed: "Closed", "Закрыто", "已关闭";
    section_traffic: "Traffic", "Трафик", "流量";
    section_routing: "Routing", "Маршрутизация", "路由";
    section_network: "Network", "Сеть", "网络";
    section_process: "Process", "Процесс", "进程";
    section_inbound: "Inbound", "Входящее", "入站";
    section_other: "Other", "Прочее", "其他";
    download_speed: "Download Speed", "Скорость скачивания", "下载速度";
    upload_speed: "Upload Speed", "Скорость отдачи", "上传速度";
    download_amount: "Download Amount", "Скачано", "下载量";
    upload_amount: "Upload Amount", "Отдано", "上传量";
    no_rule: "No Rule Matched", "Совпадений по правилам нет", "未命中任何规则";
    proxy_chain: "Proxy Chain", "Цепочка прокси", "代理链";
    connection_type: "Connection Type", "Тип подключения", "连接类型";
    host: "Host", "Хост", "主机";
    sniff_host: "Sniffed Host", "Обнаруженный хост", "嗅探主机";
    destination_ip: "Destination IP", "IP назначения", "目标 IP";
    destination_geoip: "Destination GeoIP", "GeoIP назначения", "目标 GeoIP";
    destination_asn: "Destination ASN", "ASN назначения", "目标 ASN";
    source_ip: "Source IP", "IP источника", "来源 IP";
    source_geoip: "Source GeoIP", "GeoIP источника", "来源 GeoIP";
    source_asn: "Source ASN", "ASN источника", "来源 ASN";
    source_port: "Source Port", "Порт источника", "来源端口";
    destination_port: "Destination Port", "Порт назначения", "目标端口";
    remote_destination: "Remote Destination", "Удалённое назначение", "远程目标";
    process_name: "Process Name", "Имя процесса", "进程名";
    process_path: "Process Path", "Путь к процессу", "进程路径";
    inbound_ip: "Inbound IP", "Входящий IP", "入站 IP";
    inbound_port: "Inbound Port", "Входящий порт", "入站端口";
    inbound_name: "Inbound Name", "Имя входящего подключения", "入站名称";
    inbound_user: "Inbound User", "Пользователь входящего подключения", "入站用户";
    dns_mode: "DNS Mode", "Режим DNS", "DNS 模式";
    special_proxy: "Special Proxy", "Особый прокси", "特殊代理";
    special_rule: "Special Rule", "Особое правило", "特殊规则";
    column_status: "Status", "Статус", "状态";
    column_established: "Establish Time", "Время установления", "连接建立时间";
    column_type: "Connection Type", "Тип подключения", "连接类型";
    column_host: "Host", "Хост", "主机";
    column_sniff_host: "Sniff Host", "Обнаруженный хост", "嗅探主机";
    column_process: "Process Name", "Имя процесса", "进程名";
    column_process_path: "Process Path", "Путь процесса", "进程路径";
    column_rule: "Rule", "Правило", "规则";
    column_chain: "Proxy Chain", "Цепочка прокси", "代理链";
    column_source_ip: "Source IP", "IP источника", "来源 IP";
    column_source_port: "Source Port", "Порт источника", "来源端口";
    column_destination_port: "Destination Port", "Порт назначения", "目标端口";
    column_inbound_ip: "Inbound IP", "Входящий IP", "入站 IP";
    column_inbound_port: "Inbound Port", "Входящий порт", "入站端口";
    column_down_speed: "Down Speed", "Скорость скачивания", "下载速度";
    column_up_speed: "Up Speed", "Скорость отдачи", "上传速度";
    column_download: "Download", "Скачано", "下载量";
    column_upload: "Upload", "Отдано", "上传量";
    column_dscp: "DSCP", "DSCP", "DSCP";
    column_remote: "Remote Destination", "Удалённое назначение", "远程目标";
    column_dns_mode: "DNS Mode", "Режим DNS", "DNS 模式";
    status_active: "Active", "Активно", "活动中";
    status_closed: "Closed", "Закрыто", "已关闭";
    // Rules and Resources.
    rules_title: "Rules", "Правила", "分流规则";
    everything_else: "Everything else", "Всё остальное", "其余所有流量";
    resources_title: "External Resources", "Внешние ресурсы", "外部资源";
    geoip_database: "GeoIP Database", "База данных GeoIP", "GeoIP 数据库";
    geosite_database: "GeoSite Database", "База данных GeoSite", "GeoSite 数据库";
    mmdb_database: "MMDB Database", "База данных MMDB", "MMDB 数据库";
    asn_database: "ASN Database", "База данных ASN", "ASN 数据库";
    geo_mode: "GeoIP Data Mode", "Режим данных GeoIP", "GeoIP 数据模式";
    geo_auto_update: "Auto Update Geo Database", "Автоматическое обновление Geo-баз данных", "自动更新 Geo 数据库";
    geo_interval: "Update Interval (Hours)", "Интервал обновления (часы)", "更新间隔（小时）";
    geo_updated: "Geo Database Updated Successfully", "Geo-базы успешно обновлены", "Geo 数据库更新成功";
    proxy_provider: "Proxy Provider", "Провайдер прокси", "代理集合";
    rule_provider: "Rule Provider", "Провайдер правил", "规则集合";
    view: "View", "Просмотр", "查看";
    update_all_providers: "Update All", "Обновить все", "更新全部";
    provider_failed: "{} update failed", "Не удалось обновить {}", "{} 更新失败";
    long_term: "Long-term Valid", "Действует бессрочно", "长期有效";
    loading: "Loading...", "Загрузка...", "加载中…";
    file_unreadable: "Could not read this file", "Не удалось прочитать файл", "无法读取此文件";
    // System Proxy, TUN, DNS and Sniffer.
    edit_list: "Edit", "Редактировать", "编辑";
    proxy_host: "Proxy Host", "Хост прокси", "代理主机";
    proxy_host_hint: "Default 127.0.0.1, do not modify unless necessary", "По умолчанию: 127.0.0.1. Не меняйте без необходимости", "默认 127.0.0.1，若无特殊需求请勿修改";
    proxy_mode: "Proxy Mode", "Режим прокси", "代理模式";
    manual: "Manual", "Вручную", "手动";
    pac: "PAC", "PAC", "PAC";
    edit_pac: "Edit PAC Script", "Редактировать PAC-скрипт", "编辑 PAC 脚本";
    pac_script: "PAC Script", "PAC-скрипт", "PAC 脚本";
    default_bypass: "Default Proxy Bypass", "Стандартные исключения", "默认代理绕过";
    add: "Add", "Добавить", "添加";
    bypass_list: "Proxy Bypass List", "Список исключений прокси", "代理绕过列表";
    example_bypass: "e.g.: *.example.com", "напр.: *.example.com", "例：*.baidu.com";
    uwp_tool: "UWP Tool", "Инструмент UWP", "UWP 工具";
    open_uwp_tool: "Open UWP Tool", "Открыть инструмент UWP", "打开 UWP 工具";
    take_tun: "Take Over TUN Settings", "Управлять настройками TUN", "接管 TUN 设置";
    reset_firewall: "Reset Firewall", "Сбросить брандмауэр", "重设防火墙";
    firewall_reset: "Firewall reset successfully", "Брандмауэр успешно сброшен", "防火墙重设成功";
    tun_sets_dns: "Auto Set System DNS", "Автоустановка системного DNS", "自动设置系统 DNS";
    tun_stack: "TUN Stack", "Стек TUN", "TUN 堆栈";
    tun_device: "TUN Interface Name", "Имя интерфейса TUN", "TUN 网卡名称";
    strict_route: "Strict Route", "Строгая маршрутизация", "严格路由";
    auto_route: "Auto Set Route Rules", "Автонастройка маршрутов", "自动设置路由规则";
    auto_exit: "Auto Select Traffic Exit", "Автовыбор исходящего интерфейса", "自动选择流量出口";
    icmp: "ICMP Forwarding", "Пересылка ICMP", "ICMP 转发";
    dns_hijack: "DNS Hijack, separate multiple values with commas", "Перехват DNS (несколько значений через запятую)", "DNS 劫持，用逗号分隔多个值";
    exclude_networks: "Exclude Custom Networks", "Исключить пользовательские сети", "排除自定义网段";
    example_network: "e.g.: 172.20.0.0/16", "напр.: 172.20.0.0/16", "例：172.20.0.0/16";
    dns_title: "DNS", "DNS", "DNS 设置";
    domain_mapping: "Domain Mapping Mode", "Режим сопоставления доменов", "域名映射模式";
    fake_ip: "Fake IP", "Fake IP", "虚假 IP";
    real_ip: "Real IP", "Реальный IP", "真实 IP";
    mapping_off: "Off", "Выкл.", "关闭";
    fake_range4: "Fake IP Range (IPv4)", "Диапазон Fake IP (IPv4)", "虚假 IP 范围 (IPv4)";
    fake_range6: "Fake IP Range (IPv6)", "Диапазон Fake IP (IPv6)", "虚假 IP 范围 (IPv6)";
    fake_filter: "Fake IP Filter", "Фильтр Fake IP", "虚假 IP 过滤器";
    base_server: "Base Server", "Базовый сервер", "基础服务器";
    default_resolver: "Default Resolver", "Резолвер по умолчанию", "默认解析服务器";
    example: "e.g.", "напр.", "例";
    example_lan: "e.g.: +.lan", "напр.: +.lan", "例：+.lan";
    example_dns: "e.g.: 1.1.1.1", "напр.: 1.1.1.1", "例：223.5.5.5";
    example_tls: "e.g.: tls://1.1.1.1", "напр.: tls://1.1.1.1", "例：tls://dns.alidns.com";
    more_settings: "More Settings", "Дополнительные настройки", "更多设置";
    respect_rules: "Connection Respect Rules", "Применять правила маршрутизации к соединениям", "连接遵守规则";
    direct_resolver: "Direct Resolver", "Прямой резолвер", "直连解析服务器";
    proxy_resolver: "Proxy Node Resolver", "Резолвер узла прокси", "代理节点解析服务器";
    resolution_policy: "Domain Resolution Policy", "Политика разрешения доменов", "域名解析策略";
    domain: "Domain", "Домен", "域名";
    servers_commas: "DNS server, separate with commas", "DNS-сервер, разделите запятыми", "DNS 服务器，用逗号分隔";
    system_hosts: "Use System Hosts", "Использовать системный hosts", "使用系统 Hosts";
    custom_hosts: "Custom Hosts", "Пользовательский hosts", "自定义 Hosts";
    hosts_commas: "Domain or IP, separate multiple values with commas", "Домен или IP, разделите несколько значений запятыми", "域名或 IP，用逗号分隔多个值";
    sniffer_title: "Domain Sniffing", "Определение доменов", "域名嗅探设置";
    override_destination: "Override Connection Address", "Подменять адрес подключения", "覆盖连接地址";
    sniff_mapping: "Sniff Real IP Mapping", "Определять привязанные IP", "对真实 IP 映射嗅探";
    sniff_pure_ip: "Sniff Unmapped IP Addresses", "Определять непривязанные IP", "对未映射 IP 地址嗅探";
    http_ports: "HTTP Port Sniffing", "Определение HTTP-портов", "HTTP 端口嗅探";
    tls_ports: "TLS Port Sniffing", "Определение TLS-портов", "TLS 端口嗅探";
    quic_ports: "QUIC Port Sniffing", "Определение QUIC-портов", "QUIC 端口嗅探";
    ports_hint: "Port number, separate multiple values with commas", "Номер порта, несколько через запятую", "端口号，用逗号分隔多个值";
    skip_domains: "Skip Domain Sniffing", "Исключения по доменам", "跳过域名嗅探";
    force_domains: "Force Domain Sniffing", "Принудительное определение доменов", "强制域名嗅探";
    skip_destinations: "Skip Destination Address Sniffing", "Исключения по адресу назначения", "跳过目标地址嗅探";
    skip_sources: "Skip Source Address Sniffing", "Исключения по адресу источника", "跳过来源地址嗅探";
    example_push: "e.g.: +.push.apple.com", "напр.: +.push.apple.com", "例：+.push.apple.com";
    example_domain: "e.g.: example.com", "напр.: example.com", "例：v2ex.com";
    example_cidr: "e.g.: 192.168.1.1/24", "напр.: 192.168.1.1/24", "例：192.168.1.1/24";
    // The editors.
    edit_file: "Edit File", "Редактировать файл", "编辑文件";
    edit_rules: "Edit Rules", "Редактировать правила", "编辑规则";
    edit_subscription: "Edit Subscription", "Редактировать подписку", "编辑订阅";
    show_changes: "Show Changes", "Показать изменения", "显示修改";
    discard_title: "Discard changes?", "Отбросить изменения?", "放弃修改？";
    unsaved_changes: "You have unsaved changes. Are you sure you want to discard them?", "Есть несохранённые изменения. Отбросить их?", "你有未保存的修改，确定要放弃吗？";
    discard_changes: "Discard Changes", "Отбросить", "放弃修改";
    keep_editing: "Keep Editing", "Продолжить", "继续编辑";
    edit_bypass: "Edit Bypass List (YAML)", "Редактировать список исключений (YAML)", "编辑绕过列表（YAML）";
    yaml_format_error: "YAML format error", "Ошибка формата YAML", "YAML 格式错误";
    line_number: "Line {}", "Строка {}", "第 {} 行";
    save_anyway: "Save Anyway", "Всё равно сохранить", "仍然保存";
    rules_editor_title: "Edit Rules", "Редактирование правил", "编辑规则";
    rule_type: "Rule Type", "Тип правила", "规则类型";
    rule_payload: "Rule Payload", "Параметр правила", "规则内容";
    payload_placeholder: "Enter payload", "Введите параметр правила", "输入规则内容";
    rule_proxy: "Proxy", "Прокси", "代理";
    proxy_placeholder: "Select or enter proxy", "Выберите или введите прокси", "选择或输入代理";
    add_rule_start: "Add Rule to Beginning", "Добавить в начало", "添加规则到开头";
    add_rule_end: "Add Rule to End", "Добавить в конец", "添加规则到末尾";
    instructions: "Instructions", "Инструкция", "说明";
    instructions_1: "1. Select a rule type from the dropdown", "1. Выберите тип правила в выпадающем списке", "1. 从下拉菜单中选择规则类型";
    instructions_2: "2. Enter the payload", "2. Введите параметр правила", "2. 输入规则内容";
    instructions_3: "3. Select a proxy and click Add Rule", "3. Выберите прокси и нажмите «Добавить правило»", "3. 选择代理并点击添加规则";
    current_rules: "Current Rules", "Текущие правила", "当前规则";
    no_rules: "No Rules", "Нет правил", "没有规则";
    rules_hint: "The rules of the profile in use show here while the core runs.", "Здесь видны правила текущего профиля, пока работает ядро.", "内核运行时，这里显示当前配置的规则。";
    no_groups: "No Proxy Groups", "Нет групп прокси", "没有代理组";
    groups_hint: "The proxy groups of the profile in use show here while the core runs.", "Здесь видны группы прокси текущего профиля, пока работает ядро.", "内核运行时，这里显示当前配置的代理组。";
    no_matching_rules: "No Matching Rules", "Нет совпадающих правил", "没有匹配的规则";
    rules_load_error: "Failed to load rules", "Не удалось загрузить правила", "规则加载失败";
    rules_load_hint: "Saving is disabled so your existing rules are not overwritten. Use the YAML editor to fix the file manually.", "Сохранение отключено, чтобы не затереть уже добавленные правила. Откройте YAML-редактор, чтобы изменить файл вручную.", "已禁用保存，以免覆盖已添加的规则。可使用 YAML 编辑器手动修改文件。";
    no_resolve: "Skip DNS Resolution (no-resolve)", "Не выполнять DNS-резолвинг (no-resolve)", "跳过 DNS 解析（no-resolve）";
    match_src: "Match Source IP (src)", "Сопоставлять с исходным IP (src)", "匹配来源 IP（src）";
    delete_rule: "Delete Rule", "Удалить правило", "删除规则";
    restore_rule: "Restore Rule", "Восстановить правило", "恢复规则";
    invalid_payload: "Invalid payload", "Неверное значение", "无效的规则内容";
    expected_format: "Expected format", "Ожидаемый формат", "期望格式";
    yaml_mode: "YAML Editor", "YAML-редактор", "YAML 编辑器";
    visual_mode: "Visual Editor", "Визуальный редактор", "可视化编辑器";
    invalid_yaml: "Invalid YAML", "Некорректный YAML", "无效的 YAML";
    undo: "Undo", "Отменить", "撤销";
    redo: "Redo", "Повторить", "重做";
    // The editors' check of a file against mihomo's schema, in the words of 1.5's editor.
    schema_type: "Incorrect type. Expected \"{}\".", "Неверный тип. Ожидается «{}».", "类型不正确。应为“{}”。";
    schema_enum: "Value is not accepted. Valid values: {}.", "Значение не допускается. Допустимые значения: {}.", "值不被接受。有效值：{}。";
    schema_const: "Value must be {}.", "Значение должно быть {}.", "值必须为 {}。";
    schema_pattern: "String does not match the pattern of \"{}\".", "Строка не соответствует шаблону «{}».", "字符串不匹配模式“{}”。";
    schema_required: "Missing property \"{}\".", "Нет свойства «{}».", "缺少属性“{}”。";
    schema_extra: "Property {} is not allowed.", "Свойство {} не допускается.", "不允许属性 {}。";
    schema_minimum: "Value is below the minimum of {}.", "Значение меньше минимума {}.", "值低于最小值 {}。";
    schema_maximum: "Value is above the maximum of {}.", "Значение больше максимума {}.", "值超过最大值 {}。";
    schema_not: "Matches a schema that is not allowed.", "Соответствует недопустимой схеме.", "匹配了不允许的 Schema。";
    schema_depends: "Object is missing property {} required by property {}.", "Нет свойства {}, которого требует свойство {}.", "缺少属性 {}，它是属性 {} 所必需的。";
    // Logs.
    logs_title: "Logs", "Журнал", "实时日志";
    auto_scroll: "Auto-scroll", "Автопрокрутка", "自动滚动";
    clear_logs: "Clear Logs", "Очистить логи", "清空日志";
    no_logs: "No Logs Yet", "Логов пока нет", "暂无日志";
    logs_hint: "Messages from the core show here while it runs.", "Здесь появятся сообщения ядра, пока оно работает.", "内核运行时，这里显示内核输出的消息。";

    // The controller.
    controller_section: "Controller Settings", "Настройки контроллера", "控制器设置";
    listen_address: "Listen Address", "Адрес прослушивания", "监听地址";
    access_secret: "Access Secret", "Секретный ключ доступа", "访问密钥";
    enable_panel: "Enable Controller Panel", "Включить панель контроллера", "启用控制器面板";
    panel: "Controller Panel", "Панель контроллера", "控制器面板";
    update_panel: "Update Panel", "Обновить панель", "更新面板";
    open_in_browser: "Open in Browser", "Открыть в браузере", "在浏览器中打开";
    allow_private_network: "Allow Private Network Access", "Разрешить доступ из частной сети", "允许私有网络访问";
    allowed_origins: "Allowed Origins", "Разрешённые источники", "允许的来源";
    panel_updated: "Panel Updated Successfully", "Панель успешно обновлена", "面板更新成功";
    format_error: "Format Error", "Ошибка формата", "格式错误";

    // The tiles.
    your_ip: "Your IP", "Ваш IP", "你的 IP";
    proxy_ip: "Proxy IP", "IP прокси", "代理 IP";
    traffic: "Traffic", "Трафик", "流量";
    this_session: "{} this session", "{} за сеанс", "本次会话 {}";
    copied: "Copied", "Скопировано", "已复制";
    checking: "Checking…", "Проверка…", "正在检查…";
    could_not_check: "Couldn’t check", "Не удалось проверить", "无法检查";
    check_again: "Check again with the button above", "Проверьте снова кнопкой выше", "点击上方按钮重新检查";
    while_connected: "Shown while connected", "Показывается при подключении", "连接后显示";
    not_in_global: "Not available in Global mode", "Недоступно в глобальном режиме", "全局模式下不可用";
    ask_title: "Show your IP addresses?", "Показывать ваши IP-адреса?", "显示你的 IP 地址？";
    ask_text: "Noctur asks ipwho.is, ipify.org, ipinfo.io and ip.sb which addresses websites see, without the proxy and through it.", "Noctur спросит у ipwho.is, ipify.org, ipinfo.io и ip.sb, какие адреса видят сайты без прокси и через него.", "Noctur 会向 ipwho.is、ipify.org、ipinfo.io 和 ip.sb 查询网站在不经代理和经过代理时看到的地址。";
    ask_yes: "Show Addresses", "Показывать", "显示地址";
    ask_no: "Not Now", "Не сейчас", "暂不";

    // The menus.
    show_window: "Show Window", "Показать окно", "显示窗口";
    retest: "Retest", "Повторить тест", "重新测试";
    outbound_mode: "Outbound Mode ({})", "Режим маршрутизации ({})", "出站模式（{}）";
    rule_mode: "Rule Mode", "Режим правил", "规则模式";
    global_mode: "Global Mode", "Глобальный режим", "全局模式";
    connection_by: "Connection ({})", "Подключение ({})", "连接方式（{}）";
    // The menu bar's items on macOS, with the value in use as the second line.
    outbound_mode_item: "Outbound Mode", "Режим маршрутизации", "出站模式";
    connection_item: "Connection", "Подключение", "连接方式";
    system_proxy: "System Proxy", "Системный прокси", "系统代理";
    restart_app: "Restart App", "Перезапустить приложение", "重启应用";
    quit_noctur: "Quit Noctur", "Выйти из Noctur", "退出 Noctur";
    about_noctur: "About Noctur", "О программе Noctur", "关于 Noctur";
    check_updates_item: "Check for Updates…", "Проверить обновления…", "检查更新…";
    about_client: "mihomo client", "Клиент mihomo", "mihomo 客户端";
    about_version: "Version", "Версия", "版本";
    about_build: "Build", "Сборка", "构建";
    about_core: "Core", "Ядро", "内核";
    about_free: "Free software under GPL-3.0", "Свободная программа под лицензией GPL-3.0", "基于 GPL-3.0 许可的自由软件";
    about_licences: "Licences", "Лицензии", "许可证";
    settings_item: "Settings…", "Настройки…", "设置…";
    hide_noctur: "Hide Noctur", "Скрыть Noctur", "隐藏 Noctur";
    hide_others: "Hide Others", "Скрыть остальные", "隐藏其他";
    show_all: "Show All", "Показать все", "显示全部";
    edit: "Edit", "Правка", "编辑";
    cut: "Cut", "Вырезать", "剪切";
    copy: "Copy", "Копировать", "复制";
    paste: "Paste", "Вставить", "粘贴";
    select_all: "Select All", "Выбрать все", "全选";
    window: "Window", "Окно", "窗口";
    minimize: "Minimize", "Свернуть", "最小化";
    close: "Close", "Закрыть", "关闭";
    to_front: "Bring All to Front", "Вывести все окна на передний план", "前置所有窗口";
    help: "Help", "Помощь", "帮助";
    learn_more: "Learn More", "Узнать больше", "了解更多";
    report_issue: "Report Issue", "Сообщить о проблеме", "报告问题";
    show_logs: "Show Logs in Finder", "Показать журналы в Finder", "在访达中显示日志";
    show_data: "Show App Data in Finder", "Показать данные приложения в Finder", "在访达中显示应用数据";

    // Questions.
    quit_question: "Are you sure you want to quit Noctur?", "Вы уверены, что хотите выйти из Noctur?", "确定要退出 Noctur 吗？";
    quit_warning: "Proxy functionality will stop working after quitting", "После выхода прокси перестанет работать", "退出后代理功能将停止工作";
    quit_hint: "Double press or hold ⌘Q to quit directly", "Нажмите ⌘Q дважды или удерживайте для быстрого выхода", "快按两次或长按 ⌘Q 可直接退出";
    cancel: "Cancel", "Отмена", "取消";
    import_question: "Import this subscription?", "Импортировать эту подписку?", "要导入此订阅吗？";
    import_name: "Name: {}", "Имя: {}", "名称：{}";
    import_server: "Server: {}", "Сервер: {}", "服务器：{}";
    import_http: "The address is not encrypted (plain http): anyone on the network path can read and change the subscription", "Адрес без шифрования (http): любой на пути по сети может прочитать и подменить подписку", "此地址未加密（http）：网络路径上的任何人都能读取并篡改订阅";
    import_warning: "Please ensure that the subscription config source is trusted, malicious configs may affect your network security", "Убедитесь, что источник конфигурации подписки надёжен: вредоносные конфигурации могут повлиять на безопасность вашей сети", "请确保订阅配置来源可信，恶意配置可能影响你的网络安全";
    import: "Import", "Импорт", "导入";
    imported: "Profile imported successfully", "Подписка успешно импортирована", "订阅导入成功";

    // Errors.
    core_failed: "The Core Did Not Start", "Ядро не запустилось", "内核未能启动";
    core_pipe_taken: "Another program, or a core that is still running, has taken the name Noctur uses to talk to its core. Restart the computer and open Noctur again.", "Имя, по которому Noctur связывается со своим ядром, заняла другая программа или ещё работающее ядро. Перезагрузите компьютер и снова откройте Noctur.", "Noctur 与内核通信所用的名称已被其他程序或仍在运行的内核占用。请重启电脑，然后重新打开 Noctur。";
    core_crashed: "The Core Stopped", "Ядро остановилось", "内核已停止";
    core_not_found_windows: "No mihomo or clash core found that only administrators can change. Put it in C:\\Program Files\\mihomo and try again.", "Не найдено ядро mihomo или clash, которое могут изменить только администраторы. Поместите его в C:\\Program Files\\mihomo и попробуйте снова.", "未找到只有管理员才能修改的 mihomo 或 clash 内核。请将其放入 C:\\Program Files\\mihomo，然后重试。";
    system_core_unsafe: "System Core Not Used", "Системное ядро не используется", "未使用系统内核";
    system_core_unsafe_text: "Noctur runs the core as administrator, and any program can change this file. The built-in core is used instead. To use this one, move it to C:\\Program Files\\mihomo and choose Use System Core again.", "Noctur запускает ядро с правами администратора, а этот файл может изменить любая программа. Вместо него работает встроенное ядро. Чтобы использовать это, переместите его в C:\\Program Files\\mihomo и снова выберите «Использовать системное ядро».", "Noctur 以管理员身份运行内核，而任何程序都可以修改此文件，因此改用内置内核。若要使用它，请将其移到 C:\\Program Files\\mihomo，然后重新选择“使用系统内核”。";
    core_missing: "Core Not Found", "Ядро не найдено", "找不到内核";
    core_missing_text: "The core file is missing. Most likely your antivirus removed or blocked it: add the Noctur folder to its exclusions, then reinstall Noctur.", "Файл ядра пропал. Скорее всего, его удалил или заблокировал антивирус: добавьте папку Noctur в исключения антивируса и переустановите Noctur.", "内核文件不见了，多半是被杀毒软件删除或拦截了。请把 Noctur 的文件夹加入杀毒软件的排除列表，然后重新安装 Noctur。";
    core_missing_linux: "The core file is missing. Reinstall Noctur.", "Файл ядра пропал. Переустановите Noctur.", "内核文件不见了。请重新安装 Noctur。";
    profile_rejected: "The Core Refused the Profile", "Ядро не приняло профиль", "内核拒绝了该配置";
    check_timed_out: "The core did not finish checking the profile in time.", "Ядро не успело проверить профиль.", "内核未能及时完成配置检查。";
    profile_unreadable: "The Profile Cannot Be Read", "Профиль не читается", "无法读取配置";
    tun_off: "TUN Did Not Start", "TUN не запустился", "TUN 未能启动";
    tun_off_text: "The core could not start TUN, so Noctur turned it off. Quit any other VPN app, then connect again.", "Ядро не смогло запустить TUN, поэтому Noctur его выключил. Закройте другие VPN-приложения и подключитесь снова.", "内核无法启动 TUN，Noctur 已将其关闭。如果正在运行其他 VPN 应用，请先退出，然后重新连接。";
    tun_not_permitted: "The core has no permission to create a TUN yet. Allow it on the Core page.", "У ядра пока нет разрешения создать TUN. Разрешите это на странице «Ядро».", "内核尚无创建 TUN 的权限。请在“内核设置”页面授权。";
    older_runs: "Another Noctur Is Running", "Запущен другой Noctur", "另一个 Noctur 正在运行";
    older_runs_text: "Noctur 1.5 uses the same settings. Quit it, then open Noctur again.", "Noctur 1.5 использует те же настройки. Закройте его и откройте Noctur снова.", "Noctur 1.5 使用相同的设置。请先退出 Noctur 1.5，再重新打开 Noctur。";
    no_port: "System Proxy Needs a Port", "Системному прокси нужен порт", "系统代理需要端口";
    no_port_text: "The mixed port is 0. Set one in Settings.", "Смешанный порт равен 0. Укажите его в настройках.", "混合端口为 0。请在设置中指定一个端口。";
    port_closed: "Port {} Is Not Available", "Порт {} недоступен", "端口 {} 不可用";
    port_closed_text: "The core could not open this port, so System Proxy is off. Another app probably uses it: quit the other proxy app, or set another mixed port in Settings, then connect again.", "Ядро не смогло открыть этот порт, поэтому системный прокси выключен. Скорее всего, порт занят: закройте другое прокси-приложение или укажите в настройках другой смешанный порт и подключитесь снова.", "内核无法打开此端口，系统代理已关闭。该端口很可能被其他应用占用：请退出其他代理应用，或在设置中更换混合端口，然后重新连接。";
    mode_forbidden: "Global Mode Is Not Allowed", "Глобальный режим недоступен", "不允许全局模式";
    mode_forbidden_text: "This subscription allows the Rule mode only.", "Эта подписка разрешает только режим правил.", "此订阅仅允许规则模式。";
    not_added: "The Profile Was Not Added", "Профиль не добавлен", "未添加配置";
    not_a_link: "This is not a web link.", "Это не веб-ссылка.", "这不是有效的 http 或 https 链接。";
    duplicate: "This subscription already exists.", "Эта подписка уже существует.", "该订阅已存在。";
    no_such_profile: "This profile no longer exists.", "Этого профиля больше нет.", "该配置已不存在。";
    device_limit: "Device Limit Exceeded", "Лимит устройств превышен", "设备数量超限";
    device_limit_text: "This subscription has reached its maximum number of devices. It was not added or updated.", "Достигнут максимальный лимит устройств для данной подписки. Подписка не была добавлена или обновлена.", "此订阅已达到最大设备数量限制，未能添加或更新。";
    not_a_profile: "This Is Not a mihomo Profile", "Это не профиль mihomo", "这不是 mihomo 配置";
    not_a_profile_text: "The link leads to something else, such as a web page or a list of servers for another app.", "По ссылке находится что-то другое: веб-страница или список серверов для другого приложения.", "该链接指向其他内容，例如网页或其他应用的服务器列表。";
    download_failed: "The Download Failed", "Загрузка не удалась", "下载失败";
    timed_out: "The connection timed out or was reset.", "Время ожидания истекло, или соединение было сброшено.", "连接超时或被重置。";
    certificate_expired: "The server’s certificate has expired.", "Срок действия сертификата сервера истёк.", "服务器证书已过期。";
    certificate_not_trusted: "The server’s certificate is not trusted.", "Сертификат сервера не является доверенным.", "服务器证书不受信任。";
    server_answered: "The server answered {}.", "Сервер ответил {}.", "服务器返回 {}。";
    answer_too_large: "The server sent more than expected.", "Сервер прислал больше, чем ожидалось.", "服务器返回的数据过大。";
    core_refused: "The Core Refused This", "Ядро отклонило запрос", "内核拒绝了请求";
    core_silent: "The Core Does Not Answer", "Ядро не отвечает", "内核无响应";
    command_failed: "A System Command Failed", "Системная команда не выполнена", "系统命令执行失败";
    file_failed: "A File Could Not Be Read or Written", "Не удалось прочитать или записать файл", "无法读取或写入文件";
    core_not_authorized: "Core Not Authorized", "Ядро не авторизовано", "内核未授权";
    core_not_authorized_text: "Other programs could have changed its file, so it gets no administrator rights. Reinstall Noctur, or download the core again.", "Его файл могли изменить другие программы, поэтому права администратора ему не выданы. Переустановите Noctur или скачайте ядро заново.", "其他程序可能修改过内核文件，因此未授予管理员权限。请重新安装 Noctur，或重新下载内核。";
    wrong_checksum: "The Downloaded File Is Not the Published One", "Загруженный файл не совпадает с опубликованным", "下载的文件与发布的不一致";
    wrong_checksum_text: "Its SHA-256 is different. Nothing was installed.", "Его SHA-256 отличается. Ничего не установлено.", "SHA-256 校验值不匹配。未安装任何内容。";
    no_installer: "There is no installer for this system in the release.", "В выпуске нет установщика для этой системы.", "该版本没有适用于此系统的安装程序。";
    went_wrong: "Something Went Wrong", "Что-то пошло не так", "出错了";
    could_not_open: "Noctur Could Not Start", "Noctur не запустился", "Noctur 无法启动";
    quit: "Quit", "Выйти", "退出";
    no_tun_in_development: "A development build keeps the TUN off. Choose Proxy.", "В сборке для разработки TUN выключен. Выберите «Прокси».", "开发版不启用 TUN。请选择“代理”。";
}

/// Puts the values into a text, in order.
pub fn fill(text: &str, values: &[&str]) -> String {
    let mut parts = text.split("{}");
    let mut filled = parts.next().unwrap_or_default().to_owned();
    for (i, part) in parts.enumerate() {
        filled.push_str(values.get(i).copied().unwrap_or_default());
        filled.push_str(part);
    }
    filled
}

/// The setting, or else the system's first language when Noctur has it, or else English.
pub fn texts(setting: Option<&str>, system: Option<&str>) -> &'static Texts {
    match setting {
        Some("en-US") => return &ENGLISH,
        Some("ru-RU") => return &RUSSIAN,
        Some("zh-CN") => return &CHINESE,
        _ => {}
    }
    match system.unwrap_or_default().get(..2) {
        Some("ru") => &RUSSIAN,
        Some("zh") => &CHINESE,
        _ => &ENGLISH,
    }
}

impl Texts {
    /// The form of a word after a number: one, a few, many. English has two, Chinese one.
    fn count(&self, n: i64, one: &str, few: &str, many: &str) -> String {
        let form = match self.language {
            Language::Chinese => many,
            Language::English => {
                if n == 1 {
                    one
                } else {
                    many
                }
            }
            Language::Russian => match (n % 10, n % 100) {
                (_, 11..=14) => many,
                (1, _) => one,
                (2..=4, _) => few,
                _ => many,
            },
        };
        fill(form, &[&n.to_string()])
    }

    /// "Invalid YAML: the reason", with the language's own colon.
    pub fn with_reason(&self, what: &str, reason: &str) -> String {
        match self.language {
            Language::Chinese => format!("{what}：{reason}"),
            _ => format!("{what}: {reason}"),
        }
    }

    /// "Invalid payload. Expected format: example.com", with the language's own full stop and colon.
    pub fn payload_error(&self, example: &str) -> String {
        let stop = if self.language == Language::Chinese { "。" } else { ". " };
        format!("{}{stop}{}", self.invalid_payload, self.with_reason(self.expected_format, example))
    }

    pub fn days_left(&self, days: i64) -> String {
        match self.language {
            Language::English => self.count(days, "{} Day Left", "", "{} Days Left"),
            Language::Russian => self.count(days, "Остался {} день", "Осталось {} дня", "Осталось {} дней"),
            Language::Chinese => self.count(days, "", "", "剩余 {} 天"),
        }
    }

    pub fn ends_in(&self, days: i64) -> String {
        match self.language {
            Language::English => {
                self.count(days, "Your subscription ends in {} day", "", "Your subscription ends in {} days")
            }
            Language::Russian => self.count(
                days,
                "Подписка закончится через {} день",
                "Подписка закончится через {} дня",
                "Подписка закончится через {} дней",
            ),
            Language::Chinese => self.count(days, "", "", "订阅将在 {} 天后到期"),
        }
    }

    pub fn seconds_ago(&self, seconds: i64) -> String {
        match self.language {
            Language::English => self.count(seconds, "{} second ago", "", "{} seconds ago"),
            Language::Russian => {
                self.count(seconds, "{} секунду назад", "{} секунды назад", "{} секунд назад")
            }
            Language::Chinese => self.count(seconds, "", "", "{} 秒前"),
        }
    }

    /// How long ago something was, in words: "5 minutes ago".
    /// The time a log line came, as 1.5 writes it in each language: "12/18/2026 12:25:10 AM".
    pub fn log_time(&self, at: chrono::DateTime<chrono::Local>) -> String {
        let pattern = match self.language {
            Language::English => "%-m/%-d/%Y %-I:%M:%S %p",
            Language::Russian => "%d.%m.%Y %-H:%M:%S",
            Language::Chinese => "%Y/%m/%d %H:%M:%S",
        };
        at.format(pattern).to_string()
    }

    pub fn ago(&self, milliseconds: i64) -> String {
        const MINUTE: i64 = 60;
        const HOUR: i64 = 60 * MINUTE;
        const DAY: i64 = 24 * HOUR;
        let seconds = milliseconds.max(0) / 1000;
        let rounded = |unit: i64| (seconds + unit / 2) / unit;
        // The unit, how many of it, and the words for one, a few, many.
        let (n, en, ru, zh) = if seconds < 45 {
            return match self.language {
                Language::English => "a few seconds ago",
                Language::Russian => "несколько секунд назад",
                Language::Chinese => "几秒前",
            }
            .into();
        } else if seconds < 45 * MINUTE {
            (
                rounded(MINUTE).max(1),
                ["a minute ago", "{} minutes ago"],
                ["минуту назад", "{} минуту назад", "{} минуты назад", "{} минут назад"],
                "{} 分钟前",
            )
        } else if seconds < 22 * HOUR {
            (
                rounded(HOUR).max(1),
                ["an hour ago", "{} hours ago"],
                ["час назад", "{} час назад", "{} часа назад", "{} часов назад"],
                "{} 小时前",
            )
        } else if seconds < 26 * DAY {
            (
                rounded(DAY).max(1),
                ["a day ago", "{} days ago"],
                ["день назад", "{} день назад", "{} дня назад", "{} дней назад"],
                "{} 天前",
            )
        } else if seconds < 320 * DAY {
            (
                rounded(30 * DAY).max(1),
                ["a month ago", "{} months ago"],
                ["месяц назад", "{} месяц назад", "{} месяца назад", "{} месяцев назад"],
                "{} 个月前",
            )
        } else {
            (
                rounded(365 * DAY).max(1),
                ["a year ago", "{} years ago"],
                ["год назад", "{} год назад", "{} года назад", "{} лет назад"],
                "{} 年前",
            )
        };
        match self.language {
            Language::Russian if n == 1 => ru[0].into(),
            Language::Russian => self.count(n, ru[1], ru[2], ru[3]),
            Language::English => self.count(n, en[0], "", en[1]),
            Language::Chinese => self.count(n, "", "", zh),
        }
    }

    /// A day, from seconds since 1970: "Jan 27, 2027".
    pub fn date(&self, seconds: i64) -> String {
        const ENGLISH: [&str; 12] =
            ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];
        const RUSSIAN: [&str; 12] = [
            "янв.",
            "февр.",
            "мар.",
            "апр.",
            "мая",
            "июня",
            "июля",
            "авг.",
            "сент.",
            "окт.",
            "нояб.",
            "дек.",
        ];
        let Some(time) = DateTime::from_timestamp(seconds, 0) else { return String::new() };
        let day = time.with_timezone(&Local);
        let (y, m, d) = (day.year(), day.month(), day.day());
        match self.language {
            Language::English => format!("{} {d}, {y}", ENGLISH[day.month0() as usize]),
            Language::Russian => format!("{d} {} {y} г.", RUSSIAN[day.month0() as usize]),
            Language::Chinese => format!("{y}年{m}月{d}日"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // Guards against "Осталось 21 дней" and "5 минута назад".
    #[test]
    fn russian_words_follow_their_number() {
        let said: Vec<String> = [1, 2, 5, 11, 14, 21, 22, 111].map(|n| RUSSIAN.days_left(n)).into();
        let expected = [
            "Остался 1 день",
            "Осталось 2 дня",
            "Осталось 5 дней",
            "Осталось 11 дней",
            "Осталось 14 дней",
            "Остался 21 день",
            "Осталось 22 дня",
            "Осталось 111 дней",
        ];
        assert_eq!(said, expected);
        assert_eq!(RUSSIAN.ago(60_000), "минуту назад");
        assert_eq!(RUSSIAN.ago(5 * 60_000), "5 минут назад");
        assert_eq!(RUSSIAN.ago(22 * 3_600_000), "день назад");
    }

    // Guards against a "{}" on the screen, from a text whose versions take different numbers of values.
    #[test]
    fn a_text_takes_the_same_values_in_each_language() {
        for pick in [
            |t: &Texts| t.updated,
            |t: &Texts| t.every,
            |t: &Texts| t.used,
            |t: &Texts| t.renew_before,
            |t: &Texts| t.this_session,
            |t: &Texts| t.server_answered,
            |t: &Texts| t.outbound_mode,
            |t: &Texts| t.connection_by,
            |t: &Texts| t.import_name,
            |t: &Texts| t.import_server,
            |t: &Texts| t.file_selected,
            |t: &Texts| t.edited,
            |t: &Texts| t.update_available,
            |t: &Texts| t.you_have,
            |t: &Texts| t.new_version,
            |t: &Texts| t.same_as_built_in,
            |t: &Texts| t.core_in_use_now,
            |t: &Texts| t.profile_port,
            |t: &Texts| t.notes_title,
            |t: &Texts| t.downloading_update,
            |t: &Texts| t.confirm_update,
            |t: &Texts| t.installing_update,
            |t: &Texts| t.closing_for_update,
            |t: &Texts| t.update_download_failed,
            |t: &Texts| t.update_install_failed,
        ] {
            let counts = [&ENGLISH, &RUSSIAN, &CHINESE].map(|t| pick(t).matches("{}").count());
            assert!(counts[0] > 0 && counts.iter().all(|n| *n == counts[0]), "{}", pick(&ENGLISH));
        }
    }
}
