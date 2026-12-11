#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod callback;
mod chat;
mod credentials;
mod kick;
mod remembered;
mod shell;
mod sign_in;
#[cfg(windows)]
mod single_instance;
mod twitch;
mod workspace;

use std::{ffi::OsString, path::PathBuf, sync::Arc};
use tauri::{Builder, Manager, Runtime};

fn desktop_commands<R: Runtime>(builder: Builder<R>) -> Builder<R> {
    let commands: fn(tauri::ipc::Invoke<R>) -> bool = tauri::generate_handler![
        kick::accounts::kick_account_status,
        kick::accounts::kick_sign_in,
        kick::accounts::cancel_kick_sign_in,
        kick::accounts::select_kick_account,
        kick::accounts::remove_kick_account,
        kick::channels::search_kick_channels,
        kick::channels::get_kick_channel_streams,
        kick::channels::get_kick_profile_avatars,
        kick::channels::set_kick_chat_selection,
        kick::channels::open_kick_channel,
        kick::channels::close_kick_channel,
        kick::channels::emotes::get_kick_default_emotes,
        kick::channels::sending::send_kick_chat_message,
        sign_in::twitch_device_sign_in,
        sign_in::copy_sign_in_link,
        sign_in::cancel_sign_in,
        sign_in::observe_account,
        sign_in::remove_account,
        sign_in::list_saved_accounts,
        sign_in::select_saved_account,
        sign_in::remove_inactive_account,
        chat::directory::search_twitch_channels,
        chat::directory::get_channel_streams,
        chat::directory::get_chat_badges,
        chat::directory::get_profile_avatars,
        chat::directory::get_chatter_profile,
        chat::irc::decode_archived_messages,
        chat::irc::decode_recent_messages,
        chat::seven_tv::get_seven_tv_emotes,
        chat::seven_tv::personal::get_personal_seven_tv_emotes,
        chat::seven_tv::personal::get_kick_personal_seven_tv_emotes,
        chat::seven_tv::presence::watch_seven_tv_channels,
        chat::better_ttv::get_better_ttv_emotes,
        chat::franker_face_z::get_franker_face_z_emotes,
        chat::directory::get_viewer_emotes,
        chat::seven_tv::get_seven_tv_set,
        chat::list_joined_channels,
        chat::notepad::get_notepad,
        chat::notepad::edit_notepad,
        chat::filters::get_chat_filters,
        chat::filters::save_chat_filters,
        chat::get_chat_appearance,
        chat::save_chat_appearance,
        chat::get_emote_usage,
        chat::statistics::get_chat_statistics,
        chat::statistics::set_chat_focused,
        chat::record_emote_usage,
        chat::update_joined_channel_profile,
        chat::move_joined_channel,
        shell::open_chat_link,
        chat::set_local_slow_mode,
        chat::set_channel_preference,
        chat::edit_stream_link,
        chat::leave_channel,
        chat::open_channel,
        chat::open_guest_channel,
        chat::close_channel,
        chat::send_chat_message,
        chat::retry_chat_sending,
        chat::whispers::observe_whispers,
        chat::whispers::resolve_whisper_recipient,
        chat::whispers::send_whisper,
        chat::name_color::viewer_chat_color,
        shell::stream_window::fit_stream_window,
        shell::sidebar_tooltip::set_sidebar_tooltip,
        shell::channel_menu::set_channel_menu,
        shell::channel_menu::present_channel_menu,
        shell::stream_link_pane::set_stream_link_pane,
        shell::user_scripts::get_user_scripts,
        shell::user_scripts::edit_user_scripts,
        shell::play_mention_sound,
        shell::notify_go_live,
        shell::notify_category_change,
    ];

    builder
        .manage(shell::sidebar_tooltip::SidebarTooltip::default())
        .manage(chat::whispers::InboxListener::default())
        .manage(chat::seven_tv::presence::PresenceListener::default())
        .invoke_handler(move |invoke| {
            // Only the local app view owns chat, account and window commands.
            if invoke.message.webview_ref().label() != "main" {
                invoke
                    .resolver
                    .reject("This webview has no access to Twigchat commands.");
                return true;
            }
            commands(invoke)
        })
}

