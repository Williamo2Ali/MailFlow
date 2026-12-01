mod archive;
mod background;
mod blocked;
mod commands;
mod db;
mod error;
mod models;
mod notify;
mod oauth;
mod preview;
mod providers;
mod session;
mod sync;
mod time_format;

use tauri::Manager;

pub fn run() {
    tauri::Builder::default()
        // One copy of MailFlow at a time. A second launch would open a second
        // window onto the same SQLite cache and the same credential entries,
        // so it hands the running window back to the user and exits instead.
        // Registered first: the plugin must stop the duplicate before anything
        // else touches the database or the keyring.
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            if let Some(window) = app.get_webview_window("main") {
                let _ = window.unminimize();
                let _ = window.show();
                let _ = window.set_focus();
            }
        }))
        // Remembers the window size and position on this desktop.
        .plugin(tauri_plugin_window_state::Builder::default().build())
        // Native Windows toasts; Rust decides when one is shown.
        .plugin(tauri_plugin_notification::init())
        .setup(|app| {
            // Everything MailFlow knows lives in the app data directory of the
            // current Windows user; nothing is shared between machines.
            let data_dir = app.path().app_data_dir()?;
            std::fs::create_dir_all(&data_dir)?;

            let database = db::Database::open(&data_dir.join("mailflow.db"))?;
            app.manage(database);
            app.manage(session::Session::new());
            // The archive is a second database beside the cache; its connection
            // is opened lazily, so a missing drive never blocks startup.
            app.manage(archive::ArchiveState::new(&data_dir));
            // One sign-in at a time, with a cancel flag the dialog can raise.
            app.manage(oauth::OAuthFlow::new());

            // New mail only reaches the cache through a sync; without this
            // loop the toasts could only appear while someone is clicking.
            background::spawn(app.handle().clone());

            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::list_accounts,
            commands::list_messages,
            commands::cached_messages,
            commands::set_active_account,
            commands::load_more_messages,
            commands::has_more_messages,
            commands::save_message_text,
            commands::message_action,
            commands::block_sender,
            commands::unblock_sender,
            commands::list_blocked_senders,
            commands::empty_trash,
            commands::delete_messages_forever,
            commands::list_labels,
            commands::create_label,
            commands::rename_label,
            commands::set_message_label,
            commands::send_message,
            commands::list_send_reports,
            commands::save_draft,
            commands::draft_details,
            commands::download_attachment,
            commands::preview_attachment,
            commands::open_message_link,
            commands::unsubscribe_message,
            commands::pick_attachments,
            commands::list_browsers,
            commands::pick_browser,
            commands::add_account,
            commands::cancel_add_account,
            commands::remove_account,
            commands::archive_status,
            commands::archive_set_options,
            commands::archive_pick_folder,
            commands::archive_move,
            commands::archive_open_folder,
            commands::archive_verify,
            commands::archive_backup_messages,
            commands::archive_backup_folder,
            commands::archive_list_rules,
            commands::archive_add_rule,
            commands::archive_delete_rule,
            commands::archive_run_rule,
            commands::archive_cancel,
            commands::archive_marks,
            commands::archive_list_messages,
            commands::archive_count_messages,
            commands::archive_get_message,
            commands::archive_save_attachment,
            commands::archive_preview_attachment,
            commands::archive_delete_message,
            commands::archive_clear,
            commands::archive_delete_backup,
            commands::archive_export_mbox,
            commands::notification_settings,
            commands::set_notification_settings,
            commands::test_notification,
        ])
        .run(tauri::generate_context!())
        .expect("failed to start MailFlow");
}
