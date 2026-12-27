#[cfg(target_os = "android")]
mod android_diagnostics;
#[cfg(feature = "dev-tools")]
mod diagnostics;

mod front_page;
mod in_game_settings;
mod launch;
mod missing_game_content_screen;
#[cfg(feature = "mod-audit")]
mod mod_audit;
mod openzt2_game_plugin_group;
mod render_scheduling;

use bevy::{
    asset::{io::AssetSourceId, AssetApp, AssetPlugin},
    picking::mesh_picking::MeshPickingSettings,
    prelude::*,
    render::{
        settings::{Backends, RenderCreation, WgpuFeatures, WgpuSettings},
        RenderPlugin,
    },
    window::{ExitCondition, WindowResolution},
};
use launch::GameLaunchConfiguration;
use openzt2_game_assets::application_lifecycle::GamePhase;
use openzt2_game_assets::openzt2_asset_loading_plugin_group::OpenZt2AssetLoadingPluginGroup;
use openzt2_game_plugin_group::OpenZt2GamePluginGroup;
use openzt2_world_state::application_schedule::FixedGameSet;
use openzt2_world_state::application_schedule::GameSet;

/// Reads the executable arguments, assembles the Bevy application, and runs
/// OpenZT2 until its normal application exit.
///
/// # Errors
///
/// Returns an error when launch arguments, game archives or the user data
/// directory cannot be read.
pub fn run_game_application_from_process_arguments() -> std::io::Result<()> {
    // Android runs the launcher and the game in separate processes because a
    // process can only own one winit event loop. The launcher always shows the
    // front page; Play starts `GameActivity` (a different process), whose entry
    // point lands here with the game flag set.
    #[cfg(target_os = "android")]
    if !android_game_process() {
        front_page::run_front_page();
        return Ok(());
    }
    #[cfg(target_os = "android")]
    log_stage("game process confirmed; reading launch configuration");
    let launch_configuration = launch::GameLaunchConfiguration::read_from_process_arguments()?;
    #[cfg(target_os = "android")]
    match &launch_configuration.enabled_z2f_archive_paths {
        Ok(paths) => log_stage(&format!("found {} game archives", paths.len())),
        Err(error) => log_stage(&format!("game archive error: {error}")),
    }
    run_game_application(launch_configuration)
}

/// Native-activity entry point used when this crate is built as an Android
/// `cdylib`. Bevy's macro emits the `android_main` symbol that the
/// `android-activity` runtime calls.
#[bevy::prelude::bevy_main]
fn main() {
    #[cfg(target_os = "android")]
    install_android_crash_logging();
    #[cfg(target_os = "android")]
    log_stage("native entry reached");
    // A panic must never unwind into the NativeActivity C caller: that aborts
    // the whole process with no chance to show the log. Catch it here, record
    // it, and exit the entry point normally so the launcher stays alive and
    // the first screen can show what failed.
    let result = std::panic::catch_unwind(run_game_application_from_process_arguments);
    match result {
        Ok(Ok(())) => {}
        Ok(Err(error)) => {
            eprintln!("OpenZT2 exited: {error}");
            #[cfg(target_os = "android")]
            append_android_crash_log(&format!("OpenZT2 exited: {error}\n"));
        }
        Err(payload) => {
            let message = if let Some(text) = payload.downcast_ref::<&str>() {
                (*text).to_string()
            } else if let Some(text) = payload.downcast_ref::<String>() {
                text.clone()
            } else {
                "unknown panic".to_string()
            };
            eprintln!("OpenZT2 panic caught: {message}");
            #[cfg(target_os = "android")]
            append_android_crash_log(&format!("OpenZT2 panic caught: {message}\n"));
        }
    }
}

/// True inside `GameActivity`'s process, false for the launcher process.
///
/// Read from `/proc/self/cmdline` instead of JNI: on the winit thread
/// `FindClass` only sees the system class loader, so the app's own classes
/// cannot be looked up there.
#[cfg(target_os = "android")]
fn android_game_process() -> bool {
    // GameActivity runs in the `:game` process and writes `game-mode.txt`
    // into the app files folder before the native library loads. Accept
    // either signal: the process name in /proc/self/cmdline, or the marker
    // file. Both are checked because OEM builds differ in cmdline content.
    if let Ok(cmdline) = std::fs::read("/proc/self/cmdline") {
        if cmdline
            .split(|byte| *byte == 0)
            .any(|arg| arg.windows(5).any(|window| window == b":game"))
        {
            return true;
        }
    }
    if let Some(mut marker) = android_crash_log_path() {
        marker.set_file_name("game-mode.txt");
        if marker.exists() {
            return true;
        }
    }
    log_stage("game process check failed: no :game in cmdline and no marker file");
    false
}

