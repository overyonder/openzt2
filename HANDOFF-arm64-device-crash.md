# HANDOFF: OpenZT2 Android crashes on a real arm64 phone right after "Startup systems ran"

You are continuing work on the OpenZT2 Android port (Rust + Bevy reimplementation of Zoo Tycoon 2).
Fix the crash described below at its root cause.

## LOCATION

- Repo: `/media/fanom/New Volume/opencode/openzt2-android` (NOT a git repo; the files on disk are the source of truth)
- Entry point / error site: `crates/game/src/lib.rs` (`main`, `run_game_application`, lines ~224-243)
- Published build: `https://github.com/fanomdev/openzt2/releases/tag/android-arm64-v1.2.1-v36`
  (`openzt2-arm64-v1.2.1-v36.apk`, `openzt2-x86_64-v1.2.1-v36.apk`, versionCode 36, versionName 1.2.1, package `com.fanomdev.openzt2.v2`)

## SYMPTOM (real phone, arm64)

START GAME on a physical Android phone. The launcher validates the archives, the game process starts,
and then the game exits by itself and control returns to the launcher front page.

`openzt2-crash.log` from the phone (transcribed from screenshots):

```
Crash log (openzt2-crash.log):
[java] START GAME tapped, install OK, 3 archive(s) ready
OK x300_000.z2f (306223550 bytes)
OK x301_000.z2f (618013504 bytes)
OK x302_000.z2f (323156148 bytes)
OK 11 extra .z2f archive(s) found and will load
[2026-12-13 18:58:44] [java] GameActivity onCreate, native library not loaded yet
[2026-12-13 18:58:44] [java] GameActivity onCreate returned (game loop ended or suspended)
[stage] native entry reached
[stage] game process confirmed; reading launch configuration
[stage] found 14 game archives
[stage] plugins added; starting app.run()
[stage] Startup systems ran
[stage] app.run() returned an error
OpenZT2 exited: game application exited with an error
```

Then the Java lines repeat on each retry, and finally the launcher front page text
("Pick the Zoo Tycoon 2 folder ... Then tap START GAME.") is shown again.

## WHAT THIS TELLS YOU (and what it hides)

- The Java launcher side, archive validation, native entry, launch configuration and plugin setup all succeed.
- The failure is `App::run()` returning `AppExit::Error`, logged at `crates/game/src/lib.rs` ~line 235:
  `if game_application.run().is_error() { log_stage("app.run() returned an error"); Err(std::io::Error::other("game application exited with an error")) }`
- **The real error is NOT in `openzt2-crash.log`.** It is in logcat (wgpu validation error, a panic caught by
  `catch_unwind` in `main`, or a subsystem requesting exit). Do not guess from the crash log alone.

## PRIOR CONTEXT YOU SHOULD KNOW

- Android uses the GLES wgpu backend only: `supported_wgpu_backends()` in `crates/game/src/lib.rs` returns
  `Some(Backends::GL)`. Asking for Vulkan + GL makes wgpu fail with `EGL_BAD_ALLOC` on Android.
- GLES 3.x devices enforce `max_sampled_textures_per_shader_stage` >= 16 and many do not support
  `CUBE_ARRAY_TEXTURES`. Earlier validation errors on an emulator were:
  `Capability Capabilities(CUBE_ARRAY_TEXTURES) is required` for the mesh view bind group, and
  `Too many bindings of type SampledTextures ... limit is 16, count was 19` for `alpha_blend_mesh_pipeline`.
- Bevy is patched via `[patch."https://github.com/bevyengine/bevy"]` in `Cargo.toml`. Check which crates are
  vendored (`vendor/bevy_render`, `vendor/bevy_image`, `vendor/bevy_pbr`, ...) before assuming a patch exists.
- On an x86_64 emulator, an earlier build reached launcher -> splash -> main menu -> Freeform map selection ->
  Alpine map load -> live world with HUD and touch input. The device GPU/driver may hit different limits.
- `EffectPassMaterial` (D3D9 effect programs from the original game) is partially stubbed on Android
  (`crates/d3d9-effects/src/android_stubs.rs`); black terrain / untextured effect-driven surfaces are a
  known gap, not this crash. The APK builds, installs, loads textures and runs the game; some animations
  (globe, animals) are still static.
- The app needs 4 GB RAM or more.

## YOUR TASK

1. **Get the real error first. Do not change code before you have it.**
   - Connect the phone with adb (`adb devices`), then:
     `adb logcat -c`, reproduce START GAME, then
     `adb logcat -d -s RustStdoutStderr` (strip ANSI: `| sed 's/\x1b\[[0-9;]*m//g'`)
     and `adb logcat -d | grep -iE 'wgpu|validation|panic|openzt2|bevy|vulkan|gl_|EGL'`
   - If adb is unavailable, add targeted logging that records the actual `AppExit` payload and any render
     error text into `openzt2-crash.log`, then ask the user for the log. Surface the error; never swallow it.
2. **Identify the root cause.** Likely candidates: a GLES/wgpu validation error on this GPU (shader
   capability, sampler or uniform limits), an Android-specific panic, or a system that sets `AppExit::Error`.
3. **Fix the root cause.** If it is a GPU limit, make the renderer degrade correctly for that limit (e.g. a
   real fallback in the vendored Bevy crate), do not special-case the error message.
4. **Verify.** Rebuild, reinstall on the device, run START GAME, and show the log after the fix.

## HARD RULES

- Do NOT hide errors: no custom `RenderErrorHandler` that swallows validation errors, no disabling systems,
  no fake loading screens, no claiming success you have not observed.
- Do NOT redo work that already works (launcher validation, touch input, main menu, map selection on x86_64).
- Keep changes consistent with the existing code style.

## BUILD AND PACKAGE

From the repo root:

```
bash dist/build-abi.sh arm64-v8a          # cargo ndk, NDK 27.2, 16 KB page alignment
bash dist/build-abi.sh x86_64
PKG_DIR=/tmp/opencode/openzt2-apk bash dist/package-apk.sh arm64-v8a \
  /tmp/opencode/openzt2-apk/lib-arm64-v8a/libopenzt2.so 36 noextract /tmp/opencode/openzt2-arm64.apk
```

- Keystore: `~/.local/share/openzt2/openzt2-release.jks`, store/key password `openzt2`, alias `openzt2`.
- arm64 release build is ~25 min on this 4-core machine; x86_64 ~13-15 min. Cargo builds serialize on the
  target-dir lock, so run them one at a time.
- `package-apk.sh` needs `PKG_DIR` to exist; use absolute paths for its arguments (it `cd`s internally).

## DELIVERABLE

A short report with:
1. The real error text (logcat excerpt).
2. Root cause.
3. The fix (files changed).
4. Verification evidence (device log after the fix).
5. What remains untested.
