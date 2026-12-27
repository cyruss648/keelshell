#![cfg_attr(
    all(target_os = "windows", not(debug_assertions)),
    windows_subsystem = "windows"
)]

mod ai_credentials;
mod ai_request_options;
mod ai_settings;
mod app_windows;
mod assistant;
mod batch_commands;
mod command_history;
mod command_palette;
mod command_suggestions;
mod command_text;
mod configuration_recovery;
mod design;
mod directory_compare;
mod emulator;
mod files;
mod i18n;
mod input_guard;
mod jump_host_picker;
mod mcp_bridge;
mod monitor;
#[cfg(target_os = "macos")]
mod native_quit;
mod profile_sync;
mod proxy_editor;
mod runtime_bridge;
mod snippet_editor;
mod snippet_parameters;
mod ssh_bridge;
mod target_parameters;
mod terminal;
mod tunnels;
mod updater;
mod vault_settings;
mod workflow_commands;
mod workspace;

#[cfg(test)]
mod ui_tests;

use keelshell_core::{AppState, StateStore};
use std::sync::Arc;

fn main() {
    if keelshell_ai::run_local_agent_directory_launcher() {
        return;
    }
    if updater::run_update_helper() {
        return;
    }
    let path = match std::env::var_os("KEELSHELL_DATA_DIR") {
        Some(path) => std::path::PathBuf::from(path).join("state.json"),
        None => match StateStore::default_path() {
            Ok(path) => path,
            Err(error) => {
                eprintln!("Cannot resolve application data: {error}");
                std::process::exit(1);
            }
        },
    };
    let runtime = match tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .worker_threads(4)
        .build()
    {
        Ok(runtime) => Arc::new(runtime),
        Err(error) => {
            eprintln!("Cannot start networking runtime: {error}");
            std::process::exit(1);
        }
    };
    let store = Arc::new(StateStore::new(path));
    // Initial disk loading precedes the UI event loop. Subsequent writes use workers.
    let (state, load_error) = match store.load() {
        Ok(state) => (state, None),
        Err(error) => (
            AppState::default(),
            Some(format!(
                "Configuration could not be loaded: {error}. Existing file preserved."
            )),
        ),
    };
    let application = gpui_kit::application().with_assets(application_assets());
    #[cfg(target_os = "macos")]
    let review = match native_quit::prepare() {
        Ok(review) => review,
        Err(error) => {
            eprintln!("Cannot install application quit review: {error}");
            std::process::exit(1);
        }
    };
    application.run(move |cx| {
        #[cfg(target_os = "macos")]
        if let Err(error) = review.verify() {
            eprintln!("Cannot verify application quit review: {error}");
            std::process::exit(1);
        }
        cx.set_app_identity(
            app_windows::APPLICATION_IDENTIFIER,
            app_windows::APPLICATION_NAME,
        );
        gpui_kit::init(cx);
        design::apply_settings(&state.settings, None, cx);
        i18n::set_language(state.settings.language, cx);
        workspace::bind_keys(cx);
        terminal::install_shutdown(cx);
        let opening = app_windows::open(store, state, load_error, runtime, None, cx.to_async());
        cx.spawn(async move |cx| match opening.await {
            Ok(_) => cx.update(|cx| {
                #[cfg(target_os = "macos")]
                native_quit::attach(review, cx);
                cx.activate(true);
            }),
            Err(error) => {
                eprintln!("Unable to open KeelShell: {error}");
                #[cfg(target_os = "macos")]
                review.allow_next_termination();
                cx.update(|cx| cx.quit());
            }
        })
        .detach();
    });
}

// Only the final worker shutdown of an open workspace reaches this point.
// A request to quit or an in-progress cleanup does not authorize termination.
fn finish_quit(cx: &mut gpui_kit::App) {
    #[cfg(target_os = "macos")]
    native_quit::allow_final_exit(cx);
    cx.quit();
}

// Drive the same asynchronous Kit window builder from synchronous test fixtures.
// Release the App borrow before the test executor dispatches foreground tasks.
#[cfg(test)]
fn open_test_window<V: gpui_kit::Render>(
    options: gpui_kit::WindowOptions,
    cx: &gpui_kit::TestAppContext,
    build: impl FnOnce(&mut gpui_kit::Window, &mut gpui_kit::App) -> gpui_kit::Entity<V> + 'static,
) -> gpui_kit::Result<(gpui_kit::AnyWindowHandle, gpui_kit::Entity<V>)> {
    let opening = cx.update(|cx| gpui_kit::open_window(options, cx, build));
    cx.foreground_executor().block_test(opening)
}

// The component-default bundle omits application icons such as split, AI and
// package. Native apps need the full embedded catalog; no network icon fetches.
fn application_assets() -> impl gpui_kit::AssetSource + rust_embed::RustEmbed {
    gpui_kit::assets::AllAssets
}

#[cfg(test)]
mod assets_tests {
    use gpui_kit::{AssetSource, assets::IconName};

    #[test]
    fn application_source_resolves_every_declared_icon_offline() {
        let source = super::application_assets();
        for icon in IconName::ALL {
            let path = icon.path();
            let bytes = source
                .load(&path)
                .unwrap_or_else(|error| panic!("{path}: {error}"))
                .unwrap_or_else(|| panic!("missing embedded icon: {path}"));
            assert!(!bytes.is_empty(), "empty embedded icon: {path}");
            assert!(
                matches!(bytes, std::borrow::Cow::Borrowed(_)),
                "icon must be compiled static bytes, never a registry filesystem read: {path}"
            );
        }
    }
}