/// Android file that receives panics and startup errors, so a crash can be
/// diagnosed without a USB connection.
#[cfg(target_os = "android")]
pub(crate) fn android_crash_log_path() -> Option<std::path::PathBuf> {
    bevy::android::ANDROID_APP.get().and_then(|app| {
        app.external_data_path()
            .or_else(|| app.internal_data_path())
            .map(|directory| directory.join("openzt2-crash.log"))
    })
}

#[cfg(target_os = "android")]
pub(crate) fn append_android_crash_log(message: &str) {
    use std::io::Write;

    if let Some(path) = android_crash_log_path() {
        if let Some(parent) = path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        if let Ok(mut file) = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(&path)
        {
            let _ = writeln!(file, "{message}");
            let _ = file.flush();
        }
    }
}

#[cfg(target_os = "android")]
fn install_android_crash_logging() {
    let default_hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        // Write the panic message first. A backtrace can itself fail on a
        // stripped release library; the message must reach the file.
        append_android_crash_log(&format!("OpenZT2 panic\n{info}\n"));
        let backtrace = std::backtrace::Backtrace::force_capture();
        append_android_crash_log(&format!("backtrace:\n{backtrace}\n"));
        default_hook(info);
    }));
}

/// Writes one progress marker to the crash log, so the first screen can show
/// the last step the game reached before it closed.
#[cfg(target_os = "android")]
pub(crate) fn log_stage(stage: &str) {
    append_android_crash_log(&format!("[stage] {stage}\n"));
}

#[cfg(not(target_os = "android"))]
fn log_stage(_stage: &str) {}

fn run_game_application(launch_configuration: GameLaunchConfiguration) -> std::io::Result<()> {
    let GameLaunchConfiguration {
        enabled_z2f_archive_paths,
    } = launch_configuration;
    let mut game_application = App::new();
    render_scheduling::configure(&mut game_application);

    let content_result = enabled_z2f_archive_paths.and_then(|paths| {
        #[cfg(target_os = "android")]
        ensure_default_loose_ui_documents(&paths);
        add_enabled_z2f_archives_as_default_asset_source(&mut game_application, paths)
    });
    if let Err(error) = content_result {
        #[cfg(target_os = "android")]
        log_stage(&format!("content error: {error}"));
        // No winit app has run yet, so the missing-content screen can own the
        // event loop and show the precise error instead of a silent close.
        missing_game_content_screen::show_missing_game_content_screen(&error);
        return Err(error);
    }
    let original_saves =
        openzt2_game_assets::original_saved_game_source::OriginalSavedGameSources::new(
            2 * 1024 * 1024 * 1024,
        );
    game_application.register_asset_source("original-saves", original_saves.asset_source());
    game_application.insert_resource(original_saves);
    let saved_worlds = openzt2_game_assets::saved_world_asset_source::SavedWorldAssetSource::new(
        2 * 1024 * 1024 * 1024,
    );
    game_application.register_asset_source("saved-worlds", saved_worlds.asset_source());
    game_application.insert_resource(saved_worlds);
    add_game_persistence_directories(&mut game_application)?;
    add_default_bevy_platform_plugins(&mut game_application);
    add_openzt2_game_states_and_update_schedules(&mut game_application);
    // Hanabi's compute pipelines need 5-6 storage buffers per stage. Android
    // GLES exposes 4, and wgpu aborts the app when a layout exceeds that, so
    // only its asset type and loader are registered there. Effects stay
    // dormant instead of taking the whole game down.
    #[cfg(target_os = "android")]
    game_application
        .init_asset::<bevy_hanabi::EffectAsset>()
        .init_asset_loader::<bevy_hanabi::EffectAssetLoader>();
    #[cfg(not(target_os = "android"))]
    game_application.add_plugins(bevy_hanabi::HanabiPlugin);
    game_application
        .add_plugins(avian3d::prelude::PhysicsPlugins::default())
        .add_plugins(OpenZt2AssetLoadingPluginGroup)
        .add_plugins(OpenZt2GamePluginGroup)
        .add_plugins(in_game_settings::InGameSettingsPlugin);
    add_developer_diagnostics_when_enabled(&mut game_application);
    #[cfg(target_os = "android")]
    game_application.add_systems(Startup, || log_stage("Startup systems ran"));
    #[cfg(target_os = "android")]
    let rendered_frames = android_diagnostics::RenderedFrames::default();
    #[cfg(target_os = "android")]
    android_diagnostics::add_systems(&mut game_application, rendered_frames.clone());
    #[cfg(feature = "mod-audit")]
    mod_audit::install(&mut game_application);
    execute_short_main_world_systems_without_per_system_task_dispatch(&mut game_application);
    execute_short_render_world_systems_without_per_system_task_dispatch(&mut game_application);
    #[cfg(target_os = "android")]
    log_stage("plugins added; starting app.run()");
    let app_exit = game_application.run();
    #[cfg(target_os = "android")]
    android_diagnostics::log_exit(&app_exit, rendered_frames.count());
    if app_exit.is_error() {
        Err(std::io::Error::other(
            "game application exited with an error",
        ))
    } else {
        Ok(())
    }
}

