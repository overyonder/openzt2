# Android build notes

> Read [`AGENTS.md`](AGENTS.md) before changing anything. It is the binding
> rule set: no change may make the app crash, every APK must be launched on
> API 26 and API 30 emulators before publishing, and no unrelated or
> AI-slop changes.

This tree is `fanomdev/openzt2` at upstream `1.2.1-beta` with a minimal Android port.

## Changes from upstream

- `Cargo.toml`: added Bevy's `android-native-activity` feature.
- `crates/game/Cargo.toml`: added a `cdylib` library target (`libopenzt2.so`).
- `crates/game/src/lib.rs`: added `#[bevy_main] fn main()` for the Android native activity.
- `crates/d3d9-effects/build.rs`: on Android, skip the flake-provided native libraries.
- `crates/d3d9-effects/src/android_stubs.rs` (new): Rust implementations of the
  78 native ABI symbols. They report failure instead of translating shaders.

Desktop and macOS builds are unchanged: they still use the native vkd3d-shader
and MojoShader libraries from the project flake.

## Toolchain (installed user-locally on this machine)

- Rust 1.97.1 with `aarch64-linux-android` and `x86_64-linux-android` targets
- Android SDK 35, build-tools 35.0.0, NDK 27.2.12479018, platform-tools (adb)
- JDK 21, cargo-ndk 4.1.2

## Build

```sh
bash /tmp/opencode/openzt2-apk/build-abi.sh arm64-v8a
bash /tmp/opencode/openzt2-apk/build-abi.sh x86_64
bash /tmp/opencode/openzt2-apk/package-apk.sh
```

The APK is assembled directly with `aapt2`, `zipalign` and `apksigner`
(no Gradle). It uses the framework `android.app.NativeActivity` and loads
`libopenzt2.so`.

## In-app update check (build 48 and later)

- `LauncherActivity` asks `https://api.github.com/repos/fanomdev/openzt2/releases/latest`
  once when the launcher resumes (at most every 10 minutes) and when the user
  taps **Diagnostics → Check for updates**. It needs the `INTERNET` permission.
- The remote build number is the number after `-v` at the end of the release
  tag (`android-arm64-v1.2.1-v<N>`). The installed build is the package
  `versionCode`.
- Remote build > installed build shows the **Update available** card on Home.
  Its **Download update** button opens the release asset whose name starts
  with `openzt2-arm64-` or `openzt2-x86_64-` for the device ABI, preferring
  `-small.apk`; if no asset matches it opens the release page. Nothing is
  downloaded or installed by the app itself.
- Draft releases and pre-releases are ignored by GitHub's "latest" endpoint,
  so publish releases normally for the button to appear.

## Important limitations

1. **Shader backend is partially stubbed on Android.** The original game's D3D9
   effects cannot be fully translated without porting vkd3d-shader and
   MojoShader to Android, so effect-driven materials can still appear
   untextured/black. The APK builds, installs, loads textures and runs
   in-world.
2. **Some animations are static**, including the globe and animals.
3. **Game files are not bundled.** Zoo Tycoon 2 Ultimate Collection archives
   must be supplied separately; without them the app shows the missing-content
   screen. On Android there is no file picker wired up yet.
4. **Touch UI is not fully adapted.** Bevy's `touch` feature is enabled, but the
   authored desktop UI is not laid out for phone screens.

This is a working but incomplete mobile port.

## Packaging rules that matter

- Native libraries **must** be stored as `lib/<abi>/libopenzt2.so`. Storing them
  at `arm64-v8a/libopenzt2.so` (the archive root) makes the install succeed while
  the app dies at launch with an unsatisfied-link error, because Android only
  extracts libraries from `lib/<abi>/`. `package-apk.sh` copies them into
  `apkroot/lib/<abi>/` and zips that directory.
- Align with `zipalign -P 16` so the uncompressed `.so` is usable on Android 15+
  devices with 16 KB pages (the NDK 27 linker already emits `0x4000` segment
  alignment).
- `android:extractNativeLibs="true"` is set in the manifest.

## Android runtime paths

- `.z2f` discovery: `OPENZT2_Z2F_PATH`, then the app external files directory,
  then its internal data directory.
- Saves/settings: app internal data directory (`dirs::data_dir()` is `None` on
  Android because there is no `$HOME`).
- Crash diagnostics:
  `/sdcard/Android/data/com.fanomdev.openzt2.v2/files/openzt2-crash.log`.
  The file is written by three sources, in the order they happen:
  1. `[stage] ...` progress markers from the launcher, `GameActivity` and the
     Rust entry point, ending with `app.run() returned <AppExit> after N
     frames`.
  2. `[diag] ...` facts about the GPU: adapter name/backend/driver, device
     limits, device features, downlevel capabilities and the render start.
  3. The app's own `tracing` stream, mirrored from logcat by a `LogPlugin`
     layer (`crates/game/src/android_diagnostics.rs`): every warning, plus
     renderer `info` lines, including wgpu's `Caught rendering error: ...`
     validation text and `Quitting the application due to ... RenderError`.
  A render error also writes its full `RenderError` (type, description,
  source) as `[diag] render error: ...` before the app exits, because the
  default Bevy handler only prints the error type.
  The launcher's Diagnostics tab renders the last 120 lines of the crash log
  on screen, so a crash can be diagnosed from a screenshot without USB access.

## GPU backends

- GLES 3.x is the only backend requested on Android: `supported_wgpu_backends()`
  returns `Some(Backends::GL)`. Requesting Vulkan *and* GL makes wgpu connect the
  `ANativeWindow` to Vulkan while enumerating, and the GLES fallback then fails
  with `EGL_BAD_ALLOC` ("already connected to another API"), which kills the app
  at startup. The GLES path uses the same driver as the platform compositor.
- `raw_vulkan_init` is **disabled** on Android: it creates a Vulkan-only wgpu
  instance and therefore bypasses the GLES fallback.
- `POLYGON_MODE_LINE` is only requested on desktop.
- GLES advertises `max_storage_buffers_per_shader_stage == 0` on many devices,
  so compute-based features degrade instead of failing: Hanabi only registers
  its asset types, GPU clustering falls back to CPU, and sparse buffer updates
  are disabled.

