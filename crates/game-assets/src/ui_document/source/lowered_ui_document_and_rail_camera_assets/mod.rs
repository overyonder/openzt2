//! UI and rail-camera assets produced from one Blue Fang UI source.

use openzt2_game_data::{scene_prefab::ScenePrefabDocument, ui_document::document::UiDocument};

pub(in crate::ui_document) struct LoweredUiDocumentAndRailCameraAssets {
    pub(in crate::ui_document) documents: Vec<UiDocument>,
    pub(in crate::ui_document) rail_cameras: Vec<(String, ScenePrefabDocument)>,
}
