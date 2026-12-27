//! Locates the original Zoo Tycoon 2 `.z2f` archives.

use std::path::PathBuf;

/// Inputs which change how the process is assembled before Bevy starts.
pub(crate) struct GameLaunchConfiguration {
    pub(crate) enabled_z2f_archive_paths: std::io::Result<Vec<PathBuf>>,
}

impl GameLaunchConfiguration {
    /// Reads the executable's enabled content archives.
    ///
    /// # Errors
    ///
    /// Returns an error when the content cannot be read.
    pub(crate) fn read_from_process_arguments() -> std::io::Result<Self> {
        Ok(Self {
            enabled_z2f_archive_paths: find_enabled_z2f_archives(),
        })
    }
}

#[cfg(target_os = "android")]
fn default_z2f_directory() -> std::io::Result<PathBuf> {
    // Android executables live in a read-only app directory; scan the app's
    // writable storage for the original game's `.z2f` archives instead.
    if let Some(app) = bevy::android::ANDROID_APP.get() {
        if let Some(directory) = app
            .external_data_path()
            .or_else(|| app.internal_data_path())
        {
            return Ok(directory);
        }
    }
    std::env::current_dir()
}

#[cfg(not(target_os = "android"))]
fn default_z2f_directory() -> std::io::Result<PathBuf> {
    let executable = std::env::current_exe()?;
    executable
        .parent()
        .map(std::path::Path::to_owned)
        .ok_or_else(|| std::io::Error::other("executable has no parent directory"))
}

fn search_directory() -> std::io::Result<PathBuf> {
    if let Some(path) = std::env::var_os("OPENZT2_Z2F_PATH").map(PathBuf::from) {
        return Ok(path);
    }
    default_z2f_directory()
}

/// Result of looking for the original game's archives, for the front page.
#[derive(Clone, Debug, Default)]
pub(crate) struct ContentScan {
    pub(crate) directory: String,
    /// Every `.z2f` found, in load order.
    pub(crate) archives: Vec<PathBuf>,
    /// Required archive names that were not found.
    pub(crate) missing: Vec<&'static str>,
    /// Set when the directory itself cannot be read.
    pub(crate) error: Option<String>,
}

impl ContentScan {
    pub(crate) fn has_required_archives(&self) -> bool {
        self.error.is_none() && self.missing.is_empty()
    }
}

/// Scans the game-files directory without opening any archive.
pub(crate) fn scan_content() -> ContentScan {
    let mut scan = ContentScan::default();
    let directory = match search_directory() {
        Ok(directory) => directory,
        Err(error) => {
            scan.error = Some(format!("Cannot locate game folder: {error}"));
            return scan;
        }
    };
    scan.directory = directory.display().to_string();
    let entries = match std::fs::read_dir(&directory) {
        Ok(entries) => entries,
        Err(error) => {
            scan.error = Some(format!("Cannot read {}: {error}", directory.display()));
            return scan;
        }
    };
    let mut archives: Vec<PathBuf> = Vec::new();
    for entry in entries {
        match entry {
            Ok(entry) => archives.push(entry.path()),
            Err(error) => {
                scan.error = Some(format!("Cannot read {}: {error}", directory.display()));
                return scan;
            }
        }
    }
    // NOTE: do not require `path.is_file()`. On Android (FUSE scoped storage),
    // `stat()` on files placed inside the app's own `Android/data/.../files`
    // directory can report `false` even though the app can read them. Require
    // the `.z2f` extension only, and let `ArchiveSet::open` report a genuine
    // read failure with a clear "Cannot open ..." error.
    archives.retain(|path| {
        path.extension()
            .is_some_and(|extension| extension.eq_ignore_ascii_case("z2f"))
    });
    archives.sort_by(|left, right| {
        let key = |path: &std::path::Path| {
            let name = path
                .file_name()
                .map(|name| name.to_string_lossy().to_ascii_lowercase())
                .unwrap_or_default();
            let base_archive = name
                .strip_prefix('x')
                .and_then(|name| name.strip_suffix(".z2f"))
                .is_some_and(|name| {
                    name.bytes()
                        .all(|byte| byte.is_ascii_digit() || byte == b'_')
                });
            (!base_archive, name)
        };
        key(left).cmp(&key(right))
    });
    scan.missing = z2f::REQUIRED_ARCHIVES
        .iter()
        .filter(|required| {
            !archives.iter().any(|path| {
                path.file_name()
                    .is_some_and(|name| name.eq_ignore_ascii_case(required))
            })
        })
        .copied()
        .collect();
    scan.archives = archives;
    scan
}

pub(crate) fn find_enabled_z2f_archives() -> std::io::Result<Vec<PathBuf>> {
    let scan = scan_content();
    if let Some(error) = scan.error {
        return Err(std::io::Error::new(std::io::ErrorKind::NotFound, error));
    }
    if !scan.missing.is_empty() {
        return Err(std::io::Error::new(
            std::io::ErrorKind::NotFound,
            format!(
                "Missing: {}\nSearched: {}",
                scan.missing.join(", "),
                scan.directory,
            ),
        ));
    }
    Ok(scan.archives)
}
