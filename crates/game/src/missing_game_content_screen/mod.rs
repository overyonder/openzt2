//! Last-resort screen shown when the game archives cannot be loaded.
//!
//! It runs in its own small Bevy app because the normal game application never
//! reaches its first frame. The styling mirrors the launcher and the in-game
//! settings overlay so a startup failure still looks like part of OpenZT2.
//!
//! Phones run the game in a short landscape viewport, so the card uses two
//! columns: what to do on the left, what is missing and why on the right. The
//! whole card stays visible at 320 px of height without scrolling.

use bevy::prelude::*;

const BACKGROUND: Color = Color::srgb_u8(0x0B, 0x11, 0x0E);
const SURFACE: Color = Color::srgb_u8(0x12, 0x1A, 0x15);
const SURFACE_DEEP: Color = Color::srgb_u8(0x0B, 0x11, 0x0E);
const BORDER: Color = Color::srgb_u8(0x26, 0x35, 0x2C);
const WARNING: Color = Color::srgb_u8(0xD7, 0xB5, 0x6D);
const WARNING_SOFT: Color = Color::srgb_u8(0x2A, 0x24, 0x17);
const TEXT: Color = Color::srgb_u8(0xF3, 0xF1, 0xE7);
const MUTED: Color = Color::srgb_u8(0xA7, 0xB3, 0xA7);

fn label(text: impl Into<String>, size: f32, color: Color) -> (Text, TextFont, TextColor) {
    (
        Text::new(text.into()),
        TextFont {
            font_size: FontSize::Px(size),
            ..default()
        },
        TextColor(color),
    )
}

fn full_width() -> Node {
    Node {
        width: percent(100.0),
        ..default()
    }
}

fn column() -> Node {
    Node {
        flex_grow: 1.0,
        flex_basis: px(0.0),
        flex_direction: FlexDirection::Column,
        row_gap: px(6.0),
        ..default()
    }
}

pub(super) fn show_missing_game_content_screen(error: &std::io::Error) {
    let mut application = App::new();
    let render_plugin = bevy::render::RenderPlugin {
        render_creation: bevy::render::settings::RenderCreation::Automatic(Box::new(
            bevy::render::settings::WgpuSettings {
                backends: crate::supported_wgpu_backends(),
                ..default()
            },
        )),
        ..default()
    };
    application
        .add_plugins(DefaultPlugins.set(render_plugin).set(WindowPlugin {
            primary_window: Some(Window {
                title: "OpenZT2 — game files unavailable".into(),
                ..default()
            }),
            ..default()
        }))
        .insert_resource(ClearColor(BACKGROUND));
    application.world_mut().spawn(Camera2d);

    let instructions = if cfg!(target_os = "android") {
        "Open the launcher, tap Game files, then Import Game Files folder. \
         Pick the Zoo Tycoon 2 folder that contains Game Files, then start OpenZT2 again."
    } else {
        "Place the OpenZT2 executable in your existing Zoo Tycoon 2 installation folder, \
         next to these files. Then start OpenZT2 again.\n\n\
         If you set OPENZT2_Z2F_PATH, it must point to that folder."
    };
    let manual_copy = if cfg!(target_os = "android") {
        Some(
            "Manual copy: adb push x300_000.z2f \
             /sdcard/Android/data/com.fanomdev.openzt2.v2/files/",
        )
    } else {
        None
    };

    application
        .world_mut()
        .spawn(Node {
            position_type: PositionType::Absolute,
            left: px(0.0),
            top: px(0.0),
            width: percent(100.0),
            height: percent(100.0),
            align_items: AlignItems::Center,
            justify_content: JustifyContent::Center,
            padding: UiRect {
                top: Val::Vh(5.0),
                bottom: Val::Vh(5.0),
                left: px(16.0),
                right: px(16.0),
            },
            ..default()
        })
        .with_children(|root| {
            spawn_missing_card(root, error, instructions, manual_copy);
        });

    application.run();
}

fn spawn_missing_card(
    root: &mut ChildSpawner,
    error: &std::io::Error,
    instructions: &str,
    manual_copy: Option<&str>,
) {
    root.spawn((
        Node {
            width: percent(100.0),
            max_width: px(660.0),
            height: Val::Auto,
            flex_direction: FlexDirection::Column,
            row_gap: px(8.0),
            padding: UiRect::all(px(14.0)),
            border: UiRect::all(px(1.0)),
            border_radius: BorderRadius::all(px(16.0)),
            ..default()
        },
        BackgroundColor(SURFACE),
        BorderColor::all(BORDER),
    ))
    .with_children(|card| {
        card.spawn(Node {
            width: percent(100.0),
            align_items: AlignItems::Center,
            column_gap: px(10.0),
            ..default()
        })
        .with_children(spawn_card_header);

        card.spawn(Node {
            width: percent(100.0),
            flex_direction: FlexDirection::Row,
            align_items: AlignItems::FlexStart,
            column_gap: px(18.0),
            ..default()
        })
        .with_children(|body| {
            body.spawn(column())
                .with_children(|left| spawn_instructions(left, instructions, manual_copy));
            body.spawn(column())
                .with_children(|right| spawn_reference(right, error));
        });
    });
}

fn spawn_card_header(header: &mut ChildSpawner) {
    header
        .spawn((
            Node {
                width: px(30.0),
                height: px(30.0),
                flex_shrink: 0.0,
                align_items: AlignItems::Center,
                justify_content: JustifyContent::Center,
                border_radius: BorderRadius::all(px(15.0)),
                ..default()
            },
            BackgroundColor(WARNING_SOFT),
        ))
        .with_children(|badge| {
            badge.spawn(label("!", 18.0, WARNING));
        });
    header.spawn(label("Game files are unavailable", 22.0, TEXT));
}

fn spawn_instructions(left: &mut ChildSpawner, instructions: &str, manual_copy: Option<&str>) {
    left.spawn((
        full_width(),
        label(
            "OpenZT2 could not load the required game files.",
            13.0,
            MUTED,
        ),
    ));
    left.spawn((full_width(), label(instructions, 14.0, TEXT)));
    if let Some(manual) = manual_copy {
        left.spawn((full_width(), label(manual, 12.0, MUTED)));
    }
}

fn spawn_reference(right: &mut ChildSpawner, error: &std::io::Error) {
    right.spawn((full_width(), label("Required files", 11.0, MUTED)));
    right.spawn((
        full_width(),
        label(z2f::REQUIRED_ARCHIVES.join(", "), 12.0, TEXT),
    ));
    spawn_technical_details(right, error);
    right.spawn((
        full_width(),
        label(
            "Once the files are in place, start OpenZT2 again.",
            12.0,
            MUTED,
        ),
    ));
}

fn spawn_technical_details(parent: &mut ChildSpawner, error: &std::io::Error) {
    parent
        .spawn((
            Node {
                width: percent(100.0),
                padding: UiRect::all(px(10.0)),
                border: UiRect::all(px(1.0)),
                border_radius: BorderRadius::all(px(10.0)),
                flex_direction: FlexDirection::Column,
                row_gap: px(2.0),
                ..default()
            },
            BackgroundColor(SURFACE_DEEP),
            BorderColor::all(BORDER),
        ))
        .with_children(|details| {
            details.spawn(label("Technical details", 11.0, MUTED));
            details.spawn((full_width(), label(error.to_string(), 12.0, MUTED)));
        });
}
