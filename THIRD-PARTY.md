# Компоненты сторонних авторов

[Сводный SBOM](docs/dependencies/SBOM.cdx.json) · [Тексты лицензий](docs/dependencies/THIRD-PARTY-NOTICES.txt) · [Точные исходные архивы MPL](docs/dependencies/MPL-SOURCES.zip)

Релизная упаковка создаёт для каждой цели SBOM в формате CycloneDX 1.6. В нём указаны точные версии, связи пакетов, назначение зависимостей сборки, SPDX-выражения, контрольные суммы и ссылки на исходные архивы Cargo. Тексты лицензий и уведомлений входят в THIRD-PARTY-NOTICES.txt. Уведомление об авторстве GPUI также находится в корне проекта. [Генератор](tools/dependency_inventory.py) · [NOTICE](NOTICE)

Glyph использует непатченные архивы crates.io. В графе Cargo встречаются три компонента с лицензией MPL-2.0. Для каждой цели упаковщик включает применимые к ней оригинальные архивы в MPL-SOURCES.zip и сверяет их SHA-256 с Cargo.lock. Получатель также может получить эти исходники напрямую по ссылкам в SBOM и уведомлении. MPL-2.0 продолжает действовать для соответствующих файлов. [Пояснение Mozilla к распространению исполняемых файлов](https://www.mozilla.org/en-US/MPL/2.0/FAQ/#q8-i-want-to-distribute-outside-my-organization-executable-programs-or-libraries-that-i-have-compiled-from-someone-elses-unchanged-mpl-licensed-source-code-either-standalone-or-part-of-a-larger-work-what-do-i-have-to-do)

| Компонент | Как попадает в граф | Исходники |
|---|---|---|
| cbindgen 0.28.0 | Через GPUI на соответствующей цели сборки | [Архив cbindgen](https://static.crates.io/crates/cbindgen/cbindgen-0.28.0.crate) |
| dwrote 0.11.5 | Через zed-font-kit для работы со шрифтами DirectWrite в Windows | [Архив dwrote](https://static.crates.io/crates/dwrote/dwrote-0.11.5.crate) |
| option-ext 0.2.0 | Через dirs-sys при определении пользовательских каталогов | [Архив option-ext](https://static.crates.io/crates/option-ext/option-ext-0.2.0.crate) |

Исключения в политике лицензий ограничены этими именами и версиями. При смене версии требуется повторная проверка. [Политика](deny.toml)
