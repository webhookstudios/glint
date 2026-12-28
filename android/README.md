# Glint for Android

Glint's photo library and editor for the phone. It uses the same picture engine as the
desktop Glint (`../crates/glint-core`), with screens made for Android. Originals are
never changed: every edit is saved as a new copy in Pictures/Glint.

## Layout

- `rust/`: the bridge to `glint-core` (crate `glint-mobile`). Rendering, export and the
  non-pixel calls are in `rust/src/engine.rs`; the phone's looks and their strength are in `rust/src/looks.rs`.
- `app/src/main/java/.../core/`: the photo library (MediaStore), the open picture, saved edits,
  drafts of unsaved edits, and collage layouts and drawing (`Collage.kt`).
- `app/src/main/java/.../ui/`: the screens (Compose). The editor is `EditorPage.kt`, with heal,
  masks and the tone curve in `EditorTools.kt`; the collage maker is `CollagePage.kt`.
- `tools/icons.py`: makes the icon drawables from Phosphor.

## Build

Needs the Android SDK (API 36), an NDK, and Rust with the
`aarch64-linux-android` and `x86_64-linux-android` targets.

    ./gradlew :app:assembleDebug      # also builds the Rust part
    ./gradlew :app:assembleRelease    # small version, as published: one APK per chip type

## Test

    (cd rust && cargo test --release)

## Rules to keep

- Originals are never modified. Edits, collages and shares are new files.
- Sliders only move with a clearly sideways drag, so scrolling past one never changes it.
- Marks drawn over the picture (heal spots, mask handles) stay the same size on screen at any zoom.

## Before a release

- Raise `versionCode` and `versionName` in `app/build.gradle.kts`.
- Published versions are signed with the webhookstudios Android key, read from `~/.config/webhookstudios/android-release.properties`
  (or the file `ANDROID_RELEASE_KEY` names). It isn't in the project. Android only installs an update signed with the same key, so
  it has to be kept. Without it, a build is signed for trying out, and can't replace a published one.
- Publish the arm64 APK as `Glint-<version>-android.apk` under the tag `android-v<version>` in the Glint repository, never as the
  latest release: that one is the desktop app's, which Grove looks for.

## Not here yet

- Automatic masks (subject and sky), which the desktop has.
- Favorites and the trash need Android 11 or later; on Android 10 they are hidden.