fn execute_short_render_world_systems_without_per_system_task_dispatch(app: &mut App) {
    use bevy::{
        core_pipeline::schedule::{Core2d, Core3d},
        ecs::schedule::{ScheduleLabel, SingleThreadedExecutor},
        render::{renderer::RenderGraph, ExtractSchedule, RenderApp},
    };

    // Preserve the render thread, query-level parallelism and topological
    // command order without dispatching each short pass to another worker.
    let render_app = app.sub_app_mut(RenderApp);
    for label in [
        ExtractSchedule.intern(),
        // macOS needs Bevy's multi-threaded executor to move NonSend
        // `create_surfaces` onto the main thread; NSView access panics elsewhere.
        #[cfg(not(target_vendor = "apple"))]
        bevy::render::Render.intern(),
        RenderGraph.intern(),
        Core3d.intern(),
        Core2d.intern(),
    ] {
        render_app.edit_schedule(label, |schedule| {
            schedule.set_executor(SingleThreadedExecutor::default());
            // Extraction's commands belong to the render world and are applied
            // later by apply_extract_commands, unlike the render schedules.
            schedule.set_apply_final_deferred(label != ExtractSchedule.intern());
        });
    }
}

fn execute_short_main_world_systems_without_per_system_task_dispatch(app: &mut App) {
    use bevy::ecs::schedule::{ScheduleLabel, SingleThreadedExecutor};

    // These schedules contain many short, ordered systems. Run their outer
    // dispatch inline; parallel queries, asset tasks and the render thread keep
    // using Bevy's task pools. Schedule dependency ordering is unchanged.
    for label in [
        First.intern(),
        PreUpdate.intern(),
        Update.intern(),
        Last.intern(),
        FixedFirst.intern(),
        FixedPreUpdate.intern(),
        FixedUpdate.intern(),
        FixedPostUpdate.intern(),
        FixedLast.intern(),
    ] {
        app.edit_schedule(label, |schedule| {
            schedule.set_executor(SingleThreadedExecutor::default());
            schedule.set_apply_final_deferred(true);
        });
    }
}

/// Writes the loose `ztapp4.xml` application-root UI document next to the
/// archives when the installation does not ship one.
///
/// The authored UI needs this file for the tooltip root it declares. The
/// Ultimate Collection archives contain `UI/layout/mainmenu.xml` but no
/// `ztapp4.xml`, so its absence otherwise fails the main-menu load with
/// "has no source document for role ApplicationRoot".
#[cfg(target_os = "android")]
fn ensure_default_loose_ui_documents(archive_paths: &[std::path::PathBuf]) {
    const DEFAULT_ZAPP4: &str = include_str!("../assets/ztapp4.xml");
    let Some(installation_directory) = archive_paths.first().and_then(|path| path.parent()) else {
        return;
    };
    let path = installation_directory.join("ztapp4.xml");
    if path.exists() {
        return;
    }
    if let Err(error) = std::fs::write(&path, DEFAULT_ZAPP4) {
        log_stage(&format!("could not write default ztapp4.xml: {error}"));
    } else {
        log_stage("wrote default ztapp4.xml");
    }
}

