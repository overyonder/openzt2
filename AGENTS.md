# Rules for changing OpenZT2 Android

These rules are binding for anyone (human or AI) editing this repository. A
change that breaks one of them is not finished and must not be published.

## 1. Never ship a crash

- Do not change anything in the app that makes it crash, hang, or lose a
  working feature. If a change cannot be proven not to, revert it.
- Before any APK is published, install that exact APK on an emulator and
  confirm the launcher opens to the Home screen, all three tabs render, and
  `adb logcat -d -b crash` has no entry for `com.fanomdev.openzt2.v2`.
- Test at least two Android API levels: **26** (`minSdk`) and **30**. A build
  checked on only one API level is not verified. Build 47 shipped a launcher
  that crashed on every Android 11 phone because it was only checked on API 26.
- Never call a Window/View API that depends on the decor view before
  `setContentView()` has installed it. `getWindow().getInsetsController()`
  throws `NullPointerException` on API 30 until then. Guard every API-level
  branch with `Build.VERSION.SDK_INT` and actually run both sides of the guard.
- Every `catch` must either fix something harmless (closing a stream) or show
  the error to the user and write it to `openzt2-crash.log`. Never swallow an
  error that leaves the user stuck.
- If an emulator cannot reproduce a device-only problem, say so in the release
  notes instead of guessing.

## 2. No unrelated changes

- Change only what the task asks for. Do not refactor, reword, restyle, or
  "clean up" neighbouring code, other screens, gameplay, the native library,
  saves, or game files.
- A launcher or UI change must not touch `crates/`, `vendor/`, `Cargo.toml`
  or the packaged native libraries. A gameplay change must not touch the
  launcher.
- Keep the existing palette, helpers (`label`, `makeButton`, `shape`, `dp`)
  and layout patterns. Do not add a second way to build a button, card, or
  status message.

## 3. No AI slop

- UI copy: sentence case, plain words, short. No emoji, no exclamation marks,
  no marketing words ("seamless", "powerful", "blazing"), no filler.
- No placeholder content, dead code, commented-out blocks, speculative
  comments, or comments that restate the line below them. A comment explains
  why, not what.
- No new gradients, glass, glows, animated backgrounds, or decorative icons.
  One icon means one thing and is drawn from the existing 24-unit grid.
- Do not claim anything was tested, fixed, or verified unless you ran it and
  saw the result. Release notes state exactly what was tested, on what
  emulator or device and API level, and what was not.

## 4. Release checklist

- Package name stays `com.fanomdev.openzt2.v2`; signing key stays
  `~/.local/share/openzt2/openzt2-release.jks` (`CN=OpenZT2 Debug`).
- `versionCode` increases by one per release; `versionName` stays `1.2.1`.
- Tag: `android-arm64-v1.2.1-v<N>`. Assets:
  - `openzt2-arm64-v1.2.1-v<N>.apk` (normal, stored 16 KB-aligned lib)
  - `openzt2-arm64-v1.2.1-v<N>-small.apk` (same build, compressed lib)
  - `openzt2-x86_64-v1.2.1-v<N>.apk`
  - `openzt2-x86_64-v1.2.1-v<N>-small.apk`
  - `zoo-tycoon-2-logo.png`
- The update checker in the launcher reads the GitHub *latest release* and
  compares the number in the tag suffix (`-v<N>`) with the installed
  `versionCode`. Newer installed build > release build means no update card.
- Before publishing, verify every APK: `aapt2 dump badging` (package,
  versionCode, `android.permission.INTERNET`), `apksigner verify --print-certs`
  (same SHA-256 as the previous release), `zipalign -c -P 16 4`, and that
  `classes.dex` has the same CRC in all four files.
- Never overwrite or delete APKs already shipped in `dist/` or in a published
  release.
