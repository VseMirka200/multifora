# Реестр функционального паритета Multifora

Эталон: [ad13602](https://github.com/VseMirka200/multifora/commit/ad13602d633309fb9faeffc6289db744f73e38ff). Rust-пути ниже сокращены: core = crates/multifora-core/src, platform = crates/multifora-platform/src. Это начальный **файловый реестр**, не утверждение полного функционального аудита. Каждую строку следует декомпозировать до отдельных сценариев, тестов и визуальных эталонов при переносе. Ни один GUI-сценарий не принят. Совместимые Python-фасады сохраняются до миграции потребителей.

| Исходный файл | Rust | Реализация | Тестирование | Функциональный паритет / ограничения | Визуальный паритет |
| --- | --- | --- | --- | --- | --- |
| [app/config/app_identity.py](https://github.com/VseMirka200/multifora/blob/ad13602d633309fb9faeffc6289db744f73e38ff/app/config/app_identity.py) | — | не начато | — | не подтверждён | не применим |
| [app/config/settings_values.py](https://github.com/VseMirka200/multifora/blob/ad13602d633309fb9faeffc6289db744f73e38ff/app/config/settings_values.py) | core/src/settings.rs | реализовано | CI №14: Windows/Linux успешно | не подтверждён полностью | не применим |
| [app/core/app_icons.py](https://github.com/VseMirka200/multifora/blob/ad13602d633309fb9faeffc6289db744f73e38ff/app/core/app_icons.py) | — | фасад; потребители не проверены | — | не подтверждён | не применим |
| [app/core/app_identity.py](https://github.com/VseMirka200/multifora/blob/ad13602d633309fb9faeffc6289db744f73e38ff/app/core/app_identity.py) | — | фасад; потребители не проверены | — | не подтверждён | не применим |
| [app/core/app_ipc.py](https://github.com/VseMirka200/multifora/blob/ad13602d633309fb9faeffc6289db744f73e38ff/app/core/app_ipc.py) | — | фасад; потребители не проверены | — | не подтверждён | не применим |
| [app/core/app_utils.py](https://github.com/VseMirka200/multifora/blob/ad13602d633309fb9faeffc6289db744f73e38ff/app/core/app_utils.py) | — | фасад; потребители не проверены | — | не подтверждён | не применим |
| [app/core/assets.py](https://github.com/VseMirka200/multifora/blob/ad13602d633309fb9faeffc6289db744f73e38ff/app/core/assets.py) | — | фасад; потребители не проверены | — | не подтверждён | не применим |
| [app/core/auto_updater.py](https://github.com/VseMirka200/multifora/blob/ad13602d633309fb9faeffc6289db744f73e38ff/app/core/auto_updater.py) | — | фасад; потребители не проверены | — | не подтверждён | не применим |
| [app/core/conversion_formats.py](https://github.com/VseMirka200/multifora/blob/ad13602d633309fb9faeffc6289db744f73e38ff/app/core/conversion_formats.py) | — | фасад; потребители не проверены | — | не подтверждён | не применим |
| [app/core/ipc_server.py](https://github.com/VseMirka200/multifora/blob/ad13602d633309fb9faeffc6289db744f73e38ff/app/core/ipc_server.py) | — | фасад; потребители не проверены | — | не подтверждён | не применим |
| [app/core/message_boxes.py](https://github.com/VseMirka200/multifora/blob/ad13602d633309fb9faeffc6289db744f73e38ff/app/core/message_boxes.py) | — | фасад; потребители не проверены | — | не подтверждён | не применим |
| [app/core/rename_templates.py](https://github.com/VseMirka200/multifora/blob/ad13602d633309fb9faeffc6289db744f73e38ff/app/core/rename_templates.py) | — | фасад; потребители не проверены | — | не подтверждён | не применим |
| [app/core/runtime_logging.py](https://github.com/VseMirka200/multifora/blob/ad13602d633309fb9faeffc6289db744f73e38ff/app/core/runtime_logging.py) | — | фасад; потребители не проверены | — | не подтверждён | не применим |
| [app/core/settings.py](https://github.com/VseMirka200/multifora/blob/ad13602d633309fb9faeffc6289db744f73e38ff/app/core/settings.py) | — | фасад; потребители не проверены | — | не подтверждён | не применим |
| [app/core/settings_storage.py](https://github.com/VseMirka200/multifora/blob/ad13602d633309fb9faeffc6289db744f73e38ff/app/core/settings_storage.py) | — | фасад; потребители не проверены | — | не подтверждён | не применим |
| [app/core/settings_values.py](https://github.com/VseMirka200/multifora/blob/ad13602d633309fb9faeffc6289db744f73e38ff/app/core/settings_values.py) | — | фасад; потребители не проверены | — | не подтверждён | не применим |
| [app/core/update_checker.py](https://github.com/VseMirka200/multifora/blob/ad13602d633309fb9faeffc6289db744f73e38ff/app/core/update_checker.py) | — | фасад; потребители не проверены | — | не подтверждён | не применим |
| [app/diagnostics/release_smoke.py](https://github.com/VseMirka200/multifora/blob/ad13602d633309fb9faeffc6289db744f73e38ff/app/diagnostics/release_smoke.py) | — | не начато | — | не подтверждён | не применим |
| [app/domain/conversion_formats.py](https://github.com/VseMirka200/multifora/blob/ad13602d633309fb9faeffc6289db744f73e38ff/app/domain/conversion_formats.py) | core/formats.rs | реализовано | CI 01/02 | реестр подтверждён | не применим |
| [app/domain/craft_routes.py](https://github.com/VseMirka200/multifora/blob/ad13602d633309fb9faeffc6289db744f73e38ff/app/domain/craft_routes.py) | core/formats.rs | реализовано | CI 01/02 | маршруты подтверждены; CLI нет | не применим |
| [app/domain/file_models.py](https://github.com/VseMirka200/multifora/blob/ad13602d633309fb9faeffc6289db744f73e38ff/app/domain/file_models.py) | core/files.rs; platform/metadata.rs | частично | CI 05 ожидается | снимки и сортировка; GUI не подключён | не применим |
| [app/domain/file_types.py](https://github.com/VseMirka200/multifora/blob/ad13602d633309fb9faeffc6289db744f73e38ff/app/domain/file_types.py) | core/formats.rs | реализовано | CI 01/02 | реестр подтверждён | не применим |
| [app/domain/merge.py](https://github.com/VseMirka200/multifora/blob/ad13602d633309fb9faeffc6289db744f73e38ff/app/domain/merge.py) | core/merge.rs | реализовано | CI 01/02 | план подтверждён; выполнение нет | не применим |
| [app/domain/operation_requests.py](https://github.com/VseMirka200/multifora/blob/ad13602d633309fb9faeffc6289db744f73e38ff/app/domain/operation_requests.py) | core/operations.rs; core/merge.rs | реализовано | CI 05 ожидается | контракты; исполнители предстоят | не применим |
| [app/domain/operation_result.py](https://github.com/VseMirka200/multifora/blob/ad13602d633309fb9faeffc6289db744f73e38ff/app/domain/operation_result.py) | core/operations.rs | реализовано | CI 05 ожидается | исходы; UI не подключён | не применим |
| [app/domain/rename_templates.py](https://github.com/VseMirka200/multifora/blob/ad13602d633309fb9faeffc6289db744f73e38ff/app/domain/rename_templates.py) | core/templates.rs; core/template_library.rs | частично | CI 04 | правила и JSON; regex helper и метаданные не закрыты | не применим |
| [app/infrastructure/app_data.py](https://github.com/VseMirka200/multifora/blob/ad13602d633309fb9faeffc6289db744f73e38ff/app/infrastructure/app_data.py) | platform/src/profile.rs, journal.rs | частично | CI №14: Windows/Linux успешно | не подтверждён полностью | не применим |
| [app/infrastructure/app_icons.py](https://github.com/VseMirka200/multifora/blob/ad13602d633309fb9faeffc6289db744f73e38ff/app/infrastructure/app_icons.py) | platform/shell.rs | частично | CI ожидается | AppUserModelID; свойства окна и иконки ещё не перенесены | не проверен |
| [app/infrastructure/app_ipc.py](https://github.com/VseMirka200/multifora/blob/ad13602d633309fb9faeffc6289db744f73e38ff/app/infrastructure/app_ipc.py) | — | не начато | — | не подтверждён | не применим |
| [app/infrastructure/assets.py](https://github.com/VseMirka200/multifora/blob/ad13602d633309fb9faeffc6289db744f73e38ff/app/infrastructure/assets.py) | — | не начато | — | не подтверждён | не применим |
| [app/infrastructure/filesystem.py](https://github.com/VseMirka200/multifora/blob/ad13602d633309fb9faeffc6289db744f73e38ff/app/infrastructure/filesystem.py) | platform/filesystem.rs; platform/paths.rs | частично | CI 02/03 | публикация/ключи; stamp и имена результата предстоят | не применим |
| [app/infrastructure/ipc_server.py](https://github.com/VseMirka200/multifora/blob/ad13602d633309fb9faeffc6289db744f73e38ff/app/infrastructure/ipc_server.py) | — | не начато | — | не подтверждён | не применим |
| [app/infrastructure/rename_metadata.py](https://github.com/VseMirka200/multifora/blob/ad13602d633309fb9faeffc6289db744f73e38ff/app/infrastructure/rename_metadata.py) | platform/metadata.rs | частично | CI 05 ожидается | реальные заголовки/EXIF; полный набор Pillow не проверен | не применим |
| [app/infrastructure/runtime_logging.py](https://github.com/VseMirka200/multifora/blob/ad13602d633309fb9faeffc6289db744f73e38ff/app/infrastructure/runtime_logging.py) | — | не начато | — | не подтверждён | не применим |
| [app/infrastructure/settings_storage.py](https://github.com/VseMirka200/multifora/blob/ad13602d633309fb9faeffc6289db744f73e38ff/app/infrastructure/settings_storage.py) | platform/src/settings_store.rs | реализовано | CI №14: Windows/Linux успешно | не подтверждён полностью | не применим |
| [app/infrastructure/windows/context_menu.py](https://github.com/VseMirka200/multifora/blob/ad13602d633309fb9faeffc6289db744f73e38ff/app/infrastructure/windows/context_menu.py) | platform/shell.rs | реализовано | CI ожидается | реестр/команды, Explorer вручную не проверен | н/п |
| [app/infrastructure/windows/shortcuts.py](https://github.com/VseMirka200/multifora/blob/ad13602d633309fb9faeffc6289db744f73e38ff/app/infrastructure/windows/shortcuts.py) | platform/shell/com.rs | реализовано | CI ожидается | нативный COM; проверка ярлыка ожидается | н/п |
| [app/integrations/craft/bridge.py](https://github.com/VseMirka200/multifora/blob/ad13602d633309fb9faeffc6289db744f73e38ff/app/integrations/craft/bridge.py) | platform/src/craft/{bridge,locator,process}.rs | частично: команды и поиск | CI ожидается | официальные CLI и автоустановка не проверены | не применим |
| [app/integrations/craft/install.py](https://github.com/VseMirka200/multifora/blob/ad13602d633309fb9faeffc6289db744f73e38ff/app/integrations/craft/install.py) | — | не начато | — | не подтверждён | не применим |
| [app/integrations/craft/releases.py](https://github.com/VseMirka200/multifora/blob/ad13602d633309fb9faeffc6289db744f73e38ff/app/integrations/craft/releases.py) | — | не начато | — | не подтверждён | не применим |
| [app/integrations/updates/checker.py](https://github.com/VseMirka200/multifora/blob/ad13602d633309fb9faeffc6289db744f73e38ff/app/integrations/updates/checker.py) | — | не начато | — | не подтверждён | не применим |
| [app/integrations/updates/installer.py](https://github.com/VseMirka200/multifora/blob/ad13602d633309fb9faeffc6289db744f73e38ff/app/integrations/updates/installer.py) | — | не начато | — | не подтверждён | не применим |
| [app/main.py](https://github.com/VseMirka200/multifora/blob/ad13602d633309fb9faeffc6289db744f73e38ff/app/main.py) | — | не начато | — | не подтверждён | не применим |
| [app/services/craft_operations.py](https://github.com/VseMirka200/multifora/blob/ad13602d633309fb9faeffc6289db744f73e38ff/app/services/craft_operations.py) | — | не начато | — | не подтверждён | не применим |
| [app/services/rename_plan.py](https://github.com/VseMirka200/multifora/blob/ad13602d633309fb9faeffc6289db744f73e38ff/app/services/rename_plan.py) | core/rename_plan.rs; platform/rename.rs | реализовано | CI 02/03 | частично | не применим |
| [app/services/rename_transaction.py](https://github.com/VseMirka200/multifora/blob/ad13602d633309fb9faeffc6289db744f73e38ff/app/services/rename_transaction.py) | platform/rename.rs | реализовано | CI 02/03 | частично; вложенные папки и реальные UNC не проверены | не применим |
| [app/services/rename_validation.py](https://github.com/VseMirka200/multifora/blob/ad13602d633309fb9faeffc6289db744f73e38ff/app/services/rename_validation.py) | core/rename.rs; core/rename_plan.rs | реализовано | CI 02/03 | частично; Unicode/пути | не применим |
| [app/ui/operations/actions.py](https://github.com/VseMirka200/multifora/blob/ad13602d633309fb9faeffc6289db744f73e38ff/app/ui/operations/actions.py) | — | не начато | — | не подтверждён | не проверен |
| [app/ui/operations/compression/actions.py](https://github.com/VseMirka200/multifora/blob/ad13602d633309fb9faeffc6289db744f73e38ff/app/ui/operations/compression/actions.py) | — | не начато | — | не подтверждён | не проверен |
| [app/ui/operations/compression/panel.py](https://github.com/VseMirka200/multifora/blob/ad13602d633309fb9faeffc6289db744f73e38ff/app/ui/operations/compression/panel.py) | — | не начато | — | не подтверждён | не проверен |
| [app/ui/operations/compression/preview.py](https://github.com/VseMirka200/multifora/blob/ad13602d633309fb9faeffc6289db744f73e38ff/app/ui/operations/compression/preview.py) | — | не начато | — | не подтверждён | не проверен |
| [app/ui/operations/controller.py](https://github.com/VseMirka200/multifora/blob/ad13602d633309fb9faeffc6289db744f73e38ff/app/ui/operations/controller.py) | — | не начато | — | не подтверждён | не проверен |
| [app/ui/operations/conversion/actions.py](https://github.com/VseMirka200/multifora/blob/ad13602d633309fb9faeffc6289db744f73e38ff/app/ui/operations/conversion/actions.py) | — | не начато | — | не подтверждён | не проверен |
| [app/ui/operations/conversion/formats.py](https://github.com/VseMirka200/multifora/blob/ad13602d633309fb9faeffc6289db744f73e38ff/app/ui/operations/conversion/formats.py) | core/formats.rs | правила реализованы | CI 01/02 | списки подтверждены; GUI нет | не проверен |
| [app/ui/operations/conversion/panel.py](https://github.com/VseMirka200/multifora/blob/ad13602d633309fb9faeffc6289db744f73e38ff/app/ui/operations/conversion/panel.py) | — | не начато | — | не подтверждён | не проверен |
| [app/ui/operations/conversion/preview.py](https://github.com/VseMirka200/multifora/blob/ad13602d633309fb9faeffc6289db744f73e38ff/app/ui/operations/conversion/preview.py) | — | не начато | — | не подтверждён | не проверен |
| [app/ui/operations/layout.py](https://github.com/VseMirka200/multifora/blob/ad13602d633309fb9faeffc6289db744f73e38ff/app/ui/operations/layout.py) | — | не начато | — | не подтверждён | не проверен |
| [app/ui/operations/lifecycle.py](https://github.com/VseMirka200/multifora/blob/ad13602d633309fb9faeffc6289db744f73e38ff/app/ui/operations/lifecycle.py) | — | не начато | — | не подтверждён | не проверен |
| [app/ui/operations/merge/actions.py](https://github.com/VseMirka200/multifora/blob/ad13602d633309fb9faeffc6289db744f73e38ff/app/ui/operations/merge/actions.py) | — | не начато | — | не подтверждён | не проверен |
| [app/ui/operations/merge/panel.py](https://github.com/VseMirka200/multifora/blob/ad13602d633309fb9faeffc6289db744f73e38ff/app/ui/operations/merge/panel.py) | — | не начато | — | не подтверждён | не проверен |
| [app/ui/operations/progress.py](https://github.com/VseMirka200/multifora/blob/ad13602d633309fb9faeffc6289db744f73e38ff/app/ui/operations/progress.py) | — | не начато | — | не подтверждён | не проверен |
| [app/ui/operations/rename/actions.py](https://github.com/VseMirka200/multifora/blob/ad13602d633309fb9faeffc6289db744f73e38ff/app/ui/operations/rename/actions.py) | — | не начато | — | не подтверждён | не проверен |
| [app/ui/operations/rename/layout.py](https://github.com/VseMirka200/multifora/blob/ad13602d633309fb9faeffc6289db744f73e38ff/app/ui/operations/rename/layout.py) | — | не начато | — | не подтверждён | не проверен |
| [app/ui/operations/rename/library.py](https://github.com/VseMirka200/multifora/blob/ad13602d633309fb9faeffc6289db744f73e38ff/app/ui/operations/rename/library.py) | core/template_library.rs | частично | CI 04 | логика библиотеки; диалоги и persistence нет | не проверен |
| [app/ui/operations/rename/numbering.py](https://github.com/VseMirka200/multifora/blob/ad13602d633309fb9faeffc6289db744f73e38ff/app/ui/operations/rename/numbering.py) | — | не начато | — | не подтверждён | не проверен |
| [app/ui/operations/rename/panel.py](https://github.com/VseMirka200/multifora/blob/ad13602d633309fb9faeffc6289db744f73e38ff/app/ui/operations/rename/panel.py) | — | не начато | — | не подтверждён | не проверен |
| [app/ui/operations/rename/parameters.py](https://github.com/VseMirka200/multifora/blob/ad13602d633309fb9faeffc6289db744f73e38ff/app/ui/operations/rename/parameters.py) | — | не начато | — | не подтверждён | не проверен |
| [app/ui/operations/rename/preview.py](https://github.com/VseMirka200/multifora/blob/ad13602d633309fb9faeffc6289db744f73e38ff/app/ui/operations/rename/preview.py) | — | не начато | — | не подтверждён | не проверен |
| [app/ui/operations/rename/text_parameters.py](https://github.com/VseMirka200/multifora/blob/ad13602d633309fb9faeffc6289db744f73e38ff/app/ui/operations/rename/text_parameters.py) | — | не начато | — | не подтверждён | не проверен |
| [app/ui/operations/results.py](https://github.com/VseMirka200/multifora/blob/ad13602d633309fb9faeffc6289db744f73e38ff/app/ui/operations/results.py) | — | не начато | — | не подтверждён | не проверен |
| [app/ui/operations/tabs.py](https://github.com/VseMirka200/multifora/blob/ad13602d633309fb9faeffc6289db744f73e38ff/app/ui/operations/tabs.py) | — | не начато | — | не подтверждён | не проверен |
| [app/ui/qt_utils.py](https://github.com/VseMirka200/multifora/blob/ad13602d633309fb9faeffc6289db744f73e38ff/app/ui/qt_utils.py) | — | не начато | — | не подтверждён | не проверен |
| [app/ui/queue/actions.py](https://github.com/VseMirka200/multifora/blob/ad13602d633309fb9faeffc6289db744f73e38ff/app/ui/queue/actions.py) | — | не начато | — | не подтверждён | не проверен |
| [app/ui/queue/file_commands.py](https://github.com/VseMirka200/multifora/blob/ad13602d633309fb9faeffc6289db744f73e38ff/app/ui/queue/file_commands.py) | platform/shell.rs; platform/worker.rs | частично | CI ожидается | open/clipboard/rename; корзина и диалоги предстоят | не проверен |
| [app/ui/queue/filters.py](https://github.com/VseMirka200/multifora/blob/ad13602d633309fb9faeffc6289db744f73e38ff/app/ui/queue/filters.py) | — | не начато | — | не подтверждён | не проверен |
| [app/ui/queue/preview.py](https://github.com/VseMirka200/multifora/blob/ad13602d633309fb9faeffc6289db744f73e38ff/app/ui/queue/preview.py) | — | не начато | — | не подтверждён | не проверен |
| [app/ui/queue/selection.py](https://github.com/VseMirka200/multifora/blob/ad13602d633309fb9faeffc6289db744f73e38ff/app/ui/queue/selection.py) | core/queue.rs | реализовано | CI 01/02 | правила выбора проверены | не проверен |
| [app/ui/queue/table.py](https://github.com/VseMirka200/multifora/blob/ad13602d633309fb9faeffc6289db744f73e38ff/app/ui/queue/table.py) | — | не начато | — | не подтверждён | не проверен |
| [app/ui/settings/bindings.py](https://github.com/VseMirka200/multifora/blob/ad13602d633309fb9faeffc6289db744f73e38ff/app/ui/settings/bindings.py) | — | не начато | — | не подтверждён | не проверен |
| [app/ui/settings/engines.py](https://github.com/VseMirka200/multifora/blob/ad13602d633309fb9faeffc6289db744f73e38ff/app/ui/settings/engines.py) | — | не начато | — | не подтверждён | не проверен |
| [app/ui/settings/panel.py](https://github.com/VseMirka200/multifora/blob/ad13602d633309fb9faeffc6289db744f73e38ff/app/ui/settings/panel.py) | — | не начато | — | не подтверждён | не проверен |
| [app/ui/settings/switch.py](https://github.com/VseMirka200/multifora/blob/ad13602d633309fb9faeffc6289db744f73e38ff/app/ui/settings/switch.py) | — | не начато | — | не подтверждён | не проверен |
| [app/ui/settings/updates.py](https://github.com/VseMirka200/multifora/blob/ad13602d633309fb9faeffc6289db744f73e38ff/app/ui/settings/updates.py) | — | не начато | — | не подтверждён | не проверен |
| [app/ui/settings/windows.py](https://github.com/VseMirka200/multifora/blob/ad13602d633309fb9faeffc6289db744f73e38ff/app/ui/settings/windows.py) | — | не начато | — | не подтверждён | не проверен |
| [app/ui/theme/appearance.py](https://github.com/VseMirka200/multifora/blob/ad13602d633309fb9faeffc6289db744f73e38ff/app/ui/theme/appearance.py) | — | не начато | — | не подтверждён | не проверен |
| [app/ui/theme/application_styles.py](https://github.com/VseMirka200/multifora/blob/ad13602d633309fb9faeffc6289db744f73e38ff/app/ui/theme/application_styles.py) | — | не начато | — | не подтверждён | не проверен |
| [app/ui/theme/checkbox.py](https://github.com/VseMirka200/multifora/blob/ad13602d633309fb9faeffc6289db744f73e38ff/app/ui/theme/checkbox.py) | — | не начато | — | не подтверждён | не проверен |
| [app/ui/theme/control_styles.py](https://github.com/VseMirka200/multifora/blob/ad13602d633309fb9faeffc6289db744f73e38ff/app/ui/theme/control_styles.py) | — | не начато | — | не подтверждён | не проверен |
| [app/ui/theme/field_styles.py](https://github.com/VseMirka200/multifora/blob/ad13602d633309fb9faeffc6289db744f73e38ff/app/ui/theme/field_styles.py) | — | не начато | — | не подтверждён | не проверен |
| [app/ui/theme/icons.py](https://github.com/VseMirka200/multifora/blob/ad13602d633309fb9faeffc6289db744f73e38ff/app/ui/theme/icons.py) | — | не начато | — | не подтверждён | не проверен |
| [app/ui/theme/palette.py](https://github.com/VseMirka200/multifora/blob/ad13602d633309fb9faeffc6289db744f73e38ff/app/ui/theme/palette.py) | — | не начато | — | не подтверждён | не проверен |
| [app/ui/theme/typography.py](https://github.com/VseMirka200/multifora/blob/ad13602d633309fb9faeffc6289db744f73e38ff/app/ui/theme/typography.py) | — | не начато | — | не подтверждён | не проверен |
| [app/ui/theme/workspace_styles.py](https://github.com/VseMirka200/multifora/blob/ad13602d633309fb9faeffc6289db744f73e38ff/app/ui/theme/workspace_styles.py) | — | не начато | — | не подтверждён | не проверен |
| [app/ui/ui_components.py](https://github.com/VseMirka200/multifora/blob/ad13602d633309fb9faeffc6289db744f73e38ff/app/ui/ui_components.py) | — | не начато | — | не подтверждён | не проверен |
| [app/ui/widgets/buttons.py](https://github.com/VseMirka200/multifora/blob/ad13602d633309fb9faeffc6289db744f73e38ff/app/ui/widgets/buttons.py) | — | не начато | — | не подтверждён | не проверен |
| [app/ui/widgets/dialogs.py](https://github.com/VseMirka200/multifora/blob/ad13602d633309fb9faeffc6289db744f73e38ff/app/ui/widgets/dialogs.py) | — | не начато | — | не подтверждён | не проверен |
| [app/ui/widgets/fields.py](https://github.com/VseMirka200/multifora/blob/ad13602d633309fb9faeffc6289db744f73e38ff/app/ui/widgets/fields.py) | — | не начато | — | не подтверждён | не проверен |
| [app/ui/widgets/formatting.py](https://github.com/VseMirka200/multifora/blob/ad13602d633309fb9faeffc6289db744f73e38ff/app/ui/widgets/formatting.py) | — | не начато | — | не подтверждён | не проверен |
| [app/ui/widgets/menus.py](https://github.com/VseMirka200/multifora/blob/ad13602d633309fb9faeffc6289db744f73e38ff/app/ui/widgets/menus.py) | — | не начато | — | не подтверждён | не проверен |
| [app/ui/widgets/message_boxes.py](https://github.com/VseMirka200/multifora/blob/ad13602d633309fb9faeffc6289db744f73e38ff/app/ui/widgets/message_boxes.py) | — | не начато | — | не подтверждён | не проверен |
| [app/ui/widgets/navigation.py](https://github.com/VseMirka200/multifora/blob/ad13602d633309fb9faeffc6289db744f73e38ff/app/ui/widgets/navigation.py) | — | не начато | — | не подтверждён | не проверен |
| [app/ui/widgets/output_folder.py](https://github.com/VseMirka200/multifora/blob/ad13602d633309fb9faeffc6289db744f73e38ff/app/ui/widgets/output_folder.py) | — | не начато | — | не подтверждён | не проверен |
| [app/ui/widgets/theme.py](https://github.com/VseMirka200/multifora/blob/ad13602d633309fb9faeffc6289db744f73e38ff/app/ui/widgets/theme.py) | — | не начато | — | не подтверждён | не проверен |
| [app/ui/widgets/workspace.py](https://github.com/VseMirka200/multifora/blob/ad13602d633309fb9faeffc6289db744f73e38ff/app/ui/widgets/workspace.py) | — | не начато | — | не подтверждён | не проверен |
| [app/ui/window/lifecycle.py](https://github.com/VseMirka200/multifora/blob/ad13602d633309fb9faeffc6289db744f73e38ff/app/ui/window/lifecycle.py) | — | не начато | — | не подтверждён | не проверен |
| [app/ui/window/main.py](https://github.com/VseMirka200/multifora/blob/ad13602d633309fb9faeffc6289db744f73e38ff/app/ui/window/main.py) | — | не начато | — | не подтверждён | не проверен |
| [app/ui/window/operation_log.py](https://github.com/VseMirka200/multifora/blob/ad13602d633309fb9faeffc6289db744f73e38ff/app/ui/window/operation_log.py) | platform/src/journal.rs | частично: журнал и экспорт; UI отсутствует | CI №14: Windows/Linux успешно | не подтверждён | не подтверждён |
| [app/ui/window/ribbon.py](https://github.com/VseMirka200/multifora/blob/ad13602d633309fb9faeffc6289db744f73e38ff/app/ui/window/ribbon.py) | — | не начато | — | не подтверждён | не проверен |
| [app/ui/window/support.py](https://github.com/VseMirka200/multifora/blob/ad13602d633309fb9faeffc6289db744f73e38ff/app/ui/window/support.py) | — | не начато | — | не подтверждён | не проверен |
| [app/workers/craft_worker.py](https://github.com/VseMirka200/multifora/blob/ad13602d633309fb9faeffc6289db744f73e38ff/app/workers/craft_worker.py) | — | не начато | — | не подтверждён | не применим |
| [app/workers/factory.py](https://github.com/VseMirka200/multifora/blob/ad13602d633309fb9faeffc6289db744f73e38ff/app/workers/factory.py) | — | не начато | — | не подтверждён | не применим |
| [app/workers/file_metadata_worker.py](https://github.com/VseMirka200/multifora/blob/ad13602d633309fb9faeffc6289db744f73e38ff/app/workers/file_metadata_worker.py) | platform/src/worker.rs | реализовано; UI не подключён | CI ожидается | не подтверждён полностью | не применим |
| [app/workers/operation_worker.py](https://github.com/VseMirka200/multifora/blob/ad13602d633309fb9faeffc6289db744f73e38ff/app/workers/operation_worker.py) | platform/src/worker.rs | частично: события, отмена, rename | CI ожидается | не подтверждён полностью | не применим |
| [app/workers/rename_worker.py](https://github.com/VseMirka200/multifora/blob/ad13602d633309fb9faeffc6289db744f73e38ff/app/workers/rename_worker.py) | platform/src/worker.rs | реализовано; UI не подключён | CI ожидается | не подтверждён полностью | не применим |

## Проверяемые сценарии (срезы 01–03)

| Функция | Python | Rust | Реализация | Тест | Функциональный паритет | Визуальный |
| --- | --- | --- | --- | --- | --- | --- |
| 32 формата, алиасы, суффиксы и 4 категории | domain/conversion_formats.py, craft_routes.py | core/formats.rs | да | route_matrix, domain_parity | 5396 строк CI совпали | н/п |
| Очередь: скрытые отметки, все видимые при отсутствии отметок, порядок, исключение папок | ui/queue/selection.py | core/queue.rs | да | domain_parity | проверенные случаи | не проверен |
| PDF/DOCX: порядок источников, ограничения формата, stamps | domain/merge.py | core/merge.rs | план | domain_parity | только план | не проверен |
| Имена Windows, коллизии, свободные суффиксы | services/rename_validation.py, rename_plan.py | core/rename.rs, rename_plan.rs | да | filesystem_parity | проверенные случаи | не проверен |
| Обмен имён, отмена, откат, заблокированное восстановление | services/rename_transaction.py | platform/rename.rs | да | filesystem_parity | проверенные случаи | н/п |
| Конкурентный вывод, пустой результат, очистка | infrastructure/filesystem.py | platform/filesystem.rs | да | filesystem_parity | проверенные случаи | н/п |
| Unicode, относительные, UNC и длинные пути | infrastructure/filesystem.py | core/unicode.rs, platform/paths.rs | да | path_parity, CI 03 | проверенные пути; UNC только лексический | н/п |

| Стандартные правила, маски, legacy JSON, импорт и порядок шаблонов | domain/rename_templates.py, ui/operations/rename/library.py | core/templates.rs, template_library.rs | частично | template_parity; CI 04 (239 случаев) | метаданные, UI и хранение не проверены | не проверен |

| Метаданные, EXIF, размеры, даты, file stamp и natural sort | infrastructure/rename_metadata.py, filesystem.py, domain/file_models.py | platform/metadata.rs, core/files.rs | частично | metadata_parity, operation_contracts, CI 05 ожидается | полный набор Pillow и UI не проверены | н/п |

## Независимые обязательства выпуска

- Все окна, темы, анимации, диалоги и состояния, горячие клавиши и доступность: нужны фактические скриншоты и сценарии Windows.
- Все 6 ArtCraft CLI: команда, версия, лицензии, отмена, ошибки, реальные входные/выходные файлы.
- Сохранение старого профиля, журнал, IPC, Shell/COM, обновление поверх старой установки, чистая Windows, EXE, установщик.
- Полный набор Python-тестов и список файлов design/ остаются эталоном; удаление Python только после доказанного паритета.