fn desktop_storage(
    mut directory: PathBuf,
    client_id: &str,
    mut arguments: impl Iterator<Item = OsString>,
) -> Result<(workspace::Workspace, credentials::WindowsCredentials), &'static str> {
    let mut credential_key = client_id.to_owned();
    if arguments.any(|arg| arg == "--acceptance-run") {
        let run = arguments
            .next()
            .and_then(|arg| arg.into_string().ok())
            .filter(|id| id.len() == 32 && id.bytes().all(|byte| byte.is_ascii_hexdigit()))
            .ok_or("Pass a 32-digit hexadecimal run ID after --acceptance-run.")?;
        let run = run.to_ascii_lowercase();
        directory = directory.join("acceptance").join(&run);
        credential_key = format!("acceptance/{run}/{client_id}");
    }
    let vault = credentials::WindowsCredentials::new(&credential_key, directory.clone());
    Ok((workspace::Workspace::new(directory), vault))
}

fn main() {
    let builder = Builder::default();
    #[cfg(windows)]
    let builder = builder.plugin(tauri_plugin_updater::Builder::new().build());
    #[cfg(windows)]
    let builder = single_instance::install(builder);

    desktop_commands(builder)
        .setup(|app| {
            #[cfg(windows)]
            single_instance::restore_if_requested(app.handle());
            let client_id = std::env::var("TWIGCHAT_TWITCH_CLIENT_ID")
                .ok()
                .filter(|id| !id.trim().is_empty())
                .or_else(|| option_env!("TWIGCHAT_TWITCH_CLIENT_ID").map(str::to_owned))
                .ok_or("Missing public Twitch application ID.")?;
            let (workspace, vault) = desktop_storage(
                app.path().app_local_data_dir()?,
                &client_id,
                std::env::args_os().skip(1),
            )?;
            let workspace = Arc::new(workspace);
            app.manage(workspace.clone());
            let kick_accounts =
                Arc::new(kick::KickAccounts::new(workspace.directory().to_owned())?);
            let kick_channels = kick::channels::KickChannels::new()?;
            kick_channels.recover_subscriptions(workspace.clone(), kick_accounts.clone());
            app.manage(kick_channels);
            app.manage(kick_accounts);
            app.manage(kick::webhook::KickWebhook::new(
                workspace.directory().to_owned(),
            ));
            let handle = app.handle().clone();
            tauri::async_runtime::spawn(async move {
                let personal = handle.state::<Arc<kick::KickAccounts>>().has_personal_app();
                handle
                    .state::<kick::webhook::KickWebhook>()
                    .restore(personal.unwrap_or(false))
                    .await;
            });
            app.manage(shell::stream_link_pane::StreamLinkPane::new(
                workspace.browser_profiles(),
            ));
            if let Some(window) = app.get_window("main") {
                shell::stream_window::install(&window, workspace.clone())?;
            }
            app.manage(chat::Chat::new(client_id.clone(), workspace)?);
            let remembered = remembered::RememberedAccount::new(
                twitch::Twitch::new(client_id)?,
                Arc::new(vault),
            );
            let accounts = Arc::new(sign_in::Accounts::new(remembered));
            app.manage(accounts.clone());
            if let Some(window) = app.get_window("main") {
                let account = accounts.clone();
                let mut changes = account.remembered.observe();
                tauri::async_runtime::spawn(async move {
                    while changes.changed().await.is_ok() {
                        window
                            .state::<shell::stream_link_pane::StreamLinkPane>()
                            .close_stale(&window, &account)
                            .await;
                    }
                });
            }
            tauri::async_runtime::spawn(async move { accounts.remembered.maintain().await });
            Ok(())
        })
        .build(tauri::generate_context!())
        .expect("could not build Twigchat")
        .run(|app, event| {
            if let tauri::RunEvent::Exit = event {
                app.state::<chat::Chat>().finish_chat_time();
            }
        });
}