fn add_enabled_z2f_archives_as_default_asset_source(
    game_application: &mut App,
    enabled_archive_paths: Vec<std::path::PathBuf>,
) -> std::io::Result<()> {
    let (asset_source, asset_archives) =
        openzt2_game_assets::asset_source::create_bevy_asset_source_for_enabled_z2f_archives(
            enabled_archive_paths,
        )?;
    game_application.register_asset_source(AssetSourceId::Default, asset_source);
    game_application.insert_resource(asset_archives);
    Ok(())
}

fn add_game_persistence_directories(game_application: &mut App) -> std::io::Result<()> {
    let data_directory = default_user_data_directory()?.join("openzt2");
    game_application.insert_resource(
        openzt2_session::persistence::persistence_filesystem_paths::PersistenceFilesystemPaths::new(
            data_directory,
        ),
    );
    Ok(())
}

/// User data directory used for saves and settings.
///
/// Android app processes have no `$HOME`, so the XDG lookup that `dirs`
/// performs returns `None` there. Use the app's own storage instead.
#[cfg(target_os = "android")]
fn default_user_data_directory() -> std::io::Result<std::path::PathBuf> {
    if let Some(app) = bevy::android::ANDROID_APP.get() {
        if let Some(directory) = app
            .internal_data_path()
            .or_else(|| app.external_data_path())
        {
            return Ok(directory);
        }
    }
    std::env::current_dir()
}

#[cfg(not(target_os = "android"))]
fn default_user_data_directory() -> std::io::Result<std::path::PathBuf> {
    dirs::data_dir()
        .ok_or_else(|| std::io::Error::other("could not locate the user data directory"))
}

/// Bevy's log plugin, with the Android crash-log layer attached.
///
/// Both processes render with wgpu, so both need the renderer's warnings and
/// validation errors written next to the stage markers.
fn platform_log_plugin() -> bevy::log::LogPlugin {
    #[allow(unused_mut, reason = "only Android replaces the default layer")]
    let mut log_plugin = bevy::log::LogPlugin::default();
    #[cfg(target_os = "android")]
    {
        log_plugin.custom_layer = android_diagnostics::crash_log_layer;
    }
    log_plugin
}

fn add_default_bevy_platform_plugins(game_application: &mut App) {
    let launcher_settings = front_page::FrontPageSettings::load_or_default();
    let default_plugins = DefaultPlugins
        .set(platform_log_plugin())
        .set(
            bevy::gltf::GltfPlugin::default()
                .add_custom_vertex_attribute(
                    "UV_2",
                    openzt2_game_assets::model::custom_vertex_attributes::ATTRIBUTE_UV_2,
                )
                .add_custom_vertex_attribute(
                    "UV_EFFECTS",
                    openzt2_game_assets::model::custom_vertex_attributes::ATTRIBUTE_UV_EFFECTS,
                )
                .add_custom_vertex_attribute(
                    "AUXILIARY_VECTOR",
                    openzt2_game_assets::model::custom_vertex_attributes::ATTRIBUTE_AUXILIARY_VECTOR,
                )
                .add_custom_vertex_attribute(
                    "BIOME_INDEX",
                    openzt2_game_assets::model::custom_vertex_attributes::ATTRIBUTE_BIOME_INDEX,
                )
                .add_custom_vertex_attribute(
                    "GROUND_COVER",
                    openzt2_game_assets::model::custom_vertex_attributes::ATTRIBUTE_GROUND_COVER,
                )
                .add_custom_vertex_attribute(
                    "WATER_TYPE",
                    openzt2_game_assets::model::custom_vertex_attributes::ATTRIBUTE_WATER_TYPE,
                ),
        )
        .set(RenderPlugin {
            render_creation: RenderCreation::Automatic(Box::new(WgpuSettings {
                features: supported_wgpu_features(),
                backends: supported_wgpu_backends(),
                ..default()
            })),
            ..default()
        })
        .set(AssetPlugin {
            watch_for_changes_override: Some(true),
            ..default()
        })
        .set(WindowPlugin {
            // Diagnostic captures are genuine offscreen renders: creating
            // a hidden native window still registers compositor surface
            // state and can disrupt the user's desktop.
            // Keep a logical primary window for UI layout and camera systems
            // during offscreen capture. Winit is disabled below, so this ECS
            // window can never become a compositor/native window.
            primary_window: Some(Window {
                title: "OpenZT2".into(),
                resolution: WindowResolution::new(1600, 900),
                present_mode: front_page::launcher_present_mode(launcher_settings),
                ..default()
            }),
            exit_condition: ExitCondition::OnAllClosed,
            ..default()
        });
    game_application.add_plugins(default_plugins);
    game_application.insert_resource(front_page::launcher_winit_settings(launcher_settings));
    game_application.insert_resource(front_page::quality_graphics_settings(
        launcher_settings.quality,
    ));
    game_application.insert_resource(front_page::launcher_audio_settings(launcher_settings));
    game_application.insert_resource(launcher_settings.camera_input_tuning());
    game_application.insert_resource(in_game_settings::InGameSettings::new(launcher_settings));
    game_application.insert_resource(front_page::LauncherUiScale(front_page::launcher_ui_scale(
        launcher_settings,
    )));
    game_application.add_systems(Startup, front_page::apply_launcher_ui_scale);
    game_application.insert_resource(MeshPickingSettings {
        require_markers: true,
        ..default()
    });
}

