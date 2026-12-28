<p align="center">
  <img src="./docs/icon.png" alt="Noctur" width="112" />
</p>

<h1 align="center">Noctur</h1>

<p align="center">Молниеносный нативный клиент <a href="https://github.com/MetaCubeX/mihomo">mihomo</a>, написанный на Rust</p>

<p align="center"><a href="./README.md">English</a> | <b>Русский</b> | <a href="./README.zh-CN.md">简体中文</a></p>

<p align="center">
  <a href="https://github.com/derpcrawler/noctur/releases/latest"><img src="https://img.shields.io/github/v/release/derpcrawler/noctur?label=latest"></a>
  <a href="./Cargo.toml"><img src="https://img.shields.io/badge/written%20in-Rust-b7410e?logo=rust"></a>
  <a href="./LICENSE"><img src="https://img.shields.io/badge/license-GPL--3.0-blue"></a>
</p>

<p align="center"><img src="./docs/screenshots/ru/home.webp" alt="Главная страница Noctur" width="800" /></p>

## Возможности

- Красивый интерфейс со светлой и тёмной темой и множеством настроек
- Эффект жидкого стекла, который рисует видеокарта через Metal и Vulkan
- Настраиваемая главная страница с виджетами трафика и IP
- Режим TUN и системный прокси
- Группы прокси с проверкой задержки, правила, соединения и журнал
- Настройки TUN, DNS и сниффера
- Редактор профилей с проверкой ошибок
- Импорт профилей по ссылкам `noctur://`, `clash://` и `mihomo://`
- Работает с подписками [Remnawave](https://github.com/remnawave/panel) и лимитом устройств ([как добавить Noctur на страницу подписки](./docs/remnawave/README.md))
- Обновление ядра mihomo отдельно от приложения
- Обновление приложения прямо из него самого на macOS и Windows
- Русский, английский и китайский языки

## Переписан на Rust

Многие клиенты mihomo сделаны на Electron или других веб-технологиях. Таким был и Noctur 1.5. Noctur 1.6 полностью переписан на Rust, его нативный интерфейс рисует видеокарта.

| | Noctur 1.5, Electron | Noctur 1.6, Rust | |
|---|---:|---:|---|
| Время запуска | 1,9 с | **0,4 с** | в 5 раз быстрее |
| Память, окно открыто | 501 МБ | **102 МБ** | в 5 раз меньше |
| Память, строка меню macOS | 122 МБ | **24 МБ** | в 5 раз меньше |
| Память, трей Windows | 134 МБ | **9 МБ** | в 15 раз меньше |
| Процессор, окно открыто | 73% | **18%** | в 4 раза меньше |
| Размер приложения | 380 МБ | **120 МБ** | в 3 раза меньше |

## Скачать

Последняя версия всегда на странице [Releases](https://github.com/derpcrawler/noctur/releases/latest).

| Система | Файл |
|---|---|
| macOS 13 и новее, Apple Silicon | `Noctur_<version>_arm64.pkg` |
| Windows 10 и 11, x64 | `Noctur_<version>_x64-setup.exe` |
| Debian 11, Ubuntu 20.04 и новее, x64 | `Noctur_<version>_amd64.deb` |
| Fedora и другие системы с RPM, x64 | `Noctur_<version>_x86_64.rpm` |
| Arch, x64 | `Noctur_<version>_x64.pkg.tar.xz` |

При обновлении с 1.5 настройки, профили и автозапуск сохраняются.

### Первый запуск

Сборки не подписаны сертификатами Apple и Microsoft, поэтому система спросит подтверждение:

- **macOS:** откройте «Системные настройки» → «Конфиденциальность и безопасность», нажмите «Все равно открыть» и запустите установщик ещё раз.
- **Windows:** в окне SmartScreen нажмите «Подробнее», затем «Выполнить в любом случае».

### Linux

- Установка: `sudo apt install ./<file>`, `sudo dnf install ./<file>` или `sudo pacman -U <file>`.
- Для обновления установите новый пакет поверх старого и выберите «Перезапустить приложение» в меню трея.
- Ядро работает без root. Нужные для TUN права (capabilities) выдаёт ему пакет.
- В GNOME для значка в трее нужно расширение AppIndicator.
- Глобальные сочетания клавиш работают только в X11.

Нашли ошибку? [Создайте issue](https://github.com/derpcrawler/noctur/issues).

## Сборка из исходников

Понадобятся Git и стабильный Rust, установленный через [rustup](https://rustup.rs).

```bash
git clone https://github.com/derpcrawler/noctur.git
cd noctur
sh scripts/fetch.sh                 # ядро mihomo и геоданные
cargo run --release -p noctur-app   # сборка для разработки с отдельной папкой данных
```

| Команда | Результат |
|---|---|
| `sh scripts/check.sh` | Форматирование, линтер и тесты |
| `sh scripts/package-mac.sh` | Пакет для macOS в `dist/macos/` |
| `sh scripts/package-windows.sh` | Установщик для Windows в `dist/windows/`, собирается на macOS через cargo-xwin и makensis |
| `sh scripts/package-linux.sh` | Пакеты для Linux в `dist/linux/`, собираются на macOS через cargo-zigbuild и rpmbuild |

## Скриншоты

| | |
|---|---|
| ![Главная, тёмная тема](./docs/screenshots/ru/home.webp) | ![Главная, светлая тема](./docs/screenshots/ru/light.webp) |
| ![Минимальная главная, тёмная тема](./docs/screenshots/ru/minimal.webp) | ![Минимальная главная, светлая тема](./docs/screenshots/ru/minimal-light.webp) |
| ![Группы прокси](./docs/screenshots/ru/proxies.webp) | ![Соединения](./docs/screenshots/ru/connections.webp) |
| ![Настройки](./docs/screenshots/ru/settings.webp) | |

## Благодарности

Noctur работает на ядре [mihomo](https://github.com/MetaCubeX/mihomo). Сторонние проекты и их лицензии перечислены в [ATTRIBUTIONS.md](./ATTRIBUTIONS.md).

## Лицензия

GPL-3.0, полный текст в файле [LICENSE](./LICENSE).