/// GPU features to require from the adapter.
///
/// Bevy's default `Functionality` priority already enables every feature the
/// adapter reports, so the list here only exists to force features that must
/// not be missed. `POLYGON_MODE_LINE` backs wireframe debug drawing on
/// desktop; several mobile drivers do not expose `fillModeNonSolid`, and
/// `request_device` fails when a requested feature is unsupported. Android
/// therefore requests nothing extra instead of risking device creation.
#[cfg(target_os = "android")]
pub(crate) const fn supported_wgpu_features() -> WgpuFeatures {
    WgpuFeatures::empty()
}

#[cfg(not(target_os = "android"))]
pub(crate) fn supported_wgpu_features() -> WgpuFeatures {
    WgpuFeatures::TEXTURE_ADAPTER_SPECIFIC_FORMAT_FEATURES | WgpuFeatures::POLYGON_MODE_LINE
}

/// wgpu backends to consider, or `None` to keep the platform default.
///
/// Exactly one backend is requested on Android. Asking for Vulkan *and* GL
/// makes wgpu connect the `ANativeWindow` to Vulkan while enumerating, and the
/// GLES fallback then fails with `EGL_BAD_ALLOC` ("already connected to another
/// API"), which kills the app on startup. GLES 3.x is present on every Android
/// device and uses the same drivers the platform compositor uses, so it is the
/// single backend here.
#[cfg(target_os = "android")]
pub(crate) const fn supported_wgpu_backends() -> Option<Backends> {
    Some(Backends::GL)
}

#[cfg(not(target_os = "android"))]
pub(crate) const fn supported_wgpu_backends() -> Option<Backends> {
    None
}

fn add_openzt2_game_states_and_update_schedules(game_application: &mut App) {
    game_application
        .init_state::<GamePhase>()
        .insert_resource(Time::<Fixed>::from_hz(30.0))
        .insert_resource(Time::<Virtual>::from_max_delta(
            std::time::Duration::from_millis(250),
        ))
        .configure_sets(
            Update,
            (
                GameSet::Input,
                GameSet::Intent,
                GameSet::Ui,
                GameSet::Presentation,
                GameSet::Diagnostics,
            )
                .chain(),
        )
        .configure_sets(
            FixedUpdate,
            (
                FixedGameSet::Clock,
                FixedGameSet::Think,
                FixedGameSet::Navigate,
                FixedGameSet::Act,
                FixedGameSet::Economy,
                FixedGameSet::Cleanup,
            )
                .chain()
                .run_if(in_state(GamePhase::InGame))
                .run_if(
                    openzt2_world_state::simulation_time::simulation_control_queries::simulation_is_running,
                ),
        );
}

fn add_developer_diagnostics_when_enabled(game_application: &mut App) {
    // Bevy's remote protocol on 127.0.0.1:15702, for inspecting a running game.
    #[cfg(feature = "remote")]
    game_application.add_plugins((
        bevy::remote::RemotePlugin::default(),
        bevy::remote::http::RemoteHttpPlugin::default(),
    ));
    #[cfg(feature = "dev-tools")]
    game_application.add_plugins(diagnostics::OpenZt2DeveloperDiagnosticsPlugin);
    #[cfg(not(feature = "dev-tools"))]
    let _ = game_application;
}
